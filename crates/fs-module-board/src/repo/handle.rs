//! [`BoardRepo`]: the handle on the object store.
//!
//! Pattern: Repository + Facade — hides the object store and the envelope rules behind [`Boards`](crate::Boards). Its
//! collaborators are injected as the two narrowest store traits (`ObjectRepository`, `ObjectQuery`).

use std::sync::Arc;

use fs_objects::traits::{ObjectQuery, ObjectRepository};
use fs_objects::{By, Origin, PersonRef, Store};

use super::backend::StoreAdapter;
use crate::error::{Error, Result};

/// Boards over an object store. Cheap to clone; clones share the write turn.
#[derive(Clone)]
pub struct BoardRepo {
    /// The whole store, for the history (undo, changes, feed); none over the narrow traits.
    pub(super) store: Option<Arc<dyn Store>>,
    pub(super) objects: Arc<dyn ObjectRepository>,
    pub(super) queries: Arc<dyn ObjectQuery>,
    /// Who writes, for whom, from where and in which step: every write of this handle goes through it (`write_by`).
    pub(super) by: By,
    /// The command that writes through this handle; noted with every unit (see `command_note.rs`).
    pub(super) command: Option<Arc<str>>,
    /// Set for sample data: every write is refused with this text (nothing is written).
    pub(super) read_only: Option<Arc<str>>,
    pub(super) instance: String,
    /// One write flow at a time: each reads, decides and writes, and a backend may yield in between.
    pub(super) writes: Arc<tokio::sync::Mutex<()>>,
}

impl BoardRepo {
    /// Boards over a whole [`Store`]. `actor` is the IRI of the acting person / program (written to the log), `owner` the
    /// owner of the store.
    pub fn new(store: Arc<dyn Store>, actor: impl Into<String>, owner: PersonRef) -> Self {
        let adapter = Arc::new(StoreAdapter(store.clone()));
        Self {
            store: Some(store),
            ..Self::with_backend(adapter.clone(), adapter, actor, owner)
        }
    }

    /// Boards over the narrow store traits only (a remote or fake backend can supply them).
    pub fn with_backend(
        objects: Arc<dyn ObjectRepository>,
        queries: Arc<dyn ObjectQuery>,
        actor: impl Into<String>,
        owner: PersonRef,
    ) -> Self {
        Self {
            store: None,
            objects,
            queries,
            by: By::new(actor, owner),
            command: None,
            read_only: None,
            instance: "local.invalid".into(),
            writes: Arc::default(),
        }
    }

    /// The owner of the store (the person the written objects belong to).
    #[must_use]
    pub fn owner(&self) -> &PersonRef {
        &self.by.owner
    }

    /// The same boards written as another actor; the store and the write turn stay shared.
    #[must_use]
    pub fn as_actor(&self, actor: impl Into<String>) -> Self {
        let mut by = self.by.clone();
        by.actor = actor.into();
        Self { by, ..self.clone() }
    }

    /// The same boards, written from `origin` (program, instance, device); the person stays.
    #[must_use]
    pub fn with_origin(&self, origin: Origin) -> Self {
        let mut by = self.by.clone();
        by.origin = origin;
        Self { by, ..self.clone() }
    }

    /// Pattern: Idempotent Receiver with Request Fingerprint over `By::step_for` — the same boards, written as the step `step`
    /// of the run `run`, asked by `request`. The same pair with the same request acts once.
    #[must_use]
    pub fn with_step_for(&self, run: &str, step: &str, request: &[u8]) -> Self {
        Self {
            by: self.by.clone().step_for(run, step, request),
            ..self.clone()
        }
    }

    /// Refuse every write of this handle (and its clones) with `reason`: for sample data.
    #[must_use]
    pub fn with_read_only(mut self, reason: &str) -> Self {
        self.read_only = Some(reason.into());
        self
    }

    /// Instance domain for IRIs `https://<instance>/boards/<id>` (ADR 0027).
    #[must_use]
    pub fn with_instance(mut self, instance: impl Into<String>) -> Self {
        self.instance = instance.into();
        self
    }

    /// `Err` with the reason when this handle is read only.
    pub(super) fn check_writable(&self) -> Result<()> {
        match &self.read_only {
            Some(reason) => Err(Error::Rejected(reason.to_string())),
            None => Ok(()),
        }
    }
}
