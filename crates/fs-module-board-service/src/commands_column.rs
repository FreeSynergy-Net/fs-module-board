//! `column.create` and `column.limit`: one change of the columns of one board.
//!
//! Pattern: Command + Optimistic Lock (written with the revision that was read).

use async_trait::async_trait;
use fs_module_board::model::{Board, Column};
use fs_module_board::{BoardRepo, Boards};
use fs_rpc::Underway;

use crate::args::{Pairs, check_uid, take, text_args};
use crate::commands::{AT_BOARD, Asker, BoardCommand, Ran, board_named};
use crate::errors::{BAD_ARGS, Failure, INTERNAL, REJECTED, UNKNOWN_RECORD, boxed, to_problem};

/// Apply `change` to the board `record` (id or name) and write it.
pub(crate) async fn edit(
    underway: &Underway,
    repo: &BoardRepo,
    record: &str,
    expect: Option<u64>,
    text: &'static str,
    change: impl FnOnce(&mut Board) -> Result<(), Failure>,
) -> Result<Ran, Failure> {
    check_uid(record)?;
    let boards = repo.boards().await.map_err(to_problem)?;
    // here the board is the record, not the scope
    let entry = board_named(&boards, record).map_err(|mut p| {
        if p.status == 404 {
            UNKNOWN_RECORD.clone_into(&mut p.problem_type);
        }
        p
    })?;
    let (id, revision) = (entry.id, entry.revision());
    let mut board = entry.board.clone();
    change(&mut board)?;
    let repo = repo.clone();
    let outcome = underway
        .run_to_end(async move { repo.board_write(id, revision, &board, expect).await })
        .await
        .map_err(|e| boxed(INTERNAL, e.to_string(), 500))?
        .map_err(to_problem)?;
    Ran::of(outcome, id.to_string(), text)
}

/// `column.create`: a column `id` with the name `name` at the right end of the board `record`.
pub(crate) struct CreateColumn;

#[async_trait(?Send)]
impl BoardCommand for CreateColumn {
    fn id(&self) -> &'static str {
        "column.create"
    }

    fn offered_at(&self) -> &'static str {
        AT_BOARD
    }

    async fn run(
        &self,
        repo: &BoardRepo,
        asker: Asker<'_>,
        record: &str,
        args: &Pairs,
        expect: Option<u64>,
    ) -> Result<Ran, Failure> {
        let mut got = text_args(args, &["id", "name"])?;
        let (id, name) = (take(&mut got, "id")?, take(&mut got, "name")?);
        edit(
            asker.underway,
            repo,
            record,
            expect,
            "column-created",
            |board| {
                // a column id twice or empty is refused by the check of the board
                board.columns.push(Column::new(&id, &name, &[]));
                Ok(())
            },
        )
        .await
    }
}

/// `column.limit`: the most cards the column `column` of the board `record` should hold; 0 = no limit.
pub(crate) struct LimitColumn;

#[async_trait(?Send)]
impl BoardCommand for LimitColumn {
    fn id(&self) -> &'static str {
        "column.limit"
    }

    fn offered_at(&self) -> &'static str {
        AT_BOARD
    }

    async fn run(
        &self,
        repo: &BoardRepo,
        asker: Asker<'_>,
        record: &str,
        args: &Pairs,
        expect: Option<u64>,
    ) -> Result<Ran, Failure> {
        let mut got = text_args(args, &["column", "limit"])?;
        let column = take(&mut got, "column")?;
        let limit: u32 = take(&mut got, "limit")?
            .parse()
            .map_err(|_| boxed(BAD_ARGS, "`limit` is not a whole number (0 = none)", 400))?;
        edit(
            asker.underway,
            repo,
            record,
            expect,
            "column-limited",
            |board| {
                let found = board.columns.iter_mut().find(|c| c.id == column);
                let Some(found) = found else {
                    return Err(boxed(REJECTED, format!("no column {column:?}"), 422));
                };
                found.wip_limit = (limit != 0).then_some(limit);
                Ok(())
            },
        )
        .await
    }
}
