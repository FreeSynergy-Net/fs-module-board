//! `Boards` of the contract `board.capnp` over the `Boards` trait of the core.
//!
//! Pattern: Adapter — create, list, layout, editColumns (compare-and-set on the revision) and moveCard. Capabilities:
//! board.open (list, layout), board.create (create), column.create and column.limit (editColumns), card.move (moveCard).
//! Every answer is made from the cards THIS caller sees, and a write names only such cards. Every method first asks the profile
//! step of the seat (`Ports::clears`, the same step the form door asks, with the same key for the same act), BEFORE the rules
//! and the store; then the rights on the board are asked from `BoardRules`, the same object the form is guarded by.

use std::collections::BTreeSet;
use std::rc::Rc;

use fs_interfaces::board_capnp::boards;
use fs_interfaces::module::{Ask, Context, Declaration, RightsRules as _};
use fs_module_board::model::{Board, Column};
use fs_module_board::{BoardEntry, BoardRepo, Boards, Error, Revision};
use fs_objects::ObjectId;
use fs_rpc::{Ports, READ_COMMAND, Seat, Underway};
use fs_types::Utc;

use crate::cards::{Cards, Seen, no_fields, standard_columns};
use crate::errors::{refusal_error, rejected, rpc_error};
use crate::pages::boards_for;
use crate::rules::{Act, BoardRules};
use crate::source::{self, kind_of};
use crate::wire::{
    count, read_column, read_id, read_order, read_source, write_board, write_layout,
};

pub(crate) struct BoardsImpl {
    pub(crate) repo: BoardRepo,
    pub(crate) cards: Rc<Cards>,
    pub(crate) rules: BoardRules,
    pub(crate) ports: Rc<Ports>,
    /// The keys the doors of this contract may ask (`declared.rs`).
    pub(crate) doors: Rc<Declaration>,
    pub(crate) underway: Underway,
    /// The seat of this connection, shared with the form door; `None` = no known person, who gets nothing.
    pub(crate) seat: Option<Rc<Seat>>,
}

type Done = Result<(), capnp::Error>;

fn now() -> Utc {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    Utc::from_millis(millis)
}

impl BoardsImpl {
    fn seat(&self) -> capnp::Result<&Seat> {
        self.seat
            .as_deref()
            .ok_or_else(|| rejected("this connection has no known person"))
    }

    /// The context of the seat, never one built here.
    fn who(&self) -> capnp::Result<Context> {
        Ok(self.seat()?.context())
    }

    /// The profile step of the seat for `command`.
    async fn cleared(&self, command: &str) -> Done {
        let seat = self.seat()?;
        // reading is a word of the wrapper; every other key is one the module declares
        let cleared = if command == READ_COMMAND {
            self.ports.clears(seat, command, now()).await
        } else {
            self.ports
                .clears_declared(seat, &self.doors, command, now())
                .await
        };
        cleared.map_err(|r| rejected(format!("forbidden: outside the profile: {}", r.detail)))
    }

    /// The rules say yes to `command` for this caller.
    fn permit(&self, command: &str) -> Done {
        let who = self.who()?;
        let ask = Ask::new(&who, command, None, now());
        if self.rules.may(&ask).is_allowed() {
            Ok(())
        } else {
            Err(rejected("forbidden: this caller may not do that"))
        }
    }

    /// The board for this caller: one they may not see is the same as one that does not exist.
    async fn shown(&self, id: ObjectId) -> capnp::Result<BoardEntry> {
        if !self.rules.allows(&self.who()?, Act::See) {
            return Err(rpc_error(Error::NotFound(id)));
        }
        self.stored(id).await
    }

    async fn stored(&self, id: ObjectId) -> capnp::Result<BoardEntry> {
        let found = self.repo.board_get(id).await.map_err(rpc_error)?;
        found.ok_or_else(|| rpc_error(Error::NotFound(id)))
    }

    async fn seen(&self, board: &Board) -> capnp::Result<Seen> {
        // the contract carries references only, so no field is asked
        self.cards
            .seen(&self.who()?, board, &no_fields())
            .await
            .map_err(refusal_error)
    }

    async fn edit(
        &self,
        command: &str,
        id: ObjectId,
        revision: Revision,
        board: Board,
    ) -> capnp::Result<BoardEntry> {
        let repo = self.repo.for_command(command);
        self.underway
            .run_to_end(async move { repo.board_edit(id, revision, board).await })
            .await?
            .map_err(rpc_error)
    }
}

impl boards::Server for BoardsImpl {
    async fn create(
        self: Rc<Self>,
        params: boards::CreateParams,
        mut results: boards::CreateResults,
    ) -> Done {
        self.cleared("board.create").await?;
        self.permit("board.create")?;
        let p = params.get()?;
        let name = p.get_name()?.to_string()?;
        let sources = p
            .get_sources()?
            .iter()
            .map(read_source)
            .collect::<capnp::Result<_>>()?;
        let mut columns: Vec<Column> = p
            .get_columns()?
            .iter()
            .map(read_column)
            .collect::<capnp::Result<_>>()?;
        let source = source::one(sources).map_err(rejected)?;
        if columns.is_empty() {
            columns = standard_columns(&source).map_err(rejected)?;
        }
        let checked = self.cards.check(&source);
        checked.map_err(refusal_error)?;
        let mut board = Board::new(name.trim(), columns);
        board.sources = vec![source];
        let repo = self.repo.for_command("board.create");
        let (id, _) = self
            .underway
            .run_to_end(async move { repo.board_add(board).await })
            .await?
            .map_err(rpc_error)?;
        let entry = self.stored(id).await?;
        write_board(results.get().init_board(), &entry, &BTreeSet::new())
    }

