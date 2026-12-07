//! Boards: own objects, columns from values, places, several boards per card, limits that only report.

mod common;

use common::repo;
use fs_module_board::model::{Board, Card, Column, Filter, Place, Source};
use fs_module_board::{Boards, Error};
use std::collections::BTreeMap;

fn card(id: &str, value: &str) -> Card {
    Card {
        kind: "Task".into(),
        id: id.into(),
        value: value.into(),
    }
}

fn source(label: &str) -> Source {
    Source {
        kind: "Task".into(),
        filter: Some(Filter {
            kind: "label".into(),
            args: BTreeMap::from([("is".into(), label.into())]),
            parts: Vec::new(),
        }),
        by: "progress".into(),
    }
}

fn cards(layout: &fs_module_board::model::Layout, column: &str) -> Vec<String> {
    layout
        .columns
        .iter()
        .find(|c| c.column.id == column)
        .unwrap()
        .cards
        .clone()
}

#[test]
fn the_standard_board_puts_a_card_where_its_value_says_and_a_place_wins() {
    let b = common::standard("Work");
    assert_eq!(b.problem(), None);
    let tasks = |v: &[(&str, &str)]| -> Vec<Card> { v.iter().map(|(u, p)| card(u, p)).collect() };
    let t = tasks(&[
        ("a", "needs-action"),
        ("b", "in-process"),
        ("c", "completed"),
        ("d", "cancelled"),
        ("e", "failed"),
        ("f", "odd"),
    ]);
    let l = b.layout(&t);
    assert_eq!(
        cards(&l, "todo"),
        ["a", "f"],
        "an unknown value goes to the first column"
    );
    assert_eq!(cards(&l, "doing"), ["b"]);
    assert_eq!(cards(&l, "done"), ["c"]);
    assert_eq!(cards(&l, "closed"), ["d", "e"]);
    // placing a card moves it and keeps the order; the value is not touched
    let mut b = b;
    b.move_card("c", "todo", Some(0)).unwrap();
    b.move_card("a", "todo", None).unwrap();
    let l = b.layout(&t);
    assert_eq!(cards(&l, "todo"), ["c", "a", "f"]);
    assert_eq!(cards(&l, "done"), Vec::<String>::new());
    // moving it again leaves it in one place only
    b.move_card("c", "doing", Some(0)).unwrap();
    assert_eq!(cards(&b.layout(&t), "doing"), ["c", "b"]);
    assert!(b.move_card("c", "nowhere", None).is_err());
    // a column that is taken away gives its cards back to their value
    b.remove_column("doing");
    let l = b.layout(&t);
    assert_eq!(
        cards(&l, "todo"),
        ["a", "b", "f"],
        "b falls to the first column: nothing lists in-process now"
    );
}

#[test]
fn a_board_that_is_not_valid_says_why() {
    let mut b = common::standard("x");
    b.columns.push(Column::new("todo", "Again", &[]));
    assert!(b.problem().unwrap().contains("twice"));
    let mut b = common::standard("x");
    b.columns[0].wip_limit = Some(0);
    assert!(b.problem().is_some());
    let mut b = common::standard("x");
    b.place.insert(
        "a".into(),
        Place {
            column: "ghost".into(),
            key: "80".into(),
            moves: 0,
        },
    );
    assert!(b.problem().unwrap().contains("does not exist"));
    let mut b = common::standard("x");
    let twice = BTreeMap::from([
        ("todo".into(), vec!["a".into()]),
        ("done".into(), vec!["a".into()]),
    ]);
    assert!(b.set_order(&twice).unwrap_err().contains("more than once"));
    assert!(
        Board {
            columns: vec![],
            ..common::standard("x")
        }
        .problem()
        .is_some()
    );
}

