//! The ONE place of the rules about the sources of a board and the cards that fit them.
//!
//! Pattern: Specification — the contract carries a list of sources; this provider serves exactly ONE and says so when asked
//! for another number. A place is keyed by the card id alone, so a card of another kind than the source's is refused too.

use fs_module_board::model::{Board, Source};

/// The one source of a request; none or several is refused with the reason.
pub(crate) fn one(mut sources: Vec<Source>) -> Result<Source, String> {
    if sources.len() != 1 {
        return Err(format!(
            "a board of this module has exactly one source for now, {} were given",
            sources.len()
        ));
    }
    let source = sources.remove(0);
    if source.kind.trim().is_empty() || source.by.trim().is_empty() {
        return Err("a source needs a `kind` and the field `by` that picks the column".into());
    }
    Ok(source)
}

/// The kind of the cards of a stored board (empty for a board that has no source).
pub(crate) fn kind_of(board: &Board) -> &str {
    board.sources.first().map_or("", |s| s.kind.as_str())
}

/// A card of `kind` may be placed on `board`.
pub(crate) fn fits(board: &Board, kind: &str) -> Result<(), String> {
    let wanted = kind_of(board);
    if kind == wanted {
        return Ok(());
    }
    Err(format!(
        "a card of the kind {kind:?} does not belong on a board of {wanted:?}"
    ))
}
