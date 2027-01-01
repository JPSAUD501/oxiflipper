// SPDX-License-Identifier: GPL-3.0-only

//! Who is there besides the jobs, for as long as the device is on: what a program on a computer or a phone talks to, the
//! updater, the theme, the lock, the keyboard and the beacon. `src/start.rs` starts none of them yet.

use core::cell::RefCell;

use embassy_executor::Spawner;
use embassy_futures::select::{Either3, select3};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use embassy_time::Instant;
use oxiflipper_area_find as find;
use oxiflipper_area_home as home;
use oxiflipper_packages::Own as Chosens;
use oxiflipper_parts::identity::Identity;
use oxiflipper_ports::{Asking, KeyDesk, Keys, Links, Pool, disk::Disk, mods::Shelf};
use oxiflipper_theme::ThemeName;

use crate::{
    arena::Arena,
    card::Keeper,
    handed,
    platform::{
        self,
        beacon::{Finder, Rounds},
        cable::{Guest, Role, Users},
        console::{Console, Doors, Memory},
        home::{Home, Why},
        link::{Host, Sessions},
        lock::{self, Lock},
        notices::Notices,
        region::Country,
        roles::Roles,
        theme::{self, Tools, Wardrobe},
    },
    ports::{
        battery,
        bench::cable::PlugRole,
        bridge::{Adapter, CommandLine},
        card_reader::CardRole,
        clock::Ticking,
        device::{Files, Own},
        disk::DiskRole,
        files::OwnDesk,
        given::Given,
        key_cable::LoginKey,
        keyboard::{self, Keyboard},
        links::Everybody,
        machine::{self, Machine},
        mods,
        store::Store,
        tester::Tester,
        update::Updates,
        updating::{self, Updating},
    },
    rooms::Shelves,
    shared::Shared,
    usb::Serial,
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
    pub adapter: &'static Adapter<Terminal>,
    pub lender: &'static RefCell<dyn Disk>,
    #[cfg(feature = "apps")]
    pub disk: &'static DiskRole,
    pub plug: &'static PlugRole,
    pub reader: &'static CardRole,
    pub login_key: &'static LoginKey,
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
    updating: &'static Updating,
    sessions: &'static Sessions,
    pub console: &'static Console,
    finder: &'static Finder<'static>,
}

impl World {
    /// The first of these is of `src/start.rs`, which has all that is handed here. Apart from the task, which would keep the
    /// room for what is made.
    #[inline(never)]
    pub fn new(given: Given, store: &'static Store) -> (&'static Self, OwnDesk) {
        let Given { shared, card, cable: users, roles, finder, .. } = given;
        let (arena, keeper): (&'static Arena, &'static Keeper) = (handed(), handed());
        let identity = lasting!(Identity, handed());
        let machine = lasting!(Machine, Machine::new(*identity, store, keeper, shared.bluetooth, arena, shared));
        let updates =
            || Updates::new(machine, Chosens { store, chosen: handed() }, arena, crate::made::MANIFEST.modules);
        let updating = lasting!(Updating, Updating::new(updates(), arena));

        let own = lasting!(Own, Own::new(shared, identity, arena));
        let files = lasting!(Files, Files::new(keeper, identity, arena));
        let (sessions, console) =
            programs(Doors { own, files, tester: Tester::new(roles), updating }, shared, arena, store);
        let links = lasting!(Everybody<'static>, Everybody::new(roles, sessions));

        let me = platform::guise::put_on(&handed(), identity);
        let place = defmt::unwrap!(cortex_m::singleton!(: Option<Keyboard> = None));
        let disk: &DiskRole = lasting!(DiskRole, DiskRole::new(keeper, handed()));
        let (mods, _) = mods::shelves();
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
                keyboard: keyboard::new(place, users, roles, &me),
                adapter: lasting!(Adapter<Terminal>, Adapter::new(users, handed(), Terminal(console))),
                lender: lender(disk, users),
                #[cfg(feature = "apps")]
                disk,
                plug: lasting!(PlugRole, PlugRole::new()),
                reader: lasting!(CardRole, CardRole::new(handed())),
                login_key: lasting!(LoginKey, LoginKey::new()),
                keys: lasting!(KeyDesk, KeyDesk::new()),
                asking: lasting!(Asking, Asking::new()),
                mods: mods.front,
                wardrobe: lasting!(Wardrobe, theme::wardrobe(handed::<ThemeName>())),
                machine,
                updates: lasting!(Updates, updates()),
                store,
                keeper,
                identity,
                updating,
                sessions,
                console,
                finder,
            }
        );
        (world, card)
    }
}

