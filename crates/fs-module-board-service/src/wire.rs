//! Boards, columns, sources and layouts between the model and `board.capnp`.
//!
//! Pattern: Adapter. The contract's `Column.limit` (0 = none) is the stored `wip_limit: Option`; a card on the wire is
//! kind + id, the kind being the one of the board's source.

use std::collections::{BTreeMap, BTreeSet};

use fs_interfaces::board_capnp::{board, board_layout, card_ref, column, placement, source};
use fs_interfaces::common_capnp::{condition_spec, uuid};
use fs_interfaces::module::Value;
use fs_interfaces::object::ConditionSpec;
use fs_module_board::BoardEntry;
use fs_module_board::model::{Column, Filter, Layout, Source};
use fs_objects::ObjectId;
use fs_rpc::{read_uuid, write_envelope};

use crate::errors::rejected;
use crate::source::kind_of;

/// The deepest condition a filter may nest (a stored filter is read again by every client).
const FILTER_DEPTH: usize = 16;

pub(crate) fn count(n: usize) -> capnp::Result<u32> {
    u32::try_from(n).map_err(|_| capnp::Error::failed("list too long".into()))
}

/// Read an object id; none or not a valid id is a rejected request.
pub(crate) fn read_id(r: uuid::Reader<'_>) -> capnp::Result<ObjectId> {
    let id = read_uuid(r).ok_or_else(|| rejected("id is missing"))?;
    ObjectId::from_uuid(id).map_err(rejected)
}

fn write_column(mut out: column::Builder<'_>, c: &Column) -> capnp::Result<()> {
    out.set_id(c.id.as_str());
    out.set_name(c.name.as_str());
    out.set_limit(c.wip_limit.unwrap_or(0));
    let mut list = out.init_values(count(c.values.len())?);
    for (i, v) in (0u32..).zip(&c.values) {
        list.set(i, v.as_str());
    }
    Ok(())
}

pub(crate) fn read_column(r: column::Reader<'_>) -> capnp::Result<Column> {
    let limit = r.get_limit();
    Ok(Column {
        id: r.get_id()?.to_string()?,
        name: r.get_name()?.to_string()?,
        wip_limit: (limit != 0).then_some(limit),
        values: r
            .get_values()?
            .iter()
            .map(|p| Ok(p?.to_string()?))
            .collect::<capnp::Result<_>>()?,
    })
}

fn write_filter(mut out: condition_spec::Builder<'_>, f: &Filter) -> capnp::Result<()> {
    out.set_kind(f.kind.as_str());
    let mut args = out.reborrow().init_args(count(f.args.len())?);
    for (i, (path, text)) in (0u32..).zip(&f.args) {
        let mut a = args.reborrow().get(i);
        a.set_path(path.as_str());
        a.set_text(text.as_str());
    }
    let mut parts = out.init_parts(count(f.parts.len())?);
    for (i, p) in (0u32..).zip(&f.parts) {
        write_filter(parts.reborrow().get(i), p)?;
    }
    Ok(())
}

fn read_filter(r: condition_spec::Reader<'_>, depth: usize) -> capnp::Result<Filter> {
    if depth > FILTER_DEPTH {
        return Err(rejected("the filter nests too deep"));
    }
    let mut filter = Filter {
        kind: r.get_kind()?.to_string()?,
        ..Filter::default()
    };
    for a in r.get_args()? {
        let path = a.get_path()?.to_string()?;
        if filter
            .args
            .insert(path, a.get_text()?.to_string()?)
            .is_some()
        {
            return Err(rejected("a filter argument is given twice"));
        }
    }
    for p in r.get_parts()? {
        filter.parts.push(read_filter(p, depth + 1)?);
    }
    Ok(filter)
}

/// A stored column as the value of the contract.
pub(crate) fn contract_column(c: &Column) -> fs_interfaces::board::Column {
    let mut out = fs_interfaces::board::Column::new(&c.id, &c.name);
    out.limit = c.wip_limit.unwrap_or(0);
    out.values.clone_from(&c.values);
    out
}

