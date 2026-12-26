// SPDX-License-Identifier: GPL-3.0-only

//! Puts the beacon on trial by which the person finds the Flipper: it goes on beside whatever has the radio, gives way to
//! an app, and comes back after a restart. scripts/beacon-test/run.py runs it in the emulator, plays the person and the
//! phone, and says if it held.
//!
//! Nothing is in the air until somebody presses a key:
//!
//! - OK: the switch of the person, on and off. Only this one is still on after Back.
//! - Right: a program turns the beacon on, or off.
//! - Left: an app opens and has a beacon of its own, or closes.
//! - Up: phones find the device, or not any more.
//! - Down: a remote takes the radio, or gives it back.
//! - Back: starts again. What was kept is in the memory, so it is gone with the power.

#![no_std]
#![no_main]

use core::{
    hint::black_box,
    sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
};

use cortex_m::{asm, peripheral::SCB};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::{
    gpio::{Input, Pull},
    interrupt,
    interrupt::{InterruptExt, Priority},
    pac::RCC,
};
use embassy_time::{Duration, Ticker};
use oxiflipper_bluetooth::{Address, AddressKind, Beacon, Name, Pace, Power, information};
use oxiflipper_hid::BluetoothIdentity;
use oxiflipper_ports::{Beacons, Desk, LastingYes, Permit, Silent, Store, Unkept};
use oxiflipper_second_core::{About, Book, Me, Shelf, Use};
use oxiflipper_storage::Stamp;
use panic_probe as _;

#[path = "../src/platform/beacon.rs"]
#[expect(dead_code, reason = "there is no keeper of a finder tag here, and no screen")]
mod beacon;
#[path = "../src/ports/beacons.rs"]
mod beacons;
#[expect(dead_code, reason = "it does not try all that there is")]
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/held.rs"]
#[expect(dead_code, reason = "nobody asks who holds it here")]
mod held;
#[path = "../src/random.rs"]
mod random;
#[expect(dead_code, reason = "it does not try all that there is")]
#[path = "../src/platform/roles.rs"]
mod roles;
#[path = "../src/second_core.rs"]
#[expect(dead_code, reason = "nobody writes the flash here")]
mod second_core;
#[path = "../src/semaphore.rs"]
#[expect(dead_code, reason = "nobody writes the flash here")]
mod semaphore;
/// This one never sleeps deeply.
mod sleep {
    use crate::held::{Count, Held};

    static AWAKE: Count = Count::new();

    pub fn stay_awake() -> Held {
        AWAKE.hold()
    }
}
#[path = "../src/time.rs"]
mod time;
#[expect(dead_code, reason = "only one part rests here")]
#[path = "../src/turns.rs"]
mod turns;
mod platform {
    pub(crate) use crate::{beacon, roles};
}

use beacon::Finder;
use beacons::OfGuest;
use bluetooth::{Bluetooth, State};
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
}

