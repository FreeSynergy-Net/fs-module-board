//! The time the contract doors ask their rights with.
//!
//! Pattern: Adapter (the system clock as the contract's `Utc`).

use fs_types::Utc;

pub(crate) fn now() -> Utc {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    Utc::from_millis(millis)
}