#[tokio::test]
async fn boards_are_objects_of_their_own_and_a_card_can_be_on_several() {
    let r = repo().await;
    let web = r
        .board_create("Web", vec![source("web")], common::columns())
        .await
        .unwrap();
    let all = r
        .board_create("All", Vec::new(), common::columns())
        .await
        .unwrap();
    assert_eq!(
        r.boards()
            .await
            .unwrap()
            .iter()
            .map(|b| b.board.name.clone())
            .collect::<Vec<_>>(),
        ["All", "Web"]
    );
    assert_eq!(web.board.sources, [source("web")], "the source is stored");
    let of_web = [card("a", "needs-action"), card("b", "in-process")];
    let of_all = [
        card("a", "needs-action"),
        card("b", "in-process"),
        card("c", "needs-action"),
    ];
    let lw = r.board_layout(web.id, &of_web).await.unwrap();
    assert_eq!(
        (cards(&lw, "todo"), cards(&lw, "doing")),
        (vec!["a".to_string()], vec!["b".to_string()])
    );
    // the same card, two boards, two places
    r.board_move_card(web.id, "a", "done", None).await.unwrap();
    assert_eq!(
        cards(&r.board_layout(web.id, &of_web).await.unwrap(), "done"),
        ["a"]
    );
    assert_eq!(
        cards(&r.board_layout(all.id, &of_all).await.unwrap(), "todo").len(),
        2
    );
    // a placed card is on the board when the caller hands it in
    r.board_move_card(web.id, "c", "doing", Some(0))
        .await
        .unwrap();
    assert_eq!(
        cards(&r.board_layout(web.id, &of_all).await.unwrap(), "doing"),
        ["c", "b"]
    );
    r.board_delete(web.id).await.unwrap();
    assert!(r.board_get(web.id).await.unwrap().is_none());
    assert_eq!(r.boards().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_full_column_is_reported_and_never_refuses_a_card() {
    let r = repo().await;
    let mut now: Vec<Card> = (0..4)
        .map(|i| card(&format!("t{i}"), "in-process"))
        .collect();
    let b = r
        .board_create("Limits", Vec::new(), common::columns())
        .await
        .unwrap();
    let mut board = b.board.clone();
    board.columns[1].wip_limit = Some(2);
    let b = r.board_edit(b.id, b.revision(), board).await.unwrap();
    let layout = r.board_layout(b.id, &now).await.unwrap();
    let doing = layout
        .columns
        .iter()
        .find(|c| c.column.id == "doing")
        .unwrap();
    assert_eq!((doing.cards.len(), doing.over_limit), (4, true));
    // moving one more in is not refused
    now.push(card("extra", "needs-action"));
    r.board_move_card(b.id, "extra", "doing", None)
        .await
        .unwrap();
    let layout = r.board_layout(b.id, &now).await.unwrap();
    let doing = layout
        .columns
        .iter()
        .find(|c| c.column.id == "doing")
        .unwrap();
    assert_eq!(doing.cards.len(), 5);
    assert_eq!(layout.columns.iter().filter(|c| c.over_limit).count(), 1);
}

#[tokio::test]
async fn editing_a_board_is_compare_and_set_and_refuses_an_invalid_board() {
    let r = repo().await;
    let b = r
        .board_create("One", Vec::new(), common::columns())
        .await
        .unwrap();
    let mut changed = b.board.clone();
    changed.name = "Two".into();
    let edited = r
        .board_edit(b.id, b.revision(), changed.clone())
        .await
        .unwrap();
    assert_eq!(edited.board.name, "Two");
    assert_eq!(edited.envelope.name, "Two");
    assert!(matches!(
        r.board_edit(b.id, b.revision(), changed).await,
        Err(Error::Changed(_))
    ));
    let mut bad = edited.board.clone();
    bad.columns.clear();
    assert!(matches!(
        r.board_edit(b.id, edited.revision(), bad).await,
        Err(Error::Rejected(_))
    ));
    assert!(matches!(
        r.board_create("  ", Vec::new(), common::columns()).await,
        Err(Error::Rejected(_))
    ));
    assert!(
        r.board_layout(fs_objects::ObjectId::new(), &[])
            .await
            .is_err()
    );
}

#[test]
fn a_board_without_lanes_loads_and_lanes_round_trip() {
    let plain = serde_json::to_value(common::standard("x")).unwrap();
    assert!(plain.get("lanes").is_none(), "empty lanes are not written");
    let b: Board = serde_json::from_value(plain).unwrap();
    assert!(b.lanes.is_empty());
    let mut with = common::standard("x");
    with.lanes
        .insert("assignee".into(), vec!["b".into(), "a".into()]);
    let back: Board = serde_json::from_str(&serde_json::to_string(&with).unwrap()).unwrap();
    assert_eq!(back, with);
}
