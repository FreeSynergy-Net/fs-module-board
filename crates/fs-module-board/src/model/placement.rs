//! Where the cards of a board stand: the placement kinds.
//!
//! Pattern: Strategy + Registry — one object per kind behind [`Placement`]; a new kind is a new object and one line of
//! [`KINDS`], nothing else branches on the kind. `column-rank`: a column and a rank key per card (the hand order of
//! today, [`ColumnRank`]). The board names its kind as data (`Board::placement`, default `column-rank`, so an old board is read
//! unchanged). Outside code tells the object what is wanted and gets yes or a typed refusal ([`PlaceRefusal`]).

use std::any::Any;
use std::collections::BTreeMap;
use std::fmt::Debug;

use super::{Board, ColumnRank, Free};

/// The name of the kind of today's hand order: a column and a rank key per card.
pub const COLUMN_RANK: &str = "column-rank";

/// The arguments of a command as the outer edge hands them in (text); the kind makes its [`PlaceValue`] of them, once.
pub type Given = BTreeMap<String, String>;

/// Pattern: Strategy — where one board puts its cards.
pub trait Placement: Debug + Sync {
    /// The name of the kind as stored.
    fn kind(&self) -> &'static str;
    /// What is wrong with the board for this kind (its columns, its places), if anything.
    fn problem(&self, board: &Board) -> Option<String>;
    /// Whether the board has lanes: yes, or why not.
    ///
    /// # Errors
    /// [`PlaceRefusal::NoLanes`] for a kind that has no lanes.
    fn lanes(&self) -> Result<(), PlaceRefusal>;
    /// Whether the board has columns and moves its cards between them: yes, or why not.
    ///
    /// # Errors
    /// [`PlaceRefusal::NoColumns`] for a kind that has none.
    fn columns(&self) -> Result<(), PlaceRefusal>;
    /// The value this kind sets for a card, made of the arguments (checked here, once).
    ///
    /// # Errors
    /// What is missing or wrong in `given`, or the kind does not set a place this way.
    fn value_from(&self, given: &Given) -> Result<Box<dyn PlaceValue>, PlaceRefusal>;
    /// Put the card `card` at `value`; nothing else is written.
    ///
    /// # Errors
    /// The value is not one of this kind, or it is not acceptable.
    fn set(
        &self,
        board: &mut Board,
        card: &str,
        value: &dyn PlaceValue,
    ) -> Result<(), PlaceRefusal>;
    /// Whether the card has a place of its own on the board.
    fn is_placed(&self, board: &Board, card: &str) -> bool;
    /// The ids of the cards that have a place of their own.
    fn placed(&self, board: &Board) -> Vec<String>;
    /// The one card that was moved by hand between `before` and `board`; `None` if no card (or more than one) was.
    fn moved_since(&self, board: &Board, before: &Board) -> Option<String>;
    /// A column is gone: its places go with it.
    fn remove_column(&self, board: &mut Board, column: &str);
}

/// What a kind sets for one card: its own object, never a bare number or text.
pub trait PlaceValue: Debug {
    /// The value as `Any`, so the kind it belongs to can take it back.
    fn as_any(&self) -> &dyn Any;
}

/// Why a command on places says no. The code names the refusal; nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PlaceRefusal {
    /// No column with this id.
    #[error("no column {0:?}")]
    ColumnUnknown(String),
    /// A width or a height is zero or below.
    #[error("the width and the height must be above zero")]
    SizeNotPositive,
    /// The value or the command belongs to another kind than the board's.
    #[error("this board is of the placement kind {board:?}: {why}")]
    WrongKind {
        /// The kind of the board.
        board: String,
        /// What to do instead.
        why: &'static str,
    },
    /// The kind has no lanes.
    #[error("this board is of the placement kind {0:?}: it has no lanes")]
    NoLanes(String),
    /// The kind has no columns.
    #[error("this board is of the placement kind {0:?}: it has no columns")]
    NoColumns(String),
    /// The card has no place on the board.
    #[error("the card {0:?} has no place on this board")]
    NotPlaced(String),
    /// An argument is missing.
    #[error("the argument {0:?} is missing")]
    Missing(&'static str),
    /// An argument is no number.
    #[error("{0:?} is not a number")]
    NotANumber(String),
    /// An argument is no rank key.
    #[error("{0:?} is not a rank key")]
    NotAKey(String),
    /// No placement kind of this name.
    #[error("the placement kind {0:?} is not known")]
    UnknownKind(String),
    /// The kind of a board with cards is not changed (a conversion command comes later).
    #[error("the placement kind of a board is not changed ({0:?} to {1:?})")]
    KindFixed(String, String),
}

impl PlaceRefusal {
    /// The short name of the refusal, as the answer of a command carries it.
    pub fn code(&self) -> &'static str {
        match self {
            Self::ColumnUnknown(_) => "column-unknown",
            Self::SizeNotPositive => "size-not-positive",
            Self::WrongKind { .. } => "wrong-kind-for-this-board",
            Self::NoLanes(_) => "no-lanes",
            Self::NoColumns(_) => "no-columns",
            Self::NotPlaced(_) => "card-not-placed",
            Self::Missing(_) => "argument-missing",
            Self::NotANumber(_) => "not-a-number",
            Self::NotAKey(_) => "not-a-key",
            Self::UnknownKind(_) => "placement-unknown",
            Self::KindFixed(..) => "placement-kind-fixed",
        }
    }
}

/// The ONE table of the kinds.
const KINDS: [&dyn Placement; 2] = [&ColumnRank, &Free];

/// The kind with this name.
pub fn placement_named(name: &str) -> Option<&'static dyn Placement> {
    KINDS.into_iter().find(|k| k.kind() == name)
}

/// The names of all kinds.
pub fn placement_kinds() -> Vec<&'static str> {
    KINDS.iter().map(|k| k.kind()).collect()
}