static REPORT: Report = Report {
    mark: *b"oxi beacon  test",
    state: AtomicU32::new(0),
    code: AtomicU32::new(0),
    starts: AtomicU32::new(0),
    is_left_on: AtomicU32::new(0),
    silent: AtomicU32::new(0),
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

/// What outlives a restart, and is anything after the power came.
struct Kept {
    starts: AtomicU32,
    length: AtomicU32,
    beacon: [AtomicU8; 64],
}

#[unsafe(link_section = ".uninit.kept")]
static KEPT: Kept =
    Kept { starts: AtomicU32::new(0), length: AtomicU32::new(0), beacon: [const { AtomicU8::new(0) }; 64] };

impl Kept {
    /// Only our own restart leaves something here that counts. So nothing goes out by what the memory had by chance.
    fn look_back(&self) {
        let is_our_restart = RCC.csr().read().sftrstf();
        RCC.csr().modify(|w| w.set_rmvf(true));
        RCC.csr().modify(|w| w.set_rmvf(false));
        if !is_our_restart {
            self.starts.store(0, Relaxed);
            self.length.store(0, Relaxed);
        }
        REPORT.starts.store(self.starts.fetch_add(1, Relaxed) + 1, Relaxed);
    }
}

/// It keeps the beacon. Whoever pairs is only known until the restart, which changes nothing here.
impl Store for Kept {
    fn show(&self, name: &str, text: &mut dyn FnMut(&[u8])) {
        if name != "bluetooth.beacon" {
            return;
        }
        let mut bytes = [0; 64];
        bytes.iter_mut().zip(&self.beacon).for_each(|(to, from)| *to = from.load(Relaxed));
        text(bytes.get(..self.length.load(Relaxed) as usize).unwrap_or_default());
    }

    fn keep(&self, name: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept> {
        if name != "bluetooth.beacon" {
            return Err(Unkept);
        }
        let mut bytes = [0; 64];
        let mut length = 0;
        while let new @ 1.. = fill(bytes.get_mut(length..).filter(|room| !room.is_empty()).ok_or(Unkept)?) {
            length += new;
        }
        self.beacon.iter().zip(bytes).for_each(|(to, from)| to.store(from, Relaxed));
        self.length.store(length as u32, Relaxed);
        Ok(())
    }
}

/// Somebody pressed a key for it, just now.
struct Pressed;

impl Permit for Pressed {}

struct Parts {
    second_core: SecondCore,
    random: Random,
    bluetooth: Bluetooth,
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
    KEPT.look_back();
    let (p, _) = clock::start();
    time::start(p.LPTIM1, |_| {});
    let parts: &Parts = defmt::unwrap!(cortex_m::singleton!(: Parts = Parts {
        second_core: SecondCore::new(),
        random: Random::new(p.RNG),
        bluetooth: Bluetooth::new(),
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
    spawner.spawn(defmt::unwrap!(bluetooth::run(p.IPCC, &parts.second_core, &parts.random, &parts.bluetooth)));
    let roles: &Roles =
        defmt::unwrap!(cortex_m::singleton!(: Roles = Roles::new(&parts.bluetooth, &parts.random, about(), me())));
    spawner.spawn(defmt::unwrap!(begin(keys, &parts.bluetooth, roles)));
    loop {
        asm::wfi();
    }
}

/// What only one executor can have.
#[embassy_executor::task]
async fn begin(keys: Keys, bluetooth: &'static Bluetooth, roles: &'static Roles) {
    // SAFETY: this is a task of that executor, and all of them are there until the power goes.
    let spawner = unsafe { Spawner::for_current_executor().await };
    spawner.spawn(defmt::unwrap!(own(bluetooth, roles)));
    spawner.spawn(defmt::unwrap!(watch(bluetooth)));
    spawner.spawn(defmt::unwrap!(person(keys, roles)));
}

#[embassy_executor::task]
async fn own(bluetooth: &'static Bluetooth, roles: &'static Roles) {
    // Nobody says that there is a card, so nothing is asked here.
    let desk = Desk::new();
    let giver = defmt::unwrap!(bluetooth.giver());
    roles.run(giver, Shelf::new(&KEPT, &desk), || Stamp::EARLIEST).await
}

/// Carries out what the keys ask for.
#[embassy_executor::task]
async fn person(keys: Keys, roles: &'static Roles) {
    let finder = Finder::new(roles, &KEPT);
    let port: &dyn Beacons = &finder;
    let yes = LastingYes::from_permit(&Pressed);
    let (mut app, mut remote) = (None, None);
    let mut has_phones = false;
    // As the shell has it: whether it is on, and whether by the person.
    let mut is_on = finder.is_left_on().then_some(true);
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
        REPORT.is_left_on.store(finder.is_left_on().into(), Relaxed);
        look.next().await;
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
            is_on = is_on.is_none().then_some(ok);
            match beacon(1).filter(|_| is_on.is_some()) {
                Some(beacon) => port.send(&beacon, &yes),
                None => port.rest(),
            }
            finder.keep(is_on == Some(true));
        }
        if left {
            app = if app.is_some() { None } else { Some(OfGuest::new(roles)) };
            if let (Some(app), Some(beacon)) = (&app, beacon(2)) {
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
fn beacon(number: u8) -> Option<Beacon> {
    let address = Address([0xC0, 0x01, 0x02, 0x03, 0x04, number]);
    let data = [4, 0xFF, 0xFF, 0xFF, number];
    Beacon::new(address, AddressKind::RandomStatic, Pace::between(200, 300), Power::up_to_dbm(-10), &data)
}

/// Shows what the person would see.
#[embassy_executor::task]
async fn watch(bluetooth: &'static Bluetooth) {
    let mut looker = defmt::unwrap!(bluetooth.state());
    loop {
        let state = match looker.changed().await {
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
