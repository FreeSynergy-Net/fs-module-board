//! The board module as a `ModuleCore` for `fs_rpc::Guarded`: reading, changing, taking back and following, and nothing else.
//!
//! Pattern: Template Method (steps) - this delivers only the steps; check -> change -> record -> report stands once in
//! `Guarded<BoardCore>`. Adapter: the bodies read and write through the
//! values of `fs_interfaces::module` (`pages.rs`, `changes.rs`, `commands.rs`). Moved from the planning module. Rights are NOT asked here (`rules.rs`). Who writes: the actor is the IRI of the system id of the
//! connection (`cx.caller`, the same text as `actor_of`), the origin is what the program said of itself (`cx.claimed`), the owner is
//! the owner of the store (the repo says it); a module keeps no "current user".
//!
//! Served by `root.rs` as `Guarded<BoardCore>`. `feed` needs the `LocalSet` of the program (it spawns a local task).

#![allow(clippy::result_large_err)] // `Refusal` is the one refusal type of the contract `ModuleCore`

use std::cell::RefCell;
use std::rc::Rc;

use fs_interfaces::module::{
    Applied, Blob, Caller, ChangeFeed, ChangePage, ChangesQuery, Context, FeedBreak, FeedLoss,
    Follow, Invocation, ModuleCore, Page, PageQuery, RecordView, Refusal, RightsRules, StepRef,
    Value,
};
use fs_module_board::BoardRepo;
use fs_objects::{ActivityId, Origin};
use tokio::task::JoinHandle;

use crate::args::{Pairs, parse_expect, parse_step};
use crate::cards::Cards;
use crate::changes::{Reverted, changes_page, revert_of, scopes_of, seen, seen_of_head};
use crate::commands::{Asker, Ran, board_named, command};
use crate::core_conv::{applied, change_ref, clash, refusal_of, refusal_of_error};
use crate::errors::{
    UNKNOWN_CHANGE, UNKNOWN_COMMAND, UNKNOWN_FORM, UNSUPPORTED, problem, rpc_error,
};
use crate::feed::pump;
use crate::forms::{LEVEL, PROVIDER, limit_of, offset_of, serves_cards, unknown_form_why};
use crate::pages::{boards_for, page_data};
use crate::root::actor_iri;
use crate::rules::{Act, BoardRules};

/// The board module over one store.
pub struct BoardCore {
    repo: BoardRepo,
    rules: BoardRules,
    cards: Rc<Cards>,
    broke: RefCell<Option<Rc<FeedBreak>>>,
    feeds: RefCell<Vec<JoinHandle<()>>>,
}

impl BoardCore {
    /// The module over `repo` (its owner is the owner of the store) with the card sources `cards`.
    #[must_use]
    pub fn new(repo: BoardRepo, cards: Rc<Cards>) -> Self {
        Self {
            rules: BoardRules::new(repo.owner().clone()),
            repo,
            cards,
            broke: RefCell::default(),
            feeds: RefCell::default(),
        }
    }

