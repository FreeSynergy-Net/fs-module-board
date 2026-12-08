//! The factory of the capability of one connection.
//!
//! Pattern: Factory + Adapter — `Board` builds, for every connection, `Boards` (contract `board.capnp`) over a view of the
//! store written AS THE CALLER of that connection (the system says who it is, never a field a client sends); next to it, on
//! the same capability, `FormSource` is served by `Guarded<BoardCore>`. Both doors get the ONE seat of the connection
//! (`Ports::seat`), so the profile step is asked at both and the connection is one.

use std::rc::Rc;

use capnp_rpc::new_client;
use fs_interfaces::board_capnp::boards;
use fs_interfaces::module::Declaration;
use fs_module_board::BoardRepo;
use fs_rpc::{
    ActorOfConnection, Caller, CallerError, Guarded, OsUserIsPerson, PerConnection,
    PersonOfConnection, Ports, Run, Underway, with_form_source,
};

use crate::boards::BoardsImpl;
use crate::cards::Cards;
use crate::core::BoardCore;
use crate::declared;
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
    doors: Rc<Declaration>,
    underway: Underway,
    refused: Rc<dyn Fn(&CallerError)>,
}

impl Board {
    /// Serve `repo` with the card sources `cards`; `person` says whom a connection acts for, `refused` is told when the system did not say who is on a
    /// connection (that connection is dropped). Writes are handed to `underway`: the one of the serving (`Serving::underway`), which
    /// the stop waits for.
    ///
    /// # Panics
    /// Outside a `LocalSet`: `Guarded::new` starts the pump of the change feed as a local task.
    pub fn new(
        repo: BoardRepo,
        cards: Cards,
        person: impl PersonOfConnection + 'static,
        underway: Underway,
        refused: impl Fn(&CallerError) + 'static,
    ) -> Self {
        Self::with_actor(repo, cards, OsUserIsPerson, person, underway, refused)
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
        underway: Underway,
        refused: impl Fn(&CallerError) + 'static,
    ) -> Self {
        Self::with_ports(repo, cards, Ports::new(actor, person), underway, refused)
    }

    /// [`Board::new`] with the whole ports of the wrapper: a host that has a store of profiles or conditions wires them here.
    ///
    /// # Panics
    /// As [`Board::new`].
    pub fn with_ports(
        repo: BoardRepo,
        cards: Cards,
        ports: Ports,
        underway: Underway,
        refused: impl Fn(&CallerError) + 'static,
    ) -> Self {
        let cards = Rc::new(cards);
        let core = BoardCore::new(repo.clone(), cards.clone(), underway.clone());
        Self {
            guarded: Guarded::new(core, ports),
            cards,
            repo,
            doors: Rc::new(declared::of_the_contract_doors()),
            underway,
            refused: Rc::new(refused),
        }
    }

    /// The door of ONE run: serve it on a listener only that run can reach (as `Guarded::door`). Every connection of it is a
    /// seat of that run, at the contract and at the form. The public socket never makes one.
    #[must_use]
    pub fn door(self, run: Rc<Run>) -> BoardRunDoor {
        BoardRunDoor { of: self, run }
    }

    /// Both doors of one connection over its ONE seat.
    fn open(&self, caller: &Caller, run: Option<Rc<Run>>) -> capnp::capability::Client {
        let repo = self.repo.as_actor(actor_of(caller));
        let ports = self.guarded.ports();
        let seat = ports.seat(caller, run).map(Rc::new);
        let form = self.guarded.connect_seat(seat.clone());
        let contract = new_client::<boards::Client, _>(BoardsImpl {
            rules: BoardRules::new(repo.owner().clone()),
            repo,
            cards: self.cards.clone(),
            ports: ports.clone(),
            doors: self.doors.clone(),
            underway: self.underway.clone(),
            seat,
        })
        .client;
        with_form_source(contract, form)
    }
}

/// Pattern: Factory per connection - every connection of this door is a seat of one run.
pub struct BoardRunDoor {
    of: Board,
    run: Rc<Run>,
}

impl PerConnection for BoardRunDoor {
    fn bootstrap(&mut self, caller: &Caller) -> capnp::capability::Client {
        self.of.open(caller, Some(self.run.clone()))
    }

    fn refused(&mut self, why: &CallerError) {
        (self.of.refused)(why);
    }
}

impl PerConnection for Board {
    fn bootstrap(&mut self, caller: &Caller) -> capnp::capability::Client {
        self.open(caller, None)
    }

    fn refused(&mut self, why: &CallerError) {
        (self.refused)(why);
    }
}
