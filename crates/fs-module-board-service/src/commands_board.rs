//! `board.create`.
//!
//! Pattern: Command.

use async_trait::async_trait;
use fs_module_board::BoardRepo;
use fs_module_board::model::{Board, Source};
use fs_rpc::run_to_end;

use crate::args::{Pairs, take, text_args};
use crate::commands::{AT_BOARDS, BoardCommand, Done, Ran};
use crate::errors::{BAD_ARGS, Failure, INTERNAL, REJECTED, boxed, to_problem};
use crate::source;

/// `board.create`: a board `name` over ONE source (`kind`, `by`) with the standard columns of that kind. `record` must be
/// empty; the answer is the id of the new board.
pub(crate) struct CreateBoard;

#[async_trait]
impl BoardCommand for CreateBoard {
    fn id(&self) -> &'static str {
        "board.create"
    }

    fn offered_at(&self) -> &'static str {
        AT_BOARDS
    }

    async fn run(
        &self,
        repo: &BoardRepo,
        record: &str,
        args: &Pairs,
        _expect: Option<u64>,
    ) -> Result<Ran, Failure> {
        let mut got = text_args(args, &["name", "kind", "by"])?;
        if !record.is_empty() {
            return Err(boxed(
                BAD_ARGS,
                "`record` must be empty for board.create",
                400,
            ));
        }
        let name = take(&mut got, "name")?;
        let source = Source {
            kind: take(&mut got, "kind")?,
            filter: None,
            by: take(&mut got, "by")?,
        };
        let rejected = |why: String| boxed(REJECTED, why, 422);
        let source = source::one(vec![source]).map_err(rejected)?;
        source::standard_columns(&source).map_err(rejected)?;
        let mut board = Board::standard(name.trim());
        board.sources = vec![source];
        let repo = repo.clone();
        let (id, done) = run_to_end(async move { repo.board_add(board).await })
            .await
            .map_err(|e| boxed(INTERNAL, e.to_string(), 500))?
            .map_err(to_problem)?;
        Ok(Ran::Done(Done {
            record: id.to_string(),
            text: "board-created",
            head: Some(Box::new(done.head)),
        }))
    }
}
