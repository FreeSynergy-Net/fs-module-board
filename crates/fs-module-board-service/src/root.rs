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
    ActorOfConnection as _, Caller, CallerError, Guarded, OsUserIsPerson, PerConnection,
    PersonOfConnection, Ports, with_form_source,
};

use crate::boards::BoardsImpl;
use crate::cards::Cards;
use crate::core::BoardCore;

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
        let cards = Rc::new(cards);
        let person: Rc<dyn PersonOfConnection> = Rc::new(person);
        let core = BoardCore::new(repo.clone(), cards.clone());
        let of_guarded = person.clone();
        let ports = Ports::new(OsUserIsPerson, move |c: &Caller| of_guarded.person(c));
        Self {
            guarded: Guarded::new(core, ports),
            cards,
            person,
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
            Context::from_connection(from, OsUserIsPerson.actor(caller), person)
        });
        let contract = new_client::<boards::Client, _>(BoardsImpl {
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
