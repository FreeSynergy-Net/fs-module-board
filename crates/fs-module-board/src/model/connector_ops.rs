//! What a board does with its connectors: add, edit, remove, and read them as one asker sees them.
//!
//! Pattern: Tell, don't ask — the board is told what is wanted and answers yes or the reason (`ConnectorRefusal`). Only `remove`
//! deletes a connector; a card that leaves the board leaves its connectors behind as dangling ones.

use std::collections::BTreeSet;

use super::connector::{End, StyleName};
use super::{Board, Connector, ConnectorId, ConnectorRefusal, ConnectorView};

/// What `board.connector.edit` changes; what is `None` stays.
#[derive(Clone, Debug, Default)]
pub struct ConnectorChange {
    /// The new start card.
    pub from: Option<String>,
    /// The new end card.
    pub to: Option<String>,
    /// The new label.
    pub label: Option<String>,
    /// The new style.
    pub style: Option<StyleName>,
}

impl Board {
    /// `board.connector.add`: a new connector.
    ///
    /// # Errors
    /// The identity is taken.
    pub fn add_connector(
        &mut self,
        id: ConnectorId,
        connector: Connector,
    ) -> Result<(), ConnectorRefusal> {
        if self.connectors.contains_key(&id) {
            return Err(ConnectorRefusal::Taken(id));
        }
        self.connectors.insert(id, connector);
        Ok(())
    }

    /// `board.connector.edit`: change what `change` names; the connector is written as ONE field.
    ///
    /// # Errors
    /// No connector has this identity, or the result is no connector.
    pub fn edit_connector(
        &mut self,
        id: &ConnectorId,
        change: ConnectorChange,
    ) -> Result<(), ConnectorRefusal> {
        let old = self
            .connectors
            .get(id)
            .ok_or_else(|| ConnectorRefusal::Unknown(id.clone()))?;
        let new = Connector::new(
            change.from.as_deref().unwrap_or(&old.from),
            change.to.as_deref().unwrap_or(&old.to),
            change.label.as_deref().unwrap_or(&old.label),
            change.style.unwrap_or_else(|| old.style.clone()),
        )?;
        self.connectors.insert(id.clone(), new);
        Ok(())
    }

    /// `board.connector.remove`: the one way a connector goes.
    ///
    /// # Errors
    /// No connector has this identity.
    pub fn remove_connector(&mut self, id: &ConnectorId) -> Result<(), ConnectorRefusal> {
        self.connectors
            .remove(id)
            .map(|_| ())
            .ok_or_else(|| ConnectorRefusal::Unknown(id.clone()))
    }

    /// The connectors as an asker reads them. `on_board` are the cards that are on the board for anybody, `seen` those the asker may
    /// see now, `known` those the asker was shown before (so it may know the id of one that has left). An end the asker may not see
    /// is [`End::Hidden`] (no id); an end that is on no list dangles: [`End::Gone`] with its id only if the asker `known` it, else
    /// [`End::Vanished`] without any id (a card the asker never saw must not tell its id by leaving). Derived here, never stored,
    /// nothing is deleted.
    pub fn connectors_seen(
        &self,
        on_board: &BTreeSet<String>,
        seen: &BTreeSet<String>,
        known: &BTreeSet<String>,
    ) -> Vec<ConnectorView> {
        let end = |card: &String| {
            if seen.contains(card) {
                End::Card(card.clone())
            } else if on_board.contains(card) {
                End::Hidden
            } else if known.contains(card) {
                End::Gone(card.clone())
            } else {
                End::Vanished
            }
        };
        self.connectors
            .iter()
            .map(|(id, c)| ConnectorView {
                id: id.clone(),
                from: end(&c.from),
                to: end(&c.to),
                label: c.label.clone(),
                style: c.style.clone(),
            })
            .collect()
    }
}
