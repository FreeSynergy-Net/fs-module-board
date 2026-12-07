//! The service with a public socket and one socket per run, and one call for every door of the contract.
//!
//! Pattern: Test Fixture + Test Double (a fake `Permits`, the store of profiles as a map).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use fs_interfaces::module::{Actor, Refusal};
use fs_interfaces::object::{Budget, Frame, Permit, Permits, ProfileRef, Reply, STEPS};
use fs_module_board::BoardRepo;
use fs_module_board_service::{Board, Cards};
use fs_objects::{Store, TursoStore};
use fs_rpc::{Caller, PerConnection, Ports, Run};
use fs_types::{PersonRef, Utc};
use tokio::sync::oneshot;
use tokio::task::LocalSet;

use crate::common::{self, Identity};
use crate::rights_support::Seat;

mod doors;

pub use doors::{ALL, DOORS, Door, PROFILE, RULES, call, without};

/// Pattern: Test double (Fake) - the keys of the named profiles; a name that is not in the map is unknown.
struct Profiles {
    listed: HashMap<String, Vec<&'static str>>,
    steps: Rc<Cell<u64>>,
}

impl Permits for Profiles {
    fn permit<'a>(&'a self, profile: &'a ProfileRef) -> Reply<'a, Permit> {
        let found = self.listed.get(profile.name()).map(|keys| {
            let budget = Budget::of([(STEPS, self.steps.get())]);
            Permit::of(keys.iter().copied(), Vec::new(), budget).expect("permit")
        });
        Box::pin(std::future::ready(
            found.ok_or_else(|| Refusal::forbidden("unknown-profile")),
        ))
    }
}

/// A first run under the profile `name`, started by `person` at their own seat.
async fn start(person: PersonRef, name: &str) -> Rc<Run> {
    let ports = Ports::new(
        |_: &Caller| Actor::Person,
        move |_: &Caller| Some(person.clone()),
    );
    let by = ports
        .seat(&Caller::new("starter", None), None)
        .expect("a seat");
    let profile = ProfileRef::named(name).expect("a name");
    let frame = Frame::new("test", name);
    ports
        .start_run(&by, profile, frame, Utc::from_millis(0))
        .await
        .expect("started")
}

fn cards() -> Cards {
    common::fake_cards(common::visible(&["a", "b", "c"]))
}

pub struct World {
    dir: PathBuf,
    repo: BoardRepo,
    listed: HashMap<String, Vec<&'static str>>,
    steps: Rc<Cell<u64>>,
    identity: Identity,
    socket: PathBuf,
    doors: Cell<u32>,
    stops: RefCell<Vec<oneshot::Sender<()>>>,
    /// The board `work` with the cards a, b, c in `todo`.
    pub id: [u8; 16],
}

impl World {
    async fn new(dir: &Path, profiles: &[(String, Vec<&'static str>)]) -> Self {
        let owner = common::owner();
        let options = fs_objects::OpenOptions::default().with_owner(owner.clone());
        let store = TursoStore::open_with(dir.join("objects.db"), options)
            .await
            .unwrap();
        let store: Arc<dyn Store> = Arc::new(store);
        let repo = BoardRepo::new(store, "https://local.invalid/users/owner", owner.clone());
        let mut world = Self {
            dir: dir.to_owned(),
            repo,
            listed: profiles.iter().cloned().collect(),
            steps: Rc::new(Cell::new(1000)),
            identity: Rc::new(RefCell::new((Actor::Person, owner))),
            socket: dir.join("board.sock"),
            doors: Cell::new(0),
            stops: RefCell::default(),
            id: [0; 16],
        };
        let (who, of) = (world.identity.clone(), world.identity.clone());
        let ports = Ports::new(
            move |_: &Caller| who.borrow().0,
            move |_: &Caller| Some(of.borrow().1.clone()),
        );
        let board = Board::with_ports(world.repo.clone(), cards(), world.wired(ports), |_| {});
        world.listen(&world.socket, board).await;
        let owner = Seat::connect(&world.socket).await;
        world.id = common::board_with(&owner.contract, &["a", "b", "c"]).await;
        world
    }

    fn wired(&self, ports: Ports) -> Ports {
        ports.with_permits(Profiles {
            listed: self.listed.clone(),
            steps: self.steps.clone(),
        })
    }

    async fn listen(&self, socket: &Path, service: impl PerConnection + 'static) {
        let bound = fs_rpc::bind_socket(socket).await.unwrap();
        let (stop, stopped) = oneshot::channel::<()>();
        self.stops.borrow_mut().push(stop);
        tokio::task::spawn_local(async move {
            let _ = fs_rpc::serve_callers(bound, service, async {
                let _ = stopped.await;
            })
            .await;
        });
    }

    /// A connection of the public socket by this asker.
    pub async fn public(&self, actor: Actor, person: PersonRef) -> Seat {
        *self.identity.borrow_mut() = (actor, person);
        let seat = Seat::connect(&self.socket).await;
        // answered once on both, so the service has seen who it is before the identity changes
        let _ = seat.contract.list_request().send().promise.await;
        seat.form.hello_request().send().promise.await.unwrap();
        seat
    }

    /// The service of the owner behind the door of `run`.
    async fn behind(&self, run: Rc<Run>) -> Seat {
        let owner = common::owner();
        let ports = Ports::new(
            |_: &Caller| Actor::Person,
            move |_: &Caller| Some(owner.clone()),
        );
        let board = Board::with_ports(self.repo.clone(), cards(), self.wired(ports), |_| {});
        self.doors.set(self.doors.get() + 1);
        let socket = self.dir.join(format!("r{}.sock", self.doors.get()));
        self.listen(&socket, board.door(run)).await;
        Seat::connect(&socket).await
    }

    pub async fn run_seat(&self, profile: &str) -> Seat {
        self.behind(start(common::owner(), profile).await).await
    }

    /// A run whose profile has a budget of `steps`.
    pub async fn run_seat_of(&self, profile: &str, steps: u64) -> Seat {
        self.steps.set(steps);
        self.run_seat(profile).await
    }

    /// A run of ANOTHER person at the service of the owner.
    pub async fn foreign_run_seat(&self, profile: &str) -> Seat {
        self.behind(start(common::other(), profile).await).await
    }

    /// Every board the owner has: name, revision, number of columns.
    pub async fn state(&self, owner: &Seat) -> Vec<(String, u64, u32)> {
        let list = owner.contract.list_request().send().promise.await.unwrap();
        let boards = list.get().unwrap().get_boards().unwrap();
        boards
            .iter()
            .map(|b| {
                let name = b.get_name().unwrap().to_string().unwrap();
                (name, b.get_revision(), b.get_columns().unwrap().len())
            })
            .collect()
    }
}

pub fn run(profiles: &[(String, Vec<&'static str>)], test: impl AsyncFnOnce(World)) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::Builder::new().prefix("fs").tempdir().unwrap();
    runtime.block_on(LocalSet::new().run_until(async {
        test(World::new(dir.path(), profiles).await).await;
    }));
}
