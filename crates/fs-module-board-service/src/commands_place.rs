//! `board.place.set`: a card at the place its board's placement kind takes; `board.connector.add`, `board.connector.edit`, `board.connector.remove`.
//!
//! Pattern: Command + Tell, don't ask — the command hands the arguments to the placement object of the board and gets yes or a typed
//! refusal (`PlaceRefusal`, its code first in the detail); the rules of a place stand in the object, never here. Only the board is
//! written, ONE field of it (the card, or the connector), with the revision that was read.

use std::collections::BTreeSet;

use async_trait::async_trait;
use fs_module_board::model::PlaceRefusal;
use fs_module_board::{BoardRepo, Boards};

use crate::args::{Pairs, check_uid, take, text_args};
use crate::cards::no_fields;
use crate::commands::{AT_CARD, Asker, BoardCommand, Ran, board_named};
use crate::core_conv::problem_of;
use crate::errors::{BAD_ARGS, Failure, INTERNAL, REJECTED, UNKNOWN_RECORD, boxed, to_problem};
use crate::rules::PLACE_SET;

/// A refusal of a placement as the answer of the command: the code, then what is wrong or missing; nothing was changed.
#[allow(clippy::unnecessary_box_returns)] // `Failure` is the boxed problem every command of the door returns
pub(crate) fn refused(why: &PlaceRefusal) -> Failure {
    // a missing argument is a bad request (400), as for every command; the rest is a refusal of the board (422)
    let (kind, status) = match why {
        PlaceRefusal::Missing(_) => (BAD_ARGS, 400),
        _ => (REJECTED, 422),
    };
    boxed(kind, format!("{}: {why}", why.code()), status)
}

/// `board.place.set`: the card `record` of the board `board` gets the place the placement kind of the board takes (for `free`: `x`, `y`,
/// `width`, `height`, and `front` = `true` to bring it in front). A column board is refused: its cards move with `card.move`.
pub(crate) struct SetPlace;

#[async_trait(?Send)]
impl BoardCommand for SetPlace {
    fn id(&self) -> &'static str {
        PLACE_SET
    }

    fn offered_at(&self) -> &'static str {
        AT_CARD
    }

    async fn run(
        &self,
        repo: &BoardRepo,
        asker: Asker<'_>,
        record: &str,
        args: &Pairs,
        expect: Option<u64>,
    ) -> Result<Ran, Failure> {
        let mut given = text_args(args, &["board", "x", "y", "width", "height", "front"])?;
        check_uid(record)?;
        let board = take(&mut given, "board")?;
        let boards = repo.boards().await.map_err(to_problem)?;
        let entry = board_named(&boards, &board)?;
        let (id, revision) = (entry.id, entry.revision());
        let seen = asker
            .cards
            .seen(asker.who, &entry.board, &no_fields())
            .await;
        let seen = seen.map_err(problem_of)?;
        let ids: BTreeSet<String> = seen.ids();
        if !ids.contains(record) {
            let why = format!("no card {record:?} on this board");
            return Err(boxed(UNKNOWN_RECORD, why, 404));
        }
        let mut board = entry.board.clone();
        let kind = board.placement();
        let value = kind.value_from(&given).map_err(|e| refused(&e))?;
        kind.set(&mut board, record, &*value)
            .map_err(|e| refused(&e))?;
        let repo = repo.clone();
        let outcome = asker
            .underway
            .run_to_end(async move { repo.board_write(id, revision, &board, expect).await })
            .await
            .map_err(|e| boxed(INTERNAL, e.to_string(), 500))?
            .map_err(to_problem)?;
        Ran::of(outcome, record.to_owned(), "card-placed")
    }
}
