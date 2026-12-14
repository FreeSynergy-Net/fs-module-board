//! The lanes of a board as rows (`rows@1.0.0`, type `Lane`), also the empty ones: scope `lanes:<axis>[:<board>]`. Moved from the
//! planning module (`lanes.rs`).
//!
//! Pattern: Strategy in a table — one object per axis; a new axis is a new object and one line of [`AXES`]. The axes: `column` (the
//! columns of ONE board), `state` (the words of the kind, then the others the cards carry), `assignee` (the persons in charge of the
//! cards), `lane` (the boards) and `manual` (the lane objects of ONE board, `lane.add`). Except for `column`, the lanes stored at the board (`Board::lanes`) come first: that is how an
//! empty lane exists. Boards and card values are those THIS asker gets.

use std::collections::BTreeSet;

use fs_interfaces::object::Disclosure;
use fs_module_board::{BoardEntry, BoardRepo};

use crate::cards::STATE_WORDS;
use crate::commands::{Asker, board_named};
use crate::core_conv::problem_of;
use crate::errors::{Failure, UNKNOWN_SCOPE, boxed, rpc_error};
use crate::pages::{Row, boards_for};
use crate::source::kind_of;

/// The scope prefix of the lane lists.
pub(crate) const LANES: &str = "lanes:";

/// A lane: the value the cards are grouped by, and the name shown.
type Lane = (String, String);

/// What an axis makes its lanes from.
struct Ground<'a> {
    /// The boards in the scope.
    boards: Vec<&'a BoardEntry>,
    /// Whether the scope names one board.
    one: bool,
    /// The values of the field the axis reads, in the order the cards stand.
    values: Vec<String>,
}

/// Pattern: Strategy — one way to divide a board into lanes.
trait LaneAxis: Sync {
    /// The name in the scope, in `Board::lanes` and in the field `axis`.
    fn name(&self) -> &'static str;
    /// The field of the cards the axis reads; none = the boards alone say the lanes.
    fn reads(&self) -> Option<&'static str> {
        None
    }
    /// The lanes in the order shown.
    fn lanes(&self, ground: &Ground<'_>) -> Result<Vec<Lane>, Failure>;
}

/// The stored lanes of the axis, then `found`; none twice, each named by its value.
fn stored_then(axis: &str, ground: &Ground<'_>, found: Vec<String>) -> Vec<Lane> {
    let stored = ground.boards.iter().filter_map(|e| e.board.lanes.get(axis));
    let mut seen = BTreeSet::new();
    stored
        .flatten()
        .cloned()
        .chain(found)
        .filter(|id| seen.insert(id.clone()))
        .map(|id| (id.clone(), id))
        .collect()
}

struct Columns;

impl LaneAxis for Columns {
    fn name(&self) -> &'static str {
        "column"
    }

    fn lanes(&self, ground: &Ground<'_>) -> Result<Vec<Lane>, Failure> {
        let board = ground.boards.first().filter(|_| ground.one);
        let Some(entry) = board else {
            let why = "lanes:column needs a board: lanes:column:<board>";
            return Err(boxed(UNKNOWN_SCOPE, why, 404));
        };
        let columns = entry.board.columns.iter();
        Ok(columns.map(|c| (c.id.clone(), c.name.clone())).collect())
    }
}

struct States;

impl LaneAxis for States {
    fn name(&self) -> &'static str {
        "state"
    }

    fn reads(&self) -> Option<&'static str> {
        Some("progress")
    }

    fn lanes(&self, ground: &Ground<'_>) -> Result<Vec<Lane>, Failure> {
        let kinds: BTreeSet<&str> = ground.boards.iter().map(|e| kind_of(&e.board)).collect();
        let standard = STATE_WORDS.iter().filter(|(k, _)| kinds.contains(k));
        let standard = standard.flat_map(|(_, words)| words.iter().map(ToString::to_string));
        let carried: BTreeSet<String> = ground.values.iter().cloned().collect();
        let found = standard.chain(carried).collect();
        Ok(stored_then(self.name(), ground, found))
    }
}

struct Assignees;

impl LaneAxis for Assignees {
    fn name(&self) -> &'static str {
        "assignee"
    }

    fn reads(&self) -> Option<&'static str> {
        Some("assignee")
    }

    fn lanes(&self, ground: &Ground<'_>) -> Result<Vec<Lane>, Failure> {
        Ok(stored_then(self.name(), ground, ground.values.clone()))
    }
}

