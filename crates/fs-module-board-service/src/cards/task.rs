//! The cards of the kind `Task`, read from the planning module over its contract `tasks.capnp`.
//!
//! Pattern: Strategy (`CardSource`) + Proxy. Only `Items.list` is called, nothing is written. The connection of this process has
//! the rights of the person who runs it, so it answers ONLY that person (the owner of the store) and no bot: for everybody else
//! there is no card (never the module's own authority). The client crate of the planning module has no call for a page of tasks,
//! so it gives the socket only.

use std::path::PathBuf;

use fs_interfaces::board::{Card, CardAsk, CardPage, CardSource, Source};
use fs_interfaces::module::{Refusal, Value};
use fs_interfaces::object::{Keyed, ObjectRef, Reply};
use fs_interfaces::tasks_capnp::tasks;
use fs_jscalendar::time::{Zone, fmt_utc, parse_local};
use fs_tasks_core::Task;
use fs_types::PersonRef;
use fs_types::contract_name::{CheckedName as _, KindName};

use super::facts;
use super::task_filter::TaskFilter;
use crate::core_conv::{refusal_of, refusal_of_error};
use crate::errors::{REJECTED, problem};

const KIND: &str = "Task";

/// The fields a card of this kind can pick its column by.
const BY: [&str; 2] = ["progress", "priority"];

/// The tasks of the planning service on `socket`, for `owner`.
pub struct TaskCards {
    socket: PathBuf,
    owner: PersonRef,
}

impl TaskCards {
    /// `socket`: the planning service of the person `owner`.
    #[must_use]
    pub fn new(socket: PathBuf, owner: PersonRef) -> Self {
        Self { socket, owner }
    }

    async fn read(&self) -> capnp::Result<Vec<String>> {
        let connection = fs_rpc::connect::<tasks::Client>(&self.socket)
            .await
            .map_err(|e| capnp::Error::failed(format!("the planning module: {e}")))?;
        let items = connection
            .client
            .items_request()
            .send()
            .pipeline
            .get_items();
        let answer = items.list_request().send().promise.await?;
        let mut out = Vec::new();
        for task in answer.get()?.get_page()?.get_items()? {
            out.push(task.get_jscalendar()?.to_string()?);
        }
        Ok(out)
    }
}

fn refused(why: &str) -> Refusal {
    refusal_of(&problem(REJECTED, why, 422))
}

/// The JSCalendar task of `text`; `None` for a text that is no task.
fn task_of(text: &str) -> Option<Task> {
    let task = Task::from_value(serde_json::from_str(text).ok()?).ok()?;
    (!task.uid.is_empty()).then_some(task)
}

/// The card of one task with the asked fields.
fn card_of(task: &Task, ask: &CardAsk<'_>) -> Card {
    let mut values = vec![("title", task.title.clone().unwrap_or_default())];
    // A floating time is read as UTC, as the planning service does.
    let zone = task.time_zone.as_deref().map_or(Ok(Zone::Utc), Zone::parse);
    if let (Ok(zone), Some(Ok(due))) = (zone, task.due.as_deref().map(parse_local)) {
        values.push(("due", fmt_utc(zone.to_utc(due))));
    }
    values.extend(
        task.percent_complete
            .map(|p| ("percentComplete", p.to_string())),
    );
    values.extend(facts::channels(task));
    values.extend(facts::of(task));
    let by = values
        .iter()
        .find(|(name, _)| *name == ask.source.by)
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let mut card = Card::new(
        ObjectRef::new(KindName::parse(KIND).expect("a kind name"), &task.uid),
        &by,
    );
    card.values = values
        .iter()
        .filter(|(name, _)| ask.asked.shows(name))
        .map(|(name, v)| Value::new(name, v))
        .collect();
    card
}

impl Keyed for TaskCards {
    fn key(&self) -> &str {
        KIND
    }
}

