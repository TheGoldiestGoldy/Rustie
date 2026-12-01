//! Session intentions cross the control boundary as one fixed-size ring item.
//! The render thread chooses the grid line when it observes that item.
use crate::graph::{NodeSpec, Source, deliver_live_midi};
use crate::live_plugin::LiveMidiMessage;
use daw_core::{
    Clip, ClipKind, ControllerTarget, GroovePlan, PPQ, PitchGrooves, TempoMap,
    clip_controller_events, groove_clip_notes,
};
use std::sync::{
    Arc,
    atomic::{AtomicU8, AtomicU64, Ordering},
};

pub const SESSION_TRACKS: usize = 48;

#[derive(Debug, Clone, Copy, Default)]
pub enum TrackLaunch {
    #[default]
    Keep,
    Stop,
    Clip(u64),
    Cancel,
}

#[derive(Clone, Copy)]
pub struct SessionLaunch {
    pub grid_ticks: i64,
    pub tracks: [TrackLaunch; SESSION_TRACKS],
}

impl SessionLaunch {
    pub fn new(grid_ticks: i64) -> Self {
        Self {
            grid_ticks: grid_ticks.max(1),
            tracks: [TrackLaunch::Keep; SESSION_TRACKS],
        }
    }
}

#[derive(Debug)]
struct Segment {
    tick: i64,
    frame: f64,
    frames_per_tick: f64,
}

#[derive(Debug)]
pub struct SessionClock(Vec<Segment>);

impl SessionClock {
    pub fn new(map: &TempoMap, rate: u32) -> Result<Self, &'static str> {
        let mut segments: Vec<Segment> = Vec::new();
        for (at, tempo) in map.changes() {
            let tick = at.ticks();
            let frame = segments.last().map_or(0.0, |p| {
                p.frame + (tick - p.tick) as f64 * p.frames_per_tick
            });
            if tempo.micro_bpm() == 0 || rate == 0 {
                return Err("invalid Session clock");
            }
            segments.push(Segment {
                tick,
                frame,
                frames_per_tick: rate as f64 * 60.0 / (tempo.bpm() * PPQ as f64),
            });
        }
        if segments.first().is_none_or(|s| s.tick != 0) {
            return Err("missing initial tempo");
        }
        Ok(Self(segments))
    }
    pub fn frame(&self, tick: i64) -> u64 {
        let index = self.0.partition_point(|s| s.tick <= tick).saturating_sub(1);
        let s = &self.0[index];
        (s.frame + (tick - s.tick) as f64 * s.frames_per_tick).round() as u64
    }
    fn tick(&self, frame: f64) -> f64 {
        let index = self
            .0
            .partition_point(|s| s.frame <= frame)
            .saturating_sub(1);
        let s = &self.0[index];
        s.tick as f64 + (frame - s.frame) / s.frames_per_tick
    }
    fn next_grid(&self, frame: u64, step: i64) -> i64 {
        // Include rounded frame ties even at fractional BPM or sub-frame tick lengths.
        let index = (self.tick(frame as f64 + 0.5) / step as f64).ceil() as i64;
        let candidate = index.saturating_mul(step);
        if self.frame(candidate) <= frame {
            candidate.saturating_add(step)
        } else {
            candidate
        }
    }
}

