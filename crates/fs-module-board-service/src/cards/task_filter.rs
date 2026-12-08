//! The conditions a board of tasks can be filtered by: the leaf `task.keyword` (JSCalendar `keywords`).
//!
//! Pattern: Specification ([`Condition`]) built by a Factory Method in a Registry ([`ConditionMaker`]) — a new leaf is a new
//! maker and one line of [`TaskFilter::over`]. Deviation: the leaf does not read through the bus (this module has no link to the
//! planning module there); it gets the keywords of the tasks the card source has read for THIS asker.

#![allow(clippy::result_large_err)] // `Refusal` is the one refusal type of the contract

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fs_interfaces::module::{Refusal, Value};
use fs_interfaces::object::{
    ABOUT_KIND, ABOUT_RECORD, Answer, Answering, Bound, Condition, ConditionMaker, ConditionSpec,
    Dispatch, Keyed, Registry, Router,
};
use fs_module_board::model::Filter;
use fs_tasks_core::Task;
use fs_types::Utc;

use crate::core_conv::refusal_of;
use crate::errors::{BAD_ARGS, REJECTED, problem};

/// The kind of object these conditions are about.
const OF: &str = "Task";
const KEYWORD_LEAF: &str = "task.keyword";
const KEYWORD: &str = "keyword";

/// The keywords of each task that was read, by its id.
type Keywords = Arc<BTreeMap<String, BTreeSet<String>>>;

/// The stored filter "the task has `keyword`".
pub(crate) fn keyword_filter(keyword: String) -> Filter {
    Filter {
        kind: KEYWORD_LEAF.into(),
        args: BTreeMap::from([(KEYWORD.to_owned(), keyword)]),
        parts: Vec::new(),
    }
}

fn bad(why: &str) -> Refusal {
    refusal_of(&problem(BAD_ARGS, why, 400))
}

/// The condition makers of the card source `Task` over the tasks it has read.
pub(super) struct TaskFilter {
    makers: Registry<dyn ConditionMaker>,
}

impl TaskFilter {
    /// Over `tasks`; with none, a filter can still be checked.
    pub(super) fn over(tasks: &[Task]) -> Self {
        let on = |t: &Task| {
            let set = t.keywords.iter().filter(|(_, on)| **on);
            (t.uid.clone(), set.map(|(k, _)| k.clone()).collect())
        };
        let keywords: Keywords = Arc::new(tasks.iter().map(on).collect());
        let mut makers: Registry<dyn ConditionMaker> = Registry::new();
        let _ = makers.register(Box::new(KeywordMaker(keywords)));
        Self { makers }
    }

    /// The condition of the stored `spec`, asked about `facts` (always through [`ConditionSpec::about`] first).
    ///
    /// # Errors
    /// A filter that is not served, does not fit its kind, or says itself what it is asked about.
    pub(super) fn condition(
        &self,
        spec: &ConditionSpec,
        facts: &[Value],
    ) -> Result<Box<dyn Condition>, Refusal> {
        let asked = spec.about(facts)?;
        let Some(maker) = self.makers.get(asked.kind()) else {
            let why = format!("a filter {:?} on tasks is not served", asked.kind());
            return Err(refusal_of(&problem(REJECTED, why, 422)));
        };
        maker.make(&asked, &self.makers)
    }

    /// Whether `spec` holds for the task `uid`; only `Yes` counts.
    ///
    /// # Errors
    /// As [`TaskFilter::condition`].
    pub(super) async fn holds(&self, spec: &ConditionSpec, uid: &str) -> Result<bool, Refusal> {
        let facts = [Value::new(ABOUT_RECORD, uid), Value::new(ABOUT_KIND, OF)];
        let condition = self.condition(spec, &facts)?;
        // The leaves of this source reach no module and read no time.
        let bus = Router::new();
        let answer = condition.fulfilled(&bus, Utc::from_millis(0)).await;
        Ok(answer == Answer::Yes)
    }
}

struct KeywordMaker(Keywords);

impl Keyed for KeywordMaker {
    fn key(&self) -> &'static str {
        KEYWORD_LEAF
    }
}

