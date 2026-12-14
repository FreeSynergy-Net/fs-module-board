//! The placement kind `free` and the connectors: one field per card, one field per connector, exact numbers, typed refusals.

use std::collections::BTreeSet;

use fs_module_board::model::{
    Board, Column, Connector, ConnectorChange, ConnectorId, End, Extent, Free, FreeValue, Given,
    LaneName, LaneRef, Place, PlaceRefusal, Point, StyleName, placement_named,
};

fn put(board: &mut Board, card: &str, x: &str, y: &str, front: bool) {
    let given: Given = [("x", x), ("y", y), ("width", "10.5"), ("height", "4")]
        .into_iter()
        .chain(front.then_some(("front", "true")))
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .collect();
    let value = board.placement().value_from(&given).unwrap();
    board.placement().set(board, card, &*value).unwrap();
}

fn ids(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(ToString::to_string).collect()
}

fn conn(from: &str, to: &str) -> Connector {
    Connector::new(from, to, "needs", StyleName::standard()).unwrap()
}

fn id(text: &str) -> ConnectorId {
    ConnectorId::parse(text).unwrap()
}

#[test]
fn an_old_board_is_a_column_board_and_a_free_board_says_so() {
    let old: Board =
        serde_json::from_str(r#"{"name":"x","columns":[{"id":"todo","name":"To do"}]}"#).unwrap();
    assert_eq!(old.placement().kind(), "column-rank");
    assert_eq!(placement_named("free").unwrap().kind(), "free");
    assert!(placement_named("timeline").is_none());
    let free = Board::free("wb");
    assert_eq!(free.placement().kind(), "free");
    assert_eq!(free.problem(), None);
    // the column kind is not written, the free kind is
    assert!(
        serde_json::to_value(&old)
            .unwrap()
            .get("placement")
            .is_none()
    );
    assert_eq!(serde_json::to_value(&free).unwrap()["placement"], "free");
}

#[test]
fn a_free_place_is_written_and_read_back_exactly() {
    let mut board = Board::free("wb");
    put(&mut board, "a", "0.1", "-3.25", false);
    let stored = serde_json::to_value(&board).unwrap();
    // text, never a JSON number: a reader cannot turn it into a float
    assert_eq!(stored["free"]["a"]["x"], "0.1");
    assert_eq!(stored["free"]["a"]["y"], "-3.25");
    let back: Board = serde_json::from_value(stored).unwrap();
    assert_eq!(back, board);
    let place = &back.free["a"];
    assert_eq!(place.origin(), &Point::read("0.1", "-3.25").unwrap());
    assert_eq!(place.size(), &Extent::read("10.5", "4").unwrap());
    assert!(back.placement().is_placed(&back, "a"));
}

#[test]
fn a_size_of_zero_or_below_is_refused_and_nothing_is_written() {
    let board = Board::free("wb");
    for (w, h) in [("0", "4"), ("5", "-1"), ("-2", "-2")] {
        let given: Given = [("x", "1"), ("y", "1"), ("width", w), ("height", h)]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into();
        let why = board.placement().value_from(&given).unwrap_err();
        assert_eq!(why, PlaceRefusal::SizeNotPositive);
        assert_eq!(why.code(), "size-not-positive");
    }
    assert!(board.free.is_empty());
    let mut given = Given::new();
    given.insert("x".into(), "one".into());
    given.insert("y".into(), "1".into());
    assert_eq!(
        board.placement().value_from(&given).unwrap_err().code(),
        "not-a-number"
    );
    // a stored size of zero is not read either
    let bad = r#"{"name":"x","placement":"free","columns":[],"free":{"a":{"x":"1","y":"1","width":"0","height":"1","z":"V"}}}"#;
    assert!(serde_json::from_str::<Board>(bad).is_err());
}

#[test]
fn bringing_a_card_to_the_front_writes_that_one_card() {
    let mut board = Board::free("wb");
    for card in ["a", "b", "c"] {
        put(&mut board, card, "0", "0", false);
    }
    // a card without a place went to the front each time
    assert!(board.free["a"].z() < board.free["b"].z() && board.free["b"].z() < board.free["c"].z());
    let before = board.clone();
    Free.bring_to_front(&mut board, "a").unwrap();
    let changed: Vec<&String> = board
        .free
        .keys()
        .filter(|k| board.free[*k] != before.free[*k])
        .collect();
    assert_eq!(changed, ["a"]);
    assert!(board.free["a"].z() > board.free["c"].z());
    // moving without `front` keeps the rank
    let z = board.free["b"].z().clone();
    put(&mut board, "b", "7", "7", false);
    assert_eq!(board.free["b"].z(), &z);
    assert_eq!(
        Free.bring_to_front(&mut board, "zz").unwrap_err().code(),
        "card-not-placed"
    );
    assert_eq!(board.moved_since(&before).as_deref(), None);
}

#[test]
fn two_writers_on_different_cards_change_different_fields() {
    let mut base = Board::free("wb");
    put(&mut base, "a", "0", "0", false);
    put(&mut base, "b", "1", "1", false);
    let (mut one, mut two) = (base.clone(), base.clone());
    put(&mut one, "a", "5", "5", false);
    put(&mut two, "b", "9", "9", false);
    let keys = |board: &Board| -> BTreeSet<String> {
        let (now, then) = (
            serde_json::to_value(board).unwrap(),
            serde_json::to_value(&base).unwrap(),
        );
        let (now, then) = (
            now["free"].as_object().unwrap().clone(),
            then["free"].clone(),
        );
        now.into_iter()
            .filter(|(k, v)| &then[k] != v)
            .map(|(k, _)| k)
            .collect()
    };
    // the unit of a merge is the field: each writer changed exactly one card, and not the same one
    assert_eq!(keys(&one), ids(&["a"]));
    assert_eq!(keys(&two), ids(&["b"]));
    assert_eq!(one.moved_since(&base).as_deref(), Some("a"));
}

#[test]
fn a_free_board_has_no_lanes_and_no_columns_and_a_column_board_has_no_free_places() {
    let mut free = Board::free("wb");
    let refused = free
        .add_lane(
            LaneRef::parse("a").unwrap(),
            LaneName::parse("A").unwrap(),
            None,
        )
        .unwrap_err();
    assert!(refused.to_string().starts_with("no-lanes:"), "{refused}");
    assert!(
        free.move_card("a", "todo", None)
            .unwrap_err()
            .contains("no columns")
    );
    assert_eq!(free.placement().columns().unwrap_err().code(), "no-columns");
    // a free board with a column is a wrong board
    free.columns.push(Column::new("todo", "To do", &[]));
    assert!(free.problem().is_some());
    // the value of the other kind is the wrong kind, and a column board does not take place.set arguments
    let board = Board::new("c", vec![Column::new("todo", "To do", &[])]);
    let given = Given::new();
    let why = board.placement().value_from(&given).unwrap_err();
    assert_eq!(why.code(), "wrong-kind-for-this-board");
    let value = FreeValue {
        origin: Point::read("0", "0").unwrap(),
        size: Extent::read("1", "1").unwrap(),
        front: false,
    };
    let why = board
        .placement()
        .set(&mut board.clone(), "a", &value)
        .unwrap_err();
    assert_eq!(why.code(), "wrong-kind-for-this-board");
    let other = Board::free("f");
    let place = Place {
        column: "todo".into(),
        key: "V".into(),
        moves: 0,
    };
    assert_eq!(
        other
            .placement()
            .set(&mut other.clone(), "a", &place)
            .unwrap_err()
            .code(),
        "wrong-kind-for-this-board"
    );
    // the column kind knows a column that is not there
    let place = Place {
        column: "nope".into(),
        key: "V".into(),
        moves: 0,
    };
    let why = board
        .placement()
        .set(&mut board.clone(), "a", &place)
        .unwrap_err();
    assert_eq!(why, PlaceRefusal::ColumnUnknown("nope".into()));
}

#[test]
fn a_connector_to_a_removed_card_dangles_and_stays() {
    let mut board = Board::free("wb");
    board.add_connector(id("c1"), conn("a", "b")).unwrap();
    let on = ids(&["a", "b"]);
    let view = board.connectors_seen(&on, &on, &on);
    assert_eq!(view.len(), 1);
    assert!(!view[0].dangling());
    // the card b leaves the board: nothing is deleted, the connector reads as dangling
    let on = ids(&["a"]);
    let view = board.connectors_seen(&on, &on, &ids(&["a", "b"]));
    assert_eq!(view.len(), 1);
    assert_eq!(view[0].to, End::Gone("b".into()));
    assert!(view[0].dangling());
    assert_eq!(board.connectors.len(), 1);
    // dangling is derived, never stored
    assert!(!serde_json::to_string(&board).unwrap().contains("dangling"));
    // only remove deletes
    assert_eq!(
        board.remove_connector(&id("zz")).unwrap_err(),
        fs_module_board::model::ConnectorRefusal::Unknown(id("zz"))
    );
    board.remove_connector(&id("c1")).unwrap();
    assert!(board.connectors.is_empty());
}

#[test]
fn an_end_the_asker_cannot_see_is_read_as_hidden_without_its_id() {
    let mut board = Board::free("wb");
    board.add_connector(id("c1"), conn("a", "secret")).unwrap();
    let on_board = ids(&["a", "secret"]);
    let view = board.connectors_seen(&on_board, &ids(&["a"]), &ids(&[]));
    assert_eq!(view[0].from, End::Card("a".into()));
    assert_eq!(view[0].to, End::Hidden);
    assert_eq!(view[0].to.id(), None);
    assert!(!view[0].dangling());
    assert!(!format!("{:?}", view[0].to).contains("secret"));
}

#[test]
fn a_gone_end_tells_its_id_only_to_an_asker_who_knew_the_card() {
    let mut board = Board::free("wb");
    board.add_connector(id("c1"), conn("a", "removed")).unwrap();
    let on = ids(&["a"]);
    // the asker saw the card before: the id is its own
    let view = board.connectors_seen(&on, &on, &ids(&["a", "removed"]));
    assert_eq!(view[0].to, End::Gone("removed".into()));
    assert_eq!(view[0].to.id(), Some("removed"));
    // the asker never saw it (it was hidden to them while on the board): the end dangles without its id
    let view = board.connectors_seen(&on, &on, &ids(&["a"]));
    assert_eq!(view[0].to, End::Vanished);
    assert_eq!(view[0].to.id(), None);
    assert!(view[0].dangling());
    assert!(!format!("{:?}", view[0]).contains("removed"));
    // a bot or an asker with an unplaced card in the list of none: no proof, so no id (same rule)
    let view = board.connectors_seen(&ids(&[]), &ids(&[]), &ids(&[]));
    assert_eq!(view[0].from, End::Vanished);
    assert_eq!(view[0].to, End::Vanished);
}

#[test]
fn connectors_are_added_edited_and_merge_per_connector_on_any_board() {
    let mut board = Board::new("c", vec![Column::new("todo", "To do", &[])]);
    board.add_connector(id("c1"), conn("a", "b")).unwrap();
    board.add_connector(id("c2"), conn("b", "c")).unwrap();
    assert_eq!(
        board
            .add_connector(id("c1"), conn("x", "y"))
            .unwrap_err()
            .to_string(),
        "the connector \"c1\" exists already"
    );
    let base = board.clone();
    board
        .edit_connector(
            &id("c2"),
            ConnectorChange {
                label: Some("blocks".into()),
                style: Some(StyleName::parse("connector.dashed").unwrap()),
                ..ConnectorChange::default()
            },
        )
        .unwrap();
    assert_eq!(board.connectors[&id("c2")].label, "blocks");
    assert_eq!(board.connectors[&id("c1")], base.connectors[&id("c1")]);
    // the style is a name, never a colour or a raw string
    for bad in ["#ff0000", "Red", "", "has space", "9lives"] {
        assert!(StyleName::parse(bad).is_err(), "{bad}");
    }
    let stored = serde_json::to_value(&board).unwrap();
    assert_eq!(stored["connectors"]["c2"]["style"], "connector.dashed");
    let back: Board = serde_json::from_value(stored).unwrap();
    assert_eq!(back, board);
}
