//! What the module draws and says of itself: the forms it serves, its provider name and level.
//!
//! Pattern: Value objects and pure functions. Moved from the planning module.

use fs_interfaces::forms::parse_key;

use crate::errors::{BAD_ARGS, problem};

/// Who the service says it is in `hello`.
pub const PROVIDER: &str = "board";

/// The level of `FormSource` this service speaks: compare-and-set, undo, `changes` and `watch`.
pub const LEVEL: u32 = 2;

/// The form of the cards; the older minors 1.0 to 1.3 are read too.
pub const FORM_CARDS: &str = "cards-in-columns@1.4.0";

/// The list of the boards (type `Board`, scope `boards`).
pub const FORM_ROWS: &str = "rows@1.0.0";

/// The fields of a card `cards-in-columns` asks its owner module for (`catalog/forms.json` without the board's own).
pub(crate) const CARD_FIELDS: [&str; 12] = [
    "title",
    "due",
    "percentComplete",
    "participants",
    "keywords",
    "description",
    "color",
    "estimatedDuration",
    "priority",
    "progress",
    "assignee",
    "timeZone",
];

/// The most records of one page.
const PAGE_MAX: u32 = 500;

pub(crate) fn unknown_form_why() -> String {
    format!("this module draws {FORM_CARDS} (and 1.3, 1.2, 1.1, 1.0 for reading) and {FORM_ROWS}")
}

pub(crate) fn serves_rows(form: &str) -> bool {
    parse_key(form).is_some_and(|(name, v)| name == "rows" && v.major == 1 && v.minor == 0)
}

pub(crate) fn serves_cards(form: &str) -> bool {
    parse_key(form)
        .is_some_and(|(name, v)| name == "cards-in-columns" && v.major == 1 && v.minor <= 4)
}

/// The offset a cursor of this service says (empty = the start).
pub(crate) fn offset_of(bytes: &[u8]) -> capnp::Result<usize> {
    if bytes.is_empty() {
        return Ok(0);
    }
    std::str::from_utf8(bytes)
        .ok()
        .and_then(|t| t.parse().ok())
        .ok_or_else(|| problem(BAD_ARGS, "the cursor is not one of this service", 400).into_error())
}

pub(crate) fn limit_of(limit: u32) -> usize {
    (match limit {
        0 => PAGE_MAX,
        n => n.min(PAGE_MAX),
    }) as usize
}
