//! The table of the rights: (owner · other person · bot) × (see · edit · move).
//!
//! Pattern: Table-driven test.

use fs_interfaces::module::{Actor, Ask, Caller, Context, RightsRules as _};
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
            (&["card.move"], may[2]),
        ] {
            for command in commands {
                let ask = Ask::new(&who, command, None, Utc::from_millis(0));
                assert_eq!(rules.may(&ask).is_allowed(), allowed, "{name}: {command}");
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
