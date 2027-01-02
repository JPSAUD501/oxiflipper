// SPDX-License-Identifier: GPL-3.0-only

//! Who is there besides the jobs, for as long as the device is on: what a program on a computer or a phone talks to, the
//! updater, the lock and the keyboard. `src/start.rs` starts none of them yet.

use core::cell::RefCell;

use embassy_executor::Spawner;
use embassy_time::Instant;
use oxiflipper_area_home as home;
use oxiflipper_operations::{Calls, Unpacking};
use oxiflipper_packages::Own as Chosens;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{Asking, KeyDesk, Keys, Links, Pool, disk::Disk, mods::Shelf};
use oxiflipper_programs::Answers;
use oxiflipper_usb::Serial;

use crate::{
    arena::Arena,
    at_cable::AtCables,
    card::Keeper,
    handed, pieces,
    platform::{
        self,
        answers::{self, Counter},
        at_cable::AtCable,
        beacon::Finder,
        cable::{CommandLine, Guest, Role, Users},
        commands::{self, Code, Drivers},
        console::{Console, Doors, Memory},
        home::{Home, Why},
        link::{Host, Sessions},
        lock::{self, Lock},
        notices::Notices,
        region::Country,
        roles::Roles,
        sets::Sets,
        theme::Wardrobe,
    },
    ports::{
        app_cable::AppAtCable,
        bench::cable::PlugRole,
        bridge::Adapter,
        card_reader::CardRole,
        device::{Files, Own},
        disk::DiskRole,
        files::OwnDesk,
        given::Given,
        key_cable::LoginKey,
        keyboard::{self, Keyboard},
        links::Everybody,
        machine::{self, Machine},
        mods,
        offer::Offer,
        store::Store,
        tester::Tester,
        update::Updates,
    },
    rooms::Shelves,
    shared::Shared,
};

macro_rules! lasting {
    ($what:ty, $made:expr) => {
        &*defmt::unwrap!(cortex_m::singleton!(: $what = $made))
    };
}

