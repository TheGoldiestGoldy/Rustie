// SPDX-License-Identifier: GPL-3.0-or-later
//! Per-voice disk read-ahead transport for streamed assets.
//!
//! This stage owns the realtime contract between a playback voice and one
//! normal-priority reader thread:
//!
//! - [`MediaTransport`] (control thread) owns the reader thread and a registry
//!   of voices. It allocates every voice's SPSC ring and interpolation history
//!   off the audio path and joins the thread on shutdown.
//! - The reader thread owns all file handles and reusable I/O buffers. It
//!   services the emptiest voice first, reads through the checksummed
//!   [`BlockingReader`] in roughly 64 KiB segments, and keeps each ring filled
//!   two seconds of source frames ahead of the voice's published position in
//!   its playback direction. It never blocks, locks, allocates or joins on
//!   behalf of the audio thread.
//! - [`VoiceReader`] is the audio-thread consumer. Every method is
//!   non-blocking, lock-free and allocation-free; buffers are allocated at
//!   construction. The ring carries tagged segments (generation, first frame,
//!   count), so data from an in-flight read that finished after a seek is
//!   rejected instead of played.
//!
//! Forward voices buffer ascending frames; reverse voices buffer descending
//! frames so that the frames a voice finishes first always sit at the ring's
//! reclaimable front. Both directions share one fill window of two seconds of
//! source frames; at high varispeed the same window covers less wall-clock
//! time, which is why capacity is reported in source frames.
//!
//! Intentional silence (positions outside the source) never counts as an
//! underrun. A starvation episode is counted once per transition into a gap;
//! recovery fades into the first valid frame of the current generation with an
//! adjacent-sample step within -40 dBFS.
//!
//! Arrangement, Session, export, recording and the graph itself are later
//! integration stages; nothing in the product calls this module yet.

use std::io;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use rtrb::{Consumer, Producer, RingBuffer};

use crate::graph::StereoFrame;

use super::cache::StreamedAsset;
use super::pcm::decode_frame;

/// Source-frame window each ring keeps filled ahead of the voice.
pub const RING_SECONDS: f64 = 2.0;
/// Frames per delivered segment: 8192 frames is 64 KiB of stereo PCM.
const SEGMENT_FRAMES: usize = 8192;
/// Segment tag: generation, first source frame, frame count (4 + 8 + 4).
const SEGMENT_HEADER_BYTES: usize = 16;
/// Stale segments discarded per audio-thread call. One call can therefore
/// always clear the two-second ring of any session rate up to 96 kHz.
const MAX_DISCARD_SEGMENTS_PER_CALL: usize = 32;
/// Ring bytes reclaimed per audio-thread call at most, beyond stale discards.
const MAX_COMMIT_BYTES_PER_CALL: usize = SEGMENT_FRAMES * 8 * 2;
/// Frames kept available at or below the published position so the
/// interpolation bracket never needs data that was already reclaimed.
const BRACKET_BEHIND: i64 = 1;
/// Frames kept available above a reverse voice's position for the same reason.
const BRACKET_AHEAD: i64 = 2;
/// Shortest fade applied at a starvation boundary.
pub const FADE_MIN_FRAMES: u32 = 64;
/// Adjacent-sample step bound across a fade: -40 dBFS.
pub const FADE_STEP_LIMIT: f32 = 0.01;
/// Longest fade the step bound can require for sample peaks up to 5.12.
pub const FADE_MAX_FRAMES: u32 = 512;
/// Interpolation window held in the voice: the bracket plus slack so a 1x
/// forward pass pulls roughly one window per span instead of per frame.
const WINDOW_FRAMES: usize = 16;
/// Idle reader sleep when every ring is filled.
const IDLE_SLEEP: Duration = Duration::from_millis(2);

/// Playback direction through the source, published with each position.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    Forward,
    Reverse,
}

impl Direction {
    fn discriminant(self) -> u32 {
        u32::from(self == Direction::Reverse)
    }
}

/// Result of one plain-path render block.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct FillReport {
    /// Frames taken from valid ring data (fade frames included).
    pub valid: usize,
    /// Frames of silence: intentional boundaries and starvation.
    pub silent: usize,
    /// A starvation episode began in this block.
    pub episode: bool,
    /// The render crossed the end of the source.
    pub eof: bool,
}

/// Result of one interpolated source read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FrameStatus {
    /// A PCM frame; source-boundary brackets read as zero, matching
    /// `graph.rs::read_clip_frame`.
    Valid(StereoFrame),
    /// The position is outside the source: intentional silence.
    OutOfRange,
    /// The position is inside the source but its frames are not currently
    /// buffered; the caller treats this like a starvation gap.
    Unavailable,
}

/// Result of one seam sample.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SeamStatus {
    Valid,
    OutOfRange,
    Unavailable,
}

/// Voice state shared between the audio/control threads and the reader.
#[derive(Debug)]
struct VoiceShared {
    /// Retention and fill boundary in source frames; advanced by the audio
    /// thread. Forward: the lowest frame still needed. Reverse: the highest.
    position: AtomicI64,
    /// Bumped by the voice on seek, loop wrap or reassignment.
    generation: AtomicU32,
    direction: AtomicU32,
    active: AtomicBool,
}

