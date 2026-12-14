//! Which cards stand in a lane: the membership kinds.
//!
//! Pattern: Strategy + Registry — one object per kind behind [`Membership`]; a new kind is a new object and one line of
//! [`KINDS`], nothing else branches on the kind. `manual`: the cards named at the lane. `by-field`: the cards whose field has
//! the value of the lane (the old projection, the adapter of today's `Board::lanes`).

use std::fmt::Debug;

/// Pattern: Strategy — how one lane decides which cards are in it.
pub trait Membership: Debug {
    /// The name of the kind as stored.
    fn kind(&self) -> &'static str;
    /// Whether the card `card`, whose field now has `value`, stands in the lane.
    fn holds(&self, card: &str, value: &str) -> bool;
    /// The cards the lane holds by itself (named at the lane); a projection holds none, its cards stand where their field says.
    fn items(&self) -> Vec<String>;
    /// Take cards in. `false`: this kind cannot hold cards by itself (nothing was taken).
    fn take_in(&mut self, items: &[String]) -> bool;
    /// Whether the lane is a projection of a field: its identity and name come from stored values, so no command changes it.
    fn is_projection(&self) -> bool;
    /// What is stored besides the kind.
    fn data(&self) -> Vec<String>;
}

/// Pattern: Factory Method — makes the [`Membership`] of one kind from what was stored.
pub trait MembershipKind: Sync {
    /// The name of the kind as stored.
    fn name(&self) -> &'static str;
    /// The membership of this kind with the stored `data`.
    fn open(&self, data: &[String]) -> Box<dyn Membership>;
}

/// The cards named at the lane.
#[derive(Debug, Default)]
struct Manual {
    members: Vec<String>,
}

impl Membership for Manual {
    fn kind(&self) -> &'static str {
        MANUAL
    }

    fn holds(&self, card: &str, _value: &str) -> bool {
        self.members.iter().any(|m| m == card)
    }

    fn items(&self) -> Vec<String> {
        self.members.clone()
    }

    fn take_in(&mut self, items: &[String]) -> bool {
        for item in items {
            if !self.members.contains(item) {
                self.members.push(item.clone());
            }
        }
        true
    }

    fn is_projection(&self) -> bool {
        false
    }

    fn data(&self) -> Vec<String> {
        self.members.clone()
    }
}

struct ManualKind;

impl MembershipKind for ManualKind {
    fn name(&self) -> &'static str {
        MANUAL
    }

    fn open(&self, data: &[String]) -> Box<dyn Membership> {
        Box::new(Manual {
            members: data.to_vec(),
        })
    }
}

/// The cards whose field (the `axis` of `Board::lanes`) has this value.
#[derive(Debug)]
struct ByField {
    axis: String,
    value: String,
}

impl Membership for ByField {
    fn kind(&self) -> &'static str {
        BY_FIELD
    }

    fn holds(&self, _card: &str, value: &str) -> bool {
        self.value == value
    }

    fn items(&self) -> Vec<String> {
        Vec::new()
    }

    fn take_in(&mut self, _items: &[String]) -> bool {
        false
    }

    fn is_projection(&self) -> bool {
        true
    }

    fn data(&self) -> Vec<String> {
        vec![self.axis.clone(), self.value.clone()]
    }
}

struct ByFieldKind;

impl MembershipKind for ByFieldKind {
    fn name(&self) -> &'static str {
        BY_FIELD
    }

    fn open(&self, data: &[String]) -> Box<dyn Membership> {
        let at = |i: usize| data.get(i).cloned().unwrap_or_default();
        Box::new(ByField {
            axis: at(0),
            value: at(1),
        })
    }
}

/// The kind of a lane that holds the cards named at it.
pub const MANUAL: &str = "manual";
/// The kind of a lane that is the projection over a field value.
pub const BY_FIELD: &str = "by-field";

/// The ONE table of the kinds.
const KINDS: [&dyn MembershipKind; 2] = [&ManualKind, &ByFieldKind];

/// The kind with this name.
pub fn kind_named(name: &str) -> Option<&'static dyn MembershipKind> {
    KINDS.into_iter().find(|k| k.name() == name)
}

/// The lane of the stored axis `axis` for the value `value`: what an old board holds in `Board::lanes`.
pub(super) fn projection(axis: &str, value: &str) -> Box<dyn Membership> {
    Box::new(ByField {
        axis: axis.to_owned(),
        value: value.to_owned(),
    })
}
