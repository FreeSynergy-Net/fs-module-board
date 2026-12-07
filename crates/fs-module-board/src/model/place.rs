//! The hand order of the cards of a board: one place per card (column and rank key), never a list per column.
//!
//! Pattern: Value object + pure functions over `Board`. A place is a field of the board (a card = one field), so two people who move
//! different cards merge field by field. The key is text made by `fs-lib-rank` (fractional index): a card put between two neighbours gets
//! a key between theirs and no other card is written. Reading sorts by `(key, id)`; two equal keys are decided by the id, there is
//! no renumbering. The cards that were never placed stand after the placed ones, by their `value` (see `Board::layout`).

use std::collections::{BTreeMap, BTreeSet};

use fs_lib_rank::Key;
use serde::{Deserialize, Serialize};

use super::{Board, Layout};

/// Where one card stands: its column and its rank key (text form of `fs_lib_rank::Key`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    /// The column id.
    pub column: String,
    /// The rank key as text; sorts like the key.
    pub key: String,
    /// How often this card was moved by hand (0: it was only given the place it already had). A move always raises it, also one
    /// that changes no position, so the change of a move says which card it is about (`Board::moved_since`).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub moves: u64,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // the signature serde asks for
fn is_zero(n: &u64) -> bool {
    *n == 0
}

fn key_of(place: &Place) -> Result<Key, String> {
    Key::from_text(&place.key).map_err(|e| e.to_string())
}

/// The key between two neighbours; if they are equal (two writers, no room between them) after the lower one.
fn between(lower: Option<&Key>, upper: Option<&Key>) -> Key {
    Key::place(lower, upper)
        .unwrap_or_else(|_| Key::after(lower.expect("a failed place has a lower key")))
}

impl Board {
    /// The placed cards per column, top to bottom (sorted by `(key, id)`); derived from `place`.
    pub fn order(&self) -> BTreeMap<String, Vec<String>> {
        let mut sorted: Vec<(&Place, &String)> = self.place.iter().map(|(u, p)| (p, u)).collect();
        sorted.sort_by(|a, b| (&a.0.key, a.1).cmp(&(&b.0.key, b.1)));
        let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for (place, id) in sorted {
            out.entry(place.column.clone())
                .or_default()
                .push(id.clone());
        }
        out
    }

    /// [`Board::set_order_seen`] for somebody who sees every card.
    ///
    /// # Errors
    /// A card is placed more than once, or in a column that does not exist.
    pub fn set_order(&mut self, order: &BTreeMap<String, Vec<String>>) -> Result<(), String> {
        let mut seen: BTreeSet<String> = self.place.keys().cloned().collect();
        seen.extend(order.values().flatten().cloned());
        self.set_order_seen(order, &seen)
    }

    /// Replace the places of the cards in `seen` by this order (a card per column, top to bottom). The place of every other card
    /// stays; only a column that is gone takes its places with it (the caller decides who may remove a column). Unchanged if it
    /// is the order already stored, so a client that writes back what it read does not rewrite any key.
    ///
    /// # Errors
    /// A card is placed more than once, is not in `seen`, or stands in a column that does not exist.
    pub fn set_order_seen(
        &mut self,
        order: &BTreeMap<String, Vec<String>>,
        seen: &BTreeSet<String>,
    ) -> Result<(), String> {
        let mut twice = BTreeSet::new();
        for (column, cards) in order {
            self.check_column(column)?;
            for id in cards {
                if !twice.insert(id.as_str()) {
                    return Err(format!("the card {id:?} is placed more than once"));
                }
                if !seen.contains(id) {
                    return Err(format!("no card {id:?}"));
                }
            }
        }
        let columns = &self.columns;
        self.place
            .retain(|_, p| columns.iter().any(|c| c.id == p.column));
        if *order == self.order_of(seen) {
            return Ok(());
        }
        self.place.retain(|id, _| !seen.contains(id));
        for (column, cards) in order {
            let mut last: Option<Key> = None;
            for id in cards {
                let key = last.as_ref().map_or_else(Key::first, Key::after);
                let place = Place {
                    column: column.clone(),
                    key: key.to_text(),
                    moves: 0,
                };
                last = Some(key);
                self.place.insert(id.clone(), place);
            }
        }
        Ok(())
    }