impl VoiceShared {
    fn new(position: i64, direction: Direction) -> Arc<Self> {
        Arc::new(Self {
            position: AtomicI64::new(position),
            generation: AtomicU32::new(0),
            direction: AtomicU32::new(direction.discriminant()),
            active: AtomicBool::new(true),
        })
    }
}

/// Control-thread handle for one voice.
#[derive(Debug)]
pub struct VoiceControl {
    shared: Arc<VoiceShared>,
}

impl VoiceControl {
    /// Retire the voice. The reader thread stops servicing it and reclaims
    /// its ring and file handles off the audio path. Idempotent.
    pub fn retire(&self) {
        self.shared.active.store(false, Ordering::Release);
    }
}

impl Drop for VoiceControl {
    fn drop(&mut self) {
        self.retire();
    }
}

/// Off-thread producer side of one voice ring. The reader thread uses this
/// internally; tests and offline tooling may fill a voice deterministically.
/// Never call from the audio thread. `start` names the source frame at the
/// payload's first byte; forward segments carry ascending frames, reverse
/// segments carry descending frames.
#[derive(Debug)]
pub struct VoiceProducer {
    producer: Producer<u8>,
    scratch: Vec<u8>,
}

impl VoiceProducer {
    /// Total ring capacity in bytes.
    pub fn capacity_bytes(&self) -> usize {
        self.producer.buffer().capacity()
    }

    /// Publish one tagged segment (header plus PCM frames). Returns false
    /// and keeps the data when the ring cannot fit it or a segment is
    /// oversized.
    pub fn push_segment(&mut self, generation: u32, start: i64, frames: &[StereoFrame]) -> bool {
        if frames.is_empty() || frames.len() > SEGMENT_FRAMES {
            return false;
        }
        let total = SEGMENT_HEADER_BYTES + frames.len() * 8;
        if self.producer.slots() < total {
            return false;
        }
        self.scratch.clear();
        self.scratch.extend_from_slice(&generation.to_le_bytes());
        self.scratch.extend_from_slice(&start.to_le_bytes());
        self.scratch
            .extend_from_slice(&(frames.len() as u32).to_le_bytes());
        for frame in frames {
            self.scratch.extend_from_slice(&frame.left.to_le_bytes());
            self.scratch.extend_from_slice(&frame.right.to_le_bytes());
        }
        use std::io::Write as _;
        self.producer.write_all(&self.scratch).is_ok()
    }
}

/// The ring segment currently held at the front of a consumer. The segment's
/// header bytes are consumed on adoption, so the ring front is always the
/// payload of `start`.
#[derive(Clone, Copy, Debug)]
struct HeadSegment {
    start: i64,
    remaining: u32,
}

/// Copy `out.len()` bytes starting at ring byte `offset`, handling the
/// wrap between the consumer's two slices. Peeks: nothing is consumed.
fn ring_bytes(consumer: &mut Consumer<u8>, offset: usize, out: &mut [u8]) -> bool {
    if offset + out.len() > consumer.slots() {
        return false;
    }
    let Ok(chunk) = consumer.read_chunk(offset + out.len()) else {
        return false;
    };
    let (first, second) = chunk.as_slices();
    if offset < first.len() {
        let from_first = (first.len() - offset).min(out.len());
        out[..from_first].copy_from_slice(&first[offset..offset + from_first]);
        if from_first < out.len() {
            let tail = out.len() - from_first;
            out[from_first..].copy_from_slice(&second[..tail]);
        }
    } else {
        let start = offset - first.len();
        out.copy_from_slice(&second[start..start + out.len()]);
    }
    true
}

/// Audio-thread consumer for one voice.
#[derive(Debug)]
pub struct VoiceReader {
    consumer: Consumer<u8>,
    shared: Arc<VoiceShared>,
    frames: u64,
    ring_bytes: usize,
    generation: u32,
    reversed: bool,
    /// Next source frame the render wants to output.
    play_cursor: i64,
    /// Source frame the next segment must start at (the ring's head start
    /// when a segment is loaded, otherwise the start still awaited).
    expected_next: i64,
    head: Option<HeadSegment>,
    starving: bool,
    fade_in_remaining: u32,
    fade_in_step: f32,
    episodes: u64,
    window: Box<[StereoFrame; WINDOW_FRAMES]>,
    window_base: i64,
    window_len: usize,
}

impl VoiceReader {
    /// Retire this voice; the reader thread reclaims it off the audio path.
    pub fn retire(&mut self) {
        self.shared.active.store(false, Ordering::Release);
    }

    /// Total frames of the source asset.
    pub fn source_frames(&self) -> u64 {
        self.frames
    }

    /// Bytes of this voice's ring allocation (storage audit, not PCM).
    pub fn ring_capacity_bytes(&self) -> usize {
        self.ring_bytes
    }

    /// Starvation episodes counted for this voice so far.
    pub fn underrun_episodes(&self) -> u64 {
        self.episodes
    }

    /// Current seek generation of this voice. The reader tags segments with
    /// it and the consumer rejects every other generation.
    pub fn generation(&self) -> u32 {
        self.generation
    }

