//! One page of a form: the cards of the boards, the list of the boards, or the columns of one board.
//!
//! Pattern: Projection — records by the field names of `catalog/forms.json`. The cards and their fields are the ones the card
//! source gives this asker.

use fs_interfaces::module::Context;
use fs_interfaces::object::Disclosure;
use fs_module_board::{BoardEntry, BoardRepo, Boards};

use crate::commands::{AT_BOARD, AT_BOARDS, AT_CARD, Asker, board_named, offered};
use crate::core_conv::problem_of;
use crate::errors::{UNKNOWN_FORM, UNKNOWN_SCOPE, problem, rpc_error};
use crate::forms::{CARD_FIELDS, limit_of, serves_cards, serves_rows, unknown_form_why};
use crate::rules::{Act, BoardRules};

/// The scope that selects the board list of `rows@1.0.0`.
pub(crate) const BOARDS: &str = "boards";

/// The scope prefix of the columns of one board (`lanes:column:<board>`), as the planning module names it.
pub(crate) const COLUMNS: &str = "lanes:column:";

/// One record: its id and its values.
pub(crate) struct Row {
    pub(crate) id: String,
    pub(crate) values: Vec<(String, String)>,
}

pub(crate) struct PageData {
    pub(crate) total: usize,
    pub(crate) rows: Vec<Row>,
    pub(crate) end: usize,
    pub(crate) on_record: Vec<&'static str>,
    pub(crate) on_set: Vec<&'static str>,
}

/// The boards `who` may see; none for somebody without the right, so a name or id says nothing to them.
pub(crate) async fn boards_for(
    repo: &BoardRepo,
    rules: &BoardRules,
    who: &Context,
) -> fs_module_board::Result<Vec<BoardEntry>> {
    if rules.allows(who, Act::See) {
        repo.boards().await
    } else {
        Ok(Vec::new())
    }
}

/// The cards of the boards in `scope` (empty = every board), column by column, as `asker` sees them.
async fn cards(repo: &BoardRepo, asker: Asker<'_>, scope: &str) -> capnp::Result<Vec<Row>> {
    let boards = boards_for(repo, asker.rules, asker.who).await;
    let boards = boards.map_err(rpc_error)?;
    let wanted = Disclosure::only(CARD_FIELDS);
    let chosen = if scope.is_empty() {
        boards.iter().collect()
    } else {
        vec![board_named(&boards, scope).map_err(|p| p.into_error())?]
    };
    let failed = |r| problem_of(r).into_error();
    let mut out = Vec::new();
    for entry in chosen {
        let seen = asker.cards.seen(asker.who, &entry.board, &wanted).await;
        let seen = seen.map_err(failed)?;
        let layout = asker.cards.layout(asker.who, &entry.board, &seen).await;
        for column in layout.map_err(failed)?.columns {
            for (at, id) in column.cards.into_iter().enumerate() {
                let mut values = vec![
                    ("board".to_owned(), entry.board.name.clone()),
                    ("column".to_owned(), column.column.id.clone()),
                    ("card".to_owned(), id.clone()),
                    ("index".to_owned(), at.to_string()),
                    ("column-label".to_owned(), column.column.name.clone()),
                ];
                if let Some(limit) = column.column.wip_limit {
                    values.push(("column-limit".to_owned(), limit.to_string()));
                }
                let given = seen.fields.get(&id).into_iter().flatten();
                values.extend(given.map(|v| (v.path.clone(), v.text.clone())));
                out.push(Row { id, values });
            }
        }
    }
    Ok(out)
}

/// The columns of ONE board, also the empty ones: what a dialog offers to choose a column from (moved from the planning
/// module, `lanes.rs`, the axis `column`).
async fn column_rows(repo: &BoardRepo, asker: Asker<'_>, board: &str) -> capnp::Result<Vec<Row>> {
    let boards = boards_for(repo, asker.rules, asker.who).await;
    let boards = boards.map_err(rpc_error)?;
    let entry = board_named(&boards, board).map_err(|p| p.into_error())?;
    Ok(entry
        .board
        .columns
        .iter()
        .enumerate()
        .map(|(at, c)| Row {
            id: c.id.clone(),
            values: vec![
                ("label".to_owned(), c.name.clone()),
                ("order".to_owned(), at.to_string()),
                ("axis".to_owned(), "column".to_owned()),
            ],
        })
        .collect())
}

/// The boards, by name.
async fn board_rows(repo: &BoardRepo, asker: Asker<'_>) -> capnp::Result<Vec<Row>> {
    let boards = boards_for(repo, asker.rules, asker.who).await;
    let boards = boards.map_err(rpc_error)?;
    Ok(boards
        .iter()
        .enumerate()
        .map(|(at, b)| Row {
            id: b.id.to_string(),
            values: vec![
                ("label".to_owned(), b.board.name.clone()),
                ("order".to_owned(), at.to_string()),
            ],
        })
        .collect())
}

/// The page of `form` in `scope` from `skip`, at most `limit` records.
pub(crate) async fn page_data(
    repo: &BoardRepo,
    asker: Asker<'_>,
    form: &str,
    scope: &str,
    skip: usize,
    limit: u32,
) -> capnp::Result<PageData> {
    let (all, on_record, on_set) = if serves_cards(form) {
        (
            cards(repo, asker, scope).await?,
            offered(AT_CARD),
            Vec::new(),
        )
    } else if let Some(board) = scope.strip_prefix(COLUMNS).filter(|_| serves_rows(form)) {
        (
            column_rows(repo, asker, board).await?,
            Vec::new(),
            Vec::new(),
        )
    } else if serves_rows(form) {
        if !scope.is_empty() && scope != BOARDS {
            let why = format!("the rows of this module have the scope {BOARDS:?}");
            return Err(problem(UNKNOWN_SCOPE, why, 404).into_error());
        }
        (
            board_rows(repo, asker).await?,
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
