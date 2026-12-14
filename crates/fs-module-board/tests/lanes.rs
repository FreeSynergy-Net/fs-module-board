//! The lane object: identity, membership kinds, add, rename, move, remove, and the old way of storing lanes.
//!
//! Pattern: Table-driven test over the model (no store needed) and one round trip through the repository.

mod common;

use fs_module_board::Boards as _;
use fs_module_board::model::{
    BY_FIELD, Board, LaneName, LaneRef, LaneRefusal, MANUAL, Neighbour, kind_named,
};
use fs_objects::ObjectId;

fn id(text: &str) -> LaneRef {
    LaneRef::parse(text).unwrap()
}

fn name(text: &str) -> LaneName {
    LaneName::parse(text).unwrap()
}

fn refs(board: &Board) -> Vec<String> {
    let lanes = board.lanes_of(ObjectId::new());
    lanes.iter().map(|l| l.reference.to_string()).collect()
}

fn board_with(ids: &[&str]) -> Board {
    let mut board = common::standard("work");
    for lane in ids {
        board.add_lane(id(lane), name(lane), None).unwrap();
    }
    board
}

#[test]
fn identity_and_name_are_checked_once() {
    for bad in ["", " a", "a b", "a\tb", &"x".repeat(129)] {
        assert_eq!(
            LaneRef::parse(bad),
            Err(LaneRefusal::BadRef(bad.to_owned()))
        );
    }
    for bad in ["", "  ", "a\nb", &"x".repeat(201)] {
        assert!(LaneName::parse(bad).is_err(), "{bad:?}");
    }
    assert_eq!(LaneName::parse("  Review  ").unwrap().as_str(), "Review");
    // read from stored text the same checks hold
    assert!(serde_json::from_str::<LaneRef>("\"a b\"").is_err());
    assert!(serde_json::from_str::<LaneRef>("\"ok\"").is_ok());
}

#[test]
fn the_kinds_are_objects_of_one_table() {
    assert_eq!(kind_named(MANUAL).unwrap().name(), MANUAL);
    assert_eq!(kind_named(BY_FIELD).unwrap().name(), BY_FIELD);
    assert!(kind_named("by-rule").is_none());
}

#[test]
fn add_puts_a_lane_at_the_end_or_next_to_another_and_refuses_a_taken_identity() {
    let mut board = board_with(&["a", "b"]);
    board
        .add_lane(id("c"), name("C"), Some(&Neighbour::Before(id("b"))))
        .unwrap();
    board
        .add_lane(id("d"), name("D"), Some(&Neighbour::After(id("a"))))
        .unwrap();
    assert_eq!(refs(&board), ["a", "d", "c", "b"]);
    assert_eq!(
        board.add_lane(id("a"), name("again"), None),
        Err(LaneRefusal::Taken(id("a")))
    );
    assert_eq!(
        board.add_lane(id("e"), name("E"), Some(&Neighbour::After(id("nope")))),
        Err(LaneRefusal::Unknown(id("nope")))
    );
    assert_eq!(
        refs(&board),
        ["a", "d", "c", "b"],
        "a refusal changes nothing"
    );
    assert_eq!(board.problem(), None);
}

#[test]
fn rename_and_move_keep_the_identity_and_the_cards() {
    let mut board = board_with(&["a", "b", "c"]);
    board.assign_to_lane(&id("b"), "card1").unwrap();
    board.rename_lane(&id("b"), name("Second")).unwrap();
    board
        .move_lane(&id("b"), &Neighbour::Before(id("a")))
        .unwrap();
    let lanes = board.lanes_of(ObjectId::new());
    let first = &lanes[0];
    assert_eq!(first.reference, id("b"));
    assert_eq!(first.name.as_str(), "Second");
    assert_eq!(first.order, 0);
    assert!(first.membership.holds("card1", ""));
    board
        .move_lane(&id("b"), &Neighbour::After(id("c")))
        .unwrap();
    assert_eq!(refs(&board), ["a", "c", "b"]);
    assert_eq!(
        board.rename_lane(&id("zz"), name("x")),
        Err(LaneRefusal::Unknown(id("zz")))
    );
    assert_eq!(
        board.move_lane(&id("a"), &Neighbour::After(id("a"))),
        Err(LaneRefusal::SameLane(id("a")))
    );
    assert_eq!(
        board.move_lane(&id("a"), &Neighbour::After(id("zz"))),
        Err(LaneRefusal::Unknown(id("zz")))
    );
    assert_eq!(
        refs(&board),
        ["a", "c", "b"],
        "a refused move keeps the lane where it was"
    );
}

#[test]
fn remove_of_a_manual_lane_with_cards_needs_a_target_and_loses_nothing() {
    let mut board = board_with(&["a", "b"]);
    board.assign_to_lane(&id("a"), "card1").unwrap();
    board.assign_to_lane(&id("a"), "card2").unwrap();
    let before = board.clone();
    assert_eq!(
        board.remove_lane(&id("a"), None),
        Err(LaneRefusal::NeedsTarget {
            lane: id("a"),
            items: 2
        })
    );
    assert_eq!(board, before, "refused: nothing lost");
    assert_eq!(
        board.remove_lane(&id("a"), Some(&id("a"))),
        Err(LaneRefusal::SameLane(id("a")))
    );
    assert_eq!(
        board.remove_lane(&id("a"), Some(&id("zz"))),
        Err(LaneRefusal::Unknown(id("zz")))
    );
    assert_eq!(board, before);
    board.remove_lane(&id("a"), Some(&id("b"))).unwrap();
    assert_eq!(refs(&board), ["b"]);
    let lanes = board.lanes_of(ObjectId::new());
    assert!(lanes[0].membership.holds("card1", "") && lanes[0].membership.holds("card2", ""));
    // an empty lane goes without a target
    board.add_lane(id("e"), name("E"), None).unwrap();
    board.remove_lane(&id("e"), None).unwrap();
    assert_eq!(refs(&board), ["b"]);
}

