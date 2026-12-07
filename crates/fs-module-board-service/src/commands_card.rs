//! `card.move`: a card between its neighbours, never by a number. Moved from the planning module (`place.rs`, `write.rs`).
//!
//! Pattern: Command over the core (one checked edit of the board as ONE unit). Only the board is written. The card must be
//! one the card source gives THIS asker.

use async_trait::async_trait;
use fs_module_board::{BoardRepo, Boards};
use fs_rpc::run_to_end;

use crate::args::{Pairs, check_uid, take, take_neighbour, text_args};
use crate::cards::no_fields;
use crate::commands::{AT_CARD, Asker, BoardCommand, Ran, board_named};
use crate::core_conv::problem_of;
use crate::errors::{Failure, INTERNAL, REJECTED, UNKNOWN_RECORD, boxed, to_problem};

/// `card.move`: the card `record` into `column` of the board `board`, right after `after` and right before `before`.
pub(crate) struct MoveCard;

#[async_trait(?Send)]
impl BoardCommand for MoveCard {
    fn id(&self) -> &'static str {
        "card.move"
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
        let mut got = text_args(args, &["board", "column", "after", "before"])?;
        check_uid(record)?;
        let (board, column) = (take(&mut got, "board")?, take(&mut got, "column")?);
        let after = take_neighbour(&mut got, "after");
        let before = take_neighbour(&mut got, "before");
        let boards = repo.boards().await.map_err(to_problem)?;
        let entry = board_named(&boards, &board)?;
        let (id, revision) = (entry.id, entry.revision());
        let seen = asker
            .cards
            .seen(asker.who, &entry.board, &no_fields())
            .await;
        let seen = seen.map_err(problem_of)?;
        if !seen.ids().contains(record) {
            let why = format!("no card {record:?} on this board");
            return Err(boxed(UNKNOWN_RECORD, why, 404));
        }
        let layout = asker.cards.layout(asker.who, &entry.board, &seen).await;
        let layout = layout.map_err(problem_of)?;
        let mut board = entry.board.clone();
        board
            .place_card(
                &layout,
                record,
                &column,
                after.as_deref(),
                before.as_deref(),
            )
            .map_err(|why| boxed(REJECTED, why, 422))?;
        let repo = repo.clone();
        let outcome =
            run_to_end(async move { repo.board_write(id, revision, &board, expect).await })
                .await
                .map_err(|e| boxed(INTERNAL, e.to_string(), 500))?
                .map_err(to_problem)?;
        Ran::of(outcome, record.to_owned(), "card-moved")
    }
}