impl CardSource for TaskCards {
    fn serves(&self, source: &Source) -> Result<(), Refusal> {
        if let Some(filter) = &source.filter {
            TaskFilter::over(&[]).condition(filter, &[])?;
        }
        if !BY.contains(&source.by.as_str()) {
            return Err(refused(
                "a board of tasks is arranged by progress or priority",
            ));
        }
        Ok(())
    }

    fn cards<'a>(&'a self, ask: CardAsk<'a>) -> Reply<'a, CardPage> {
        Box::pin(async move {
            self.serves(ask.source)?;
            // After the checks of the source: they say the same to everybody and read nothing.
            if !ask.who.in_person() || ask.who.person() != &self.owner {
                return Ok(CardPage::default());
            }
            let texts = self.read().await.map_err(|e| refusal_of_error(&e))?;
            let tasks: Vec<Task> = texts.iter().filter_map(|t| task_of(t)).collect();
            let filter = TaskFilter::over(&tasks);
            let mut cards = Vec::new();
            for task in &tasks {
                if let Some(spec) = &ask.source.filter
                    && !filter.holds(spec, &task.uid).await?
                {
                    continue;
                }
                cards.push(card_of(task, &ask));
            }
            Ok(CardPage::new(cards, ""))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fs_interfaces::module::{Actor, Caller, Context};
    use fs_interfaces::object::{ConditionSpec, Disclosure, Object as _};

    #[test]
    fn a_task_becomes_a_card_with_the_asked_fields_only() {
        let owner = fs_objects::testing::owner();
        let caller = Caller::Connection {
            system_id: "1".into(),
            system_name: None,
        };
        let who = Context::from_connection(caller, Actor::Person, owner);
        let source = Source::new(KIND, "progress");
        let ask = CardAsk::new(&who, &source).asking(Disclosure::only(["title", "due"]));
        let mut task = Task::new("write");
        task.due = Some("2026-12-08T10:00:00".into());
        task.description = Some("secret".into());
        let read = task_of(&task.to_value().to_string()).unwrap();
        let card = card_of(&read, &ask);
        assert_eq!(card.object.id(), task.uid);
        assert_eq!(card.value, "needs-action");
        let got: Vec<_> = card
            .values
            .iter()
            .map(|v| (v.path.as_str(), v.text.as_str()))
            .collect();
        assert_eq!(got, [("title", "write"), ("due", "2026-12-08T10:00:00Z")]);
        assert!(task_of("{}").is_none());
    }

    /// A run on the owner's own seat is no person: nothing is read for it. Nobody listens on the socket, so reading would fail.
    #[tokio::test(flavor = "current_thread")]
    async fn a_run_on_the_owners_seat_gets_no_card() {
        let owner = fs_objects::testing::owner();
        let cards = TaskCards::new(PathBuf::from("/nonexistent/planning.sock"), owner.clone());
        let caller = Caller::Connection {
            system_id: "1".into(),
            system_name: None,
        };
        let person = Context::from_connection(caller, Actor::Person, owner);
        let run = person
            .clone()
            .in_run(fs_interfaces::object::ProfileRef::named("test").unwrap());
        let source = Source::new(KIND, "progress");
        assert!(cards.cards(CardAsk::new(&person, &source)).await.is_err());
        let page = cards.cards(CardAsk::new(&run, &source)).await.unwrap();
        assert_eq!(page.cards.len(), 0);
    }

    #[test]
    fn serves_reads_nothing_and_refuses_what_cannot_be_served() {
        // No planning service listens on this socket and no runtime runs: an answer that read would not be `Ok`.
        let socket = PathBuf::from("/nonexistent/planning.sock");
        let source = TaskCards::new(socket, fs_objects::testing::owner());
        assert!(source.serves(&Source::new(KIND, "progress")).is_ok());
        assert!(source.serves(&Source::new(KIND, "title")).is_err());
        let mut leaf = ConditionSpec::default();
        leaf.kind = "task.title".into();
        let unknown = Source::new(KIND, "progress").filtered(leaf);
        assert!(source.serves(&unknown).is_err());
    }
}
