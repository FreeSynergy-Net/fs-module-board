//! The factory of the capability of one connection.
//!
//! Pattern: Factory + Adapter — `Board` builds, for every connection, `Boards` (contract `board.capnp`) over a view of the
//! store written AS THE CALLER of that connection (the system says who it is, never a field a client sends); next to it, on
//! the same capability, `FormSource` is served by `Guarded<BoardCore>`.

use std::rc::Rc;

use capnp_rpc::new_client;
use fs_interfaces::board_capnp::boards;
use fs_interfaces::module::{Caller as WhoCaller, Context};
use fs_module_board::BoardRepo;
use fs_rpc::{
    ActorOfConnection, Caller, CallerError, Guarded, OsUserIsPerson, PerConnection,
    PersonOfConnection, Ports, with_form_source,
};

use crate::boards::BoardsImpl;
use crate::cards::Cards;
use crate::core::BoardCore;
use crate::rules::BoardRules;

/// The actor written to the log and to `attributedTo` for a caller: from the system's id of the caller only.
#[must_use]
pub fn actor_of(caller: &Caller) -> String {
    actor_iri(caller.id())
}

/// The same IRI from the system id as text.
pub(crate) fn actor_iri(system_id: &str) -> String {
    format!("urn:freesynergy:os-user:{system_id}")
}

/// The service: one store, one capability per connection.
pub struct Board {
    repo: BoardRepo,
    guarded: Guarded<BoardCore>,
    cards: Rc<Cards>,
    person: Rc<dyn PersonOfConnection>,
    actor: Rc<dyn ActorOfConnection>,
    refused: Rc<dyn Fn(&CallerError)>,
}

impl Board {
    /// Serve `repo` with the card sources `cards`; `person` says whom a connection acts for, `refused` is told when the system did not say who is on a
    /// connection (that connection is dropped).
    ///
    /// # Panics
    /// Outside a `LocalSet`: `Guarded::new` starts the pump of the change feed as a local task.
    pub fn new(
        repo: BoardRepo,
        cards: Cards,
        person: impl PersonOfConnection + 'static,
        refused: impl Fn(&CallerError) + 'static,
    ) -> Self {
        Self::with_actor(repo, cards, OsUserIsPerson, person, refused)
    }

    /// [`Board::new`] where `actor` says whether a connection is a person or a bot.
    ///
    /// # Panics
    /// As [`Board::new`].
    pub fn with_actor(
        repo: BoardRepo,
        cards: Cards,
        actor: impl ActorOfConnection + 'static,
        person: impl PersonOfConnection + 'static,
        refused: impl Fn(&CallerError) + 'static,
    ) -> Self {
        let cards = Rc::new(cards);
        let person: Rc<dyn PersonOfConnection> = Rc::new(person);
        let core = BoardCore::new(repo.clone(), cards.clone());
        let actor: Rc<dyn ActorOfConnection> = Rc::new(actor);
        let (of_person, of_actor) = (person.clone(), actor.clone());
        let ports = Ports::new(
            move |c: &Caller| of_actor.actor(c),
            move |c: &Caller| of_person.person(c),
        );
        Self {
            guarded: Guarded::new(core, ports),
            cards,
            person,
            actor,
            repo,
            refused: Rc::new(refused),
        }
    }
}

impl PerConnection for Board {
    fn bootstrap(&mut self, caller: &Caller) -> capnp::capability::Client {
        let repo = self.repo.as_actor(actor_of(caller));
        let form = self.guarded.connect(caller);
        let who = self.person.person(caller).map(|person| {
            let from = WhoCaller::Connection {
                system_id: caller.id().to_owned(),
                system_name: caller.name().map(str::to_owned),
            };
            Context::from_connection(from, self.actor.actor(caller), person)
        });
        let contract = new_client::<boards::Client, _>(BoardsImpl {
            rules: BoardRules::new(repo.owner().clone()),
            repo,
            cards: self.cards.clone(),
            who,
        })
        .client;
        with_form_source(contract, form)
    }

    fn refused(&mut self, why: &CallerError) {
        (self.refused)(why);
    }
}