    async fn list(
        self: Rc<Self>,
        _params: boards::ListParams,
        mut results: boards::ListResults,
    ) -> Done {
        self.cleared(READ_COMMAND).await?;
        let entries = boards_for(&self.repo, &self.rules, &self.who()?).await;
        let entries = entries.map_err(rpc_error)?;
        let mut seen = Vec::new();
        for entry in &entries {
            seen.push(self.seen(&entry.board).await?.ids());
        }
        let mut list = results.get().init_boards(count(entries.len())?);
        for (i, (entry, ids)) in (0u32..).zip(entries.iter().zip(&seen)) {
            write_board(list.reborrow().get(i), entry, ids)?;
        }
        Ok(())
    }

    async fn layout(
        self: Rc<Self>,
        params: boards::LayoutParams,
        mut results: boards::LayoutResults,
    ) -> Done {
        self.cleared(READ_COMMAND).await?;
        let id = read_id(params.get()?.get_id()?)?;
        let entry = self.shown(id).await?;
        let seen = self.seen(&entry.board).await?;
        let layout = self.cards.layout(&self.who()?, &entry.board, &seen).await;
        let layout = layout.map_err(refusal_error)?;
        write_layout(results.get().init_layout(), kind_of(&entry.board), &layout)
    }

    async fn edit_columns(
        self: Rc<Self>,
        params: boards::EditColumnsParams,
        mut results: boards::EditColumnsResults,
    ) -> Done {
        self.cleared("column.limit").await?;
        self.cleared("card.move").await?;
        let p = params.get()?;
        let id = read_id(p.get_id()?)?;
        let revision = Revision::from(p.get_revision());
        let columns: Vec<Column> = p
            .get_columns()?
            .iter()
            .map(read_column)
            .collect::<capnp::Result<_>>()?;
        let order = read_order(p.get_order()?)?;
        // The name and the sources stay as stored; only columns and places are replaced here.
        let current = self.shown(id).await?;
        // Adding and removing a column is only known against the stored board.
        let adds = columns
            .iter()
            .any(|new| !current.board.columns.iter().any(|old| old.id == new.id));
        let removes = current
            .board
            .columns
            .iter()
            .any(|old| !columns.iter().any(|new| new.id == old.id));
        if adds {
            self.cleared("column.create").await?;
        }
        if removes {
            self.cleared("column.remove").await?;
        }
        self.permit("column.limit")?;
        self.permit("card.move")?;
        if adds {
            self.permit("column.create")?;
        }
        if removes {
            self.permit("column.remove")?;
        }
        let mut board = Board {
            columns,
            ..current.board
        };
        for kind in &order.kinds {
            source::fits(&board, kind).map_err(rejected)?;
        }
        let seen = self.seen(&board).await?.ids();
        board
            .set_order_seen(&order.cards, &seen)
            .map_err(rejected)?;
        // one note per unit: the strongest key of the call (`column.remove` is no command of the form door: not taken back there)
        let command = if removes {
            "column.remove"
        } else if adds {
            "column.create"
        } else {
            "column.limit"
        };
        let entry = self.edit(command, id, revision, board).await?;
        write_board(results.get().init_board(), &entry, &seen)
    }

    async fn move_card(
        self: Rc<Self>,
        params: boards::MoveCardParams,
        mut results: boards::MoveCardResults,
    ) -> Done {
        self.cleared("card.move").await?;
        let p = params.get()?;
        let id = read_id(p.get_id()?)?;
        let card = p.get_card()?;
        let (kind, uid) = (card.get_kind()?.to_string()?, card.get_id()?.to_string()?);
        crate::args::check_uid(&uid).map_err(|why| rejected(&why.detail))?;
        let column = p.get_column()?.to_string()?;
        let index = usize::try_from(p.get_index()).ok();
        let current = self.shown(id).await?;
        self.permit("card.move")?;
        source::fits(&current.board, &kind).map_err(rejected)?;
        let who = self.who()?;
        // Asked without the filter: a card the filter does not pick may be placed, one the source does not give may not.
        let mut every = current.board.clone();
        every.sources.iter_mut().for_each(|s| s.filter = None);
        if !self.seen(&every).await?.ids().contains(&uid) {
            return Err(rejected(format!("no card {uid:?} of the kind {kind:?}")));
        }
        let seen = self.seen(&current.board).await?;
        let layout = self.cards.layout(&who, &current.board, &seen).await;
        let layout = layout.map_err(refusal_error)?;
        // `index` counts the cards the caller sees.
        let shown: Vec<&String> = layout
            .columns
            .iter()
            .find(|c| c.column.id == column)
            .map(|c| c.cards.iter().filter(|u| **u != uid).collect())
            .unwrap_or_default();
        let at = index.map_or(shown.len(), |i| i.min(shown.len()));
        let after = at.checked_sub(1).map(|i| shown[i].as_str());
        let before = shown.get(at).map(|u| u.as_str());
        let revision = current.revision();
        let mut board = current.board.clone();
        board
            .place_card(&layout, &uid, &column, after, before)
            .map_err(rejected)?;
        let entry = self.edit("card.move", id, revision, board).await?;
        let mut ids = seen.ids();
        ids.insert(uid);
        write_board(results.get().init_board(), &entry, &ids)
    }
}
