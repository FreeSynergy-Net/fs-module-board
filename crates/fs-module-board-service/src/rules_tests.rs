//! The table of the rights: (owner · other person · bot) × (see · edit · move).
//!
//! Pattern: Table-driven test.

use fs_interfaces::module::{Actor, Ask, Caller, Context, RightsRules as _};
use fs_kernel_decision::{Decide as _, Ruling};
use fs_types::{BasicValue as _, PersonRef, Reference, Utc};

use super::BoardRules;

fn other() -> PersonRef {
    let mut other = fs_objects::testing::owner();
    other.id = Reference::parse("urn:uuid:01900000-0000-7000-8000-00000000000b").unwrap();
    other
}

fn context(actor: Actor, person: PersonRef) -> Context {
    let caller = Caller::Connection {
        system_id: "1".into(),
        system_name: None,
    };
    Context::from_connection(caller, actor, person)
}

#[test]
fn who_may_see_edit_and_move() {
    let owner = fs_objects::testing::owner();
    let rules = BoardRules::new(owner.clone());
    let see = ["form.read", "change.watch"];
    let edit = [
        "board.create",
        "board.rename",
        "board.delete",
        "column.create",
        "column.limit",
        "column.remove",
        "lane.add",
        "lane.rename",
        "lane.move",
        "lane.remove",
        "board.connector.add",
        "board.connector.edit",
        "board.connector.remove",
        "change.revert",
        "something.new",
    ];
    for (name, actor, person, may) in [
        ("owner", Actor::Person, owner.clone(), [true, true, true]),
        (
            "other person",
            Actor::Person,
            other(),
            [false, false, false],
        ),
        (
            "owner's bot",
            Actor::Bot,
            owner.clone(),
            [true, false, false],
        ),
        ("other bot", Actor::Bot, other(), [false, false, false]),
    ] {
        let who = context(actor, person);
        for (commands, allowed) in [
            (&see[..], may[0]),
            (&edit[..], may[1]),
            (&["card.move", "board.place.set"], may[2]),
        ] {
            for command in commands {
                let ask = Ask::new(&who, command, None, Utc::from_millis(0));
                assert_eq!(
                    matches!(rules.decide(&ask), Ruling::Yes(_)),
                    allowed,
                    "{name}: {command}"
                );
            }
        }
        let fields = name == "owner";
        assert_eq!(rules.hidden(&who, "a", "title").is_none(), fields, "{name}");
        assert_eq!(
            rules.hidden(&who, "a", "column").is_none(),
            may[0],
            "{name}"
        );
    }
}

#[test]
fn every_field_of_the_card_form_is_the_boards_own_or_asked_of_the_card() {
    let forms: serde_json::Value =
        serde_json::from_str(include_str!("../../../catalog/forms.json")).unwrap();
    let card = forms
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "Card");
    for field in card.unwrap()["fields"].as_object().unwrap().keys() {
        let own = super::BOARD_FIELDS.contains(&field.as_str());
        let asked = crate::forms::CARD_FIELDS.contains(&field.as_str());
        let argument = field == "after" || field == "before";
        assert!(
            usize::from(own) + usize::from(asked) + usize::from(argument) == 1,
            "{field}"
        );
    }
}

/// A run on the owner's own seat carries the person, but nobody acts in person: it gets what a bot of the owner gets.
#[test]
fn a_run_of_the_owner_gets_no_owner_rules() {
    let owner = fs_objects::testing::owner();
    let rules = BoardRules::new(owner.clone());
    let profile = fs_interfaces::object::ProfileRef::named("test").unwrap();
    let who = context(Actor::Person, owner).in_run(profile);
    for (command, allowed) in [
        ("form.read", true),
        ("card.move", false),
        ("board.place.set", false),
        ("board.connector.add", false),
        ("column.remove", false),
        ("lane.add", false),
        ("lane.remove", false),
        ("change.revert", false),
    ] {
        let ask = Ask::new(&who, command, None, Utc::from_millis(0));
        assert_eq!(
            matches!(rules.decide(&ask), Ruling::Yes(_)),
            allowed,
            "{command}"
        );
    }
    assert!(rules.hidden(&who, "a", "title").is_some());
}
