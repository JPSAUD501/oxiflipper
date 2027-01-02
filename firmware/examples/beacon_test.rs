// SPDX-License-Identifier: GPL-3.0-only

//! Puts the beacon on trial by which the person finds the Flipper: it goes on beside whatever has the radio, gives way to
//! an app, goes from one of its keys to the next, and comes back after a restart. scripts/beacon-test/run.py runs it in the emulator, plays the person and the
//! phone, and says if it held.
//!
//! Nothing is in the air until somebody presses a key:
//!
//! - OK: the switch of the person, on and off. Only this one is still on after Back.
//! - Right: a program turns the beacon on, or off.
//! - Left: an app opens and has a beacon of its own, or closes.
//! - Up: phones find the device, or not any more.
//! - Down: a remote takes the radio, or gives it back.
//! - Back: starts again, when what was changed is in the flash.
//!
//! A quarter of an hour is over here in a second. The keys are of nobody, so nobody finds the Flipper by them.

#![no_std]
#![no_main]

use core::{
    future::poll_fn,
    hint::black_box,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::{asm, peripheral::SCB};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{
    Peri,
    gpio::{Input, Pull},
    interrupt,
    interrupt::{InterruptExt, Priority},
    pac::RCC,
    peripherals::IPCC,
};
use embassy_time::{Duration, Instant, Ticker};
use oxiflipper_bluetooth::{Address, AddressKind, Beacon, Name, Pace, Power, information};
use oxiflipper_design::Text;
use oxiflipper_findmy::{PublicKey, Tag};
use oxiflipper_hid::BluetoothIdentity;
use oxiflipper_ports::{
    Beacons, Desk, Files, LastingYes, Permit, Silent,
    finding::{Finding, Owner},
};
use oxiflipper_second_core::{About, Book, Me, Shelf, Use};
use oxiflipper_storage::Stamp;
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/platform/beacon.rs"]
#[expect(dead_code, reason = "there is no screen here")]
mod beacon;
#[path = "../src/ports/beacons.rs"]
mod beacons;
#[expect(dead_code, reason = "it does not try all that there is")]
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/flash.rs"]
#[expect(dead_code, reason = "only the store writes it here")]
mod flash;
#[path = "../src/held.rs"]
#[expect(dead_code, reason = "nobody asks who holds it here")]
mod held;
#[path = "../src/log.rs"]
#[expect(dead_code, reason = "nobody reads the log here")]
mod log;
#[path = "../src/ports"]
mod ports {
    #[expect(dead_code, reason = "it has a trial of its own")]
    pub mod store;
}
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/random.rs"]
mod random;
#[expect(dead_code, reason = "it does not try all that there is")]
#[path = "../src/platform/roles.rs"]
mod roles;
#[path = "../src/second_core.rs"]
mod second_core;
#[path = "../src/semaphore.rs"]
mod semaphore;
/// This one never sleeps deeply.
mod sleep {
    use crate::held::{Count, Held};

    static AWAKE: Count = Count::new();

    pub fn stay_awake() -> Held {
        AWAKE.hold()
    }
}
#[path = "../src/stand.rs"]
#[expect(dead_code, reason = "only errands stand here")]
mod stand;
#[path = "../src/time.rs"]
mod time;
#[expect(dead_code, reason = "only one part rests here")]
#[path = "../src/turns.rs"]
mod turns;
mod platform {
    pub(crate) use crate::{beacon, roles};
}

use arena::Arena;
use beacon::Finder;
use beacons::OfGuest;
use bluetooth::{Bluetooth, State};
use flash::Flash;
use ports::store::{self, Store};
use random::Random;
use roles::Roles;
use second_core::SecondCore;

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// One of [`state`].
    state: AtomicU32,
    /// What the person would read on the display.
    code: AtomicU32,
    /// How often it started since the power came.
    starts: AtomicU32,
    /// Whether the beacon comes back after a restart, which is what the shell shows a mark for.
    is_left_on: AtomicU32,
    /// Why nothing goes out: 0 when nothing is in the way, then in the order of [`Silent`].
    silent: AtomicU32,
    /// Which of the [`KEYS`] is in use.
    key: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi beacon  test",
    state: AtomicU32::new(0),
    code: AtomicU32::new(0),
    starts: AtomicU32::new(0),
    is_left_on: AtomicU32::new(0),
    silent: AtomicU32::new(0),
    key: AtomicU32::new(0),
};