struct PerBoard;

impl LaneAxis for PerBoard {
    fn name(&self) -> &'static str {
        "lane"
    }

    fn lanes(&self, ground: &Ground<'_>) -> Result<Vec<Lane>, Failure> {
        let names = ground.boards.iter().map(|e| e.board.name.clone()).collect();
        Ok(stored_then(self.name(), ground, names))
    }
}

/// The lanes of ONE board that are objects of their own (`lane.add`), in the order shown, named by their name.
struct Manual;

impl LaneAxis for Manual {
    fn name(&self) -> &'static str {
        "manual"
    }

    fn lanes(&self, ground: &Ground<'_>) -> Result<Vec<Lane>, Failure> {
        let board = ground.boards.first().filter(|_| ground.one);
        let Some(entry) = board else {
            let why = "lanes:manual needs a board: lanes:manual:<board>";
            return Err(boxed(UNKNOWN_SCOPE, why, 404));
        };
        let stored = entry.board.lane_objects.iter();
        Ok(stored
            .map(|l| (l.id.to_string(), l.name.as_str().to_owned()))
            .collect())
    }
}

/// The ONE table of the axes.
const AXES: [&dyn LaneAxis; 5] = [&States, &Assignees, &PerBoard, &Columns, &Manual];

/// The axis and the board (name or id) of what follows `lanes:`.
fn split(scope: &str) -> Result<(&'static dyn LaneAxis, Option<&str>), Failure> {
    let (word, board) = scope
        .split_once(':')
        .map_or((scope, None), |(a, b)| (a, Some(b)));
    let axis = AXES.into_iter().find(|a| a.name() == word).ok_or_else(|| {
        let names: Vec<&str> = AXES.iter().map(|a| a.name()).collect();
        let why = format!("no lanes {word:?}: the axes are {}", names.join(", "));
        boxed(UNKNOWN_SCOPE, why, 404)
    })?;
    Ok((axis, board.filter(|b| !b.is_empty())))
}

/// The values of `field` on the cards of `boards` as `asker` gets them, in the order the cards stand.
async fn values_of(
    asker: Asker<'_>,
    boards: &[&BoardEntry],
    field: &str,
) -> capnp::Result<Vec<String>> {
    let failed = |r| problem_of(r).into_error();
    let only = Disclosure::only([field]);
    let mut out = Vec::new();
    for entry in boards {
        let seen = asker.cards.seen(asker.who, &entry.board, &only).await;
        let seen = seen.map_err(failed)?;
        let layout = asker.cards.layout(asker.who, &entry.board, &seen).await;
        for column in layout.map_err(failed)?.columns {
            let given = column.cards.iter().filter_map(|id| seen.fields.get(id));
            let wanted = given.flatten().filter(|v| v.path == field);
            out.extend(wanted.map(|v| v.text.clone()));
        }
    }
    Ok(out)
}

/// The rows of the scope `lanes:<axis>[:<board>]` (the part after `lanes:`).
pub(crate) async fn lane_rows(
    repo: &BoardRepo,
    asker: Asker<'_>,
    scope: &str,
) -> capnp::Result<Vec<Row>> {
    let (axis, board) = split(scope).map_err(|p| p.into_error())?;
    let all = boards_for(repo, asker.rules, asker.who).await;
    let all = all.map_err(rpc_error)?;
    let boards = match board {
        None => all.iter().collect(),
        Some(name) => vec![board_named(&all, name).map_err(|p| p.into_error())?],
    };
    let values = match axis.reads() {
        None => Vec::new(),
        Some(field) => values_of(asker, &boards, field).await?,
    };
    let ground = Ground {
        boards,
        one: board.is_some(),
        values,
    };
    let lanes = axis.lanes(&ground).map_err(|p| p.into_error())?;
    Ok(lanes
        .into_iter()
        .enumerate()
        .map(|(at, (id, label))| Row {
            id,
            values: vec![
                ("label".to_owned(), label),
                ("order".to_owned(), at.to_string()),
                ("axis".to_owned(), axis.name().to_owned()),
            ],
        })
        .collect())
}
