//! `--sample` of this service over `--sample` of the planning service: the whole chain from the form to the tasks.
//!
//! Pattern: End-to-end test; each service in its own thread. The board runs as it is started; the planning module is served from
//! its library over its sample data (its serving moved into its own binary, which a test of this crate does not build).
#![cfg(unix)]

use std::ffi::OsString;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use fs_interfaces::formsource_capnp::form_source;
use fs_interfaces::module::Actor;
use fs_interfaces::owner::fake::FixedOwner;
use fs_rpc::{FixedPerson, Ports};
use fs_tasks_sample::sample_owner;

/// Id and values of each record.
type Records = Vec<(String, Vec<(String, String)>)>;

fn words(parts: &[&str]) -> Vec<OsString> {
    parts.iter().map(OsString::from).collect()
}

async fn page(form: &form_source::Client, name: &str, scope: &str) -> capnp::Result<Records> {
    let mut request = form.page_request();
    request.get().set_form(name);
    request.get().set_scope(scope);
    let answer = request.send().promise.await?;
    let mut out = Vec::new();
    for record in answer.get()?.get_page()?.get_records()? {
        let mut values = Vec::new();
        for v in record.get_values()? {
            values.push((v.get_path()?.to_string()?, v.get_text()?.to_string()?));
        }
        out.push((record.get_id()?.to_string()?, values));
    }
    Ok(out)
}

async fn connected(socket: &Path) -> fs_rpc::Connection<form_source::Client> {
    for _ in 0..200 {
        if let Ok(connection) = fs_rpc::connect::<form_source::Client>(socket).await {
            return connection;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no service on {}", socket.display());
}

fn serve_planning_sample(socket: &Path) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(tokio::task::LocalSet::new().run_until(async {
        let repo = fs_modules_planning::sample_repo("urn:freesynergy:test:sample")
            .await
            .unwrap();
        let ports = Ports::new(
            |_: &fs_rpc::Caller| Actor::Person,
            FixedPerson(sample_owner()),
        );
        let planning = fs_modules_planning::Planning::with_ports(Arc::new(repo), ports, |_| {});
        let bound = fs_rpc::bind_socket(socket).await.unwrap();
        fs_rpc::serve_callers(bound, planning, std::future::pending::<()>())
            .await
            .unwrap();
    }));
}

#[test]
fn the_sample_board_shows_the_sample_tasks_and_takes_no_write() {
    let dir = tempfile::Builder::new().prefix("sa").tempdir().unwrap();
    let planning = dir.path().join("p.sock");
    let board = dir.path().join("b.sock");
    let data = dir.path().to_str().unwrap().to_owned();
    let of_board = words(&[
        "--sample",
        "--socket",
        board.to_str().unwrap(),
        "--data",
        &data,
        "--planning",
        planning.to_str().unwrap(),
    ]);
    let socket = planning.clone();
    std::thread::spawn(move || serve_planning_sample(&socket));
    std::thread::spawn(move || {
        let unused = FixedOwner(fs_objects::testing::owner()); // sample mode asks for no owner
        fs_module_board_service::serve_with(of_board, &unused, &mut std::io::stderr())
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(tokio::task::LocalSet::new().run_until(async {
        drop(connected(&planning).await);
        let connection = connected(&board).await;
        let form = &connection.client;
        let cards = page(form, "cards-in-columns@1.4.0", "Beispiel")
            .await
            .unwrap();
        assert_eq!(cards.len(), 9, "{cards:?}");
        let has = |values: &[(String, String)], path: &str| values.iter().any(|v| v.0 == path);
        assert!(cards.iter().all(|c| has(&c.1, "title")), "{cards:?}");
        let people = page(form, "rows@1.0.0", "lanes:assignee:Beispiel")
            .await
            .unwrap();
        assert_ne!(people.len(), 0);

        let mut request = form.invoke_if_request();
        {
            let mut p = request.get();
            p.set_command("card.move");
            p.set_record(&cards[0].0);
            let mut args = p.init_args(2);
            let mut a = args.reborrow().get(0);
            a.set_path("board");
            a.set_text("Beispiel");
            let mut a = args.get(1);
            a.set_path("column");
            a.set_text("in-arbeit");
        }
        let answer = request.send().promise.await.unwrap();
        assert!(answer.get().unwrap().get_failed());
    }));
}