impl ConditionMaker for KeywordMaker {
    fn make(
        &self,
        bound: &Bound,
        _makers: &Registry<dyn ConditionMaker>,
    ) -> Result<Box<dyn Condition>, Refusal> {
        if !bound.parts().is_empty() {
            return Err(bad("task.keyword has no parts"));
        }
        let mut args = BTreeMap::new();
        for arg in bound.args() {
            if arg.path != KEYWORD {
                return Err(bad("task.keyword takes the argument `keyword` only"));
            }
            if args.insert(arg.path.as_str(), arg.text.clone()).is_some() {
                return Err(bad("an argument of task.keyword is given twice"));
            }
        }
        let Some(keyword) = args.remove(KEYWORD).filter(|k| !k.is_empty()) else {
            return Err(bad("task.keyword needs a `keyword`"));
        };
        Ok(Box::new(HasKeyword {
            keyword,
            record: bound.fact(ABOUT_RECORD).map(str::to_owned),
            kind: bound.fact(ABOUT_KIND).map(str::to_owned),
            keywords: Arc::clone(&self.0),
        }))
    }
}

struct HasKeyword {
    keyword: String,
    record: Option<String>,
    kind: Option<String>,
    keywords: Keywords,
}

impl HasKeyword {
    fn answer(&self) -> Answer {
        let Some(record) = &self.record else {
            return Answer::Open;
        };
        if self.kind.as_deref() != Some(OF) {
            return Answer::No;
        }
        match self.keywords.get(record) {
            // a task that was not read for this asker: not known
            None => Answer::Open,
            Some(set) if set.contains(&self.keyword) => Answer::Yes,
            Some(_) => Answer::No,
        }
    }
}

impl Condition for HasKeyword {
    fn fulfilled<'a>(&'a self, _bus: &'a dyn Dispatch, _at: Utc) -> Answering<'a> {
        Box::pin(async move { self.answer() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tagged() -> (TaskFilter, String) {
        let mut task = Task::new("plant");
        task.keywords.insert("garden".into(), true);
        let uid = task.uid.clone();
        (TaskFilter::over(&[task]), uid)
    }

    fn spec(keyword: &str) -> ConditionSpec {
        crate::wire::condition_of(&keyword_filter(keyword.into()))
    }

    async fn ask(filter: &TaskFilter, facts: &[Value]) -> Answer {
        let condition = filter.condition(&spec("garden"), facts).unwrap();
        let bus = Router::new();
        condition.fulfilled(&bus, Utc::from_millis(0)).await
    }

    #[tokio::test(flavor = "current_thread")]
    async fn without_about_record_the_answer_is_open() {
        let (filter, _) = tagged();
        let facts = [Value::new(ABOUT_KIND, OF)];
        assert_eq!(ask(&filter, &facts).await, Answer::Open);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn about_another_kind_the_answer_is_no() {
        let (filter, uid) = tagged();
        let facts = |kind| [Value::new(ABOUT_RECORD, &uid), Value::new(ABOUT_KIND, kind)];
        assert_eq!(ask(&filter, &facts("Event")).await, Answer::No);
        assert_eq!(ask(&filter, &facts(OF)).await, Answer::Yes);
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_keyword_is_the_stored_argument_and_the_object_is_not() {
        let (filter, uid) = tagged();
        assert!(filter.holds(&spec("garden"), &uid).await.unwrap());
        assert!(!filter.holds(&spec("house"), &uid).await.unwrap());
        let mut fixed = spec("garden");
        fixed.args.push(Value::new(ABOUT_RECORD, &uid));
        assert!(filter.condition(&fixed, &[]).is_err());
    }

    #[test]
    fn an_unknown_argument_name_is_refused() {
        let (filter, _) = tagged();
        let mut wrong = spec("garden");
        wrong.args.push(Value::new("label", "garden"));
        let why = filter.condition(&wrong, &[]).map(|_| ()).unwrap_err();
        assert_eq!(why.kind, "bad-arguments");
    }
}