    /// Currently published retention/fill boundary. The reader thread keeps
    /// the ring filled from this position in the voice's playback direction.
    pub fn published_boundary(&self) -> i64 {
        self.shared.position.load(Ordering::Acquire)
    }

    /// Frames currently buffered for this voice (tags excluded). Peeks the
    /// ring without consuming; only the front segment's header has been
    /// consumed, later ones are counted through their headers.
    pub fn buffered_frames(&mut self) -> u64 {
        let mut total = 0u64;
        let mut offset = 0usize;
        if let Some(segment) = self.head {
            total += segment.remaining as u64;
            offset = segment.remaining as usize * 8;
        }
        let mut header = [0u8; SEGMENT_HEADER_BYTES];
        while ring_bytes(&mut self.consumer, offset, &mut header) {
            let count = u32::from_le_bytes(
                header[12..16]
                    .try_into()
                    .expect("four-byte segment frame count"),
            );
            total += count as u64;
            offset += SEGMENT_HEADER_BYTES + count as usize * 8;
        }
        total
    }

    /// Seek to `position` in the source. Bumps the generation so buffered
    /// data and in-flight reads from the old position are rejected by tag.
    /// The ring refills from the new position; until data arrives the voice
    /// renders starvation behaviour. Audio-thread safe: it only stores and
    /// reclaims the current segment's remaining frames (at most one segment).
    pub fn seek(&mut self, position: u64, direction: Direction) {
        // Reclaim the partially consumed front segment so the ring starts
        // at a segment boundary again; its data is stale by generation.
        if let Some(segment) = self.head.take() {
            let bytes = segment.remaining as usize * 8;
            if let Ok(chunk) = self.consumer.read_chunk(bytes) {
                chunk.commit_all();
            }
        }
        let generation = self.shared.generation.fetch_add(1, Ordering::AcqRel) + 1;
        self.generation = generation;
        self.reversed = direction == Direction::Reverse;
        self.shared
            .direction
            .store(direction.discriminant(), Ordering::Release);
        self.play_cursor = position as i64;
        let boundary = self.retention_boundary();
        self.shared.position.store(boundary, Ordering::Release);
        self.expected_next = boundary;
        self.head = None;
        self.starving = false;
        self.fade_in_remaining = 0;
        self.window_len = 0;
    }

    /// Retention and fill boundary for the current cursor and direction.
    fn retention_boundary(&self) -> i64 {
        if self.reversed {
            (self.play_cursor + BRACKET_AHEAD).min(self.frames.saturating_sub(1) as i64)
        } else {
            (self.play_cursor - BRACKET_BEHIND).max(0)
        }
    }

    /// Render the next plain block (integer positions, one source frame per
    /// output frame) from the ring into `out`. Reverse walks the source
    /// backwards; both directions stay bit-identical to the cached PCM when
    /// valid data remains available and no seek or underrun occurs.
    pub fn fill(&mut self, out: &mut [StereoFrame]) -> FillReport {
        let mut report = FillReport::default();
        let mut run_start = 0usize;
        let mut last_valid = StereoFrame::ZERO;
        for index in 0..out.len() {
            let wanted = self.play_cursor;
            if wanted < 0 || wanted as u64 >= self.frames {
                report.eof |= wanted as u64 >= self.frames;
                out[index] = StereoFrame::ZERO;
                report.silent += 1;
                self.advance_cursor();
                continue;
            }
            match self.pull_frame(wanted) {
                Some(frame) => {
                    if self.starving {
                        self.starving = false;
                        let length = fade_length(frame);
                        // The first recovered frame already carries 1/length
                        // of its own amplitude, so the step from silence is
                        // bounded and the first valid frame is audible.
                        self.fade_in_remaining = length - 1;
                        self.fade_in_step = 1.0 / length as f32;
                        run_start = index;
                    }
                    let frame = if self.fade_in_remaining > 0 {
                        let gain = 1.0 - self.fade_in_remaining as f32 * self.fade_in_step;
                        self.fade_in_remaining -= 1;
                        StereoFrame {
                            left: frame.left * gain,
                            right: frame.right * gain,
                        }
                    } else {
                        frame
                    };
                    out[index] = frame;
                    last_valid = frame;
                    report.valid += 1;
                    self.advance_cursor();
                }
                None => {
                    if !self.starving {
                        self.starving = true;
                        self.episodes += 1;
                        report.episode = true;
                        // Fade this block's own valid run into silence so no
                        // step larger than the bound crosses the boundary.
                        // Frames already returned by earlier blocks cannot
                        // be revised; the two-second read-ahead makes that
                        // residual boundary step a rare degraded mode that
                        // is documented with the stage.
                        let reachable = index - run_start;
                        let length = fade_length(last_valid);
                        let ramp = (length as usize).min(reachable);
                        if ramp > 0 {
                            for step in 0..ramp {
                                let target = index - ramp + step;
                                let gain = 1.0 - (step + 1) as f32 / (ramp + 1) as f32;
                                out[target].left *= gain;
                                out[target].right *= gain;
                            }
                        }
                    }
                    out[index] = StereoFrame::ZERO;
                    report.silent += 1;
                    self.advance_cursor();
                }
            }
        }
        self.publish();
        report
    }

