//! The description of a board: what a generated frontend is told (ADR 0066).
//!
//! Pattern: Registry entry — [`BoardType`] implements `DescribesType`. Only what the service serves in the list of boards.

use fs_types::{BasicType, DescribesType, FieldDescription, TypeDescription};

/// The board as a data type.
pub struct BoardType;

impl DescribesType for BoardType {
    fn describe() -> TypeDescription {
        TypeDescription::new(
            "Board",
            crate::serve::PROGRAM,
            "ActivityStreams 2.0 Collection",
            "board.board",
        )
        .field(FieldDescription::new("label", BasicType::Text).label("board.board.name"))
        .field(FieldDescription::new("order", BasicType::Integer).label("board.board.order"))
    }
}
