//! What a board does with its lanes: read them as objects, add, rename, move, remove.
//!
//! Pattern: Tell, don't ask — the board is told what is wanted and answers yes or the reason (`LaneRefusal`); the rules of
//! the cards of a lane stand in its [`Membership`], not here. Strangler Fig: the lanes stored the old way (`Board::lanes`, the
//! axis to the values) are read as lanes of the kind `by-field`; the new lanes are stored in `Board::lane_objects`.

use fs_objects::ObjectId;

use super::lane_membership::{kind_named, projection};
use super::{Board, Lane, LaneName, LaneRef, LaneRefusal, StoredLane};

/// Where a lane goes: next to another lane, never by a number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Neighbour {
    /// Right behind this lane.
    After(LaneRef),
    /// Right before this lane.
    Before(LaneRef),
}

impl Board {
    /// The lanes of the board as objects: the stored ones in their order, then the ones the old axes (`Board::lanes`) stand for,
    /// each named by its value as before. A stored lane of a kind this version does not know is left out.
    pub fn lanes_of(&self, board: ObjectId) -> Vec<Lane> {
        let stored = self.lane_objects.iter().filter_map(|s| s.open(board, 0));
        let old = self.lanes.iter().flat_map(|(axis, values)| {
            values.iter().map(move |value| Lane {
                reference: LaneRef::projected(axis, value),
                board,
                name: LaneName::shown(value),
                order: 0,
                membership: projection(axis, value),
            })
        });
        let mut all: Vec<Lane> = stored.chain(old).collect();
        for (at, lane) in all.iter_mut().enumerate() {
            lane.order = at;
        }
        all
    }

    /// What is wrong with the stored lanes, if anything: an identity twice, a kind that is not known.
    pub(super) fn lane_problem(&self) -> Option<String> {
        let mut seen = std::collections::BTreeSet::new();
        for lane in &self.lane_objects {
            if !seen.insert(&lane.id) {
                return Some(format!("the lane {:?} exists twice", lane.id.as_str()));
            }
            if kind_named(&lane.membership).is_none() {
                return Some(LaneRefusal::UnknownKind(lane.membership.clone()).to_string());
            }
        }
        None
    }

    /// Whether any lane, stored or projected, has this identity.
    fn lane_exists(&self, id: &LaneRef) -> bool {
        self.lane_objects.iter().any(|l| &l.id == id)
            || self
                .lanes
                .iter()
                .any(|(axis, vs)| vs.iter().any(|v| &LaneRef::projected(axis, v) == id))
    }

    /// The place in `lane_objects` of the lane `id`, or the reason there is none (a projection is named as one).
    fn stored_at(&self, id: &LaneRef) -> Result<usize, LaneRefusal> {
        match self.lane_objects.iter().position(|l| &l.id == id) {
            Some(at) => Ok(at),
            None if self.lane_exists(id) => Err(LaneRefusal::Projection(id.clone())),
            None => Err(LaneRefusal::Unknown(id.clone())),
        }
    }

    /// `lane.add`: a lane of the kind `manual` with this identity and name, at the end or next to `at`.
    ///
    /// # Errors
    /// The identity is taken, or `at` names no stored lane.
    pub fn add_lane(
        &mut self,
        id: LaneRef,
        name: LaneName,
        at: Option<&Neighbour>,
    ) -> Result<(), LaneRefusal> {
        self.placement().lanes()?;
        if self.lane_exists(&id) {
            return Err(LaneRefusal::Taken(id));
        }
        let place = match at {
            None => self.lane_objects.len(),
            Some(n) => self.place_next_to(n, &id)?,
        };
        self.lane_objects
            .insert(place, StoredLane::manual(id, name));
        Ok(())
    }

    /// `lane.rename`: the name changes, the identity and the cards stay.
    ///
    /// # Errors
    /// No stored lane has this identity.
    pub fn rename_lane(&mut self, id: &LaneRef, name: LaneName) -> Result<(), LaneRefusal> {
        self.placement().lanes()?;
        let at = self.stored_at(id)?;
        self.lane_objects[at].name = name;
        Ok(())
    }

