//! The kind `free` of [`Placement`]: a card stands at a place on a canvas.
//!
//! Pattern: Strategy (the kind `free` of [`Placement`]) over value objects. The place of a card is ONE field of the board
//! (`Board::free`, the card id to its [`FreePlace`]): x, y, width and height are exact decimals ([`Point`], [`Extent`], never a
//! float) and are written together, so two people who move different cards merge card by card and one card is never half of
//! two writers. The stacking order (z) is a rank key of `fs-lib-rank`: bringing a card to the front writes that one card.

use std::any::Any;
use std::collections::BTreeMap;

use fs_lib_rank::Key;
use fs_types::Decimal;
use serde::{Deserialize, Serialize};

use super::Board;
use super::geometry::{Extent, GeometryProblem, Point};
use super::placement::{Given, PlaceRefusal, PlaceValue, Placement};

/// The name of the kind: cards at free places on a canvas.
pub const FREE: &str = "free";

/// Where one card stands on the canvas: its place, its size and its rank in the stack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StoredFree", into = "StoredFree")]
pub struct FreePlace {
    origin: Point,
    size: Extent,
    z: Key,
}

impl FreePlace {
    /// A place from its parts.
    pub fn new(origin: Point, size: Extent, z: Key) -> Self {
        Self { origin, size, z }
    }

    /// The upper left corner.
    pub fn origin(&self) -> &Point {
        &self.origin
    }

    /// The width and the height.
    pub fn size(&self) -> &Extent {
        &self.size
    }

    /// The rank in the stack: a card with a higher key is drawn over one with a lower key.
    pub fn z(&self) -> &Key {
        &self.z
    }
}

/// The stored text form: decimals as `xsd:decimal` text (never a JSON number that a reader may turn into a float).
#[derive(Serialize, Deserialize)]
struct StoredFree {
    x: String,
    y: String,
    width: String,
    height: String,
    z: String,
}

impl TryFrom<StoredFree> for FreePlace {
    type Error = PlaceRefusal;

    fn try_from(s: StoredFree) -> Result<Self, PlaceRefusal> {
        Ok(Self {
            origin: Point::read(&s.x, &s.y)?,
            size: Extent::read(&s.width, &s.height)?,
            z: Key::from_text(&s.z).map_err(|_| PlaceRefusal::NotAKey(s.z.clone()))?,
        })
    }
}

impl From<FreePlace> for StoredFree {
    fn from(p: FreePlace) -> Self {
        let text = |d: &Decimal| d.to_string();
        Self {
            x: text(p.origin.x()),
            y: text(p.origin.y()),
            width: text(p.size.width()),
            height: text(p.size.height()),
            z: p.z.to_text(),
        }
    }
}

impl From<GeometryProblem> for PlaceRefusal {
    fn from(p: GeometryProblem) -> Self {
        match p {
            GeometryProblem::NotANumber(text) => Self::NotANumber(text),
            GeometryProblem::ExtentNotPositive => Self::SizeNotPositive,
        }
    }
}

/// What `board.place.set` sets on a free board: the place and the size, and whether the card goes in front of the others. A card
/// that is not in front keeps its rank in the stack (a card without a place goes to the front).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FreeValue {
    /// The upper left corner.
    pub origin: Point,
    /// The width and the height.
    pub size: Extent,
    /// Bring the card to the front.
    pub front: bool,
}

impl PlaceValue for FreeValue {
    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Cards at free places.
#[derive(Clone, Copy, Debug, Default)]
pub struct Free;

impl Free {
    /// The key that puts a card in front of every other card of the board.
    fn in_front(places: &BTreeMap<String, FreePlace>) -> Key {
        places
            .values()
            .map(FreePlace::z)
            .max()
            .map_or_else(Key::first, Key::after)
    }

    /// Bring the card in front of all others; only that card is written.
    ///
    /// # Errors
    /// The card has no place on the board.
    pub fn bring_to_front(&self, board: &mut Board, card: &str) -> Result<(), PlaceRefusal> {
        let z = Self::in_front(&board.free);
        let place = board
            .free
            .get_mut(card)
            .ok_or_else(|| PlaceRefusal::NotPlaced(card.to_owned()))?;
        place.z = z;
        Ok(())
    }
}

fn wanted<'a>(given: &'a Given, name: &'static str) -> Result<&'a str, PlaceRefusal> {
    given
        .get(name)
        .map(String::as_str)
        .ok_or(PlaceRefusal::Missing(name))
}

impl Placement for Free {
    fn kind(&self) -> &'static str {
        FREE
    }

    fn problem(&self, board: &Board) -> Option<String> {
        (!board.columns.is_empty() || !board.place.is_empty())
            .then(|| "a free board has no columns and no column places".to_owned())
    }

    fn lanes(&self) -> Result<(), PlaceRefusal> {
        Err(PlaceRefusal::NoLanes(FREE.to_owned()))
    }

    fn columns(&self) -> Result<(), PlaceRefusal> {
        Err(PlaceRefusal::NoColumns(FREE.to_owned()))
    }

    fn value_from(&self, given: &Given) -> Result<Box<dyn PlaceValue>, PlaceRefusal> {
        let origin = Point::read(wanted(given, "x")?, wanted(given, "y")?)?;
        let size = Extent::read(wanted(given, "width")?, wanted(given, "height")?)?;
        let front = given.get("front").is_some_and(|v| v == "true");
        Ok(Box::new(FreeValue {
            origin,
            size,
            front,
        }))
    }

    fn set(
        &self,
        board: &mut Board,
        card: &str,
        value: &dyn PlaceValue,
    ) -> Result<(), PlaceRefusal> {
        let Some(value) = value.as_any().downcast_ref::<FreeValue>() else {
            return Err(PlaceRefusal::WrongKind {
                board: FREE.to_owned(),
                why: "it places a card at x, y, width and height",
            });
        };
        let z = match board.free.get(card) {
            Some(old) if !value.front => old.z.clone(),
            _ => Self::in_front(&board.free),
        };
        let place = FreePlace::new(value.origin.clone(), value.size.clone(), z);
        board.free.insert(card.to_owned(), place);
        Ok(())
    }

    fn is_placed(&self, board: &Board, card: &str) -> bool {
        board.free.contains_key(card)
    }

    fn placed(&self, board: &Board) -> Vec<String> {
        board.free.keys().cloned().collect()
    }

    fn moved_since(&self, board: &Board, before: &Board) -> Option<String> {
        let mut changed = board
            .free
            .iter()
            .filter(|(id, now)| before.free.get(*id) != Some(*now));
        match (changed.next(), changed.next()) {
            (Some((id, _)), None) => Some(id.clone()),
            _ => None,
        }
    }

    fn remove_column(&self, _board: &mut Board, _column: &str) {}
}
