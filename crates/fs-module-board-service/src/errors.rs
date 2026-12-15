//! Errors of the board core as RPC errors (contract `board.capnp`) and as problems of the form source.
//!
//! Pattern: Adapter — a reason starting `conflict:` (nothing was written) or `rejected:` (not valid), an RFC 9457 problem
//! for the rest.

use fs_module_board::Error;
use fs_rpc::{Problem, failed};

pub(crate) const UNKNOWN_FORM: &str = "form-source-unknown-form";
pub(crate) const UNKNOWN_SCOPE: &str = "form-source-unknown-scope";
pub(crate) const UNKNOWN_COMMAND: &str = "form-source-unknown-command";
pub(crate) const UNKNOWN_RECORD: &str = "form-source-unknown-record";
pub(crate) const UNKNOWN_CHANGE: &str = "form-source-unknown-change";
pub(crate) const BAD_ARGS: &str = "form-source-bad-arguments";
pub(crate) const STEP_REUSED: &str = "form-source-step-reused";
pub(crate) const REJECTED: &str = "form-source-rejected";
pub(crate) const CONFLICT: &str = "form-source-conflict";
pub(crate) const INTERNAL: &str = "form-source-internal";
pub(crate) const NOT_REVERTIBLE: &str = "form-source-not-revertible";
pub(crate) const GONE: &str = "form-source-gone";
pub(crate) const UNSUPPORTED: &str = "form-source-unsupported";

const NOT_FOUND: &str = "https://freesynergy.net/problems/board/not-found";

pub(crate) type Failure = Box<Problem>;

/// The title is text for people made from the kind, never the kind itself.
fn title_of(kind: &str) -> String {
    let words = kind
        .strip_prefix("form-source-")
        .unwrap_or(kind)
        .replace('-', " ");
    let mut chars = words.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(chars).collect()
    })
}

pub(crate) fn problem(kind: &str, detail: impl Into<String>, status: u16) -> Problem {
    Problem::new(kind, title_of(kind), detail, status)
}

pub(crate) fn boxed(kind: &str, detail: impl Into<String>, status: u16) -> Failure {
    Box::new(problem(kind, detail, status))
}

/// A core error as an RPC error.
#[allow(clippy::needless_pass_by_value)] // used as `map_err(rpc_error)`
pub(crate) fn rpc_error(e: Error) -> capnp::Error {
    match &e {
        // Their own words already start with `conflict:` and `rejected:`.
        Error::Changed(_) | Error::Rejected(_) => capnp::Error::failed(e.to_string()),
        Error::Conflict(_) => capnp::Error::failed(format!("conflict: {e}")),
        Error::NotFound(_) => Problem::new(NOT_FOUND, "Not found", e.to_string(), 404).into_error(),
        _ => failed(e),
    }
}

/// The request itself is not acceptable.
pub(crate) fn rejected(detail: impl std::fmt::Display) -> capnp::Error {
    capnp::Error::failed(format!("rejected: {detail}"))
}

/// A core error as the problem the caller can tell apart: a refusal is not a break of the module.
// used as `map_err(to_problem)`; the error type of the commands is boxed (a `Problem` is large)
#[allow(clippy::needless_pass_by_value, clippy::unnecessary_box_returns)]
pub(crate) fn to_problem(e: Error) -> Failure {
    let text = e.to_string();
    match &e {
        Error::Rejected(_) => boxed(REJECTED, text, 422),
        Error::Changed(_) | Error::Conflict(_) => boxed(CONFLICT, text, 409),
        Error::NotFound(_) => boxed(UNKNOWN_RECORD, text, 404),
        Error::StepReused { .. } => boxed(STEP_REUSED, text, 422),
        _ => boxed(INTERNAL, text, 500),
    }
}

/// The step key was used for another request: 422, nothing was written.
#[allow(clippy::unnecessary_box_returns)] // the error type of the commands is boxed
pub(crate) fn step_reused() -> Failure {
    boxed(
        STEP_REUSED,
        "this step was already used for another request; nothing was written",
        422,
    )
}

/// A refusal of the contract as the error of a `board.capnp` method.
#[allow(clippy::needless_pass_by_value)] // used as `map_err(refusal_error)`
pub(crate) fn refusal_error(r: fs_interfaces::module::Refusal) -> capnp::Error {
    if r.status().code() == 422 {
        rejected(r.detail())
    } else {
        capnp::Error::failed(r.detail().to_owned())
    }
}