/// A stored filter as the condition of the contract.
pub(crate) fn condition_of(f: &Filter) -> ConditionSpec {
    let mut out = ConditionSpec::default();
    out.kind.clone_from(&f.kind);
    out.args = f.args.iter().map(|(p, t)| Value::new(p, t)).collect();
    out.parts = f.parts.iter().map(condition_of).collect();
    out
}

pub(crate) fn read_source(r: source::Reader<'_>) -> capnp::Result<Source> {
    let filter = if r.has_filter() {
        Some(read_filter(r.get_filter()?, 0)?)
    } else {
        None
    };
    Ok(Source {
        kind: r.get_kind()?.to_string()?,
        filter,
        by: r.get_by()?.to_string()?,
    })
}

fn write_cards(
    mut out: capnp::struct_list::Builder<'_, card_ref::Owned>,
    kind: &str,
    cards: &[String],
) {
    for (i, id) in (0u32..).zip(cards) {
        let mut c = out.reborrow().get(i);
        c.set_kind(kind);
        c.set_id(id.as_str());
    }
}

/// The board for somebody who sees the cards `seen`: no other place is named.
pub(crate) fn write_board(
    mut out: board::Builder<'_>,
    entry: &BoardEntry,
    seen: &BTreeSet<String>,
) -> capnp::Result<()> {
    write_envelope(out.reborrow().init_envelope(), &entry.envelope);
    out.set_name(entry.board.name.as_str());
    out.set_revision(entry.revision().get());
    let mut sources = out
        .reborrow()
        .init_sources(count(entry.board.sources.len())?);
    for (i, s) in (0u32..).zip(&entry.board.sources) {
        let mut w = sources.reborrow().get(i);
        w.set_kind(s.kind.as_str());
        w.set_by(s.by.as_str());
        if let Some(f) = &s.filter {
            write_filter(w.init_filter(), f)?;
        }
    }
    let mut columns = out
        .reborrow()
        .init_columns(count(entry.board.columns.len())?);
    for (i, c) in (0u32..).zip(&entry.board.columns) {
        write_column(columns.reborrow().get(i), c)?;
    }
    let by_column = entry.board.order_of(seen);
    let kind = kind_of(&entry.board);
    let mut order = out.init_order(count(by_column.len())?);
    for (i, (column, cards)) in (0u32..).zip(&by_column) {
        let mut p = order.reborrow().get(i);
        p.set_column(column.as_str());
        write_cards(p.init_cards(count(cards.len())?), kind, cards);
    }
    Ok(())
}

pub(crate) fn write_layout(
    out: board_layout::Builder<'_>,
    kind: &str,
    layout: &Layout,
) -> capnp::Result<()> {
    let mut columns = out.init_columns(count(layout.columns.len())?);
    for (i, c) in (0u32..).zip(&layout.columns) {
        let mut out = columns.reborrow().get(i);
        write_column(out.reborrow().init_column(), &c.column)?;
        write_cards(
            out.reborrow().init_cards(count(c.cards.len())?),
            kind,
            &c.cards,
        );
        out.set_over_limit(c.over_limit);
    }
    Ok(())
}

/// The placed cards per column, and the kinds the request named.
pub(crate) struct Order {
    pub(crate) cards: BTreeMap<String, Vec<String>>,
    pub(crate) kinds: Vec<String>,
}

pub(crate) fn read_order(
    list: capnp::struct_list::Reader<'_, placement::Owned>,
) -> capnp::Result<Order> {
    let (mut order, mut kinds) = (BTreeMap::new(), Vec::new());
    for p in list {
        let mut cards = Vec::new();
        for c in p.get_cards()? {
            kinds.push(c.get_kind()?.to_string()?);
            cards.push(c.get_id()?.to_string()?);
        }
        if order.insert(p.get_column()?.to_string()?, cards).is_some() {
            return Err(rejected("a column is placed twice"));
        }
    }
    Ok(Order {
        cards: order,
        kinds,
    })
}
