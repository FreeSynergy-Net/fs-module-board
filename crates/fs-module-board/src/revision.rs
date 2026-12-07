//! The revision of a stored board, for compare-and-set.
//!
//! Pattern: Newtype — a number that is only ever compared for equality, so it cannot be taken for a
//! counter, a time or an order. It is not stored: it is derived from the envelope's `updated`
//! (microseconds) and the content (FNV-1a), so two writes within one tick still differ.

use std::fmt;

/// What a board was when it was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Revision(u64);

impl Revision {
    /// The revision of a stored object, from its envelope's `updated` and its content as text.
    pub fn of_parts(updated: &fs_objects::Timestamp, content: &str) -> Self {
        let step = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for byte in updated.timestamp_micros().to_le_bytes() {
            hash = step(hash, byte);
        }
        for byte in content.bytes() {
            hash = step(hash, byte);
        }
        Self(hash)
    }

    /// The revision as it travels over a process boundary (`Board.revision`).
    pub fn get(self) -> u64 {
        self.0
    }
}

impl From<u64> for Revision {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl fmt::Display for Revision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:016x}", self.0)
    }
}
