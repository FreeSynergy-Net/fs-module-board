//! What an end of a connector tells an asker: the id of a card that left only to an asker who knew it (advisor 3d, K1).
//!
//! Pattern: Table-driven test over the model.

use std::collections::BTreeSet;

use fs_module_board::model::{Board, Connector, ConnectorId, End, StyleName};

fn ids(list: &[&str]) -> BTreeSet<String> {
    list.iter().map(ToString::to_string).collect()
}

fn conn(from: &str, to: &str) -> Connector {
    Connector::new(from, to, "", StyleName::standard()).unwrap()
}

fn id(text: &str) -> ConnectorId {
    ConnectorId::parse(text).unwrap()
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
