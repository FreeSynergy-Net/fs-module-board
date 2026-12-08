//! The history of the module: what a change is about, the changes of a scope and taking one back. Moved from the planning
//! module; here every change is a change of ONE board object, so the scope of a change is that board.
//!
//! Pattern: Compensating Transaction (`revert_of`), Observer queries (`changes_page`).

use std::collections::BTreeSet;

use fs_module_board::BoardRepo;
use fs_module_board::model::Board;
use fs_objects::{Activity, ActivityId, ActivityKind, ChangeFilter, Origin, Outcome};

use crate::commands::Done;
use crate::errors::{
    GONE, NOT_REVERTIBLE, UNKNOWN_CHANGE, problem, rpc_error, step_reused, to_problem,
};

/// What a `ChangeRef` says about the record, and for an undo the head of the unit it takes back.
pub(crate) struct Seen {
    pub(crate) object: String,
    pub(crate) undoes: Option<u128>,
}

/// The record a change is about, as the forms show it: the card that was moved by hand, else the board.
fn record_of(a: &Activity) -> String {
    let Ok(set) = a.change_set() else {
        return a.object.to_string();
    };
    let board = |o: Option<fs_objects::StoredObject>| {
        o.and_then(|o| serde_json::from_value::<Board>(o.content).ok())
    };
    if let (Some(before), Some(after)) = (board(set.before), board(set.after))
        && let Some(card) = after.moved_since(&before)
    {
        return card.clone();
    }
    a.object.to_string()
}

/// A change as the caller sees it: an undo is about the record of the unit it took back.
pub(crate) async fn seen(repo: &BoardRepo, a: &Activity) -> Seen {
    if let Some(target) = a.target {
        let member = repo.activity_of(target).await.ok().flatten();
        let head = match member {
            Some(m) => match m.unit {
                Some(u) => repo.activity_of(u).await.ok().flatten(),
                None => Some(m),
            },
            None => None,
        };
        if let Some(h) = head {
            return Seen {
                object: record_of(&h),
                undoes: Some(h.id.as_uuid().as_u128()),
            };
        }
    }
    Seen {
        object: record_of(a),
        undoes: a.target.map(|t| t.as_uuid().as_u128()),
    }
}

/// What the head of a unit that was written is about; a unit without a head is about no record.
pub(crate) async fn seen_of_head(repo: &BoardRepo, head: Option<&Activity>) -> Seen {
    match head {
        Some(head) => seen(repo, head).await,
        None => Seen {
            object: String::new(),
            undoes: None,
        },
    }
}

/// The scopes (board ids) a change belongs to.
pub(crate) fn scopes_of(a: &Activity) -> BTreeSet<String> {
    BTreeSet::from([a.object.to_string()])
}

/// The changes of the own program (`run` empty) or of one run, newest first; `scope` is a board id or empty.
pub(crate) async fn changes_page(
    repo: &BoardRepo,
    origin: &Origin,
    scope: &str,
    run: &str,
    (skip, limit): (usize, usize),
) -> capnp::Result<(Vec<Activity>, bool)> {
    let mut filter = ChangeFilter::default();
    if run.is_empty() {
        filter.program = Some(origin.program.clone());
    } else {
        filter.run = Some(run.to_owned());
    }
    let mut all = repo.changes_of(&filter).await.map_err(rpc_error)?;
    if !scope.is_empty() {
        all.retain(|a| a.object.to_string() == scope);
    }
    all.reverse();
    let more = all.len() > skip + limit;
    Ok((all.into_iter().skip(skip).take(limit).collect(), more))
}

/// The command that made the unit `id`; for an undo (of an undo, however deep) the ORIGINAL one. `None`: no such unit, or no
/// command is noted for it.
pub(crate) async fn command_made(
    repo: &BoardRepo,
    id: ActivityId,
) -> fs_module_board::Result<Option<String>> {
    let Some(mut head) = repo.activity_of(id).await? else {
        return Ok(None);
    };
    if head.unit.is_some() || !is_change(&head) {
        return Ok(None);
    }
    // an undo names a member of the unit it takes back, which is older: the walk ends
    while let Some(target) = head.target {
        let Some(member) = repo.activity_of(target).await? else {
            return Ok(None);
        };
        let next = match member.unit {
            Some(unit) => repo.activity_of(unit).await?,
            None => Some(member),
        };
        match next {
            Some(older) if older.id.as_uuid() < head.id.as_uuid() => head = older,
            _ => return Ok(None),
        }
    }
    repo.command_noted(&head).await
}

/// A log entry that changed state (the note of a command and other log-only entries are no changes).
pub(crate) fn is_change(a: &Activity) -> bool {
    matches!(
        a.kind,
        ActivityKind::Create | ActivityKind::Update | ActivityKind::Delete | ActivityKind::Undo
    )
}

/// What taking a change back came to.
pub(crate) enum Reverted {
    Done(Done),
    Clash(Box<Activity>, Vec<String>),
    Failed(fs_rpc::Problem),
}

/// Take the unit `id` back on `repo` (origin and step already set).
pub(crate) async fn revert_of(repo: &BoardRepo, id: ActivityId) -> Reverted {
    match repo.revert_change(id).await {
        Ok(Outcome::Done(done)) => Reverted::Done(Done {
            record: done.head.object.to_string(),
            text: "change-reverted",
            head: Some(Box::new(done.head)),
        }),
        Ok(Outcome::Conflict { by, fields }) => {
            Reverted::Clash(by, fields.into_iter().map(|f| f.path).collect())
        }
        Ok(Outcome::NotRevertible(why)) => Reverted::Failed(problem(NOT_REVERTIBLE, why, 422)),
        Ok(Outcome::StepReused { .. }) => Reverted::Failed(*step_reused()),
        Ok(_) => {
            let known = repo.activity_of(id).await.ok().flatten().is_some();
            Reverted::Failed(if known {
                problem(
                    GONE,
                    "the change was blacked out or its record is gone",
                    410,
                )
            } else {
                problem(UNKNOWN_CHANGE, "no such change", 404)
            })
        }
        Err(e) => Reverted::Failed(*to_problem(e)),
    }
}
