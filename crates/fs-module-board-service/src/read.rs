//! The reading half of the board module: pages, changes, the feed and the scopes. It changes nothing.
//!
//! Pattern: Strategy (`ModuleRead`) - the wrapper asks it; rights are NOT asked here (`rules.rs`), except which feed one follows.

#![allow(clippy::result_large_err)] // `Refusal` is the one refusal type of the contract

use std::rc::Rc;

use fs_interfaces::module::{
    Blob, ChangeFeed, ChangePage, ChangesQuery, Context, Declaration, FeedBreak, FeedLoss, Follow,
    ModuleRead, Page, PageQuery, RecordView, Refusal, RightsRules, Value,
};
use fs_objects::Origin;

use crate::changes::{changes_page, scopes_of, seen};
use crate::commands::{Asker, board_named};
use crate::core::BoardCore;
use crate::core_conv::{change_ref, refusal_of, refusal_of_error};
use crate::errors::{UNKNOWN_FORM, UNSUPPORTED, problem, rpc_error};
use crate::feed::pump;
use crate::forms::{LEVEL, PROVIDER, limit_of, offset_of, serves_cards, unknown_form_why};
use crate::pages::{boards_for, page_data};
use crate::rules::Act;

impl ModuleRead for BoardCore {
    fn level(&self) -> u32 {
        LEVEL
    }

    fn provider(&self) -> &str {
        PROVIDER
    }

    fn declared(&self) -> &Declaration {
        &self.declared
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
            underway: &self.underway,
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

    async fn changes(&self, cx: &Context, q: ChangesQuery) -> Result<ChangePage, Refusal> {
        let repo = self.handle(cx, None, &[])?;
        let origin = Origin::new(
            &cx.claimed().program,
            &cx.claimed().instance,
            &cx.claimed().device,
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
        let own_scope = [
            crate::lanes::LANES,
            crate::placement_rows::CONNECTORS,
            crate::placement_rows::PLACES,
        ];
        if scope == crate::pages::BOARDS || own_scope.iter().any(|p| scope.starts_with(p)) {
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