/// The command line, on the first of the two ports that the adapter has.
pub struct Terminal(pub &'static Console);

impl CommandLine for Terminal {
    async fn session(&self, port: &mut Serial<'_>, guest: &Guest<'_>) {
        self.0.serve(port, guest, None).await;
    }
}

/// What the jobs of all places share.
pub struct World {
    pub shared: &'static Shared,
    pub arena: &'static Arena,
    pub shelves: &'static Shelves,
    pub country: &'static Country,
    pub random: &'static Pool,
    pub users: &'static Users,
    pub roles: &'static Roles,
    pub links: &'static dyn Links,
    pub keyboard: &'static Keyboard,
    pub at_cable: &'static AtCables,
    /// For the tests. A piece that made one of these would leave the cable with a table that goes with the piece.
    pub plug_role: &'static dyn Role,
    pub reader_role: &'static dyn Role,
    pub lender: &'static RefCell<dyn Disk>,
    /// Only for the key to log in and for the look at the keys from the factory. The task that answers there is the one that
    /// `src/start.rs` has for the jobs in front, which has one desk.
    pub keys: &'static KeyDesk,
    pub asking: &'static Asking,
    pub mods: &'static dyn Shelf,
    pub wardrobe: &'static Wardrobe,
    pub machine: &'static Machine,
    pub updates: &'static Updates,
    pub store: &'static Store,
    pub keeper: &'static Keeper,
    identity: &'static Identity,
    calls: &'static Calls,
    offer: &'static Offer,
    own: &'static Own,
    files: &'static Files,
    unpacking: &'static Unpacking,
    sessions: &'static Sessions,
    pub console: &'static Console,
    pub finder: &'static Finder<'static>,
}

impl World {
    /// Where the drivers of one area come from.
    pub fn sets(&self) -> Sets {
        let Self { shared, shelves, arena, keeper, random, .. } = *self;
        Sets { shared, shelves, arena, keeper, random }
    }

    /// The first of these is of `src/start.rs`, which has all that is handed here. Apart from the task, which would keep the
    /// room for what is made.
    #[inline(never)]
    pub fn new(given: Given, store: &'static Store) -> (&'static Self, OwnDesk) {
        let Given { shared, card, cable: users, roles, finder, .. } = given;
        let (arena, keeper): (&'static Arena, &'static Keeper) = (handed(), handed());
        let identity = lasting!(Identity, handed());
        let machine = lasting!(Machine, Machine::new(*identity, store, keeper, shared.bluetooth, arena, shared));
        let chosens = Chosens { store, chosen: handed() };
        let updates =
            lasting!(Updates, Updates::new(machine, chosens, arena, crate::piece::needed(&crate::made::MANIFEST)));
        let (calls, offer) = (lasting!(Calls, Calls::new()), lasting!(Offer, Offer::new()));
        let unpacking = lasting!(Unpacking, Unpacking::new());

        let own = lasting!(Own, Own::new(shared, identity, arena));
        let files = lasting!(Files, Files::new(keeper, identity, unpacking));
        let (sessions, console) = programs(Doors { own, files, offer, calls }, shared, arena, store);
        let links = lasting!(Everybody<'static>, Everybody::new(roles, sessions));

        let me = platform::guise::put_on(&handed(), identity);
        let place = defmt::unwrap!(cortex_m::singleton!(: Option<Keyboard> = None));
        let keyboard = keyboard::new(place, users, roles, &me);
        let disk = lasting!(DiskRole, DiskRole::new(keeper, handed()));
        let reader = lasting!(CardRole, CardRole::new(handed()));
        let app = AppAtCable::new(users, arena, disk, reader, handed(), Terminal(console));
        let app = lasting!(AppAtCable<Terminal>, app);
        let at_cable = lasting!(
            AtCables,
            AtCables {
                disk: AtCable::new(disk, keeper),
                adapter: AtCable::new(adapter(users, console), keeper),
                reader: AtCable::new(reader, keeper),
                login_key: AtCable::new(lasting!(LoginKey, LoginKey::new()), keeper),
                plug: AtCable::new(lasting!(PlugRole, PlugRole::new()), keeper),
                keyboard: AtCable::new(keyboard, keeper),
                app_controls: AtCable::new(app, keeper),
                app_ports: AtCable::new(app, keeper),
                app_class: AtCable::new(app, keeper),
                app_card: AtCable::new(app, keeper),
            }
        );
        keyboard::is_played_by(keyboard, &at_cable.keyboard.role);
        let (mods, _) = mods::shelves(arena);
        let world = lasting!(
            World,
            World {
                shared,
                arena,
                shelves: handed(),
                country: handed(),
                random: handed(),
                users,
                roles,
                links,
                keyboard,
                at_cable,
                plug_role: &at_cable.plug.role,
                reader_role: &at_cable.reader.role,
                lender: lender(at_cable, users),
                keys: lasting!(KeyDesk, KeyDesk::new()),
                asking: lasting!(Asking, Asking::new()),
                mods: mods.front,
                wardrobe: handed(),
                machine,
                updates,
                store,
                keeper,
                identity,
                calls,
                offer,
                own,
                files,
                unpacking,
                sessions,
                console,
                finder,
            }
        );
        (world, card)
    }
}

fn lender(AtCables { disk, .. }: &'static AtCables, users: &'static Users) -> &'static RefCell<dyn Disk> {
    lasting!(RefCell<oxiflipper_usb::Lender<'static, &'static dyn Role>>, RefCell::new(disk.of.port(users, &disk.role)))
}

fn adapter(users: &'static Users, console: &'static Console) -> &'static Adapter<Terminal> {
    lasting!(Adapter<Terminal>, Adapter::new(users, handed(), Terminal(console)))
}

/// Apart, because the sessions and the console are large while they are made.
#[inline(never)]
fn programs(
    doors: Doors,
    shared: &'static Shared,
    arena: &'static Arena,
    store: &'static Store,
) -> (&'static Sessions, &'static Console) {
    let parts = platform::link::Parts { own: doors.own, files: doors.files, random: &shared.random, store };
    let boot = Instant::now().as_ticks() as u32;
    let sessions: &Sessions = lasting!(Sessions, defmt::unwrap!(Sessions::new(arena, parts, boot)));
    let memory = defmt::unwrap!(cortex_m::singleton!(: Memory = Memory::new()));
    (sessions, lasting!(Console, Console::new(memory, doors, sessions)))
}

