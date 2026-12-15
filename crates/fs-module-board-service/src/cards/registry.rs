//! The card sources by kind, and what one asker sees through them.
//!
//! Pattern: Strategy in a Registry behind a Facade.

#![allow(clippy::result_large_err)] // `Refusal` is the one refusal type of the contract

use std::collections::{BTreeMap, BTreeSet};

use fs_interfaces::board::{CardAsk, CardSource, ColumnAsk, ColumnSource, Source as AskSource};
use fs_interfaces::module::{Context, Refusal, Value};
use fs_interfaces::object::{ConditionSpec, Disclosure, Object as _, Registry};
use fs_module_board::model::{Board, Card, Layout, Source};

use fs_types::contract_name::CheckedName as _;

use super::list;
use crate::core_conv::refusal_of;
use crate::errors::{REJECTED, problem};
use crate::source::kind_of;
use crate::wire::{condition_of, contract_column};

/// The cards of a board as one asker sees them.
#[derive(Default)]
pub(crate) struct Seen {
    /// The cards that are on the board for this asker.
    pub(crate) cards: Vec<Card>,
    /// The fields of each card that are given.
    pub(crate) fields: BTreeMap<String, Vec<Value>>,
}

impl Seen {
    pub(crate) fn ids(&self) -> BTreeSet<String> {
        self.cards.iter().map(|c| c.id.clone()).collect()
    }
}

/// No field of a card: references only.
pub(crate) fn no_fields() -> Disclosure {
    Disclosure::only(Vec::<String>::new())
}

/// The card sources by kind and the column source.
pub struct Cards {
    sources: Registry<dyn CardSource>,
    columns: list::ListColumns,
}

fn refused(why: String) -> Refusal {
    refusal_of(&problem(REJECTED, why, 422))
}

impl Cards {
    /// The registry with these card sources; a second source for one kind is not registered.
    #[must_use]
    pub fn new(sources: Vec<Box<dyn CardSource>>) -> Self {
        let mut registry: Registry<dyn CardSource> = Registry::new();
        for source in sources {
            let _ = registry.register(source);
        }
        Self {
            sources: registry,
            columns: list::ListColumns,
        }
    }

    /// The source of `kind`, or why there is none.
    pub(crate) fn source_of(&self, kind: &str) -> Result<&dyn CardSource, String> {
        self.sources
            .get(kind)
            .ok_or_else(|| format!("this module has no card source for the kind {kind:?}"))
    }

    /// Whether the source of the kind serves `source` at all (kind, filter, `by`): [`CardSource::serves`], which has no
    /// asker and reads nothing. A board that could never be shown is not stored.
    pub(crate) fn check(&self, source: &Source) -> Result<(), Refusal> {
        let mut asked = AskSource::new(&source.kind, &source.by);
        if let Some(filter) = &source.filter {
            asked = asked.filtered(condition_of(filter));
        }
        let from = self.source_of(&asked.kind).map_err(refused)?;
        from.serves(&asked)
    }

    /// Every card `ask` gives, all pages.
    async fn all(
        &self,
        who: &Context,
        source: &AskSource,
        asked: &Disclosure,
    ) -> Result<Vec<fs_interfaces::board::Card>, Refusal> {
        let from = self.source_of(&source.kind).map_err(refused)?;
        let mut out = Vec::new();
        let mut cursor = String::new();
        loop {
            let ask = CardAsk::new(who, source)
                .asking(asked.clone())
                .page(&cursor, 0);
            let page = from.cards(ask).await?;
            out.extend(page.cards);
            if page.next.is_empty() || page.next == cursor {
                return Ok(out);
            }
            cursor = page.next;
        }
    }