    /// Publish the retention boundary for the cursor's new position and
    /// reclaim ring data the render has finished with.
    pub fn advance_to(&mut self, play_pos: f64) {
        let floor = if play_pos.is_finite() && play_pos >= 0.0 {
            play_pos.floor() as i64
        } else {
            0
        };
        if self.reversed {
            self.play_cursor = floor.max(self.play_cursor);
            let boundary = (floor + BRACKET_AHEAD).min(self.frames.saturating_sub(1) as i64);
            self.shared.position.store(boundary, Ordering::Release);
            self.commit_played(boundary);
            self.align_expected(boundary);
        } else {
            self.play_cursor = floor;
            let boundary = (floor - BRACKET_BEHIND).max(0);
            self.shared.position.store(boundary, Ordering::Release);
            self.commit_below(boundary);
            self.align_expected(boundary);
        }
    }

    /// When the ring has fully drained, the next segment must carry the
    /// published boundary (the reader always restarts a generation from
    /// there), so the awaited start follows the boundary instead of the
    /// position the drained data happened to end at.
    fn align_expected(&mut self, boundary: i64) {
        if self.head.is_none() && self.consumer.slots() < SEGMENT_HEADER_BYTES {
            self.expected_next = boundary;
        }
    }

    /// Read one interpolated source frame at the current render position.
    /// Call `advance_to` for the block first. Integer positions take a direct
    /// copy; fractional positions use the same four-point Hermite formula
    /// and boundary behaviour as `graph.rs::read_clip_frame`.
    pub fn frame_at(&mut self, play_pos: f64) -> FrameStatus {
        if !play_pos.is_finite() || play_pos < 0.0 || play_pos as u64 >= self.frames {
            return FrameStatus::OutOfRange;
        }
        let floor = play_pos.floor();
        let fraction = (play_pos - floor) as f32;
        let floor_index = floor as i64;
        let low = (floor_index - BRACKET_BEHIND).max(0);
        let bracket_high = (floor_index + BRACKET_AHEAD).min(self.frames as i64 - 1);
        let covered = self.window_len > 0
            && low >= self.window_base
            && bracket_high < self.window_base + self.window_len as i64;
        if !covered && !self.pull_window(low) {
            if !self.starving {
                self.starving = true;
                self.episodes += 1;
            }
            self.window_len = 0;
            return FrameStatus::Unavailable;
        }
        if self.starving {
            self.starving = false;
        }
        let offset = (low - self.window_base) as usize;
        let at = |index: i64| -> StereoFrame {
            let within = index - low;
            if within < 0 || index as u64 >= self.frames || (within as usize) >= self.window_len {
                StereoFrame::ZERO
            } else {
                self.window[offset + within as usize]
            }
        };
        if fraction == 0.0 {
            return FrameStatus::Valid(at(floor_index));
        }
        let (a, b, c, d) = (
            at(floor_index - 1),
            at(floor_index),
            at(floor_index + 1),
            at(floor_index + 2),
        );
        FrameStatus::Valid(StereoFrame {
            left: hermite(a.left, b.left, c.left, d.left, fraction),
            right: hermite(a.right, b.right, c.right, d.right, fraction),
        })
    }

    fn advance_cursor(&mut self) {
        self.play_cursor = if self.reversed {
            self.play_cursor.saturating_sub(1)
        } else {
            self.play_cursor.saturating_add(1)
        };
    }

    /// Publish the boundary for the cursor's current position and reclaim
    /// finished data.
    fn publish(&mut self) {
        let boundary = self.retention_boundary();
        self.shared.position.store(boundary, Ordering::Release);
        if self.reversed {
            self.commit_played(boundary);
        } else {
            self.commit_below(boundary);
        }
        self.align_expected(boundary);
    }

    /// Discard stale segments, then adopt the front segment (consuming its
    /// header) if it carries the awaited start.
    fn sync_head(&mut self) -> bool {
        let mut discards = 0;
        loop {
            if self.head.is_some() {
                return true;
            }
            let Some((generation, start, frames)) = self.peek_header() else {
                return false;
            };
            if generation != self.generation || start != self.expected_next || frames == 0 {
                if discards >= MAX_DISCARD_SEGMENTS_PER_CALL {
                    return false;
                }
                let bytes = SEGMENT_HEADER_BYTES + frames as usize * 8;
                let Ok(chunk) = self.consumer.read_chunk(bytes) else {
                    return false;
                };
                chunk.commit_all();
                discards += 1;
                continue;
            }
            let Ok(chunk) = self.consumer.read_chunk(SEGMENT_HEADER_BYTES) else {
                return false;
            };
            chunk.commit_all();
            self.head = Some(HeadSegment {
                start,
                remaining: frames,
            });
            self.expected_next = if self.reversed {
                start - frames as i64
            } else {
                start + frames as i64
            };
            return true;
        }
    }

    /// Copy the segment header at the front without consuming it.
    fn peek_header(&mut self) -> Option<(u32, i64, u32)> {
        let mut header = [0u8; SEGMENT_HEADER_BYTES];
        if !ring_bytes(&mut self.consumer, 0, &mut header) {
            return None;
        }
        Some((
            u32::from_le_bytes(header[0..4].try_into().expect("four-byte generation")),
            i64::from_le_bytes(header[4..12].try_into().expect("eight-byte start")),
            u32::from_le_bytes(header[12..16].try_into().expect("four-byte count")),
        ))
    }

