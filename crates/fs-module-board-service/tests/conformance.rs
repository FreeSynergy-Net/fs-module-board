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

/// The rows the suite cannot run on this fixture (nothing to lock, black out, filter or reserve to people).
const ALLOWED_SKIPS: [&str; 12] = [
    "6 unknown scope",
    "9 ",
    "11 forbidden",
    "18 twice",
    "20 blob",
    "22 standard values",
    "23 function sets",
    "L2-9 gone",
    "HR",
    "W1-W10",
    "TC1-TC6",
    "T source type", // no declared form names its type (the rows of the board name no source type)
];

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

fn scoped(key: &str, scope: &str, kind: &str) -> DeclaredForm {
    let mut form = DeclaredForm::new(key, fields(kind));
    form.scope = scope.into();
    form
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
            scoped(FORM_CARDS, "work", "Card"),
            scoped(FORM_ROWS, "boards", "Board"),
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
        let mut ordered = Ordered::new("card.move", FORM_CARDS, "b", "a");
        ordered.args = vec![a("board", "work"), a("column", "todo")];
        Some(ordered)
    }

    fn samples(&self) -> Vec<Sample> {
        let a = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        let sample = |command: &str, record: &str, args: Vec<(String, String)>, verify| {
            let mut sample = Sample::new(command, record);
            sample.args = args;
            sample.makes_record = true;
            sample.verify = verify;
            sample
        };
        let mut delete = sample("board.delete", "more", vec![], Verify::None);
        delete.makes_record = false;
        let moved = Verify::Value {
            form: FORM_CARDS.into(),
            record: None,
            path: "column".into(),
            text: "doing".into(),
        };
        vec![
            sample(
                "card.move",
                "c",
                vec![a("board", "work"), a("column", "doing")],
                moved,
            ),
            sample(
                "column.limit",
                &self.work,
                vec![a("column", "todo"), a("limit", "7")],
                Verify::None,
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
            delete,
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
            assert!(report.failures().is_empty(), "{:#?}", report.failures());
            let odd: Vec<_> = report
                .skipped()
                .iter()
                .filter(|s| !ALLOWED_SKIPS.iter().any(|a| s.starts_with(a)))
                .collect();
            assert!(odd.is_empty(), "{odd:#?}");
            println!(
                "checked {} skipped {:#?}",
                report.checked(),
                report.skipped()
            );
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
