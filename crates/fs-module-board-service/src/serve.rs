//! `fs-module-board-service serve`: the options, the data folder, the store, the serving.
//!
//! Pattern: Template method over fs-rpc `run_until_signal_serving` — registers the signals, binds the socket, starts the heartbeat (a second server on
//! the same socket does not start: it is served by somebody else), opens the store, serves until a signal or `Control.stop`. The data
//! lives in `$XDG_DATA_HOME/freesynergy/modules/board/` (0700). Returns the exit code.

use std::ffi::OsString;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::Arc;

use fs_interfaces::owner::LocalOwner;
use fs_module_board::BoardRepo;
use fs_objects::{OpenOptions, Store, TursoStore};
use fs_person_service::no_me_message;
use fs_rpc::{
    FixedPerson, ServerIdentity, ServerOptions, Serving, default_data_dir, prepare_data_dir,
    run_until_signal_serving,
};

use crate::cards::{Cards, TaskCards};
use crate::root::Board;
use crate::sample::{planning_sample_socket, serve_sample, socket_program, take_sample};

/// The name of the module for the socket (`$XDG_RUNTIME_DIR/freesynergy/board.sock`) and `Control.version`.
pub const PROGRAM: &str = "board";

/// The data folder below `$XDG_DATA_HOME/freesynergy/`: `modules/<module>`.
fn data_below() -> String {
    format!("modules/{PROGRAM}")
}

const USAGE: &str = "fs-module-board-service [serve] [--socket PATH] [--data DIR] [--instance DOMAIN] [--planning PATH] [--sample]\nDefaults: $XDG_RUNTIME_DIR/freesynergy/board.sock, $XDG_DATA_HOME/freesynergy/modules/board\nServes the contract board.capnp and the form cards-in-columns; the actor of a request is the user of the connection.\n--sample serves the sample board (read only, own socket board-sample.sock) over the cards of planning --sample (planning-sample.sock).\nWithout --sample the service waits up to 30 s for the person \"me\" of the module person.";

/// The words of `serve` with the data folder of this module where none was given; a leading `serve` is dropped.
fn words(args: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let mut args: Vec<OsString> = args.into_iter().collect();
    if args.first().is_some_and(|a| a == "serve") {
        args.remove(0);
    }
    if !args.iter().any(|a| a == "--data")
        && let Some(dir) = default_data_dir(&data_below())
    {
        args.push("--data".into());
        args.push(dir.into_os_string());
    }
    args
}

/// Take `--planning PATH` out of the words; without it `fallback`.
fn planning_socket(
    args: &mut Vec<OsString>,
    fallback: fn() -> Option<PathBuf>,
) -> Result<PathBuf, &'static str> {
    if let Some(at) = args.iter().position(|a| a == "--planning") {
        if at + 1 >= args.len() {
            return Err("--planning needs the path of the socket");
        }
        let path = args.remove(at + 1);
        args.remove(at);
        return Ok(path.into());
    }
    fallback().ok_or("no runtime folder for the socket of the planning module: give --planning")
}

/// Run the server with `args` for the person `owner` names (read once, before anything is bound or opened); the exit code: 0 after a
/// signal or `--help`, 2 for a mistake in the words, 1 when there is no owner or serving failed. The owner is the owner of the store:
/// every object written belongs to it, and a store of another owner is not opened.
#[must_use]
pub fn serve_command(args: impl IntoIterator<Item = OsString>, owner: &dyn LocalOwner) -> i32 {
    serve_with(args, owner, &mut io::stderr())
}

/// [`serve_command`] with the words for the person written to `err` (a test reads them).
#[must_use]
pub fn serve_with(
    args: impl IntoIterator<Item = OsString>,
    owner: &dyn LocalOwner,
    err: &mut dyn Write,
) -> i32 {
    let (sample, mut args) = take_sample(words(args));
    let fallback = if sample {
        planning_sample_socket
    } else {
        fs_modules_planning_client::default_socket
    };
    let planning = match planning_socket(&mut args, fallback) {
        Ok(socket) => socket,
        Err(why) => {
            let _ = writeln!(err, "fs-module-board-service: {why}");
            return 2;
        }
    };
    let options = match ServerOptions::parse(socket_program(sample), args) {
        Ok(Some(options)) => options,
        Ok(None) => {
            println!("{USAGE}");
            return 0;
        }
        Err(problem) => {
            let _ = writeln!(err, "fs-module-board-service: {problem}");
            return 2;
        }
    };
    if sample {
        return serve_sample(options, planning, err);
    }
    // Without a "me" the service does not start: there is no anonymous owner and no placeholder. Waiting for a "me" that is
    // not created yet is the job of the source (`installation_owner` of the module person).
    let owner = match owner.owner() {
        Ok(owner) => owner,
        Err(why) => {
            let _ = writeln!(err, "fs-module-board-service: {}", no_me_message(&why));
            return 1;
        }
    };
    let ServerOptions {
        socket,
        data,
        actor,
        instance,
        ..
    } = options;
    let identity = ServerIdentity::new("fs-module-board-service", env!("CARGO_PKG_VERSION"));
    // The heartbeat (ADR 0104, a duty of every module service) is fs-rpc's: started right after the bind, before `open` (the slow
    // part, the store), ticked every second by the loop that serves, ended with the serving; on every system.
    let serving = Serving::new(identity).with_heartbeat();
    let underway = serving.underway.clone();
    let served = run_until_signal_serving(&socket, serving, || async move {
        let data = prepare_data_dir(&data)?;
        let store = TursoStore::open_with(
            data.join("objects.db"),
            OpenOptions::default().with_owner(owner.clone()),
        )
        .await
        .map_err(io::Error::other)?;
        let store: Arc<dyn Store> = Arc::new(store);
        // The actor of the store itself; every connection writes as its own caller (`Board::bootstrap`).
        // one place (ADR 0090): every connection the socket admits acts for the owner, read ONCE above (`LocalPerson` would ask the module person twice)
        let person = FixedPerson(owner.clone());
        let mut repo = BoardRepo::new(store, actor, owner);
        if let Some(instance) = instance {
            repo = repo.with_instance(instance);
        }
        let cards = Cards::new(vec![Box::new(TaskCards::new(
            planning,
            repo.owner().clone(),
        ))]);
        let service = Board::new(repo, cards, person, underway, |why| {
            eprintln!(
                "fs-module-board-service: connection dropped, the system did not say who it is: {why:?}"
            );
        });
        Ok(service)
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use fs_interfaces::owner::OwnerProblem;
    use fs_person_service::{RetryWindow, Waiting};

    use super::*;

    struct Never;

    impl LocalOwner for Never {
        fn owner(&self) -> Result<fs_objects::PersonRef, OwnerProblem> {
            Err(OwnerProblem::Unreachable {
                reason: "not yet".into(),
            })
        }
    }

    #[test]
    fn the_service_says_it_in_one_line_and_exits_1_when_no_me_comes() {
        let window = RetryWindow::new(Duration::from_millis(5), Duration::from_millis(30));
        let mut err = Vec::new();
        let code = serve_with(
            [
                "serve".into(),
                "--socket".into(),
                "/nonexistent/b.sock".into(),
            ],
            &Waiting::new(Never).within(window),
            &mut err,
        );
        let text = String::from_utf8(err).unwrap();
        assert_eq!(code, 1, "{text}");
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.contains("start the person module first"), "{text}");
    }
}