mod state {
    pub const STARTING: u32 = 0;
    pub const RESTING: u32 = 1;
    pub const ALONE: u32 = 2;
    pub const CONNECTED: u32 = 3;
    pub const SHOWS_CODE: u32 = 4;
    pub const PAIRED: u32 = 5;
    pub const BROKEN: u32 = 6;
}

/// How often it started. It outlives a restart, and is anything after the power came.
#[unsafe(link_section = ".uninit.starts")]
static STARTS: AtomicU32 = AtomicU32::new(0);

fn count_the_start() {
    let is_our_restart = RCC.csr().read().sftrstf();
    RCC.csr().modify(|w| w.set_rmvf(true));
    RCC.csr().modify(|w| w.set_rmvf(false));
    let starts = if is_our_restart { STARTS.load(Relaxed) + 1 } else { 1 };
    STARTS.store(starts, Relaxed);
    REPORT.starts.store(starts, Relaxed);
}

/// Those of a file with several.
const KEYS: [PublicKey; 3] = [PublicKey([1; 28]), PublicKey([2; 28]), PublicKey([3; 28])];

/// Somebody pressed a key for it, just now.
struct Pressed;

impl Permit for Pressed {}

struct Parts {
    second_core: SecondCore,
    random: Random,
    flash: Flash,
}

struct Keys {
    up: Input<'static>,
    down: Input<'static>,
    left: Input<'static>,
    right: Input<'static>,
    ok: Input<'static>,
    back: Input<'static>,
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    // Nothing here reads it whole, and the compiler would take it apart and leave out the mark.
    black_box(&REPORT);
    count_the_start();
    let (p, _) = clock::start();
    time::start(p.LPTIM1, |_| {});
    let parts: &Parts = defmt::unwrap!(cortex_m::singleton!(: Parts = Parts {
        second_core: SecondCore::new(),
        random: Random::new(p.RNG),
        flash: Flash::new(p.FLASH),
    }));
    let keys = Keys {
        up: Input::new(p.PB10, Pull::Up),
        down: Input::new(p.PC6, Pull::Up),
        left: Input::new(p.PB11, Pull::Up),
        right: Input::new(p.PB12, Pull::Up),
        ok: Input::new(p.PH3, Pull::Down),
        back: Input::new(p.PC13, Pull::Up),
    };

    interrupt::LCD.set_priority(Priority::P15);
    let spawner = EXECUTOR.start(interrupt::LCD);
    spawner.spawn(defmt::unwrap!(begin(keys, p.IPCC, parts)));
    loop {
        asm::wfi();
    }
}

/// What only one executor can have.
#[embassy_executor::task]
async fn begin(keys: Keys, mailbox: Peri<'static, IPCC>, parts: &'static Parts) {
    // SAFETY: this is a task of that executor, and all of them are there until the power goes.
    let spawner = unsafe { Spawner::for_current_executor().await };
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    arena.share();
    let bluetooth: &Bluetooth = defmt::unwrap!(cortex_m::singleton!(: Bluetooth = Bluetooth::new()));
    spawner.spawn(defmt::unwrap!(bluetooth::run(mailbox, &parts.second_core, &parts.random, bluetooth)));
    let roles: &Roles =
        defmt::unwrap!(cortex_m::singleton!(: Roles = Roles::new(bluetooth, &parts.random, about(), me())));
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(&parts.flash, &parts.second_core)));
    spawner.spawn(defmt::unwrap!(store::run(store)));
    spawner.spawn(defmt::unwrap!(own(bluetooth, roles, store)));
    spawner.spawn(defmt::unwrap!(watch(bluetooth)));
    spawner.spawn(defmt::unwrap!(person(keys, roles, store)));
}

#[embassy_executor::task]
async fn own(bluetooth: &'static Bluetooth, roles: &'static Roles, store: &'static Store) {
    // Nobody says that there is a card, so nothing is asked here.
    let desk = Desk::new();
    let giver = defmt::unwrap!(bluetooth.giver());
    roles.run(giver, Shelf::new(store, &desk), &|| Stamp::EARLIEST).await
}