    /// Fetch the frame at source index `wanted`, or `None` when the buffered
    /// run does not cover it. A segment that lies fully behind the cursor is
    /// reclaimed while crossing it; at most a few segments are crossed per
    /// call so cleanup stays bounded in the render block.
    fn pull_frame(&mut self, wanted: i64) -> Option<StereoFrame> {
        for _ in 0..4 {
            if !self.sync_head() {
                return None;
            }
            let segment = self.head.expect("sync_head loaded the front");
            let offset = if self.reversed {
                segment.start - wanted
            } else {
                wanted - segment.start
            };
            if offset < 0 {
                // The buffered run starts above the want: a real gap.
                return None;
            }
            if offset < segment.remaining as i64 {
                let byte_offset = offset as usize * 8;
                let mut bytes = [0u8; 8];
                if !ring_bytes(&mut self.consumer, byte_offset, &mut bytes) {
                    return None;
                }
                return Some(decode_frame(&bytes));
            }
            // The want lies beyond this segment, which is now fully behind
            // the cursor: reclaim its payload and try the next segment.
            let bytes = segment.remaining as usize * 8;
            if bytes > MAX_COMMIT_BYTES_PER_CALL {
                return None;
            }
            let Ok(chunk) = self.consumer.read_chunk(bytes) else {
                return None;
            };
            chunk.commit_all();
            self.head = None;
        }
        None
    }

    /// Reclaim ring data below `boundary`. Forward voices finish with lower
    /// frames first, so those sit at the ring's front. Bounded per call.
    fn commit_below(&mut self, boundary: i64) {
        let mut budget = MAX_COMMIT_BYTES_PER_CALL;
        loop {
            if !self.sync_head() {
                return;
            }
            let segment = self.head.expect("sync_head loaded the front");
            if segment.start >= boundary {
                return;
            }
            let frames = (boundary - segment.start).min(segment.remaining as i64);
            let bytes = frames as usize * 8;
            if bytes > budget {
                return;
            }
            let Ok(chunk) = self.consumer.read_chunk(bytes) else {
                return;
            };
            chunk.commit_all();
            budget -= bytes;
            self.head = Some(HeadSegment {
                start: segment.start + frames,
                remaining: segment.remaining - frames as u32,
            });
            if self.head.expect("kept").remaining == 0 {
                self.head = None;
            }
        }
    }

    /// Reclaim ring data above `boundary`. Reverse voices finish with higher
    /// frames first, so those sit at the ring's front. Bounded per call.
    fn commit_played(&mut self, boundary: i64) {
        let mut budget = MAX_COMMIT_BYTES_PER_CALL;
        loop {
            if !self.sync_head() {
                return;
            }
            let segment = self.head.expect("sync_head loaded the front");
            if segment.start <= boundary {
                return;
            }
            let frames = (segment.start - boundary).min(segment.remaining as i64);
            let bytes = frames as usize * 8;
            if bytes > budget {
                return;
            }
            let Ok(chunk) = self.consumer.read_chunk(bytes) else {
                return;
            };
            chunk.commit_all();
            budget -= bytes;
            self.head = Some(HeadSegment {
                start: segment.start - frames,
                remaining: segment.remaining - frames as u32,
            });
            if self.head.expect("kept").remaining == 0 {
                self.head = None;
            }
        }
    }

    /// Pull an interpolation window starting at `low`. The window keeps its
    /// own copy, so segments the window fully absorbs are reclaimed from
    /// the front. Anything outside the retained or available range reports
    /// failure so the caller sees a gap.
    fn pull_window(&mut self, low: i64) -> bool {
        let available_end = if self.reversed {
            (self.play_cursor + BRACKET_AHEAD).min(self.frames as i64 - 1)
        } else {
            self.frames as i64 - 1
        };
        let needed = WINDOW_FRAMES
            .min((available_end - low + 1).max(0) as usize)
            .max(1);
        let mut filled = 0usize;
        while filled < needed {
            if !self.sync_head() {
                break;
            }
            let segment = self.head.expect("sync_head loaded the front");
            let wanted = low + filled as i64;
            let offset = if self.reversed {
                segment.start - wanted
            } else {
                wanted - segment.start
            };
            if offset < 0 {
                break;
            }
            if offset >= segment.remaining as i64 {
                // The window's want is past this segment: reclaim it and
                // continue with the next one.
                let bytes = segment.remaining as usize * 8;
                if bytes > MAX_COMMIT_BYTES_PER_CALL {
                    break;
                }
                let Ok(chunk) = self.consumer.read_chunk(bytes) else {
                    break;
                };
                chunk.commit_all();
                self.head = None;
                continue;
            }
            let take = (needed - filled).min((segment.remaining as i64 - offset) as usize);
            let byte_offset = offset as usize * 8;
            for slot in 0..take {
                let mut bytes = [0u8; 8];
                if !ring_bytes(&mut self.consumer, byte_offset + slot * 8, &mut bytes) {
                    break;
                }
                self.window[filled + slot] = decode_frame(&bytes);
            }
            if self.reversed {
                // Reverse segments carry descending frames; the window is
                // ascending by source index.
                self.window[filled..filled + take].reverse();
            }
            filled += take;
            let consumed = offset as usize + take;
            let Ok(chunk) = self.consumer.read_chunk(consumed * 8) else {
                break;
            };
            chunk.commit_all();
            if consumed >= segment.remaining as usize {
                self.head = None;
            } else {
                self.head = Some(HeadSegment {
                    start: if self.reversed {
                        segment.start - consumed as i64
                    } else {
                        segment.start + consumed as i64
                    },
                    remaining: segment.remaining - consumed as u32,
                });
            }
        }
        self.window_base = low;
        self.window_len = filled;
        filled >= needed
    }
}