fn lender(disk: &'static DiskRole, users: &'static Users) -> &'static RefCell<dyn Disk> {
    lasting!(RefCell<oxiflipper_usb::Lender<'static, &'static dyn Role>>, RefCell::new(disk.port(users)))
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
    pub wardrobe: &'static Wardrobe,
    pub updating: &'static Updating,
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
    let World { shared, keeper, store, roles, machine, arena, .. } = *world;
    tasks.spawn(defmt::unwrap!(machine::run(machine)));
    tasks.spawn(defmt::unwrap!(updating::run(world.updating, handed())));
    tasks.spawn(defmt::unwrap!(run_sessions(world.sessions)));
    tasks.spawn(defmt::unwrap!(run_console(world.console)));
    tasks.spawn(defmt::unwrap!(keyboard::run(world.keyboard, roles)));
    // What a computer sees while nobody else wants the cable. `src/start.rs` has nobody there.
    let usual: &'static dyn Role = world.console;
    core::hint::black_box(world.users.claim("Oxiflipper", oxiflipper_usb::By::Program, usual).is_ok());

    let lock: &Lock = lasting!(Lock, Lock::new(store, machine));
    tasks.spawn(defmt::unwrap!(lock::run(lock)));
    let desk = lasting!(Mutex<NoopRawMutex, OwnDesk>, Mutex::new(handed()));
    let tools = Tools { flash: &shared.flash, core: &shared.second_core, store, desk, arena, keeper };
    tasks.spawn(defmt::unwrap!(theme::run(world.wardrobe, tools)));
    tasks.spawn(defmt::unwrap!(beacon(world.finder, keeper, handed())));

    let crash = |why, is_kept| {
        let why = match why {
            Why::Broke => home::Crash::Broke,
            Why::Hung => home::Crash::Hung,
        };
        home::crash(why, is_kept)
    };
    let guests = platform::home::Guests { crash, hardware: &home::OTHER_VERSION, keys: &home::NO_KEYS };
    let home = platform::home::start(tasks, keeper, handed(), Keys::new(world.keys), world.identity, guests);
    let host = defmt::unwrap!(cortex_m::singleton!(
        : Host<crate::areas::App> = Host::new(world.sessions, world.console, world.links, &home::ALARM)
    ));
    let notices =
        platform::notices::Guests { low: &home::BATTERY_LOW, empty: &home::BATTERY_EMPTY, alarm: &home::ALARM };
    // `src/start.rs` gives nothing of this to the interface yet.
    core::hint::black_box(Guests {
        host,
        home,
        notices: Notices::new(notices),
        lock,
        wardrobe: world.wardrobe,
        updating: world.updating,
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

#[embassy_executor::task]
async fn run_sessions(sessions: &'static Sessions) {
    sessions.run().await
}

#[embassy_executor::task]
async fn run_console(console: &'static Console) {
    console.run().await
}

/// The owner of the beacon. It does each work of the area that a job of the screen or a program asks for.
#[embassy_executor::task]
async fn beacon(finder: &'static Finder<'static>, keeper: &'static Keeper, mut desk: OwnDesk) {
    let parts = find::Parts { card: desk.card(), clock: &Ticking, battery: &battery::Kept, beacons: finder };
    let mut owner = find::Keeper::new(parts, finder.is_left_on());
    let mut rounds = Rounds::new(keeper.listen());
    loop {
        if let Some(options) = owner.tend().await {
            core::hint::black_box(options);
        }
        let (mut tell, silent) = (|found: find::Found| _ = core::hint::black_box(found), finder.silent());
        let asked = async { handed::<(find::Work, Option<oxiflipper_ui::Permit>)>() };
        match select3(rounds.next(), finder.silence(silent), asked).await {
            Either3::First(()) => {}
            Either3::Second(silent) => _ = core::hint::black_box(silent),
            Either3::Third((work, permit)) => {
                let ending = owner.work(&work, permit.as_ref(), handed(), &mut tell).await;
                core::hint::black_box(ending);
                owner.ends(handed());
            }
        }
        owner.set(&handed());
        finder.keep(owner.was_on());
    }
}