/// Carries out what the keys ask for.
#[embassy_executor::task]
async fn person(keys: Keys, roles: &'static Roles, store: &'static Store) {
    let finder = Finder::new(roles, store);
    let desk = Desk::new();
    if finder.finds().tag.is_none() {
        // Right after a start nothing else waits to be written.
        defmt::assert!(finder.keep_keys(&KEYS).is_ok());
        finder.replace(Tag::of_key(&KEYS[0]), KEYS.len() as u32, 0);
    }
    let yes = LastingYes::from_permit(&Pressed);
    let (mut app, mut remote) = (None, None);
    let mut has_phones = false;
    // A key that is still held from before the restart is not pressed again.
    let mut before = [true; 6];
    let mut look = Ticker::every(Duration::from_millis(20));
    loop {
        let silent = finder.silent().map_or(0, |why| match why {
            Silent::NoStack => 1,
            Silent::CannotDoIt => 2,
            Silent::InUse => 3,
        });
        REPORT.silent.store(silent, Relaxed);
        let finds = finder.finds();
        REPORT.is_left_on.store(finds.is_on.into(), Relaxed);
        REPORT.key.store(finds.tag.map_or(0, |tag| tag.address().0[5].into()), Relaxed);
        look.next().await;
        let seconds = Instant::now().as_secs();
        let (hour, minute) = ((seconds / 4 % 24) as u8, (seconds % 4 * 15) as u8);
        finder.round(Stamp { hour, minute, ..Stamp::EARLIEST }, None, &mut Files::new(&desk)).await;
        let now = [
            keys.up.is_low(),
            keys.down.is_low(),
            keys.left.is_low(),
            keys.right.is_low(),
            keys.ok.is_high(),
            keys.back.is_low(),
        ];
        let [up, down, left, right, ok, back] = core::array::from_fn(|key| now[key] && !before[key]);
        before = now;

        if ok || right {
            let owner = if ok { Owner::Person } else { Owner::Agent(Text::of("agent")) };
            if finds.owner.is_some() { finder.end(false) } else { finder.begin(owner, &yes) }
        }
        if left {
            app = if app.is_some() { None } else { Some(OfGuest::new(roles)) };
            if let (Some(app), Some(beacon)) = (&app, beacon()) {
                app.send(&beacon, &yes);
            }
        }
        if up {
            has_phones = !has_phones;
            roles.set_phones(has_phones);
        }
        if down {
            let profile = BluetoothIdentity::of_remote(me().address, me().name.as_str(), Name::EMPTY).profile();
            let what = Use::Keyboard { book: Book::Remote, profile };
            remote = if remote.is_some() { None } else { roles.take("Remote", what, true).ok() };
        }
        if back {
            defmt::assert!(store.all_written(Duration::from_secs(10)).await);
            SCB::sys_reset();
        }
    }
}

fn me() -> Me {
    Me { address: Address::of_chip(bluetooth::chip()), name: Name::new("Oxi"), case: None }
}

fn about() -> About {
    About {
        software: information::software_revision("0123abcd", "beacon-test", "1", "26-12-2026"),
        protocol: Name::new("0.25"),
    }
}

/// One that says who made it, with the number that Bluetooth keeps for tests, and nothing else. So no network takes it for
/// a finder tag.
fn beacon() -> Option<Beacon> {
    let address = Address([0xC0, 0x01, 0x02, 0x03, 0x04, 0x05]);
    let data = [4, 0xFF, 0xFF, 0xFF, 0];
    Beacon::new(address, AddressKind::RandomStatic, Pace::between(200, 300), Power::up_to_dbm(-10), &data)
}

/// Shows what the person would see.
#[embassy_executor::task]
async fn watch(bluetooth: &'static Bluetooth) {
    let mut seen = 0;
    loop {
        let state = match poll_fn(|cx| bluetooth.poll_state(cx, &mut seen)).await {
            State::Starting => state::STARTING,
            State::Resting => state::RESTING,
            State::Alone(_) => state::ALONE,
            State::Connected(_) | State::ComparesCodes(..) => state::CONNECTED,
            State::ShowsCode(_, code) => {
                REPORT.code.store(code.value(), Relaxed);
                state::SHOWS_CODE
            }
            State::Paired(_) => state::PAIRED,
            State::Broken(_) => state::BROKEN,
        };
        REPORT.state.store(state, Relaxed);
    }
}