/// Four-point Hermite interpolation, identical to `drum_rack::hermite`.
fn hermite(xm1: f32, x0: f32, x1: f32, x2: f32, t: f32) -> f32 {
    let c1 = 0.5 * (x1 - xm1);
    let c2 = xm1 - 2.5 * x0 + 2.0 * x1 - 0.5 * x2;
    let c3 = 0.5 * (x2 - xm1) + 1.5 * (x0 - x1);
    ((c3 * t + c2) * t + c1) * t + x0
}

/// Fade length for a boundary frame: at least [`FADE_MIN_FRAMES`], extended
/// so the adjacent-sample step of the linear ramp meets the -40 dBFS bound.
fn fade_length(frame: StereoFrame) -> u32 {
    let peak = frame.left.abs().max(frame.right.abs()).clamp(0.0, 5.12);
    (FADE_MIN_FRAMES.max((peak / FADE_STEP_LIMIT).ceil() as u32)).min(FADE_MAX_FRAMES)
}

/// One reader-thread voice entry.
struct VoiceSlot {
    shared: Arc<VoiceShared>,
    producer: VoiceProducer,
    reader: super::BlockingReader,
    frames: u64,
    fill_gen: u32,
    fill_pos: i64,
    next_fill: i64,
    failed: bool,
}

struct TransportInner {
    voices: Mutex<Vec<VoiceSlot>>,
    shutdown: AtomicBool,
    fill_frames: u64,
    ring_bytes: usize,
}

impl std::fmt::Debug for TransportInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let voices = self
            .voices
            .lock()
            .map(|voices| voices.len())
            .unwrap_or_default();
        f.debug_struct("TransportInner")
            .field("voices", &voices)
            .field("fill_frames", &self.fill_frames)
            .field("ring_bytes", &self.ring_bytes)
            .finish()
    }
}

/// Control-thread owner of the single reader thread and all voices.
#[derive(Debug)]
pub struct MediaTransport {
    inner: Arc<TransportInner>,
    handle: Option<JoinHandle<()>>,
}

impl MediaTransport {
    /// Start the transport for one session rate. Every voice ring holds at
    /// least [`RING_SECONDS`] of source frames plus one full segment of
    /// slack; the raw byte capacity is reported separately so memory can be
    /// audited.
    pub fn new(sample_rate: u32) -> Self {
        let rate = sample_rate.max(1) as f64;
        let fill = (RING_SECONDS * rate).ceil() as u64;
        let headers = fill.div_ceil(SEGMENT_FRAMES as u64) as usize * SEGMENT_HEADER_BYTES;
        let slack = SEGMENT_HEADER_BYTES + SEGMENT_FRAMES * 8;
        let ring_bytes = fill as usize * 8 + headers + slack;
        let inner = Arc::new(TransportInner {
            voices: Mutex::new(Vec::new()),
            shutdown: AtomicBool::new(false),
            fill_frames: fill,
            ring_bytes,
        });
        let worker = Arc::clone(&inner);
        let handle = thread::Builder::new()
            .name("media-read-ahead".into())
            .spawn(move || reader_loop(worker))
            .expect("reader thread spawns");
        Self {
            inner,
            handle: Some(handle),
        }
    }

    /// Per-voice ring storage in bytes (the transport's mutable share).
    pub fn ring_storage_bytes(&self) -> usize {
        self.inner.ring_bytes
    }

    /// Source frames kept filled ahead of each voice's position.
    pub fn fill_frames(&self) -> u64 {
        self.inner.fill_frames
    }

    /// Create a voice for a streamed asset, starting at `start`. The ring and
    /// interpolation history are allocated here on the calling thread; the
    /// reader thread takes the producer side and opens its own blocking
    /// reader, so the audio path never opens, closes, allocates or joins.
    pub fn create_voice(
        &self,
        asset: &Arc<StreamedAsset>,
        start: u64,
        direction: Direction,
    ) -> io::Result<(VoiceControl, VoiceReader)> {
        let (control, voice, producer) = self.voice_parts(asset, start, direction)?;
        let frames = voice.frames;
        let shared = Arc::clone(&voice.shared);
        let boundary = voice.retention_boundary();
        let slot = VoiceSlot {
            shared,
            producer,
            reader: asset.blocking_reader()?,
            frames,
            fill_gen: 0,
            fill_pos: boundary,
            next_fill: boundary,
            failed: false,
        };
        self.inner.voices.lock().map_err(poison)?.push(slot);
        Ok((control, voice))
    }