    /// `lane.move`: the lane goes next to another one; its identity stays.
    ///
    /// # Errors
    /// No stored lane has this identity, or the neighbour is none or the lane itself.
    pub fn move_lane(&mut self, id: &LaneRef, to: &Neighbour) -> Result<(), LaneRefusal> {
        self.placement().lanes()?;
        let from = self.stored_at(id)?;
        let lane = self.lane_objects.remove(from);
        match self.place_next_to(to, id) {
            Ok(place) => {
                self.lane_objects.insert(place, lane);
                Ok(())
            }
            Err(refusal) => {
                self.lane_objects.insert(from, lane);
                Err(refusal)
            }
        }
    }

    /// The place in `lane_objects` next to `to` for the lane `id` (which must not be in the list now).
    fn place_next_to(&self, to: &Neighbour, id: &LaneRef) -> Result<usize, LaneRefusal> {
        let (Neighbour::After(other) | Neighbour::Before(other)) = to;
        if other == id {
            return Err(LaneRefusal::SameLane(id.clone()));
        }
        let at = self.stored_at(other)?;
        Ok(match to {
            Neighbour::After(_) => at + 1,
            Neighbour::Before(_) => at,
        })
    }

    /// `lane.remove`: the lane goes; the cards it holds by itself move to `target`. A lane with cards and no target is refused and
    /// nothing is lost.
    ///
    /// # Errors
    /// No stored lane has this identity, the lane holds cards and `target` is none, or `target` is the lane itself, is unknown
    /// or cannot take cards.
    pub fn remove_lane(
        &mut self,
        id: &LaneRef,
        target: Option<&LaneRef>,
    ) -> Result<(), LaneRefusal> {
        self.placement().lanes()?;
        let at = self.stored_at(id)?;
        let target_at = match target {
            None => None,
            Some(t) if t == id => return Err(LaneRefusal::SameLane(id.clone())),
            Some(t) => Some(self.stored_at(t)?),
        };
        let items = self.lane_objects[at].membership_of()?.items();
        self.check_no_step_points_at(id)?;
        if !items.is_empty() {
            let items_count = items.len();
            let Some(target_at) = target_at else {
                return Err(LaneRefusal::NeedsTarget {
                    lane: id.clone(),
                    items: items_count,
                });
            };
            let stored = &mut self.lane_objects[target_at];
            let mut into = stored.membership_of()?;
            if !into.take_in(&items) {
                return Err(LaneRefusal::TargetCannotTake(stored.id.clone()));
            }
            stored.data = into.data();
        }
        self.lane_objects.remove(at);
        Ok(())
    }

    /// The ONE place where `lane.remove` refuses a lane that workflow steps still point at (`step.lane`, LN-3). Steps that point
    /// at a lane do not exist yet, so nothing is refused here today; LN-3 adds the refusal (naming the steps) in this function.
    #[allow(clippy::unused_self, clippy::unnecessary_wraps)] // LN-3 reads the board's steps and can refuse
    fn check_no_step_points_at(&self, _lane: &LaneRef) -> Result<(), LaneRefusal> {
        Ok(())
    }

    /// Put the card `card` into the manual lane `id`, out of every other manual lane (a card is in one manual lane).
    ///
    /// # Errors
    /// No stored lane has this identity, or the lane cannot hold cards by itself.
    pub fn assign_to_lane(&mut self, id: &LaneRef, card: &str) -> Result<(), LaneRefusal> {
        self.placement().lanes()?;
        let at = self.stored_at(id)?;
        let mut into = self.lane_objects[at].membership_of()?;
        if !into.take_in(&[card.to_owned()]) {
            return Err(LaneRefusal::TargetCannotTake(id.clone()));
        }
        for lane in &mut self.lane_objects {
            if lane.membership == super::lane_membership::MANUAL {
                lane.data.retain(|c| c != card);
            }
        }
        self.lane_objects[at].data = into.data();
        Ok(())
    }
}
