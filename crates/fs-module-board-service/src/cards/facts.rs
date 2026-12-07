//! The optional facts of a card, as the text values of the form `cards-in-columns@1.4`: `participants`, `keywords`, `description`, and the own
//! channels `priority`, `color`, `estimated`. They come from the JSCalendar task the contract carries (RFC 8984), a fact the task does not have is not sent.
//!
//! Moved from the planning module (`facts.rs`).
//!
//! Pattern: Adapter (typed task member to the text of a form field; nothing is invented, `note` has no member in the contract). `description` goes out as it is, whatever its `descriptionContentType` (text/html stays raw).

use fs_tasks_core::Task;
use fs_tasks_core::model::actor_of;

/// The own channels of `cards-in-columns@1.4.0` that are set on `task`: `priority` (RFC 8984 section 4.4.1, 1..9; 0 is "not set", other
/// integers are reserved and not sent), `color` (section 4.2.11, as the member `color` the task carries; not typed in the model, so it is read as the
/// standard member of the open map), `estimated` (section 5.2.3 `estimatedDuration`, ISO 8601 as stored), `state` (section 5.2.5 `progress`,
/// the valid word of `effective_progress()`; a missing `progress` is derived after section 5.2.5), `time-zone` (section 4.7.1 `timeZone`, only when set; `due` stays an instant with `Z`) and `assignee` (see
/// [`assignees`]). The values go out under the field names of the catalog (`estimatedDuration`, `progress`, `timeZone`, `assignee`).
pub(crate) fn channels(task: &Task) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some(priority) = task.priority.filter(|p| (1..=9).contains(p)) {
        out.push(("priority", priority.to_string()));
    }
    if let Some(color) = task
        .vendor("color")
        .and_then(|v| v.as_str())
        .filter(|c| !c.is_empty())
    {
        out.push(("color", color.to_owned()));
    }
    if let Some(span) = task.estimated_duration.as_deref().filter(|d| !d.is_empty()) {
        out.push(("estimatedDuration", span.to_owned()));
    }
    out.extend(state_word(task).map(|word| ("progress", word)));
    if let Some(zone) = task.time_zone.as_deref().filter(|z| !z.is_empty()) {
        out.push(("timeZone", zone.to_owned()));
    }
    out.extend(assignees(task).into_iter().map(|iri| ("assignee", iri)));
    out
}

/// The five status words of RFC 8984 5.2.5, in the order of the RFC.
pub(crate) const STATES: [&str; 5] = [
    "needs-action",
    "in-process",
    "completed",
    "failed",
    "cancelled",
];

/// The status words each kind has by its standard, in its order; a kind without an entry has none.
pub(crate) const STATE_WORDS: [(&str, &[&str]); 1] = [("Task", &STATES)];

/// The status word of the task (RFC 8984 section 5.2.5, `effective_progress()`): one of the five words of the RFC, or a vendor word
/// `<domain>:<name>`. A stored word that is neither is NOT sent (no value; nothing is guessed or mapped to another status).
pub(crate) fn state_word(task: &Task) -> Option<String> {
    let word = task.effective_progress();
    let vendor = word
        .split_once(':')
        .is_some_and(|(domain, name)| !domain.is_empty() && !name.is_empty());
    (STATES.contains(&word) || vendor).then(|| word.to_owned())
}

/// The IRI of each person in charge (`Task::assignees()`, the one place that says "responsible"), in the order of the participant keys (a map: lexicographic, `p10` before `p2`): the actor IRI
/// (`freesynergy.net:actor`), else `mailto:` + the email (RFC 6068), else no value for that participant.
pub(crate) fn assignees(task: &Task) -> Vec<String> {
    task.assignees()
        .into_iter()
        .filter_map(|p| {
            actor_of(p)
                .filter(|a| !a.is_empty())
                .map(str::to_owned)
                .or_else(|| {
                    // `email` may already carry `mailto:` (as `calendar_address` does): never doubled
                    p.email
                        .as_deref()
                        .or(p.calendar_address.as_deref())
                        .map(|e| e.trim().trim_start_matches("mailto:"))
                        .filter(|e| !e.is_empty())
                        .map(|e| format!("mailto:{e}"))
                })
        })
        .collect()
}

/// The facts that are set on `task`, in the order of the form's field list.
pub(crate) fn of(task: &Task) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let names: Vec<&str> = task
        .participants
        .values()
        .filter_map(|p| p.name.as_deref().or(p.email.as_deref()))
        .collect();
    if !names.is_empty() {
        out.push(("participants", names.join(", ")));
    }
    let words: Vec<&str> = task
        .keywords
        .iter()
        .filter(|(_, on)| **on)
        .map(|(k, _)| k.as_str())
        .collect();
    if !words.is_empty() {
        out.push(("keywords", words.join(", ")));
    }
    if let Some(text) = task.description.as_deref().filter(|d| !d.is_empty()) {
        out.push(("description", text.to_owned()));
    }
    out
}
