//! The board module as a `ModuleCore` for `fs_rpc::Guarded`: changing and taking back (reading and following: `read.rs`).
//!
//! Pattern: Template Method (steps) - this delivers only the steps; check -> change -> record -> report stands once in
//! `Guarded<BoardCore>`. Adapter: the bodies read and write through the
//! values of `fs_interfaces::module` (`pages.rs`, `changes.rs`, `commands.rs`). Moved from the planning module. Rights are NOT asked here (`rules.rs`). Who writes: the actor is the IRI of the system id of the
//! connection (`cx.caller()`, the same text as `actor_of`), the origin is what the program said of itself (`cx.claimed()`), the owner is
//! the owner of the store (the repo says it); a module keeps no "current user".
//!
//! Served by `root.rs` as `Guarded<BoardCore>`. `feed` needs the `LocalSet` of the program (it spawns a local task).

#![allow(clippy::result_large_err)] // `Refusal` is the one refusal type of the contract `ModuleCore`

use std::cell::RefCell;
use std::rc::Rc;

use fs_interfaces::module::{
    Applied, Caller, ClearedRevert, Context, Declaration, FeedBreak, ModuleCore, Refusal, StepRef,
    Value,
};
use fs_interfaces::object::Stamped;
use fs_module_board::BoardRepo;
use fs_objects::{ActivityId, Origin};
use fs_rpc::Underway;
use fs_types::Utc;
use tokio::task::JoinHandle;

use crate::args::{Pairs, parse_expect, parse_step};
use crate::cards::Cards;
use crate::changes::{Reverted, command_made, revert_of, seen, seen_of_head};
use crate::commands::{Asker, Ran, command};
use crate::core_conv::{applied, clash, refusal_of};
use crate::declared;
use crate::errors::{UNKNOWN_CHANGE, UNKNOWN_COMMAND, problem, to_problem};
use crate::root::actor_iri;
use crate::rules::{Act, BoardRules};

/// The board module over one store.
pub struct BoardCore {
    pub(crate) repo: BoardRepo,
    pub(crate) rules: BoardRules,
    pub(crate) cards: Rc<Cards>,
    pub(crate) declared: Declaration,
    pub(crate) underway: Underway,
    pub(crate) broke: RefCell<Option<Rc<FeedBreak>>>,
    pub(crate) feeds: RefCell<Vec<JoinHandle<()>>>,
}

impl BoardCore {
    /// The module over `repo` (its owner is the owner of the store) with the card sources `cards`. Its writes are handed to
    /// `underway`, the one of whoever ends the service (`Serving::underway`), so a stop waits for them.
    #[must_use]
    pub fn new(repo: BoardRepo, cards: Rc<Cards>, underway: Underway) -> Self {
        Self {
            rules: BoardRules::new(repo.owner().clone()),
            repo,
            cards,
            declared: declared::of_the_form_door(),
            underway,
            broke: RefCell::default(),
            feeds: RefCell::default(),
        }
    }

    /// The store handle of ONE connection: written as its actor, from the origin it claimed, as the step if there is one. `request`
    /// = what the caller asked for (`Invocation::canonical()`, never the writes): the same step key with another request is
    /// `step-reused`, not a repetition.
    pub(crate) fn handle(
        &self,
        cx: &Context,
        step: Option<&(String, String)>,
        request: &[u8],
    ) -> Result<BoardRepo, Refusal> {
        let Caller::Connection { system_id, .. } = cx.caller() else {
            return Err(Refusal::forbidden("no-connection"));
        };
        let claimed = cx.claimed();
        let origin = Origin::new(&claimed.program, &claimed.instance, &claimed.device);
        let mut repo = self.repo.as_actor(actor_iri(system_id)).with_origin(origin);
        if let Some((run, step)) = step {
            repo = repo.with_step_for(run, step, request);
        }
        Ok(repo)
    }
}

impl Drop for BoardCore {
    fn drop(&mut self) {
        for task in self.feeds.borrow().iter() {
            task.abort();
        }
    }
}

fn pairs(args: &[Value]) -> Vec<(String, String)> {
    args.iter()
        .map(|v| (v.path.clone(), v.text.clone()))
        .collect()
}

fn activity_id(change: &str) -> Option<ActivityId> {
    let id = uuid::Uuid::parse_str(change).ok()?;
    ActivityId::from_uuid(id).ok()
}

impl ModuleCore for BoardCore {
    async fn apply(&self, sent: &Stamped) -> Result<Applied, Refusal> {
        let (cx, c) = (sent.who(), sent.command().what.clone());
        let plain = |p: Box<fs_rpc::Problem>| refusal_of(&p);
        let expect = parse_expect(c.expect.as_ref().map_or("", |t| t.wire())).map_err(plain)?;
        let step = match &c.step {
            Some(s) => parse_step(&s.run, &s.step).map_err(plain)?,
            None => None,
        };
        let Some(handler) = command(&c.command) else {
            let why = format!("no command {:?}", c.command);
            return Err(refusal_of(&problem(UNKNOWN_COMMAND, why, 404)));
        };
        let repo = self
            .handle(cx, step.as_ref(), &c.canonical())?
            .for_command(&c.command);
        let args = pairs(&c.args);
        let args: &Pairs = &args;
        let record = c.record.unwrap_or_default();
        let asker = Asker {
            cards: &self.cards,
            who: cx,
            rules: &self.rules,
            underway: &self.underway,
        };
        match handler.run(&repo, asker, &record, args, expect).await {
            Ok(Ran::Done(done)) => {
                let head = seen_of_head(&repo, done.head.as_deref()).await;
                Ok(applied(&done, &head))
            }
            Ok(Ran::Clash(by, paths)) => Err(clash(&by, &seen(&repo, &by).await, &paths)),
            Err(why) => Err(plain(why)),
        }
    }

    async fn revert(
        &self,
        cleared: ClearedRevert<'_>,
        step: StepRef,
        _at: Utc,
    ) -> Result<Applied, Refusal> {
        let (cx, change) = (cleared.cx(), cleared.change());
        let unknown = || refusal_of(&problem(UNKNOWN_CHANGE, "no such change", 404));
        let id = activity_id(change).ok_or_else(unknown)?;
        let step = parse_step(&step.run, &step.step).map_err(|p| refusal_of(&p))?;
        // the store fingerprints a revert itself (it knows the whole request: the change); the bytes here only name it
        let repo = self.handle(cx, step.as_ref(), change.as_bytes())?;
        match revert_of(&repo, id).await {
            Reverted::Done(made) => {
                let head = seen_of_head(&repo, made.head.as_deref()).await;
                Ok(applied(&made, &head))
            }
            Reverted::Clash(by, paths) => Err(clash(&by, &seen(&repo, &by).await, &paths)),
            Reverted::Failed(why) => Err(refusal_of(&why)),
        }
    }

    /// Who may not see the boards gets the same `None` as for a text that is no change id, an unknown change and a change
    /// without a noted command.
    async fn command_of(&self, cx: &Context, change: &str) -> Result<Option<String>, Refusal> {
        let Some(id) = activity_id(change) else {
            return Ok(None);
        };
        if !self.rules.allows(cx, Act::See) {
            return Ok(None);
        }
        command_made(&self.repo, id)
            .await
            .map_err(|e| refusal_of(&to_problem(e)))
    }
}
