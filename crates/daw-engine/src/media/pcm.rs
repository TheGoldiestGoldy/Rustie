// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::{File, Metadata};
use std::io;
use std::os::unix::fs::{FileExt, MetadataExt};
use std::sync::Arc;

use daw_core::preview::Sha256;

use crate::graph::StereoFrame;

use super::cache::{IO_BYTES, invalid_cache, pcm_bytes};

pub(super) const FRAME_BYTES: usize = 8;
const BLOCK_FRAMES: u64 = (IO_BYTES / FRAME_BYTES) as u64;
const CHECKSUM_BYTES: u64 = 32;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct FileVersion {
    device: u64,
    inode: u64,
    len: u64,
    modified: (i64, i64),
    changed: (i64, i64),
    links: u64,
}

impl From<Metadata> for FileVersion {
    fn from(file: Metadata) -> Self {
        Self {
            device: file.dev(),
            inode: file.ino(),
            len: file.len(),
            modified: (file.mtime(), file.mtime_nsec()),
            changed: (file.ctime(), file.ctime_nsec()),
            links: file.nlink(),
        }
    }
}

impl FileVersion {
    fn same_open_contents(self, current: Self) -> bool {
        self == current
            || (current.links == 0
                && current.modified == self.modified
                && current.device == self.device
                && current.inode == self.inode
                && current.len == self.len)
    }
}

#[derive(Debug)]
pub(super) struct CheckedPcm {
    pcm: File,
    checksums: File,
    frames: u64,
    version: (FileVersion, FileVersion),
}

impl CheckedPcm {
    pub(super) fn new(pcm: File, checksums: File, frames: u64) -> io::Result<Self> {
        let version = (pcm.metadata()?.into(), checksums.metadata()?.into());
        let (data, integrity): (FileVersion, FileVersion) = version;
        if data.len != pcm_bytes(frames)?
            || integrity.len != frames.div_ceil(BLOCK_FRAMES) * CHECKSUM_BYTES
        {
            return Err(invalid_cache("invalid media PCM or checksum length"));
        }
        Ok(Self {
            pcm,
            checksums,
            frames,
            version,
        })
    }

    pub(super) fn verify_version(&self) -> io::Result<()> {
        let current: (FileVersion, FileVersion) = (
            self.pcm.metadata()?.into(),
            self.checksums.metadata()?.into(),
        );
        if self.version.0.len != current.0.len || self.version.1.len != current.1.len {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "media cache payload length changed",
            ));
        }
        if !self.version.0.same_open_contents(current.0)
            || !self.version.1.same_open_contents(current.1)
        {
            return Err(invalid_cache(
                "media cache payload changed after validation",
            ));
        }
        Ok(())
    }

    pub(super) fn verify_all(&self) -> io::Result<()> {
        self.verify_version()?;
        let mut scratch = vec![0; IO_BYTES];
        for block in 0..self.frames.div_ceil(BLOCK_FRAMES) {
            self.read_block(block, &mut scratch)?;
        }
        self.verify_version()
    }

    fn read_block(&self, block: u64, scratch: &mut [u8]) -> io::Result<()> {
        let start = block * BLOCK_FRAMES;
        let size = (self.frames - start).min(BLOCK_FRAMES) as usize * FRAME_BYTES;
        let data = &mut scratch[..size];
        self.pcm.read_exact_at(data, pcm_bytes(start)?)?;
        let mut expected = [0; CHECKSUM_BYTES as usize];
        self.checksums
            .read_exact_at(&mut expected, block * CHECKSUM_BYTES)?;
        let mut hash = Sha256::new();
        hash.update(data);
        if hash.finish() != expected {
            return Err(invalid_cache("media PCM block checksum differs"));
        }
        Ok(())
    }
}

/// Blocking positional PCM reader. Perform reads only on a loader, reader or
/// offline render thread. A successful read verifies the requested blocks.
#[derive(Debug)]
pub struct BlockingReader {
    pcm: Arc<CheckedPcm>,
    scratch: Vec<u8>,
    cached: Option<u64>,
}

impl BlockingReader {
    pub(super) fn new(pcm: Arc<CheckedPcm>) -> Self {
        Self {
            pcm,
            scratch: vec![0; IO_BYTES],
            cached: None,
        }
    }

    /// Return the number of frames available from `start`. Normal EOF yields
    /// a short count and leaves the rest of the output untouched. Discard
    /// output from a failed read.
    pub fn read_at(&mut self, start: u64, output: &mut [StereoFrame]) -> io::Result<usize> {
        let count = self
            .pcm
            .frames
            .saturating_sub(start)
            .min(output.len() as u64) as usize;
        if count == 0 {
            return Ok(0);
        }
        self.pcm.verify_version()?;
        let mut written = 0;
        while written < count {
            let frame = start + written as u64;
            let block = frame / BLOCK_FRAMES;
            let block_offset = (frame % BLOCK_FRAMES) as usize;
            if self.cached != Some(block) {
                self.load_block(block)?;
            }
            let batch = (count - written).min(BLOCK_FRAMES as usize - block_offset);
            let bytes =
                &self.scratch[block_offset * FRAME_BYTES..(block_offset + batch) * FRAME_BYTES];
            for (frame, encoded) in output[written..written + batch]
                .iter_mut()
                .zip(bytes.chunks_exact(FRAME_BYTES))
            {
                *frame = decode_frame(encoded);
            }
            written += batch;
        }
        self.pcm.verify_version()?;
        Ok(count)
    }

    fn load_block(&mut self, block: u64) -> io::Result<()> {
        self.cached = None;
        self.pcm.read_block(block, &mut self.scratch)?;
        self.cached = Some(block);
        Ok(())
    }
}

pub(super) fn decode_frame(bytes: &[u8]) -> StereoFrame {
    StereoFrame {
        left: f32::from_le_bytes(bytes[..4].try_into().expect("four-byte channel")),
        right: f32::from_le_bytes(bytes[4..].try_into().expect("four-byte channel")),
    }
}