    /// Create a voice that no reader thread services. Tests and offline
    /// tooling fill it through the returned producer; the audio-thread
    /// consumer behaves identically. Never call from the audio thread.
    pub fn create_idle_voice(
        &self,
        asset: &Arc<StreamedAsset>,
        start: u64,
        direction: Direction,
    ) -> (VoiceControl, VoiceReader, VoiceProducer) {
        self.voice_parts(asset, start, direction)
            .expect("idle voices allocate their ring without I/O")
    }

    fn voice_parts(
        &self,
        asset: &Arc<StreamedAsset>,
        start: u64,
        direction: Direction,
    ) -> io::Result<(VoiceControl, VoiceReader, VoiceProducer)> {
        let frames = asset.source_frame_count();
        let (producer, consumer) = RingBuffer::<u8>::new(self.inner.ring_bytes);
        let cursor = start.min(frames.saturating_sub(1)) as i64;
        let shared = VoiceShared::new(0, direction);
        // Correct the initial boundary for the actual cursor.
        let voice = VoiceReader {
            consumer,
            shared: Arc::clone(&shared),
            frames,
            ring_bytes: self.inner.ring_bytes,
            generation: 0,
            reversed: direction == Direction::Reverse,
            play_cursor: cursor,
            expected_next: 0,
            head: None,
            starving: false,
            fade_in_remaining: 0,
            fade_in_step: 0.0,
            episodes: 0,
            window: Box::new([StereoFrame::ZERO; WINDOW_FRAMES]),
            window_base: 0,
            window_len: 0,
        };
        let boundary = voice.retention_boundary();
        let mut voice = voice;
        voice.shared.position.store(boundary, Ordering::Release);
        voice.expected_next = boundary;
        let control = VoiceControl {
            shared: Arc::clone(&voice.shared),
        };
        let producer = VoiceProducer {
            producer,
            scratch: Vec::with_capacity(SEGMENT_HEADER_BYTES + SEGMENT_FRAMES * 8),
        };
        Ok((control, voice, producer))
    }

    /// Stop the reader thread and join it. Control-thread only.
    pub fn shutdown(mut self) {
        self.stop_and_join();
    }