    /// [`Board::order`] with the cards in `seen` only; a column without one of them is left out.
    pub fn order_of(&self, seen: &BTreeSet<String>) -> BTreeMap<String, Vec<String>> {
        let mut order = self.order();
        for cards in order.values_mut() {
            cards.retain(|id| seen.contains(id));
        }
        order.retain(|_, cards| !cards.is_empty());
        order
    }

    /// Put the card `id` into `column` at `index` among the cards PLACED in that column (end if `None` or too large), taking it out of
    /// any other place. The object of the card is not changed, and a full column does not refuse the card.
    ///
    /// # Errors
    /// The column does not exist, or a stored key is not a key.
    pub fn move_card(
        &mut self,
        id: &str,
        column: &str,
        index: Option<usize>,
    ) -> Result<(), String> {
        self.check_column(column)?;
        let moves = self.place.remove(id).map_or(0, |p| p.moves) + 1;
        let cards = self.order().remove(column).unwrap_or_default();
        let at = index.map_or(cards.len(), |i| i.min(cards.len()));
        let key_at = |i: usize| -> Result<Option<Key>, String> {
            cards.get(i).map(|u| key_of(&self.place[u])).transpose()
        };
        let lower = at.checked_sub(1).map_or(Ok(None), key_at)?;
        let upper = key_at(at)?;
        let key = between(lower.as_ref(), upper.as_ref()).to_text();
        self.place.insert(
            id.to_owned(),
            Place {
                column: column.to_owned(),
                key,
                moves,
            },
        );
        Ok(())
    }

    /// Put the card `id` into `column` between the neighbours it was dropped between, as the `layout` shows the column (the cards that
    /// were never placed count too). `after` is the card it comes right behind, `before` the card it comes right before; `None` = no
    /// card on that side. If something moved in between, `after` is the anchor (right behind it), else `before`, else the end: nothing is
    /// refused and nothing is lost. Cards that stand before the place without a place of their own are given one (where they stand now),
    /// so nothing moves on the screen; the cards behind it keep following their `value`.
    ///
    /// # Errors
    /// The column does not exist, or a stored key is not a key.
    pub fn place_card(
        &mut self,
        layout: &Layout,
        id: &str,
        column: &str,
        after: Option<&str>,
        before: Option<&str>,
    ) -> Result<(), String> {
        self.check_column(column)?;
        let shown: Vec<&String> = layout
            .columns
            .iter()
            .find(|c| c.column.id == column)
            .map(|c| c.cards.iter().filter(|u| *u != id).collect())
            .unwrap_or_default();
        let at = Self::anchor(&shown, after, before);
        // No other place is removed: `layout` is what ONE asker sees, a card missing in it may be hidden from them.
        let moves = self.place.remove(id).map_or(0, |p| p.moves) + 1;
        let mut lower: Option<Key> = None;
        for card in &shown[..at] {
            let key = if let Some(p) = self.place.get(*card) {
                key_of(p)?
            } else {
                let key = between(lower.as_ref(), None);
                let place = Place {
                    column: column.to_owned(),
                    key: key.to_text(),
                    moves: 0,
                };
                self.place.insert((*card).clone(), place);
                key
            };
            lower = Some(key);
        }
        let upper = shown
            .get(at)
            .and_then(|u| self.place.get(*u))
            .map(key_of)
            .transpose()?;
        let key = between(lower.as_ref(), upper.as_ref()).to_text();
        self.place.insert(
            id.to_owned(),
            Place {
                column: column.to_owned(),
                key,
                moves,
            },
        );
        Ok(())
    }

    /// The one card that was moved by hand between `before` and `self`; `None` if no card (or more than one) was.
    pub fn moved_since(&self, before: &Board) -> Option<&String> {
        let mut moved = self.place.iter().filter(|(id, now)| {
            let then = before.place.get(*id).map_or(0, |p| p.moves);
            now.moves > then
        });
        match (moved.next(), moved.next()) {
            (Some((id, _)), None) => Some(id),
            _ => None,
        }
    }

    fn anchor(shown: &[&String], after: Option<&str>, before: Option<&str>) -> usize {
        let pos = |wanted: Option<&str>| wanted.and_then(|w| shown.iter().position(|u| *u == w));
        pos(after)
            .map(|p| p + 1)
            .or_else(|| pos(before))
            .unwrap_or(shown.len())
    }

    fn check_column(&self, column: &str) -> Result<(), String> {
        if self.columns.iter().any(|c| c.id == column) {
            Ok(())
        } else {
            Err(format!("no column {column:?}"))
        }
    }
}