#[derive(Debug, Default)]
pub struct SlotMeter {
    flags: AtomicU8,
    origin: AtomicU64,
    cycle_start: AtomicU64,
    cycle_end: AtomicU64,
}
impl SlotMeter {
    pub fn progress(&self, frame: u64) -> f32 {
        let start = self.cycle_start.load(Ordering::Acquire);
        let end = self.cycle_end.load(Ordering::Relaxed);
        (frame.saturating_sub(start) as f64 / end.saturating_sub(start).max(1) as f64)
            .clamp(0.0, 1.0) as f32
    }
    pub fn state(&self) -> (bool, bool, u64) {
        let flags = self.flags.load(Ordering::Acquire);
        (
            flags & 1 != 0,
            flags & 2 != 0,
            self.origin.load(Ordering::Relaxed),
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum VoiceMessage {
    NoteOn(u8, u8),
    NoteOff(u8),
    /// Controller lane data (CC, pitch bend, pressure).
    Midi(LiveMidiMessage),
}

#[derive(Debug)]
struct NoteEvent {
    tick: i64,
    message: VoiceMessage,
}

impl NoteEvent {
    /// Note-offs first, then controllers, then note-ons on a shared tick.
    fn order(&self) -> u8 {
        match self.message {
            VoiceMessage::NoteOff(_) => 0,
            VoiceMessage::Midi(_) => 1,
            VoiceMessage::NoteOn(..) => 2,
        }
    }
}

/// The live MIDI message that carries one densified controller value.
pub fn controller_message(target: ControllerTarget, raw: u16) -> LiveMidiMessage {
    match target {
        ControllerTarget::PitchBend => LiveMidiMessage::PitchBend(raw.min(16_383)),
        ControllerTarget::ChannelPressure => LiveMidiMessage::ChannelPressure(raw.min(127) as u8),
        ControllerTarget::Cc(cc) => LiveMidiMessage::ControlChange(cc & 0x7F, raw.min(127) as u8),
    }
}

#[derive(Debug)]
pub struct SessionVoice {
    clock: Arc<SessionClock>,
    track: usize,
    clip: u64,
    active: bool,
    envelope: u8,
    pending: Option<(u64, i64, bool)>,
    meter: Arc<SlotMeter>,
    events: Vec<NoteEvent>,
    /// Rest values for the controllers this clip moves, sent when it stops.
    resets: Vec<LiveMidiMessage>,
    duration: i64,
    cycle_tick: i64,
    cycle_end: u64,
    next_event: usize,
    next_frame: u64,
}

impl SessionVoice {
    pub fn new(clock: Arc<SessionClock>, track: usize, clip: &Clip, origin: Option<u64>) -> Self {
        Self::new_grooved(clock, track, clip, origin, None, None, &TempoMap::default())
    }

    /// Like [`SessionVoice::new`], with the clip's groove applied. The swung
    /// note times are computed here, on the control thread, so the render
    /// thread only walks a sorted list. Session clips swing on their own
    /// grid (clip start = bar line of the launch quantum). `pads` is the
    /// track's drum-pad swing, built by the caller on the control thread.
    pub fn new_grooved(
        clock: Arc<SessionClock>,
        track: usize,
        clip: &Clip,
        origin: Option<u64>,
        groove: Option<&GroovePlan>,
        pads: Option<&PitchGrooves>,
        tempo: &TempoMap,
    ) -> Self {
        let duration = clip.duration.ticks().max(1);
        let mut events = Vec::new();
        let mut resets = Vec::new();
        if let ClipKind::Midi(midi) = &clip.kind {
            for note in groove_clip_notes(&midi.notes, duration, 0, groove, pads, tempo) {
                events.push(NoteEvent {
                    tick: note.start,
                    message: VoiceMessage::NoteOn(note.pitch, note.velocity),
                });
                events.push(NoteEvent {
                    tick: note.end,
                    message: VoiceMessage::NoteOff(note.pitch),
                });
            }
            // Controller lanes are not swung. Each pass restarts from the
            // lane's value at tick 0, so a loop wrap restores the start.
            for event in clip_controller_events(&midi.controllers, duration, false) {
                events.push(NoteEvent {
                    tick: event.tick,
                    message: VoiceMessage::Midi(controller_message(event.target, event.raw)),
                });
            }
            for lane in &midi.controllers {
                if lane.target.resets_after_clip() && !lane.points.is_empty() {
                    let rest = lane.target.to_raw(lane.target.default_value());
                    resets.push(controller_message(lane.target, rest));
                }
            }
            events.sort_by_key(|e| (e.tick, e.order()));
        }
        let meter = Arc::new(SlotMeter::default());
        let active = origin.is_some();
        meter.flags.store(u8::from(active), Ordering::Relaxed);
        meter.origin.store(origin.unwrap_or(0), Ordering::Relaxed);
        let cycle_tick = clock.tick(origin.unwrap_or(0) as f64).round() as i64;
        Self {
            clock,
            track,
            clip: clip.id,
            active,
            pending: None,
            meter,
            events,
            resets,
            duration,
            cycle_tick,
            cycle_end: 0,
            next_event: 0,
            next_frame: u64::MAX,
            envelope: 0,
        }
    }

    pub fn meter(&self) -> Arc<SlotMeter> {
        Arc::clone(&self.meter)
    }

    pub(crate) fn queue(&mut self, launch: &SessionLaunch, now: u64) {
        let Some(action) = launch.tracks.get(self.track) else {
            return;
        };
        let target = match *action {
            TrackLaunch::Keep => return,
            TrackLaunch::Stop => Some(false),
            TrackLaunch::Clip(id) => Some(id == self.clip),
            TrackLaunch::Cancel => None,
        };
        self.pending = target
            .filter(|&active| active != self.active)
            .map(|active| {
                let tick = self.clock.next_grid(now, launch.grid_ticks.max(1));
                (self.clock.frame(tick), tick, active)
            });
        self.publish();
    }

    fn publish(&self) {
        self.meter.flags.store(
            u8::from(self.active) | (u8::from(self.pending.is_some()) << 1),
            Ordering::Release,
        );
    }

    fn update_next_event(&mut self) {
        self.next_frame = self.events.get(self.next_event).map_or(u64::MAX, |e| {
            self.clock.frame(self.cycle_tick.saturating_add(e.tick))
        });
    }

    fn begin_cycle(&mut self, frame: u64, source: &mut Source) {
        self.cycle_end = self
            .clock
            .frame(self.cycle_tick.saturating_add(self.duration))
            .max(frame.saturating_add(1));
        if let Source::LoopedSamples {
            start_frame,
            loop_frames,
            ..
        } = source
        {
            *start_frame = frame;
            *loop_frames = self.cycle_end - frame;
        }
        self.meter
            .cycle_end
            .store(self.cycle_end, Ordering::Relaxed);
        self.meter.cycle_start.store(frame, Ordering::Release);
        self.next_event = 0;
        self.update_next_event();
    }

    fn emit_due(
        &mut self,
        frame: u64,
        rate: u32,
        source: &mut Source,
        effects: &mut crate::effects::EffectRack,
    ) {
        while self.next_event < self.events.len() && self.next_frame <= frame {
            match self.events[self.next_event].message {
                VoiceMessage::NoteOn(pitch, velocity) => {
                    source.note_on(pitch, velocity, rate);
                    effects.note_on(pitch, velocity);
                }
                VoiceMessage::NoteOff(pitch) => {
                    source.note_off(pitch);
                    effects.note_off(pitch);
                }
                VoiceMessage::Midi(message) => {
                    deliver_live_midi(source, effects, 0, message, rate);
                }
            }
            self.next_event += 1;
            self.update_next_event();
        }
    }

    pub(crate) fn advance(
        &mut self,
        frame: u64,
        rate: u32,
        source: &mut Source,
        effects: &mut crate::effects::EffectRack,
    ) -> f32 {
        if let Some((at, tick, active)) = self.pending
            && frame >= at
        {
            self.pending = None;
            self.active = active;
            if active {
                self.cycle_tick = tick;
                self.cycle_end = 0;
                self.meter.origin.store(at, Ordering::Relaxed);
            } else {
                source.all_notes_off();
                effects.all_notes_off();
                for &message in &self.resets {
                    deliver_live_midi(source, effects, 0, message, rate);
                }
            }
            self.publish();
        }
        if self.active {
            if self.cycle_end == 0 {
                self.begin_cycle(frame, source);
            }
            self.emit_due(frame, rate, source, effects);
            if frame >= self.cycle_end {
                self.cycle_tick = self.cycle_tick.saturating_add(self.duration);
                self.begin_cycle(frame, source);
                self.emit_due(frame, rate, source, effects);
            }
            self.envelope = self.envelope.saturating_add(1).min(128);
        } else {
            self.envelope = self.envelope.saturating_sub(1);
        }
        f32::from(self.envelope) / 128.0
    }
}

impl NodeSpec {
    pub(crate) fn queue_session(&mut self, launch: &SessionLaunch, now: u64) {
        if let Some(voice) = &mut self.session {
            voice.queue(launch, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daw_core::{MusicalTime, Tempo};

    #[test]
    fn session_grid_before_on_and_after_fractional_bpm_meter_and_tempo_boundaries() {
        for (bar, bpm) in [(PPQ * 4, 120.0), (PPQ * 7 / 2, 137.125), (PPQ * 3, 99.9)] {
            let mut map = TempoMap::new(Tempo::from_bpm(bpm).unwrap());
            map.insert(
                MusicalTime::from_ticks(3 * bar + PPQ / 3),
                Tempo::from_bpm(87.25).unwrap(),
            )
            .unwrap();
            for rate in [44_100, 48_000] {
                let clock = SessionClock::new(&map, rate).unwrap();
                for step in [PPQ / 4, PPQ, bar] {
                    for n in [1, 2, 4, 101, 4096] {
                        let tick = step * n;
                        let frame = map
                            .sample_frame_at(MusicalTime::from_ticks(tick), rate)
                            .unwrap();
                        assert_eq!(clock.frame(tick), frame);
                        assert_eq!(clock.next_grid(frame - 1, step), tick);
                        assert_eq!(clock.next_grid(frame, step), tick + step);
                        assert_eq!(clock.next_grid(frame + 1, step), tick + step);
                    }
                }
            }
        }
    }

    #[test]
    fn grooved_session_voice_swings_off_beats_and_keeps_every_note() {
        use daw_core::{GrooveGrid, MidiClip, MidiNote};
        let map = TempoMap::new(Tempo::from_bpm(120.0).unwrap());
        let clock = Arc::new(SessionClock::new(&map, 48_000).unwrap());
        let notes = (0..16)
            .map(|i| MidiNote {
                pitch: 42,
                start: MusicalTime::from_ticks(i * PPQ / 4),
                duration: MusicalTime::from_ticks(PPQ / 4),
                velocity: 100,
                muted: false,
            })
            .collect();
        let clip = Clip {
            id: 1,
            start: MusicalTime::ZERO,
            duration: MusicalTime::from_ticks(4 * PPQ),
            kind: ClipKind::Midi(MidiClip::new(notes)),
            scale_override: None,
            groove: None,
        };
        let plan = GroovePlan::swing(60.0, GrooveGrid::Sixteenth).unwrap();
        let voice = SessionVoice::new_grooved(clock, 0, &clip, Some(0), Some(&plan), None, &map);
        let ons: Vec<i64> = voice
            .events
            .iter()
            .filter(|e| matches!(e.message, VoiceMessage::NoteOn(..)))
            .map(|e| e.tick)
            .collect();
        assert_eq!(ons.len(), 16);
        for (i, tick) in ons.iter().enumerate() {
            let straight = i as i64 * PPQ / 4;
            let expected = if i % 2 == 1 {
                straight + PPQ / 4 / 5
            } else {
                straight
            };
            assert_eq!(*tick, expected);
        }
        // Legato hats shortened so each NoteOff precedes the next NoteOn.
        let mut held = false;
        for e in &voice.events {
            let on = matches!(e.message, VoiceMessage::NoteOn(..));
            assert_ne!(on, held, "no double trigger, no orphan off");
            held = on;
        }
        assert!(voice.events.iter().all(|e| (0..=4 * PPQ).contains(&e.tick)));
    }

    #[test]
    fn session_voice_on_a_drum_rack_plays_the_swung_pad_late() {
        use daw_core::{DrumRackState, MidiClip, MidiNote};
        let map = TempoMap::new(Tempo::from_bpm(120.0).unwrap());
        let clock = Arc::new(SessionClock::new(&map, 48_000).unwrap());
        // Kick (36) and closed hat (42) on every 1/16.
        let notes = (0..8)
            .flat_map(|i| {
                [36, 42].map(|pitch| MidiNote {
                    pitch,
                    start: MusicalTime::from_ticks(i * PPQ / 4),
                    duration: MusicalTime::from_ticks(PPQ / 8),
                    velocity: 100,
                    muted: false,
                })
            })
            .collect();
        let clip = Clip {
            id: 4,
            start: MusicalTime::ZERO,
            duration: MusicalTime::from_ticks(2 * PPQ),
            kind: ClipKind::Midi(MidiClip::new(notes)),
            scale_override: None,
            groove: None,
        };
        let mut rack = DrumRackState::default();
        let hat = rack.pad_for_note(42).unwrap();
        rack.pads[hat].swing_percent = 60.0;
        let pads = PitchGrooves::from_drum_rack(&rack).unwrap();
        let voice = SessionVoice::new_grooved(clock, 0, &clip, Some(0), None, Some(&pads), &map);
        let ons = |pitch: u8| -> Vec<i64> {
            voice
                .events
                .iter()
                .filter(|e| e.message == VoiceMessage::NoteOn(pitch, 100))
                .map(|e| e.tick)
                .collect()
        };
        let grid: Vec<i64> = (0..8).map(|i| i * PPQ / 4).collect();
        assert_eq!(ons(36), grid, "kick pad stays straight");
        let hats = ons(42);
        assert_eq!(hats.len(), 8);
        for (i, (hat, straight)) in hats.iter().zip(&grid).enumerate() {
            let late = if i % 2 == 1 { PPQ / 4 / 5 } else { 0 };
            assert_eq!(*hat, straight + late, "hat {i}");
        }
    }

    #[test]
    fn session_controllers_are_not_swung_and_reset_when_the_clip_stops() {
        use daw_core::{GrooveGrid, MidiClip, MidiNote};
        let map = TempoMap::new(Tempo::from_bpm(120.0).unwrap());
        let clock = Arc::new(SessionClock::new(&map, 48_000).unwrap());
        let mut midi = MidiClip::new(vec![MidiNote {
            pitch: 60,
            start: MusicalTime::from_ticks(PPQ / 4),
            duration: MusicalTime::from_ticks(PPQ / 4),
            velocity: 90,
            muted: false,
        }]);
        // A step at the swung 1/16 position: it must stay put.
        midi.controller_mut(ControllerTarget::Cc(64))
            .set_point(0, 0.0, true);
        midi.controller_mut(ControllerTarget::Cc(64))
            .set_point(PPQ / 4, 1.0, true);
        midi.controller_mut(ControllerTarget::PitchBend)
            .set_point(0, 0.75, false);
        let clip = Clip {
            id: 3,
            start: MusicalTime::ZERO,
            duration: MusicalTime::from_ticks(PPQ),
            kind: ClipKind::Midi(midi),
            scale_override: None,
            groove: None,
        };
        let plan = GroovePlan::swing(66.0, GrooveGrid::Sixteenth).unwrap();
        let voice = SessionVoice::new_grooved(clock, 0, &clip, Some(0), Some(&plan), None, &map);
        let note_on = voice
            .events
            .iter()
            .find(|e| matches!(e.message, VoiceMessage::NoteOn(..)))
            .unwrap()
            .tick;
        assert!(note_on > PPQ / 4, "the note swings");
        let pedal = voice
            .events
            .iter()
            .find(|e| e.message == VoiceMessage::Midi(LiveMidiMessage::ControlChange(64, 127)))
            .unwrap();
        assert_eq!(pedal.tick, PPQ / 4, "controller data is not swung");
        assert!(voice.resets.contains(&LiveMidiMessage::PitchBend(8192)));
        assert!(
            voice
                .resets
                .contains(&LiveMidiMessage::ControlChange(64, 0))
        );
    }
}
