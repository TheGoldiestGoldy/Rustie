// SPDX-License-Identifier: GPL-3.0-or-later
//! Off-audio-thread identity and resident sample accounting foundations.
//!
//! The media loader prepares resident or cached assets on the control thread.
//! Graph integration and release of retired assets belong to the caller.

mod cache;
mod pcm;
mod peaks;

pub use cache::{AudioAsset, MediaLoader, SampleWindow, StreamedAsset};
pub use pcm::BlockingReader;
pub use peaks::{Peak, PeakFile};

use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

use crate::graph::StereoFrame;

/// Identifies source content decoded at one session sample rate.
///
/// Digests must be produced consistently by the caller; paths are not identity.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct AssetId {
    pub content_digest: [u8; 32],
    pub sample_rate: NonZeroU32,
}

/// Resident PCM shared by all users of an asset.
#[derive(Clone, Debug)]
pub struct ResidentAsset {
    pub id: AssetId,
    pub frames: Arc<[StereoFrame]>,
}

/// Failure to register an asset without making the accounting ambiguous.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AccountingError {
    /// The same identity was registered with a different allocation.
    ConflictingAsset,
    /// The byte count cannot be represented by `usize`.
    Overflow,
}

/// Counts resident PCM payload bytes once per shared allocation, not per clip.
///
/// This is a compile-time bookkeeping tool, not an allocator or an RT API. It
/// excludes Arc headers, container overhead, streamed heads, and voice buffers.
/// Callers must remove assets when they stop belonging to the accounted set.
#[derive(Default, Debug)]
pub struct ResidentMemory {
    assets: HashMap<AssetId, Arc<[StereoFrame]>>,
    bytes: usize,
}

impl ResidentMemory {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bytes(&self) -> usize {
        self.bytes
    }

    /// Register an asset. Re-registering the same identity and allocation is a no-op.
    pub fn register(&mut self, asset: &ResidentAsset) -> Result<(), AccountingError> {
        if let Some(existing) = self.assets.get(&asset.id) {
            return if Arc::ptr_eq(existing, &asset.frames) {
                Ok(())
            } else {
                Err(AccountingError::ConflictingAsset)
            };
        }
        let shared = self
            .assets
            .values()
            .any(|frames| Arc::ptr_eq(frames, &asset.frames));
        let bytes = if shared {
            self.bytes
        } else {
            let payload = asset
                .frames
                .len()
                .checked_mul(std::mem::size_of::<StereoFrame>())
                .ok_or(AccountingError::Overflow)?;
            self.bytes
                .checked_add(payload)
                .ok_or(AccountingError::Overflow)?
        };
        self.assets.insert(asset.id, Arc::clone(&asset.frames));
        self.bytes = bytes;
        Ok(())
    }

    /// Remove one identity; shared PCM remains counted until its last identity is removed.
    pub fn remove(&mut self, id: &AssetId) -> bool {
        let Some(frames) = self.assets.remove(id) else {
            return false;
        };
        if !self
            .assets
            .values()
            .any(|other| Arc::ptr_eq(other, &frames))
        {
            self.bytes -= std::mem::size_of_val(&*frames);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(digest: u8, rate: u32) -> AssetId {
        AssetId {
            content_digest: [digest; 32],
            sample_rate: NonZeroU32::new(rate).unwrap(),
        }
    }

    fn asset(id: AssetId, count: usize) -> ResidentAsset {
        ResidentAsset {
            id,
            frames: vec![StereoFrame::ZERO; count].into(),
        }
    }

    #[test]
    fn identity_includes_content_and_session_rate() {
        assert_eq!(id(1, 48_000), id(1, 48_000));
        assert_ne!(id(1, 48_000), id(2, 48_000));
        assert_ne!(id(1, 48_000), id(1, 44_100));
        assert!(NonZeroU32::new(0).is_none());
    }

    #[test]
    fn shared_allocations_count_once_until_last_identity_is_removed() {
        let first = asset(id(1, 48_000), 100);
        let alias = ResidentAsset {
            id: id(2, 48_000),
            frames: Arc::clone(&first.frames),
        };
        let mut memory = ResidentMemory::new();
        memory.register(&first).unwrap();
        memory.register(&first).unwrap();
        memory.register(&alias).unwrap();
        assert_eq!(memory.bytes(), 100 * std::mem::size_of::<StereoFrame>());
        assert!(memory.remove(&first.id));
        assert_eq!(memory.bytes(), 100 * std::mem::size_of::<StereoFrame>());
        assert!(!memory.remove(&first.id));
        assert!(memory.remove(&alias.id));
        assert_eq!(memory.bytes(), 0);
    }

    #[test]
    fn distinct_allocations_count_separately_and_conflicts_are_atomic() {
        let first = asset(id(1, 48_000), 3);
        let second = asset(id(1, 44_100), 5);
        let conflict = asset(first.id, 7);
        let mut memory = ResidentMemory::new();
        memory.register(&first).unwrap();
        memory.register(&second).unwrap();
        let expected = 8 * std::mem::size_of::<StereoFrame>();
        assert_eq!(
            memory.register(&conflict),
            Err(AccountingError::ConflictingAsset)
        );
        assert_eq!(memory.bytes(), expected);
        assert!(memory.remove(&first.id));
        assert_eq!(memory.bytes(), 5 * std::mem::size_of::<StereoFrame>());
    }
}