    fn stop_and_join(&mut self) {
        self.inner.shutdown.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MediaTransport {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

fn poison<T>(_: std::sync::PoisonError<T>) -> io::Error {
    io::Error::other("media transport registry poisoned")
}

/// The single reader thread: services the emptiest active voice first in its
/// playback direction, verifies before and after each read through the
/// blocking reader, and backs off when no ring needs data or a voice stops
/// making progress.
fn reader_loop(inner: Arc<TransportInner>) {
    let mut scratch: Vec<StereoFrame> = Vec::with_capacity(SEGMENT_FRAMES);
    let mut rotation = 0usize;
    while !inner.shutdown.load(Ordering::Acquire) {
        let mut worked = false;
        {
            let mut voices = match inner.voices.lock() {
                Ok(voices) => voices,
                Err(_) => return,
            };
            voices.retain(|slot| slot.shared.active.load(Ordering::Acquire));
            if voices.is_empty() {
                drop(voices);
                thread::sleep(IDLE_SLEEP);
                continue;
            }
            let count = voices.len();
            let mut best: Option<usize> = None;
            let mut best_coverage = u64::MAX;
            for offset in 0..count {
                let index = (rotation + offset) % count;
                let slot = &mut voices[index];
                if slot.failed {
                    continue;
                }
                let Some((generation, position, reverse)) = coherent(slot) else {
                    continue;
                };
                if generation != slot.fill_gen {
                    slot.fill_gen = generation;
                    slot.fill_pos = position;
                    slot.next_fill = position;
                    slot.failed = false;
                } else {
                    // Normal block-to-block advance moves the published
                    // boundary toward the filled region and must not reset
                    // it. Only a backward jump, or the cursor outrunning the
                    // fill, restarts the fill level at the boundary.
                    let jumped = if reverse {
                        position > slot.fill_pos || position < slot.next_fill
                    } else {
                        position > slot.next_fill || position < slot.fill_pos
                    };
                    if jumped {
                        slot.next_fill = position;
                        slot.failed = false;
                    }
                }
                slot.fill_pos = position;
                let coverage = if reverse {
                    slot.next_fill.saturating_sub(position).max(0) as u64
                } else {
                    position.saturating_sub(slot.next_fill).max(0) as u64
                };
                if coverage < best_coverage {
                    best_coverage = coverage;
                    best = Some(index);
                }
            }
            let Some(index) = best else {
                drop(voices);
                thread::sleep(IDLE_SLEEP);
                continue;
            };
            let slot = &mut voices[index];
            let Some((generation, position, reverse)) = coherent(slot) else {
                drop(voices);
                thread::sleep(IDLE_SLEEP);
                continue;
            };
            let take = if reverse {
                let floor = (position - inner.fill_frames as i64).max(0);
                if slot.next_fill <= floor {
                    drop(voices);
                    thread::sleep(IDLE_SLEEP);
                    continue;
                }
                (SEGMENT_FRAMES as i64)
                    .min(slot.next_fill - floor + 1)
                    .min(slot.next_fill + 1) as usize
            } else {
                let ceiling = (position + inner.fill_frames as i64).min(slot.frames as i64);
                if slot.next_fill >= ceiling {
                    drop(voices);
                    thread::sleep(IDLE_SLEEP);
                    continue;
                }
                (SEGMENT_FRAMES as i64).min(ceiling - slot.next_fill) as usize
            };
            scratch.clear();
            scratch.resize(take, StereoFrame::ZERO);
            let read_start = if reverse {
                (slot.next_fill - take as i64 + 1).max(0) as u64
            } else {
                slot.next_fill.max(0) as u64
            };
            match slot.reader.read_at(read_start, &mut scratch) {
                Ok(count) if count > 0 => {
                    if reverse {
                        // The ring's front must hold the frames the voice
                        // finishes first, so reverse playback receives the
                        // segment already descending.
                        scratch[..count].reverse();
                    }
                    let start = if reverse {
                        read_start as i64 + count as i64 - 1
                    } else {
                        read_start as i64
                    };
                    if slot
                        .producer
                        .push_segment(generation, start, &scratch[..count])
                    {
                        slot.next_fill = if reverse {
                            // The next descending segment's top frame.
                            start - count as i64
                        } else {
                            start + count as i64
                        };
                        worked = true;
                    }
                }
                Ok(_) => {}
                Err(_) => {
                    // The asset failed its version or checksum validation.
                    // Back this voice off until it seeks (a new generation)
                    // or retires.
                    slot.failed = true;
                }
            }
            rotation = rotation.wrapping_add(1);
        }
        if !worked {
            thread::sleep(IDLE_SLEEP);
        }
    }
}

/// Read a voice's published state coherently: the generation must not move
/// between the reads, otherwise the reader retries on a later round.
fn coherent(slot: &VoiceSlot) -> Option<(u32, i64, bool)> {
    let generation = slot.shared.generation.load(Ordering::Acquire);
    let position = slot.shared.position.load(Ordering::Acquire);
    let direction = slot.shared.direction.load(Ordering::Acquire) == 1;
    if generation != slot.shared.generation.load(Ordering::Acquire) {
        return None;
    }
    Some((generation, position, direction))
}

/// Immutable RAM sampling of a loop seam: frames just before a loop start
/// (the previous iteration's tail) and the post-wrap frames after it, read
/// from one shared prepared window. Sampling never disturbs a voice cursor,
/// so seam partners of simultaneously rendered sources are safe.
#[derive(Debug)]
pub struct SeamReader {
    window: Arc<super::SampleWindow>,
    base: i64,
    covered: i64,
    frames: u64,
}

impl SeamReader {
    /// Prepare seam coverage for `lookback_frames` before `loop_start` plus
    /// interpolation margin, backed by the asset's shared prepared window.
    /// Fails when the look-back extends past the two-second window. Call from
    /// the control thread; it may read the cache.
    pub fn new(
        asset: &Arc<StreamedAsset>,
        loop_start: u64,
        lookback_frames: u64,
    ) -> io::Result<Self> {
        let frames = asset.source_frame_count();
        let lookback = lookback_frames.max(1);
        let base = loop_start
            .saturating_sub(lookback)
            .saturating_sub(BRACKET_BEHIND as u64);
        let window = asset
            .prepare_window(base)?
            .ok_or_else(|| io::Error::other("seam window starts at the end of the source"))?;
        let span = window.len() as u64;
        if span < lookback + (BRACKET_BEHIND + BRACKET_AHEAD) as u64 {
            return Err(io::Error::other(
                "seam look-back exceeds the two-second window",
            ));
        }
        Ok(Self {
            window,
            base: base as i64,
            covered: span as i64,
            frames,
        })
    }

    /// Sample one source frame. Out-of-range positions are intentional
    /// silence; in-range positions outside the prepared window are
    /// unavailable rather than wrong data.
    pub fn sample(&self, position: f64) -> (StereoFrame, SeamStatus) {
        if !position.is_finite() || position < 0.0 || position as u64 >= self.frames {
            return (StereoFrame::ZERO, SeamStatus::OutOfRange);
        }
        let floor = position.floor();
        let fraction = (position - floor) as f32;
        let index = floor as i64;
        let low = (index - BRACKET_BEHIND).max(0);
        if low < self.base || index + BRACKET_AHEAD >= self.base + self.covered {
            return (StereoFrame::ZERO, SeamStatus::Unavailable);
        }
        let offset = (low - self.base) as usize;
        let at = |frame: i64| -> StereoFrame {
            let within = frame - low;
            if within < 0
                || frame as u64 >= self.frames
                || (within as usize) >= self.covered as usize
            {
                StereoFrame::ZERO
            } else {
                self.window[offset + within as usize]
            }
        };
        if fraction == 0.0 {
            return (at(index), SeamStatus::Valid);
        }
        let (a, b, c, d) = (at(index - 1), at(index), at(index + 1), at(index + 2));
        (
            StereoFrame {
                left: hermite(a.left, b.left, c.left, d.left, fraction),
                right: hermite(a.right, b.right, c.right, d.right, fraction),
            },
            SeamStatus::Valid,
        )
    }

    /// First source frame covered by the prepared window.
    pub fn base(&self) -> i64 {
        self.base
    }

    /// Frames covered by the prepared window.
    pub fn covered_frames(&self) -> u64 {
        self.covered.max(0) as u64
    }
}
