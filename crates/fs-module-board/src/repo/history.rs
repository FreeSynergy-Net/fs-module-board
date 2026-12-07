//! The history of the stored boards: the changes, taking one back, and the stream of new ones.
//!
//! Pattern: Compensating Transaction (`revert_change`) + Observer (`subscribe_changes`) over the change log of the store.

use fs_objects::{Activity, ActivityFilter, ActivityId, ChangeFilter, Outcome, Store};
use tokio::sync::broadcast;

use super::handle::BoardRepo;
use crate::error::{Error, Result};

impl BoardRepo {
    fn whole_store(&self) -> Result<&dyn Store> {
        self.store
            .as_deref()
            .ok_or_else(|| Error::Conflict("this handle has no whole store behind it".into()))
    }

    /// Take back the unit `change` as one new unit, with the origin and step of this handle.
    pub async fn revert_change(&self, change: ActivityId) -> Result<Outcome> {
        self.check_writable()?;
        Ok(self.whole_store()?.revert_by(change, &self.by).await?)
    }

    /// The heads of the units of change that match `filter`, ascending.
    pub async fn changes_of(&self, filter: &ChangeFilter) -> Result<Vec<Activity>> {
        Ok(self.whole_store()?.changes_by(filter).await?)
    }

    /// The log entry with this id (a change that is gone is told apart from one that never was).
    pub async fn activity_of(&self, id: ActivityId) -> Result<Option<Activity>> {
        let before = uuid::Uuid::from_u128(id.as_uuid().as_u128().saturating_sub(1));
        let filter = ActivityFilter {
            after: ActivityId::from_uuid(before).ok(),
            limit: Some(1),
            ..ActivityFilter::default()
        };
        let found = self.whole_store()?.activities(&filter).await?;
        Ok(found.into_iter().find(|a| a.id == id))
    }

    /// Every committed activity of the store, after its commit; a slow receiver gets `Lagged`.
    pub fn subscribe_changes(&self) -> Result<broadcast::Receiver<Activity>> {
        Ok(self.whole_store()?.subscribe())
    }
}
