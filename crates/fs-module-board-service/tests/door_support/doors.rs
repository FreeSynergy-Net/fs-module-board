//! One call for every door of the contract, with the keys it needs.
//!
//! Pattern: Table (the doors as data) for a table-driven test.

use crate::common;
use crate::rights_support::{Seat, columns_of};

/// The words of a refusal of the profile step.
pub const PROFILE: &str = "outside the profile";
/// The words of a refusal of the rules of the board.
pub const RULES: &str = "this caller may not do that";

pub const ALL: [&str; 6] = [
    "form.read",
    "board.create",
    "column.create",
    "column.limit",
    "column.remove",
    "card.move",
];

pub fn without(key: &str) -> Vec<&'static str> {
    ALL.into_iter().filter(|k| *k != key).collect()
}

/// Every way through the contract; `editColumns` three times, as its keys depend on what it changes.
#[derive(Clone, Copy, Debug)]
pub enum Door {
    Create,
    List,
    Layout,
    Edit,
    EditAdding,
    EditRemoving,
    Move,
}

pub const DOORS: [Door; 7] = [
    Door::List,
    Door::Layout,
    Door::Create,
    Door::Edit,
    Door::EditAdding,
    Door::Move,
    // last: the owner takes away the column that was added
    Door::EditRemoving,
];

impl Door {
    pub fn name(self) -> &'static str {
        match self {
            Door::Create => "create",
            Door::List => "list",
            Door::Layout => "layout",
            Door::Edit => "editColumns",
            Door::EditAdding => "editColumns adding",
            Door::EditRemoving => "editColumns removing",
            Door::Move => "moveCard",
        }
    }

    pub fn keys(self) -> &'static [&'static str] {
        match self {
            Door::Create => &["board.create"],
            Door::List | Door::Layout => &["form.read"],
            Door::Edit => &["column.limit", "card.move"],
            Door::EditAdding => &["column.limit", "card.move", "column.create"],
            Door::EditRemoving => &["column.limit", "card.move", "column.remove"],
            Door::Move => &["card.move"],
        }
    }
}

/// `editColumns` by `seat` over what the owner reads: all columns without the last `drop` ones, and `extra` new ones.
async fn edit(owner: &Seat, seat: &Seat, id: [u8; 16], drop: u32, extra: u32) -> capnp::Result<()> {
    let list = owner.contract.list_request().send().promise.await?;
    let board = work(list.get()?.get_boards()?)?;
    let mut request = seat.contract.edit_columns_request();
    {
        let mut p = request.get();
        fs_rpc::write_uuid(p.reborrow().init_id(), Some(uuid::Uuid::from_bytes(id)));
        p.set_revision(board.get_revision());
        let from = board.get_columns()?;
        let keep = from.len() - drop;
        let mut columns = p.reborrow().init_columns(keep + extra);
        for i in 0..keep {
            columns.set_with_caveats(i, from.get(i))?;
        }
        for i in 0..extra {
            let mut column = columns.reborrow().get(keep + i);
            column.set_id("extra");
            column.set_name("Extra");
        }
        p.set_order(board.get_order()?)?;
    }
    request.send().promise.await?;
    Ok(())
}

/// The board `work` of a list.
fn work(
    list: capnp::struct_list::Reader<'_, fs_interfaces::board_capnp::board::Owned>,
) -> capnp::Result<fs_interfaces::board_capnp::board::Reader<'_>> {
    for board in list {
        if board.get_name()?.to_str()? == "work" {
            return Ok(board);
        }
    }
    Err(capnp::Error::failed("no board work".into()))
}

pub async fn call(owner: &Seat, seat: &Seat, id: [u8; 16], door: Door) -> capnp::Result<()> {
    match door {
        Door::Create => common::create(&seat.contract, "new", &["Task"])
            .await
            .map(drop),
        Door::List => seat.contract.list_request().send().promise.await.map(drop),
        Door::Layout => columns_of(seat, id).await.map(drop),
        Door::Edit => edit(owner, seat, id, 0, 0).await,
        Door::EditAdding => edit(owner, seat, id, 0, 1).await,
        Door::EditRemoving => edit(owner, seat, id, 1, 0).await,
        Door::Move => common::move_card(&seat.contract, id, ("Task", "a"), "doing")
            .await
            .map(drop),
    }
}