/// What the one who has the shell turns with each key and each tick.
pub struct Guests {
    pub host: &'static mut Host<crate::areas::App>,
    pub home: Home,
    pub notices: Notices,
    pub lock: &'static Lock,
    pub calls: &'static Calls,
    pub offer: &'static Offer,
    pub console: &'static Console,
    pub sessions: &'static Sessions,
    pub updates: &'static Updates,
    pub finder: &'static Finder<'static>,
    pub roles: &'static Roles,
    pub links: &'static dyn Links,
}

/// Starts the tasks that are not in `src/start.rs`.
#[inline(never)]
pub fn start(tasks: Spawner, lent: &crate::works::Lent) {
    let world = lent.world;
    let World { keeper, store, roles, machine, arena, .. } = *world;
    tasks.spawn(defmt::unwrap!(machine::run(machine)));
    start_commands(tasks, world);
    tasks.spawn(defmt::unwrap!(run_sessions(world.sessions)));
    tasks.spawn(defmt::unwrap!(run_console(world.console)));
    tasks.spawn(defmt::unwrap!(keyboard::run(world.keyboard, roles)));
    // What a computer sees while nobody else wants the cable. `src/start.rs` has nobody there.
    let usual: &'static dyn Role = world.console;
    core::hint::black_box(world.users.claim("Oxiflipper", oxiflipper_usb::By::Program, usual).is_ok());

    let lock: &Lock = lasting!(Lock, Lock::new(store, machine));
    tasks.spawn(defmt::unwrap!(lock::run(lock)));

    let crash = |why, is_kept| {
        let why = match why {
            Why::Broke => home::Crash::Broke,
            Why::Hung => home::Crash::Hung,
        };
        home::crash(why, is_kept)
    };
    let guests = platform::home::Guests { crash, hardware: &home::OTHER_VERSION, keys: &home::NO_KEYS };
    let home = platform::home::start(tasks, keeper, handed(), Keys::new(world.keys), world.identity, guests, arena);
    let counter = lasting!(Counter, Counter::new());
    tasks.spawn(defmt::unwrap!(answers::run(counter, world.sessions.news(), arena, keeper)));
    let host = defmt::unwrap!(cortex_m::singleton!(
        : Host<crate::areas::App> =
            Host::new(world.sessions, world.console, world.links, &home::ALARM, Answers::FromCard(counter))
    ));
    let notices =
        platform::notices::Guests { low: &home::BATTERY_LOW, empty: &home::BATTERY_EMPTY, alarm: &home::ALARM };
    // `src/start.rs` gives nothing of this to the interface yet.
    core::hint::black_box(Guests {
        host,
        home,
        notices: Notices::new(notices),
        lock,
        calls: world.calls,
        offer: world.offer,
        console: world.console,
        sessions: world.sessions,
        updates: world.updates,
        finder: world.finder,
        roles,
        links: world.links,
    });
    #[cfg(feature = "apps")]
    crate::apps::start(tasks, world);
}

/// The commands that come from the card, each with the drivers of its radio.
#[inline(never)]
fn start_commands(tasks: Spawner, world: &'static World) {
    let World { shared, store, arena, shelves, keeper, calls, .. } = *world;
    let code = Code { calls, shelves, arena, keeper };
    let drivers = Drivers {
        shared,
        store,
        desk: handed(),
        random: world.random,
        tester: Tester::new(world.roles),
        identity: world.identity,
        law: world.country.law(),
        choices: handed(),
        updates: world.updates,
        offer: world.offer,
        own: world.own,
        files: world.files,
    };
    tasks.spawn(defmt::unwrap!(pieces::commands(code, drivers)));
    tasks.spawn(defmt::unwrap!(commands::keep_pins(calls, shared)));
    tasks.spawn(defmt::unwrap!(commands::take_apart(code, world.unpacking, handed())));
}

#[embassy_executor::task]
async fn run_sessions(sessions: &'static Sessions) {
    sessions.run().await
}

#[embassy_executor::task]
async fn run_console(console: &'static Console) {
    console.run().await
}