    /// The store handle of ONE connection: written as its actor, from the origin it claimed, as the step if there is one. `request`
    /// = what the caller asked for (`Invocation::canonical()`, never the writes): the same step key with another request is
    /// `step-reused`, not a repetition.
    fn handle(
        &self,
        cx: &Context,
        step: Option<&(String, String)>,
        request: &[u8],
    ) -> Result<BoardRepo, Refusal> {
        let Caller::Connection { system_id, .. } = &cx.caller else {
            return Err(Refusal::forbidden("no-connection"));
        };
        let claimed = &cx.claimed;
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

impl ModuleCore for BoardCore {
    fn level(&self) -> u32 {
        LEVEL
    }

    fn provider(&self) -> &str {
        PROVIDER
    }

    fn rules(&self) -> &dyn RightsRules {
        &self.rules
    }

    async fn page(&self, cx: &Context, q: PageQuery) -> Result<Page, Refusal> {
        let repo = self.handle(cx, None, &[])?;
        let skip = offset_of(q.cursor.as_bytes()).map_err(|e| refusal_of_error(&e))?;
        let asker = Asker {
            cards: &self.cards,
            who: cx,
            rules: &self.rules,
        };
        let data = page_data(&repo, asker, &q.form, &q.scope, skip, q.limit)
            .await
            .map_err(|e| refusal_of_error(&e))?;
        let mut page = Page::default();
        page.records = data
            .rows
            .iter()
            .map(|row| {
                let mut view = RecordView::default();
                view.id.clone_from(&row.id);
                view.may = data.on_record.iter().map(|c| (*c).to_owned()).collect();
                view.values = row.values.iter().map(|(p, t)| Value::new(p, t)).collect();
                view
            })
            .collect();
        page.total = Some(data.total as u64);
        page.may = data.on_set.iter().map(|c| (*c).to_owned()).collect();
        if data.end < data.total {
            page.next = data.end.to_string();
        }
        Ok(page)
    }

    async fn blob(&self, _cx: &Context, _record: &str, _field: &str) -> Result<Blob, Refusal> {
        Err(refusal_of(&problem(
            UNSUPPORTED,
            "this module has no image or file field",
            501,
        )))
    }

    async fn apply(&self, cx: &Context, c: Invocation) -> Result<Applied, Refusal> {
        let plain = |p: Box<fs_rpc::Problem>| refusal_of(&p);
        let expect = parse_expect(c.expect.as_deref().unwrap_or("")).map_err(plain)?;
        let step = match &c.step {
            Some(s) => parse_step(&s.run, &s.step).map_err(plain)?,
            None => None,
        };
        let Some(handler) = command(&c.command) else {
            let why = format!("no command {:?}", c.command);
            return Err(refusal_of(&problem(UNKNOWN_COMMAND, why, 404)));
        };
        let repo = self.handle(cx, step.as_ref(), &c.canonical())?;
        let args = pairs(&c.args);
        let args: &Pairs = &args;
        let record = c.record.unwrap_or_default();
        let asker = Asker {
            cards: &self.cards,
            who: cx,
            rules: &self.rules,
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

    async fn revert(&self, cx: &Context, change: &str, step: StepRef) -> Result<Applied, Refusal> {
        let unknown = || refusal_of(&problem(UNKNOWN_CHANGE, "no such change", 404));
        let id = uuid::Uuid::parse_str(change)
            .ok()
            .and_then(|u| ActivityId::from_uuid(u).ok())
            .ok_or_else(unknown)?;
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

    async fn changes(&self, cx: &Context, q: ChangesQuery) -> Result<ChangePage, Refusal> {
        let repo = self.handle(cx, None, &[])?;
        let origin = Origin::new(
            &cx.claimed.program,
            &cx.claimed.instance,
            &cx.claimed.device,
        );
        let skip = offset_of(q.cursor.as_bytes()).map_err(|e| refusal_of_error(&e))?;
        let window = (skip, limit_of(q.limit));
        let (list, more) = changes_page(&repo, &origin, &q.scope, &q.run, window)
            .await
            .map_err(|e| refusal_of_error(&e))?;
        let mut page = ChangePage::default();
        for a in &list {
            let mut change = change_ref(a, &seen(&repo, a).await);
            if !q.scope.is_empty() {
                // the scope of the query is the board id `resolve_scope` gave
                change = change.in_scopes(scopes_of(a));
            }
            page.changes.push(change);
        }
        if more {
            page.next = (skip + list.len()).to_string();
        }
        Ok(page)
    }

    /// # Panics
    /// Outside a `LocalSet`: the pump of the store is a local task (`tokio::task::spawn_local`). `Guarded::new` calls this, so build the
    /// wrapper inside the `LocalSet` of the program.
    fn feed(&self, sink: ChangeFeed) {
        // the wrapper registered `on_feed_break` before `feed` (the contract)
        let broke = self.broke.borrow().clone();
        let lost = move |loss: FeedLoss| {
            if let Some(b) = &broke {
                b(loss);
            }
        };
        let Ok(rx) = self.repo.subscribe_changes() else {
            lost(FeedLoss::Closed);
            return;
        };
        let task = pump(self.repo.clone(), rx, sink, lost);
        self.feeds.borrow_mut().push(task);
    }

    fn on_feed_break(&self, sink: FeedBreak) {
        *self.broke.borrow_mut() = Some(Rc::new(sink));
    }

    /// Pattern: Repository (lookup by key); the id or the name of a board becomes the id of the board, so a subscription survives a rename.
    async fn resolve_scope(
        &self,
        cx: &Context,
        _form: &str,
        scope: &str,
    ) -> Result<String, Refusal> {
        if scope.is_empty() {
            return Ok(String::new());
        }
        // `boards` is the scope of the board list, not one board
        if scope == crate::pages::BOARDS || scope.starts_with(crate::pages::COLUMNS) {
            return Ok(String::new());
        }
        let repo = self.handle(cx, None, &[])?;
        let boards = boards_for(&repo, &self.rules, cx)
            .await
            .map_err(|e| refusal_of_error(&rpc_error(e)))?;
        // 404 for a name that is no board (409 for a name two boards have): never passed through
        board_named(&boards, scope)
            .map(|b| b.id.to_string())
            .map_err(|p| refusal_of(&p))
    }

    fn follows(&self, cx: &Context, form: &str, scope: &str) -> Result<Follow, Refusal> {
        if !self.rules.allows(cx, Act::See) {
            return Err(Refusal::forbidden("not-owner"));
        }
        if !form.is_empty() && !serves_cards(form) {
            return Err(refusal_of(&problem(UNKNOWN_FORM, unknown_form_why(), 404)));
        }
        // `scope` is the id `resolve_scope` returned (empty = all)
        Ok(Follow::in_scope(scope))
    }
}
