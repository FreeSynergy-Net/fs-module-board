//! `board.create`, `board.rename`, `board.delete` (the last two moved from the planning module, `board_cmds.rs`).
//!
//! Pattern: Command + Optimistic Lock (a rename is written with the revision it was read with). A delete takes the board only:
//! the objects of its cards stay; who may delete is `BoardRules`.

use async_trait::async_trait;
use fs_module_board::model::{
    Board, COLUMN_RANK, PlaceRefusal, Placement, Source, placement_named,
};
use fs_module_board::{BoardRepo, Boards};

use crate::args::{Pairs, check_uid, take, take_neighbour, text_args};
use crate::cards::{keyword_filter, standard_columns};
use crate::commands::{AT_BOARD, AT_BOARDS, Asker, BoardCommand, Done, Ran, board_named};
use crate::commands_place::refused;
use crate::core_conv::problem_of;
use crate::errors::{BAD_ARGS, Failure, INTERNAL, REJECTED, boxed, to_problem};
use crate::source;

/// `board.create`: a board `name` over ONE source (`kind`, `by`) with the standard columns of that kind; with `keyword`, only
/// the tasks that have it (`task.keyword`). `record` must be empty; the answer is the id of the new board.
pub(crate) struct CreateBoard;

#[async_trait(?Send)]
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
        asker: Asker<'_>,
        record: &str,
        args: &Pairs,
        _expect: Option<u64>,
    ) -> Result<Ran, Failure> {
        let mut got = text_args(args, &["name", "kind", "by", "keyword", "placement"])?;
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
            filter: take_neighbour(&mut got, "keyword").map(keyword_filter),
            by: take(&mut got, "by")?,
        };
        let rejected = |why: String| boxed(REJECTED, why, 422);
        let source = source::one(vec![source]).map_err(rejected)?;
        let kind =
            take_neighbour(&mut got, "placement").map_or(Ok(COLUMN_RANK.to_owned()), |k| {
                placement_named(&k)
                    .map(|p| p.kind().to_owned())
                    .ok_or_else(|| refused(&PlaceRefusal::UnknownKind(k)))
            })?;
        // a kind without columns has none: the object says, nothing branches on its name here
        let columns = if board_of(&kind).columns().is_ok() {
            standard_columns(&source).map_err(rejected)?
        } else {
            Vec::new()
        };
        let checked = asker.cards.check(&source);
        checked.map_err(problem_of)?;
        let mut board = Board::new(name.trim(), columns);
        board.sources = vec![source];
        board.placement = kind;
        let repo = repo.clone();
        let (id, done) = asker
            .underway
            .run_to_end(async move { repo.board_add(board).await })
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

/// The placement object of the kind `name` (a name the registry gave, so it exists).
fn board_of(name: &str) -> &'static dyn Placement {
    placement_named(name).expect("a name the registry gave")
}

fn done(record: String, text: &'static str) -> Ran {
    Ran::Done(Done {
        record,
        text,
        head: None,
    })
}

/// `board.rename`: the board `record` (id or name) gets the new `name`; columns, sources and places stay.
pub(crate) struct RenameBoard;

#[async_trait(?Send)]
impl BoardCommand for RenameBoard {
    fn id(&self) -> &'static str {
        "board.rename"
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
        let mut got = text_args(args, &["name"])?;
        check_uid(record)?;
        let name = take(&mut got, "name")?.trim().to_owned();
        if name.is_empty() {
            return Err(boxed(BAD_ARGS, "`name` is empty", 400));
        }
        let boards = repo.boards().await.map_err(to_problem)?;
        let entry = board_named(&boards, record)?;
        let (id, revision) = (entry.id, entry.revision());
        let mut board = entry.board.clone();
        board.name = name;
        let repo = repo.clone();
        let outcome = asker
            .underway
            .run_to_end(async move { repo.board_write(id, revision, &board, expect).await })
            .await
            .map_err(|e| boxed(INTERNAL, e.to_string(), 500))?
            .map_err(to_problem)?;
        Ran::of(outcome, id.to_string(), "board-renamed")
    }
}

/// `board.delete`: the board `record` (id or name) and nothing else; it takes no argument.
pub(crate) struct DeleteBoard;

#[async_trait(?Send)]
impl BoardCommand for DeleteBoard {
    fn id(&self) -> &'static str {
        "board.delete"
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
        _expect: Option<u64>,
    ) -> Result<Ran, Failure> {
        text_args(args, &[])?;
        check_uid(record)?;
        let boards = repo.boards().await.map_err(to_problem)?;
        let id = board_named(&boards, record)?.id;
        let repo = repo.clone();
        asker
            .underway
            .run_to_end(async move { repo.board_delete(id).await })
            .await
            .map_err(|e| boxed(INTERNAL, e.to_string(), 500))?
            .map_err(to_problem)?;
        Ok(done(String::new(), "board-deleted"))
    }
}
