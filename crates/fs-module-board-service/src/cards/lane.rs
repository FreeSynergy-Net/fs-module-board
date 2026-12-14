//! The column source `lane`: the lanes of a board (`manual` and `by-field`) as columns.
//!
//! Pattern: Strategy (`ColumnSource`) over an Adapter — the lane objects of the board (`Board::lanes_of`) are shown as
//! [`Column`]s; which cards stand in a lane is asked of its [`Membership`], never decided here. `ListColumns` is not touched.

use fs_interfaces::board::{Column, ColumnAsk, ColumnSource};
use fs_interfaces::object::{Keyed, Reply};
use fs_module_board::model::{Board, Card, LaneRef, LaneRefusal, Membership};
use fs_objects::ObjectId;

use super::list::ListColumns;

/// One lane, as the source keeps it.
#[derive(Debug)]
struct Entry {
    id: LaneRef,
    column: Column,
    membership: Box<dyn Membership>,
}

/// The lanes of one board as columns.
#[derive(Debug)]
pub(crate) struct LaneColumns {
    lanes: Vec<Entry>,
}

impl LaneColumns {
    /// The lanes of `board`, in the order shown.
    pub(crate) fn of(board: &Board) -> Self {
        let lanes = board.lanes_of(ObjectId::new()).into_iter();
        let lanes = lanes.map(|lane| {
            let mut column = Column::new(lane.reference.as_str(), lane.name.as_str());
            column.values = if lane.membership.is_projection() {
                lane.membership.data().into_iter().skip(1).collect()
            } else {
                lane.membership.items()
            };
            Entry {
                id: lane.reference,
                column,
                membership: lane.membership,
            }
        });
        Self {
            lanes: lanes.collect(),
        }
    }

    /// The cards of `cards` that stand in the lane `lane`.
    ///
    /// # Errors
    /// No lane has this key.
    pub(crate) fn cards_in<'a>(
        &self,
        lane: &str,
        cards: &'a [Card],
    ) -> Result<Vec<&'a Card>, LaneRefusal> {
        let key = LaneRef::parse(lane)?;
        let entry = self
            .lanes
            .iter()
            .find(|e| e.id == key)
            .ok_or(LaneRefusal::Unknown(key))?;
        Ok(cards
            .iter()
            .filter(|c| entry.membership.holds(&c.id, &c.value))
            .collect())
    }
}

impl Keyed for LaneColumns {
    fn key(&self) -> &'static str {
        "lane"
    }
}

impl ColumnSource for LaneColumns {
    fn columns<'a>(&'a self, _ask: ColumnAsk<'a>) -> Reply<'a, Vec<Column>> {
        Box::pin(async move { Ok(self.lanes.iter().map(|e| e.column.clone()).collect()) })
    }

    /// As the source `list` does: the lane that lists the value, else the first.
    fn column_of<'a>(&self, columns: &'a [Column], value: &str) -> Option<&'a Column> {
        ListColumns.column_of(columns, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fs_interfaces::module::{Actor, Caller, Context};
    use fs_module_board::model::LaneName;

    fn card(id: &str, value: &str) -> Card {
        Card {
            kind: "Task".into(),
            id: id.into(),
            value: value.into(),
        }
    }

    fn board() -> Board {
        let mut board = Board::new("work", Vec::new());
        board.lanes.insert(
            "state".into(),
            vec!["needs-action".into(), "completed".into()],
        );
        let lane = LaneRef::parse("review").unwrap();
        board
            .add_lane(lane.clone(), LaneName::parse("Review").unwrap(), None)
            .unwrap();
        board.assign_to_lane(&lane, "c2").unwrap();
        board
    }

    async fn columns_of(source: &LaneColumns) -> Vec<Column> {
        let caller = Caller::Connection {
            system_id: "1".into(),
            system_name: None,
        };
        let who = Context::from_connection(caller, Actor::Person, fs_objects::testing::owner());
        source
            .columns(ColumnAsk::new(&who, &[], &[]))
            .await
            .unwrap()
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_manual_lane_is_a_column_with_its_cards() {
        let source = LaneColumns::of(&board());
        let columns = columns_of(&source).await;
        let review = columns.iter().find(|c| c.id == "review").unwrap();
        assert_eq!(review.name, "Review");
        assert_eq!(review.values, vec!["c2".to_owned()]);
        let cards = [card("c1", "completed"), card("c2", "completed")];
        let held = source.cards_in("review", &cards).unwrap();
        assert_eq!(
            held,
            vec![&cards[1]],
            "only the named card, not the one with the value"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_by_field_lane_gives_what_the_old_projection_gave() {
        let source = LaneColumns::of(&board());
        let columns = columns_of(&source).await;
        let cards = [
            card("c1", "completed"),
            card("c3", "needs-action"),
            card("c4", "failed"),
        ];
        let held = source.cards_in("state:completed", &cards).unwrap();
        assert_eq!(held, vec![&cards[0]]);
        let from_value = |v| source.column_of(&columns, v).map(|c| c.id.clone());
        let old = |v| ListColumns.column_of(&columns, v).map(|c| c.id.clone());
        for v in ["completed", "needs-action", "failed", ""] {
            assert_eq!(from_value(v), old(v), "{v:?}");
        }
        assert_eq!(from_value("completed").as_deref(), Some("state:completed"));
    }

    #[test]
    fn an_unknown_lane_key_is_refused() {
        let source = LaneColumns::of(&board());
        let cards = [card("c1", "completed")];
        assert_eq!(
            source.cards_in("nowhere", &cards),
            Err(LaneRefusal::Unknown(LaneRef::parse("nowhere").unwrap()))
        );
        assert!(matches!(
            source.cards_in("a b", &cards),
            Err(LaneRefusal::BadRef(_))
        ));
        assert_eq!(source.key(), "lane");
    }
}
