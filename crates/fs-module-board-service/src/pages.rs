//! One page of a form: the cards of the boards (ids only) or the list of the boards.
//!
//! Pattern: Projection — records by the field names of `catalog/forms.json`. No card is read: the cards of a board are the
//! ones placed on it, and what a card shows is its id (the fields of the cards come with the card source, B-5).

use fs_module_board::model::{Board, Card, Layout};
use fs_module_board::{BoardRepo, Boards};

use crate::commands::{AT_BOARD, AT_BOARDS, AT_CARD, board_named, offered};
use crate::errors::{UNKNOWN_FORM, UNKNOWN_SCOPE, problem, rpc_error};
use crate::forms::{limit_of, serves_cards, serves_rows, unknown_form_why};
use crate::source::kind_of;

/// The scope that selects the board list of `rows@1.0.0`.
pub(crate) const BOARDS: &str = "boards";

/// One record: its id and its values.
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) values: Vec<(&'static str, String)>,
}

pub(crate) struct PageData {
    pub(crate) total: usize,
    pub(crate) rows: Vec<Row>,
    pub(crate) end: usize,
    pub(crate) on_record: Vec<&'static str>,
    pub(crate) on_set: Vec<&'static str>,
}

/// The layout of the cards placed on `board`: all of them, so a move never drops the place of another card.
pub(crate) fn layout_of(board: &Board) -> Layout {
    let cards: Vec<Card> = board
        .place
        .keys()
        .map(|id| Card {
            kind: kind_of(board).to_owned(),
            id: id.clone(),
            value: String::new(),
        })
        .collect();
    board.layout(&cards)
}

/// The cards of the boards in `scope` (empty = every board), column by column.
async fn cards(repo: &BoardRepo, scope: &str) -> capnp::Result<Vec<Row>> {
    let boards = repo.boards().await.map_err(rpc_error)?;
    let chosen = if scope.is_empty() {
        boards.iter().collect()
    } else {
        vec![board_named(&boards, scope).map_err(|p| p.into_error())?]
    };
    let mut out = Vec::new();
    for entry in chosen {
        for column in layout_of(&entry.board).columns {
            for (at, id) in column.cards.into_iter().enumerate() {
                let mut values = vec![
                    ("board", entry.board.name.clone()),
                    ("column", column.column.id.clone()),
                    ("card", id.clone()),
                    ("index", at.to_string()),
                    ("column-label", column.column.name.clone()),
                ];
                if let Some(limit) = column.column.wip_limit {
                    values.push(("column-limit", limit.to_string()));
                }
                out.push(Row { id, values });
            }
        }
    }
    Ok(out)
}

/// The boards, by name.
async fn board_rows(repo: &BoardRepo) -> capnp::Result<Vec<Row>> {
    let boards = repo.boards().await.map_err(rpc_error)?;
    Ok(boards
        .iter()
        .enumerate()
        .map(|(at, b)| Row {
            id: b.id.to_string(),
            values: vec![("label", b.board.name.clone()), ("order", at.to_string())],
        })
        .collect())
}

/// The page of `form` in `scope` from `skip`, at most `limit` records.
pub(crate) async fn page_data(
    repo: &BoardRepo,
    form: &str,
    scope: &str,
    skip: usize,
    limit: u32,
) -> capnp::Result<PageData> {
    let (all, on_record, on_set) = if serves_cards(form) {
        (cards(repo, scope).await?, offered(AT_CARD), Vec::new())
    } else if serves_rows(form) {
        if !scope.is_empty() && scope != BOARDS {
            let why = format!("the rows of this module have the scope {BOARDS:?}");
            return Err(problem(UNKNOWN_SCOPE, why, 404).into_error());
        }
        (
            board_rows(repo).await?,
            offered(AT_BOARD),
            offered(AT_BOARDS),
        )
    } else {
        return Err(problem(UNKNOWN_FORM, unknown_form_why(), 404).into_error());
    };
    let (total, limit) = (all.len(), limit_of(limit));
    Ok(PageData {
        total,
        rows: all.into_iter().skip(skip).take(limit).collect(),
        end: (skip + limit).min(total),
        on_record,
        on_set,
    })
}
