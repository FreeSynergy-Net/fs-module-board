//! `fs-module-board-service --sample`: the board of the fixed task sample, served read only on a socket of its own.
//!
//! Pattern: Object Mother served by the real service (as `fs-modules-planning --sample`): a volatile store holds the board and is
//! never the real one; every write is refused with one clear text. The cards are read from the planning module started with
//! `--sample` (its socket `planning-sample.sock`), so the board holds references only, here too. Deviation: the owner is the
//! fixed person of the sample, and it exists only in this path.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Arc;

use fs_module_board::BoardRepo;
use fs_module_board::model::{Board as Stored, Column, Source};
use fs_objects::{OpenOptions, Store, TursoStore};
use fs_rpc::{FixedPerson, ServerIdentity, ServerOptions, Serving, run_until_signal_serving};
use fs_tasks_sample::{sample, sample_owner};

use crate::cards::{Cards, TaskCards};
use crate::root::Board;
use crate::serve::PROGRAM;

/// The name of the sample service for its socket (`board-sample.sock`): never the file of the real module.
const SAMPLE_PROGRAM: &str = "board-sample";

/// The text of every refused write.
const READ_ONLY: &str = "the sample data is read only, nothing is written";

/// The socket name of the service: the real one, or the sample one.
pub(crate) const fn socket_program(sample: bool) -> &'static str {
    if sample { SAMPLE_PROGRAM } else { PROGRAM }
}

/// The words without `--sample`, and whether it was there.
pub(crate) fn take_sample(args: Vec<OsString>) -> (bool, Vec<OsString>) {
    let sample = args.iter().any(|a| a == "--sample");
    let rest = args.into_iter().filter(|a| a != "--sample").collect();
    (sample, rest)
}

/// The socket of the planning module in sample mode.
pub(crate) fn planning_sample_socket() -> Option<PathBuf> {
    let program = format!("{}-sample", fs_modules_planning_client::SOCKET_PROGRAM);
    fs_rpc::default_socket(&program)
}

/// The board of the sample: its name and columns, over the tasks by `progress`.
fn sample_board() -> Stored {
    let from = sample().board;
    let columns = from
        .columns
        .into_iter()
        .map(|c| Column {
            id: c.id,
            name: c.name,
            wip_limit: c.wip_limit,
            values: c.progress,
        })
        .collect();
    let mut board = Stored::new(&from.name, columns);
    board.sources = vec![Source {
        kind: "Task".into(),
        filter: None,
        by: "progress".into(),
    }];
    board
}

async fn sample_repo(actor: &str) -> io::Result<BoardRepo> {
    let owner = sample_owner();
    let options = OpenOptions::default().with_owner(owner.clone());
    let store = TursoStore::open_with(":memory:", options)
        .await
        .map_err(io::Error::other)?;
    let store: Arc<dyn Store> = Arc::new(store);
    let repo = BoardRepo::new(store, actor, owner);
    repo.board_add(sample_board())
        .await
        .map_err(io::Error::other)?;
    Ok(repo.with_read_only(READ_ONLY))
}

/// Serve the sample until a signal; the exit code as `serve_with`.
pub(crate) fn serve_sample(options: ServerOptions, planning: PathBuf, err: &mut dyn Write) -> i32 {
    let ServerOptions { socket, actor, .. } = options;
    let identity = ServerIdentity::new("fs-module-board-service", env!("CARGO_PKG_VERSION"));
    let serving = Serving::new(identity).with_heartbeat();
    let underway = serving.underway.clone();
    let served = run_until_signal_serving(&socket, serving, || async move {
        let repo = sample_repo(&actor).await?;
        let cards = Cards::new(vec![Box::new(TaskCards::new(planning, sample_owner()))]);
        let person = FixedPerson(sample_owner());
        Ok(Board::new(repo, cards, person, underway, |why| {
            eprintln!(
                "fs-module-board-service: connection dropped, the system did not say who it is: {why:?}"
            );
        }))
    });
    match served {
        Ok(()) => 0,
        Err(e) if e.kind() == io::ErrorKind::Interrupted => {
            let _ = writeln!(err, "fs-module-board-service: {e}");
            0
        }
        Err(e) => {
            let _ = writeln!(err, "fs-module-board-service: {e}");
            1
        }
    }
}
