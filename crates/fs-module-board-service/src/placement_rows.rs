//! The rows of the placement: the connectors of a board as THIS asker reads them (scope `board-connectors:<board>`) and the places of the
//! cards of a `free` board (scope `board-places:<board>`), both `rows@1.0.0`.
//!
//! Pattern: Projection — the model decides what an end is (`Board::connectors_seen`: a card, hidden, gone); this file only turns the
//! answer into rows. The cards are the ones the card source gives THIS asker (a bot gets references only), so an end the asker may
//! not see has no id in the row, and a card that left the board tells its id only to an asker who knew it. The same rights as the
//! column places: the read right of the board (`Act::See`), and the places are listed for the cards the asker sees.

use std::collections::BTreeSet;

use fs_module_board::BoardEntry;
use fs_module_board::BoardRepo;
use fs_module_board::model::{End, FREE};

use crate::cards::no_fields;
use crate::commands::{Asker, board_named};
use crate::core_conv::problem_of;
use crate::errors::{UNKNOWN_SCOPE, boxed, rpc_error};
use crate::pages::{Row, boards_for};
use crate::rules::Act;

/// The scope prefix of the connector lists.
pub(crate) const CONNECTORS: &str = "board-connectors:";
/// The scope prefix of the lists of free places.
pub(crate) const PLACES: &str = "board-places:";

/// The one board of the scope, as this asker may see it.
async fn one_board(
    repo: &BoardRepo,
    asker: Asker<'_>,
    scope: &str,
    prefix: &str,
) -> capnp::Result<BoardEntry> {
    let all = boards_for(repo, asker.rules, asker.who).await;
    let all = all.map_err(rpc_error)?;
    if scope.is_empty() {
        let why = format!("{prefix}<board> needs a board");
        return Err(boxed(UNKNOWN_SCOPE, why, 404).into_error());
    }
    board_named(&all, scope)
        .cloned()
        .map_err(|p| p.into_error())
}

/// How an end is said in a row: the word, and the card id when the asker may know it.
fn said(end: &End) -> (&'static str, &str) {
    match end {
        End::Card(id) => ("card", id),
        End::Hidden => ("hidden", ""),
        End::Gone(id) => ("gone", id),
        End::Vanished => ("gone", ""),
    }
}

/// The rows of `board-connectors:<board>`: one per connector, with its ends as THIS asker reads them.
pub(crate) async fn connector_rows(
    repo: &BoardRepo,
    asker: Asker<'_>,
    scope: &str,
) -> capnp::Result<Vec<Row>> {
    let entry = one_board(repo, asker, scope, CONNECTORS).await?;
    let board = &entry.board;
    let failed = |r| problem_of(r).into_error();
    let seen = asker.cards.seen(asker.who, board, &no_fields()).await;
    let seen = seen.map_err(failed)?.ids();
    // the cards that are on the board for anybody: those the asker sees and those that stand at a place (a bot sees the places)
    let placed: BTreeSet<String> = board.placement().placed(board).into_iter().collect();
    let on_board: BTreeSet<String> = seen.union(&placed).cloned().collect();
    // an asker who acts in person (the right to the fields) may know the cards that stand at a place; nobody else has a proof
    let known = if asker.rules.allows(asker.who, Act::Fields) {
        on_board.clone()
    } else {
        seen.clone()
    };
    let views = board.connectors_seen(&on_board, &seen, &known);
    Ok(views
        .into_iter()
        .enumerate()
        .map(|(at, v)| {
            let (from_end, from) = said(&v.from);
            let (to_end, to) = said(&v.to);
            Row {
                id: v.id.to_string(),
                values: vec![
                    ("board".to_owned(), board.name.clone()),
                    ("order".to_owned(), at.to_string()),
                    ("from".to_owned(), from.to_owned()),
                    ("from-end".to_owned(), from_end.to_owned()),
                    ("to".to_owned(), to.to_owned()),
                    ("to-end".to_owned(), to_end.to_owned()),
                    ("label".to_owned(), v.label.clone()),
                    ("style".to_owned(), v.style.as_str().to_owned()),
                    ("dangling".to_owned(), v.dangling().to_string()),
                ],
            }
        })
        .collect())
}

/// The rows of `board-places:<board>`: the place of every card of a `free` board that THIS asker sees, bottom of the stack first.
///
/// # Errors
/// The board is not a free board (it has no free places; its cards stand in columns: `cards-in-columns`).
pub(crate) async fn place_rows(
    repo: &BoardRepo,
    asker: Asker<'_>,
    scope: &str,
) -> capnp::Result<Vec<Row>> {
    let entry = one_board(repo, asker, scope, PLACES).await?;
    let board = &entry.board;
    if board.placement().kind() != FREE {
        let why = format!(
            "the board {:?} is no free board: board-places:<board> lists free places",
            board.name
        );
        return Err(boxed(UNKNOWN_SCOPE, why, 404).into_error());
    }
    let failed = |r| problem_of(r).into_error();
    let seen = asker.cards.seen(asker.who, board, &no_fields()).await;
    let seen = seen.map_err(failed)?.ids();
    let mut places: Vec<_> = board
        .free
        .iter()
        .filter(|(card, _)| seen.contains(*card))
        .collect();
    places.sort_by(|a, b| a.1.z().cmp(b.1.z()).then_with(|| a.0.cmp(b.0)));
    Ok(places
        .into_iter()
        .enumerate()
        .map(|(at, (card, p))| Row {
            id: card.clone(),
            values: vec![
                ("board".to_owned(), board.name.clone()),
                ("card".to_owned(), card.clone()),
                ("index".to_owned(), at.to_string()),
                ("x".to_owned(), p.origin().x().to_string()),
                ("y".to_owned(), p.origin().y().to_string()),
                ("width".to_owned(), p.size().width().to_string()),
                ("height".to_owned(), p.size().height().to_string()),
                ("z".to_owned(), p.z().to_text()),
            ],
        })
        .collect())
}