    /// The cards of `board` for `who`: those its source picks, and the placed ones the source gives this asker. A bot gets
    /// the placed references and nothing of the owner module (until a forwarded sender exists).
    pub(crate) async fn seen(
        &self,
        who: &Context,
        board: &Board,
        asked: &Disclosure,
    ) -> Result<Seen, Refusal> {
        let kind = kind_of(board);
        let mut seen = Seen::default();
        if !who.in_person() {
            seen.cards = board
                .placement()
                .placed(board)
                .into_iter()
                .map(|id| Card {
                    kind: kind.to_owned(),
                    id,
                    value: String::new(),
                })
                .collect();
            return Ok(seen);
        }
        let Some(stored) = board.sources.first() else {
            return Ok(seen);
        };
        let every = AskSource::new(&stored.kind, &stored.by);
        let known = self.all(who, &every, asked).await?;
        let picked: Option<BTreeSet<String>> = match &stored.filter {
            None => None,
            Some(filter) => {
                let filter: ConditionSpec = condition_of(filter);
                let some = every.clone().filtered(filter);
                let some = self.all(who, &some, &no_fields()).await?;
                Some(some.iter().map(|c| c.object.id().to_owned()).collect())
            }
        };
        for card in known {
            let id = card.object.id().to_owned();
            let on_it = picked.as_ref().is_none_or(|p| p.contains(&id))
                || board.placement().is_placed(board, &id);
            if card.object.kind().as_str() != kind || !on_it {
                continue;
            }
            // a source that gives more than was asked is not passed on
            let mut values = card.values;
            values.retain(|v| asked.shows(&v.path));
            seen.fields.insert(id.clone(), values);
            seen.cards.push(Card {
                kind: kind.to_owned(),
                id,
                value: card.value,
            });
        }
        Ok(seen)
    }

    /// The columns with the cards `seen`, the column of an unplaced card by the column source `list`.
    pub(crate) async fn layout(
        &self,
        who: &Context,
        board: &Board,
        seen: &Seen,
    ) -> Result<Layout, Refusal> {
        let stored: Vec<_> = board.columns.iter().map(contract_column).collect();
        let columns = self
            .columns
            .columns(ColumnAsk::new(who, &[], &stored))
            .await?;
        Ok(board.layout_by(&seen.cards, &|value| {
            self.columns
                .column_of(&columns, value)
                .map(|c| c.id.clone())
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fs_interfaces::board::{Card as Given, CardPage};
    use fs_interfaces::module::{Actor, Caller};
    use fs_interfaces::object::{Keyed, ObjectRef, ProfileRef, Reply};
    use fs_module_board::model::Place;

    /// Pattern: Test Double — a source that gives its card with a title to whoever asks.
    struct Open;

    impl Keyed for Open {
        fn key(&self) -> &'static str {
            "Task"
        }
    }

    impl CardSource for Open {
        fn serves(&self, _: &AskSource) -> Result<(), Refusal> {
            Ok(())
        }

        fn cards<'a>(&'a self, _: CardAsk<'a>) -> Reply<'a, CardPage> {
            let mut card = Given::new(
                ObjectRef::new(
                    fs_types::contract_name::KindName::parse("Task").unwrap(),
                    "a",
                ),
                "needs-action",
            );
            card.values = vec![Value::new("title", "secret")];
            Box::pin(async move { Ok(CardPage::new(vec![card], "")) })
        }
    }

    /// A run on the owner's own seat carries the person, but nobody acts in person: the source is not asked for it.
    #[tokio::test(flavor = "current_thread")]
    async fn a_run_on_the_owners_seat_gets_no_card_fields() {
        let caller = Caller::Connection {
            system_id: "1".into(),
            system_name: None,
        };
        let owner = fs_objects::testing::owner();
        let person = Context::from_connection(caller, Actor::Person, owner);
        let run = person.clone().in_run(ProfileRef::named("test").unwrap());
        let place = Place {
            column: "todo".into(),
            key: "m".into(),
            moves: 0,
        };
        let board = Board {
            name: "work".into(),
            sources: vec![Source {
                kind: "Task".into(),
                filter: None,
                by: "progress".into(),
            }],
            placement: "column-rank".into(),
            free: BTreeMap::new(),
            connectors: BTreeMap::new(),
            columns: Vec::new(),
            place: BTreeMap::from([("a".to_owned(), place)]),
            lanes: BTreeMap::new(),
            lane_objects: Vec::new(),
        };
        let cards = Cards::new(vec![Box::new(Open)]);
        let asked = Disclosure::only(["title"]);
        let seen = cards.seen(&person, &board, &asked).await.unwrap();
        assert_eq!(seen.fields["a"].len(), 1, "the person gets the field");
        let seen = cards.seen(&run, &board, &asked).await.unwrap();
        assert!(seen.fields.is_empty(), "{:?}", seen.fields);
        assert!(seen.cards.iter().all(|c| c.value.is_empty()));
    }
}