#[test]
fn remove_refuses_every_wrong_target_and_loses_nothing() {
    let mut board = board_with(&["a", "b"]);
    board.lanes.insert("state".into(), vec!["completed".into()]);
    board.assign_to_lane(&id("a"), "card1").unwrap();
    board.assign_to_lane(&id("b"), "card2").unwrap();
    let before = board.clone();
    // the target is the removed lane itself
    assert_eq!(
        board.remove_lane(&id("a"), Some(&id("a"))),
        Err(LaneRefusal::SameLane(id("a")))
    );
    // the target is a by-field lane: it is a projection and cannot take cards
    assert_eq!(
        board.remove_lane(&id("a"), Some(&id("state:completed"))),
        Err(LaneRefusal::Projection(id("state:completed")))
    );
    // a projection cannot be removed either, with or without a target
    for target in [None, Some(id("b"))] {
        assert_eq!(
            board.remove_lane(&id("state:completed"), target.as_ref()),
            Err(LaneRefusal::Projection(id("state:completed")))
        );
    }
    assert_eq!(board, before, "every refusal left the board as it was");
}

#[test]
fn remove_into_a_lane_that_holds_cards_keeps_both_sets_once() {
    let mut board = board_with(&["a", "b", "c"]);
    for (lane, card) in [("a", "card1"), ("a", "card2"), ("b", "card3")] {
        board.assign_to_lane(&id(lane), card).unwrap();
    }
    board.remove_lane(&id("a"), Some(&id("b"))).unwrap();
    assert_eq!(refs(&board), ["b", "c"]);
    let lanes = board.lanes_of(ObjectId::new());
    let mut held = lanes[0].membership.items();
    held.sort();
    assert_eq!(held, ["card1", "card2", "card3"], "all there, none twice");
    assert!(
        lanes[1].membership.items().is_empty(),
        "the third lane is untouched"
    );
}

#[test]
fn a_card_is_in_one_manual_lane() {
    let mut board = board_with(&["a", "b"]);
    board.assign_to_lane(&id("a"), "card1").unwrap();
    board.assign_to_lane(&id("b"), "card1").unwrap();
    let lanes = board.lanes_of(ObjectId::new());
    assert!(!lanes[0].membership.holds("card1", ""));
    assert!(lanes[1].membership.holds("card1", ""));
}

fn old_board() -> Board {
    let old = r#"{"name":"work","columns":[{"id":"todo","name":"To do"}],
        "lanes":{"state":["needs-action","completed"],"assignee":["me"]}}"#;
    serde_json::from_str(old).unwrap()
}

#[test]
fn an_old_board_reads_the_same_lanes_as_before() {
    let board = old_board();
    assert_eq!(board.problem(), None);
    assert_eq!(board.lane_objects.len(), 0);
    let lanes = board.lanes_of(ObjectId::new());
    // the axes in the order of the old map, the values in their order, each named by its value
    let seen: Vec<(String, String)> = lanes
        .iter()
        .map(|l| (l.reference.to_string(), l.name.as_str().to_owned()))
        .collect();
    let want = [
        ("assignee:me", "me"),
        ("state:needs-action", "needs-action"),
        ("state:completed", "completed"),
    ];
    assert_eq!(seen, want.map(|(a, b)| (a.to_owned(), b.to_owned())));
    assert!(lanes.iter().all(|l| l.membership.is_projection()));
    assert!(lanes[1].membership.holds("any-card", "needs-action"));
    assert!(!lanes[1].membership.holds("any-card", "completed"));
    // written again, an old board has no new field
    let text = serde_json::to_string(&board).unwrap();
    assert!(!text.contains("laneObjects"));
    // no command changes a projection; it is named as one
    let mut changed = board.clone();
    let lane = id("state:completed");
    assert_eq!(
        changed.rename_lane(&lane, name("x")),
        Err(LaneRefusal::Projection(lane.clone()))
    );
    assert_eq!(
        changed.remove_lane(&lane, None),
        Err(LaneRefusal::Projection(lane.clone()))
    );
    assert_eq!(
        changed.add_lane(lane.clone(), name("x"), None),
        Err(LaneRefusal::Taken(lane))
    );
    assert_eq!(changed, board);
}

#[tokio::test]
async fn new_lanes_survive_the_store_next_to_the_old_ones() {
    let repo = common::repo().await;
    let mut board = old_board();
    board.add_lane(id("review"), name("Review"), None).unwrap();
    board.assign_to_lane(&id("review"), "card1").unwrap();
    let made = repo
        .board_create("work", Vec::new(), board.columns.clone())
        .await
        .unwrap();
    let written = repo
        .board_edit(made.id, made.revision(), board)
        .await
        .unwrap();
    let again = repo.board_get(written.id).await.unwrap().unwrap();
    let lanes = again.board.lanes_of(written.id);
    assert_eq!(lanes[0].reference, id("review"));
    assert!(lanes[0].membership.holds("card1", ""));
    assert_eq!(lanes[0].board, written.id);
    assert_eq!(lanes.len(), 4);
}
