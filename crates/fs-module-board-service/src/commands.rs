//! The commands of `catalog/commands.json`: one handler object per command, in ONE lookup table.
//!
//! Pattern: Command + Registry — a new command is a new object and one line of [`COMMANDS`]; nothing else branches on the
//! key. Rights are asked before by `Guarded` (`rules.rs`).

use async_trait::async_trait;
use fs_interfaces::module::Context;
use fs_module_board::{BoardEntry, BoardRepo};
use fs_objects::{Activity, Outcome};
use fs_rpc::Underway;

use crate::args::Pairs;
use crate::cards::Cards;
use crate::commands_board::{CreateBoard, DeleteBoard, RenameBoard};
use crate::commands_card::MoveCard;
use crate::commands_column::{CreateColumn, LimitColumn};
use crate::commands_connector::{AddConnector, EditConnector, RemoveConnector};
use crate::commands_lane::{AddLane, MoveLane, RemoveLane, RenameLane};
use crate::commands_place::SetPlace;
use crate::errors::{Failure, REJECTED, UNKNOWN_RECORD, UNKNOWN_SCOPE, boxed, step_reused};
use crate::rules::BoardRules;

/// Where a command is offered: at a card, at a board record, or at the list of boards (a new one).
pub(crate) const AT_CARD: &str = "card";
pub(crate) const AT_BOARD: &str = "board";
pub(crate) const AT_BOARDS: &str = "boards";

/// Pattern: Parameter Object — who runs a command, where the cards come from, and where its write is waited for.
#[derive(Clone, Copy)]
pub(crate) struct Asker<'a> {
    pub(crate) cards: &'a Cards,
    pub(crate) who: &'a Context,
    pub(crate) rules: &'a BoardRules,
    pub(crate) underway: &'a Underway,
}

/// Pattern: Command — one command of the board module.
#[async_trait(?Send)]
pub(crate) trait BoardCommand: Sync {
    /// The capability key of the contract.
    fn id(&self) -> &'static str;
    /// Where it is offered (`AT_CARD`, `AT_BOARD`, `AT_BOARDS`).
    fn offered_at(&self) -> &'static str;
    /// Run it for `record` with `args` (read strictly); `expect` is the `rev` of the board the caller saw.
    async fn run(
        &self,
        repo: &BoardRepo,
        asker: Asker<'_>,
        record: &str,
        args: &Pairs,
        expect: Option<u64>,
    ) -> Result<Ran, Failure>;
}

/// The ONE table of the commands.
const COMMANDS: [&dyn BoardCommand; 14] = [
    &CreateBoard,
    &RenameBoard,
    &DeleteBoard,
    &CreateColumn,
    &LimitColumn,
    &MoveCard,
    &AddLane,
    &RenameLane,
    &MoveLane,
    &RemoveLane,
    &SetPlace,
    &AddConnector,
    &EditConnector,
    &RemoveConnector,
];

/// The command with this key.
pub(crate) fn command(id: &str) -> Option<&'static dyn BoardCommand> {
    COMMANDS.into_iter().find(|c| c.id() == id)
}

/// The keys of all commands.
#[must_use]
pub fn command_ids() -> Vec<&'static str> {
    COMMANDS.iter().map(|c| c.id()).collect()
}

/// The keys offered at `place`.
pub(crate) fn offered(place: &str) -> Vec<&'static str> {
    COMMANDS
        .iter()
        .filter(|c| c.offered_at() == place)
        .map(|c| c.id())
        .collect()
}

/// What a command made or changed: the record, a short code for people, and the head of the unit it wrote.
pub(crate) struct Done {
    pub(crate) record: String,
    pub(crate) text: &'static str,
    pub(crate) head: Option<Box<Activity>>,
}

/// What a command came to: done, or the `expect` did not match (nothing was written).
pub(crate) enum Ran {
    Done(Done),
    Clash(Box<Activity>, Vec<String>),
}

impl Ran {
    /// The answer of the store for the command `record`/`text`.
    pub(crate) fn of(
        outcome: Outcome,
        record: String,
        text: &'static str,
    ) -> Result<Self, Failure> {
        match outcome {
            Outcome::Done(done) => Ok(Self::Done(Done {
                record,
                text,
                head: Some(Box::new(done.head)),
            })),
            Outcome::Conflict { by, fields } => Ok(Self::Clash(
                by,
                fields.into_iter().map(|f| f.path).collect(),
            )),
            Outcome::NotRevertible(why) => Err(boxed(REJECTED, why, 422)),
            Outcome::StepReused { .. } => Err(step_reused()),
            _ => Err(boxed(UNKNOWN_RECORD, "the record is gone", 404)),
        }
    }
}

/// The board for `scope`: the id wins; a name that more than one board has is refused (the caller uses the id).
pub(crate) fn board_named<'a>(
    boards: &'a [BoardEntry],
    scope: &str,
) -> Result<&'a BoardEntry, Failure> {
    if let Some(b) = boards.iter().find(|b| b.id.to_string() == scope) {
        return Ok(b);
    }
    let mut named = boards.iter().filter(|b| b.board.name == scope);
    match (named.next(), named.next()) {
        (Some(b), None) => Ok(b),
        (Some(_), Some(_)) => {
            let why = format!("more than one board is named {scope:?}, use its id");
            Err(boxed(UNKNOWN_SCOPE, why, 409))
        }
        _ => Err(boxed(UNKNOWN_SCOPE, format!("no board {scope:?}"), 404)),
    }
}
