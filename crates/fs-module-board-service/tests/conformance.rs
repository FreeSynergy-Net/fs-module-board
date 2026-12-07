//! The conformance suite of `module_v1`, level 2, against the real service over its socket.
//!
//! Pattern: Template Method (the rules are the suite's; this file is the fixture).
#![cfg(unix)]

mod common;

use fs_interfaces::board_capnp::boards;
use fs_interfaces::formsource_capnp::form_source;
use fs_module::conformance::run_conformance;
use fs_module::{
    CommandKind, DeclaredCommand, DeclaredForm, FormSourceFixture, Ordered, Sample, Verify,
    read_commands,
};
use fs_module_board_service::{FORM_CARDS, FORM_ROWS, LEVEL, command_ids};
use tokio::task::LocalSet;

struct Fixture {
    client: form_source::Client,
    other: form_source::Client,
    /// The id of the board `work`.
    work: String,
}

fn fields(kind: &str) -> Vec<String> {
    let forms: serde_json::Value =
        serde_json::from_str(include_str!("../../../catalog/forms.json")).unwrap();
    let form = forms
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == kind)
        .unwrap();
    form["fields"]
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}

impl FormSourceFixture for Fixture {
    fn client(&self) -> form_source::Client {
        self.client.clone()
    }

    fn level(&self) -> u32 {
        LEVEL
    }

    fn second(&self) -> Option<form_source::Client> {
        Some(self.other.clone())
    }

    fn provider(&self) -> Option<&str> {
        Some("board")
    }

    fn forms(&self) -> Vec<DeclaredForm> {
        vec![
            DeclaredForm {
                key: FORM_CARDS.into(),
                scope: "work".into(),
                fields: fields("Card"),
            },
            DeclaredForm {
                key: FORM_ROWS.into(),
                scope: "boards".into(),
                fields: fields("Board"),
            },
        ]
    }

    fn commands(&self) -> Vec<DeclaredCommand> {
        read_commands(include_str!("../../../catalog/commands.json"), |key| {
            if key == "board.create" {
                CommandKind::Set
            } else {
                CommandKind::Record
            }
        })
        .unwrap()
    }

    fn ordered(&self) -> Option<Ordered> {
        let a = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        Some(Ordered {
            command: "card.move".into(),
            form: FORM_CARDS.into(),
            record: "b".into(),
            neighbour: "a".into(),
            args: vec![a("board", "work"), a("column", "todo")],
        })
    }

    fn samples(&self) -> Vec<Sample> {
        let a = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        let sample = |command: &str, record: &str, args: Vec<(String, String)>, verify| Sample {
            command: command.into(),
            record: record.into(),
            args,
            makes_record: true,
            verify,
        };
        let moved = Verify::Value {
            form: FORM_CARDS.into(),
            record: None,
            path: "column".into(),
            text: "doing".into(),
        };
        // The first sample on one record carries the level 2 rules. It is the board `work`, not a card: a repeated
        // `card.move` that changes nothing cannot be told as a change of the card (every change is one of a board).
        vec![
            sample(
                "column.limit",
                &self.work,
                vec![a("column", "todo"), a("limit", "7")],
                Verify::None,
            ),
            sample(
                "card.move",
                "c",
                vec![a("board", "work"), a("column", "doing")],
                moved,
            ),
            sample(
                "board.create",
                "",
                vec![a("name", "extra"), a("kind", "Task"), a("by", "progress")],
                Verify::None,
            ),
            sample(
                "column.create",
                "extra",
                vec![a("id", "later"), a("name", "Later")],
                Verify::None,
            ),
            sample(
                "board.rename",
                "extra",
                vec![a("name", "more")],
                Verify::None,
            ),
            Sample {
                makes_record: false,
                ..sample("board.delete", "more", vec![], Verify::None)
            },
        ]
    }
}

#[tokio::test(flavor = "current_thread")]
async fn the_suite_of_module_v1_passes() {
    let dir = tempfile::Builder::new().prefix("fs").tempdir().unwrap();
    LocalSet::new()
        .run_until(async {
            let source = common::visible(&["a", "b", "c"]);
            let (socket, _stop) = common::serve(dir.path(), source).await;
            let contract = fs_rpc::connect::<boards::Client>(&socket).await.unwrap();
            let work = common::board_with(&contract.client, &["a", "b", "c"]).await;
            let one = fs_rpc::connect::<form_source::Client>(&socket)
                .await
                .unwrap();
            let two = fs_rpc::connect::<form_source::Client>(&socket)
                .await
                .unwrap();
            let report = run_conformance(&Fixture {
                client: one.client.clone(),
                other: two.client.clone(),
                work: uuid::Uuid::from_bytes(work).to_string(),
            })
            .await;
            assert!(report.failures.is_empty(), "{:#?}", report.failures);
            println!("checked {} skipped {:#?}", report.checked, report.skipped);
        })
        .await;
}

#[test]
fn the_catalog_names_exactly_the_commands_of_the_table() {
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../../catalog/commands.json")).unwrap();
    let mut named: Vec<&str> = v["commands"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["capability"].as_str().unwrap())
        .collect();
    let mut table = command_ids();
    named.sort_unstable();
    table.sort_unstable();
    assert_eq!(named, table);
}
