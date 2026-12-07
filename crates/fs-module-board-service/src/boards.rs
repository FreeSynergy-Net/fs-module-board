//! `Boards` of the contract `board.capnp` over the `Boards` trait of the core.
//!
//! Pattern: Adapter — create, list, layout, editColumns (compare-and-set on the revision) and moveCard, each one call of the
//! core. Capabilities: board.open (list, layout), board.create (create), column.create and column.limit (editColumns),
//! card.move (moveCard). Moved from the planning module. No right is asked here (open: B-6).

use std::rc::Rc;

use fs_interfaces::board_capnp::boards;
use fs_module_board::model::{Board, Column};
use fs_module_board::{BoardEntry, BoardRepo, Boards, Error, Revision};
use fs_rpc::run_to_end;

use crate::errors::{rejected, rpc_error};
use crate::pages::layout_of;
use crate::source::{self, kind_of};
use crate::wire::{
    count, read_column, read_id, read_order, read_source, write_board, write_layout,
};

pub(crate) struct BoardsImpl {
    pub(crate) repo: BoardRepo,
}

type Done = Result<(), capnp::Error>;

async fn stored(repo: &BoardRepo, id: fs_objects::ObjectId) -> Result<BoardEntry, Error> {
    repo.board_get(id).await?.ok_or(Error::NotFound(id))
}

impl boards::Server for BoardsImpl {
    async fn create(
        self: Rc<Self>,
        params: boards::CreateParams,
        mut results: boards::CreateResults,
    ) -> Done {
        let p = params.get()?;
        let name = p.get_name()?.to_string()?;
        let sources = p
            .get_sources()?
            .iter()
            .map(read_source)
            .collect::<capnp::Result<_>>()?;
        let columns: Vec<Column> = p
            .get_columns()?
            .iter()
            .map(read_column)
            .collect::<capnp::Result<_>>()?;
        let source = source::one(sources).map_err(rejected)?;
        if columns.is_empty() {
            source::standard_columns(&source).map_err(rejected)?;
        }
        let mut board = Board::standard(name.trim());
        board.sources = vec![source];
        if !columns.is_empty() {
            board.columns = columns;
        }
        let repo = self.repo.clone();
        let entry = run_to_end(async move {
            let (id, _) = repo.board_add(board).await?;
            stored(&repo, id).await
        })
        .await?
        .map_err(rpc_error)?;
        write_board(results.get().init_board(), &entry)
    }

    async fn list(
        self: Rc<Self>,
        _params: boards::ListParams,
        mut results: boards::ListResults,
    ) -> Done {
        let entries = self.repo.boards().await.map_err(rpc_error)?;
        let mut list = results.get().init_boards(count(entries.len())?);
        for (i, entry) in (0u32..).zip(&entries) {
            write_board(list.reborrow().get(i), entry)?;
        }
        Ok(())
    }

    async fn layout(
        self: Rc<Self>,
        params: boards::LayoutParams,
        mut results: boards::LayoutResults,
    ) -> Done {
        let id = read_id(params.get()?.get_id()?)?;
        let entry = stored(&self.repo, id).await.map_err(rpc_error)?;
        let layout = layout_of(&entry.board);
        write_layout(results.get().init_layout(), kind_of(&entry.board), &layout)
    }

    async fn edit_columns(
        self: Rc<Self>,
        params: boards::EditColumnsParams,
        mut results: boards::EditColumnsResults,
    ) -> Done {
        let p = params.get()?;
        let id = read_id(p.get_id()?)?;
        let revision = Revision::from(p.get_revision());
        let columns: Vec<Column> = p
            .get_columns()?
            .iter()
            .map(read_column)
            .collect::<capnp::Result<_>>()?;
        let order = read_order(p.get_order()?)?;
        let repo = self.repo.clone();
        let entry = run_to_end(async move {
            // The name and the sources stay as stored; only columns and places are replaced here.
            let current = stored(&repo, id).await?;
            let mut board = Board {
                columns,
                ..current.board
            };
            for kind in &order.kinds {
                source::fits(&board, kind).map_err(Error::Rejected)?;
            }
            board.set_order(&order.cards).map_err(Error::Rejected)?;
            repo.board_edit(id, revision, board).await
        })
        .await?
        .map_err(rpc_error)?;
        write_board(results.get().init_board(), &entry)
    }

    async fn move_card(
        self: Rc<Self>,
        params: boards::MoveCardParams,
        mut results: boards::MoveCardResults,
    ) -> Done {
        let p = params.get()?;
        let id = read_id(p.get_id()?)?;
        let card = p.get_card()?;
        let (kind, uid) = (card.get_kind()?.to_string()?, card.get_id()?.to_string()?);
        crate::args::check_uid(&uid).map_err(|why| rejected(&why.detail))?;
        let column = p.get_column()?.to_string()?;
        let index = usize::try_from(p.get_index()).ok();
        let repo = self.repo.clone();
        let entry = run_to_end(async move {
            let current = stored(&repo, id).await?;
            source::fits(&current.board, &kind).map_err(Error::Rejected)?;
            repo.board_move_card(id, &uid, &column, index).await
        })
        .await?
        .map_err(rpc_error)?;
        write_board(results.get().init_board(), &entry)
    }
}
