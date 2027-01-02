// SPDX-License-Identifier: GPL-3.0-only

//! Puts on trial what an app does by Bluetooth: three made-up apps, one after the other, each a device with pairings of its
//! own. scripts/app-bluetooth-test/run.py runs it in the emulator, plays the phone and the computer, and says if it held.
//!
//! Nothing is in the air until somebody presses a key:
//!
//! - Up: phones find the device, or not any more.
//! - Down: the app that is open closes, and the next one opens. They are a sensor with services of its own, a serial port,
//!   a keyboard, and one with more services than the second core takes. After the last one none is open.
//! - OK: the codes are the same. Otherwise the app begins what it is, and after that it says something: the next value, or
//!   a letter.
//! - Right: the beacon of the app, on and off.
//! - Left: the app forgets who paired with it.
//! - Back: the codes are not the same. Otherwise it ends what the person has to see.

#![no_std]
#![no_main]

use core::{
    cell::RefCell,
    future::poll_fn,
    hint::black_box,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    task::{Context, Poll},
};

use cortex_m::{asm, peripheral::DWT};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    Peri,
    gpio::{Input, Pull},
    interrupt,
    interrupt::{InterruptExt, Priority},
    peripherals::IPCC,
};
use embassy_sync::blocking_mutex::{Mutex, raw::CriticalSectionRawMutex as Raw};
use embassy_time::{Duration, Ticker};
use oxiflipper_app_bluetooth::{AppBluetooth, Who};
use oxiflipper_bluetooth::{
    Address, AddressKind, Beacon, Characteristic, Name, Pace, Power, Properties, Security, Size, Uuid, information,
};
use oxiflipper_hid::{Key, Keyboard, Report as Pressed};
use oxiflipper_kit::{
    AppIdentity, Bluetooth as _, BluetoothProfile, BluetoothRole, BluetoothService, Ending, Leaves, News, Part,
    Refusal, Right, Rights,
};
use oxiflipper_ports::{Desk, Store, Unkept};
use oxiflipper_second_core::{About, AppFolder, Me, Shelf};
use oxiflipper_storage::Stamp;
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[expect(dead_code, reason = "it does not try all that there is")]
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/held.rs"]
#[expect(dead_code, reason = "nobody asks who holds it here")]
mod held;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/ports/app_bluetooth.rs"]
mod port;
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
#[path = "../src/stand.rs"]
#[expect(dead_code, reason = "only errands stand here")]
mod stand;
#[path = "../src/time.rs"]
mod time;
#[expect(dead_code, reason = "only one part rests here")]
#[path = "../src/turns.rs"]
mod turns;
mod platform {
    pub(crate) use crate::roles;
}

use arena::Arena;
use bluetooth::{Bluetooth, Order, State};
use port::RadioOfApp;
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
    /// The place of the app that is open, from 1.
    app: AtomicU32,
    /// What the last call was told: 0 when it went well, and otherwise one of [`refusal`].
    told: AtomicU32,
    /// What the app heard: how often somebody came and left, what it did not hear whole, how it ended, and the bytes.
    came: AtomicU32,
    left: AtomicU32,
    broken: AtomicU32,
    /// 1 when the person ended it, and otherwise 1 more than its [`refusal`].
    ended: AtomicU32,
    beacon_ended: AtomicU32,
    packets: AtomicU32,
    received: AtomicU32,
    sum: AtomicU32,
    lamps: AtomicU32,
    /// The most cycles that one call or one look at the news took.
    longest: AtomicU32,
    /// How many bytes of memory an app has here for itself.
    size: AtomicU32,
}

static REPORT: Report = Report {
    mark: *b"oxi app bluetoot",
    state: AtomicU32::new(0),
    code: AtomicU32::new(0),
    app: AtomicU32::new(0),
    told: AtomicU32::new(0),
    came: AtomicU32::new(0),
    left: AtomicU32::new(0),
    broken: AtomicU32::new(0),
    ended: AtomicU32::new(0),
    beacon_ended: AtomicU32::new(0),
    packets: AtomicU32::new(0),
    received: AtomicU32::new(0),
    sum: AtomicU32::new(0),
    lamps: AtomicU32::new(0),
    longest: AtomicU32::new(0),
    size: AtomicU32::new(size_of::<App>() as u32),
};

mod state {
    pub const STARTING: u32 = 0;
    pub const RESTING: u32 = 1;
    pub const ALONE: u32 = 2;
    pub const CONNECTED: u32 = 3;
    pub const COMPARES_CODES: u32 = 4;
    pub const PAIRED: u32 = 5;
    pub const BROKEN: u32 = 6;
}

const fn refusal(why: Refusal) -> u32 {
    match why {
        Refusal::NotPossible => 1,
        Refusal::InUse(_) => 2,
        Refusal::Missing(_) => 3,
        Refusal::NotAllowed(_) => 4,
        Refusal::Damaged | Refusal::Overloaded => 5,
        Refusal::Broken | Refusal::Card(_) | Refusal::File(_) => 6,
    }
}

/// What the device keeps, until the power goes.
struct Kept(Mutex<Raw, RefCell<[Record; 3]>>);

struct Record {
    name: &'static str,
    bytes: [u8; Shelf::LONGEST_APPS],
    length: usize,
}

static KEPT: Kept = Kept(Mutex::new(RefCell::new([
    Record::new("bluetooth.phones"),
    Record::new("bluetooth.known"),
    Record::new(Shelf::APPS),
])));

impl Record {
    const fn new(name: &'static str) -> Self {
        Self { name, bytes: [0; _], length: 0 }
    }
}

impl Store for Kept {
    fn show(&self, name: &str, text: &mut dyn FnMut(&[u8])) {
        self.0.lock(|records| {
            if let Some(record) = records.borrow().iter().find(|record| record.name == name) {
                text(record.bytes.get(..record.length).unwrap_or_default());
            }
        });
    }

    fn keep(&self, name: &str, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Unkept> {
        // What fills it may read the one from before.
        let mut bytes = [0; Shelf::LONGEST_APPS];
        let mut length = 0;
        while let Some(room) = bytes.get_mut(length..).filter(|room| !room.is_empty())
            && let new @ 1.. = fill(room)
        {
            length += new;
        }
        self.0.lock(|records| {
            let mut records = records.borrow_mut();
            let record = records.iter_mut().find(|record| record.name == name).ok_or(Unkept::Never)?;
            (record.bytes, record.length) = (bytes, length);
            Ok(())
        })
    }

    fn free(&self) -> usize {
        usize::MAX
    }

    fn is_failing(&self) -> bool {
        false
    }
}

type App = AppBluetooth<'static, RadioOfApp<'static>>;

struct Parts {
    second_core: SecondCore,
    random: Random,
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
    let mut core = defmt::unwrap!(cortex_m::Peripherals::take());
    core.DCB.enable_trace();
    core.DWT.enable_cycle_counter();
    let (p, _) = clock::start();
    time::start(p.LPTIM1, |_| {});
    let parts: &Parts = defmt::unwrap!(cortex_m::singleton!(: Parts = Parts {
        second_core: SecondCore::new(),
        random: Random::new(p.RNG),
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
    spawner.spawn(defmt::unwrap!(own(bluetooth, roles)));
    spawner.spawn(defmt::unwrap!(watch(bluetooth)));
    spawner.spawn(defmt::unwrap!(person(keys, bluetooth, roles)));
}

#[embassy_executor::task]
async fn own(bluetooth: &'static Bluetooth, roles: &'static Roles) {
    // Nobody says that there is a card, so nothing is asked here.
    let desk = Desk::new();
    let giver = defmt::unwrap!(bluetooth.giver());
    roles.run(giver, Shelf::new(&KEPT, &desk), &|| Stamp::EARLIEST).await
}

/// The apps: their folders, their names, and what the person let them do.
const APPS: [(&str, &str, Right); 4] = [
    ("sensor", "Sensor", Right::Accessory),
    ("modem", "Modem", Right::Accessory),
    ("clicker", "Clicker", Right::Keyboard),
    ("giant", "Giant", Right::Accessory),
];
const SENSOR: usize = 0;
const CLICKER: usize = 2;

/// Carries out what the keys ask for, and lets the app hear its news.
#[embassy_executor::task]
async fn person(keys: Keys, bluetooth: &'static Bluetooth, roles: &'static Roles) {
    let mut app: Option<App> = None;
    let mut at = APPS.len();
    let (mut has_phones, mut has_begun, mut has_beacon, mut value) = (false, false, false, 0);
    let mut bytes = [0; 512];
    let mut before = [false; 6];
    let mut look = Ticker::every(Duration::from_millis(20));
    loop {
        let news = poll_fn(|cx| match &mut app {
            Some(app) => timed(|| hear(app, cx, &mut bytes)),
            None => Poll::Pending,
        });
        if let Either::Second((channel, length)) = select(look.next(), news).await {
            // The app answers with the same: the sensor by the next characteristic, and the serial port by itself.
            let (answer, bytes) = (channel + u8::from(at == SENSOR), bytes.get(..length).unwrap_or_default());
            if let Some(app) = &mut app {
                tell(timed(|| app.send(answer, bytes)).map(drop));
            }
            continue;
        }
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

        if up {
            has_phones = !has_phones;
            roles.set_phones(has_phones);
        }
        if down {
            // The one from before is over first.
            timed(|| app = None);
            (has_begun, has_beacon) = (false, false);
            at = if at == APPS.len() { 0 } else { at + 1 };
            app = APPS.get(at).map(|(folder, name, right)| {
                let rights = Rights::NONE.with(*right);
                let folder = AppFolder::new(folder);
                port::open(roles, Who { device: me(), folder, name, named: rights, given: rights })
            });
            REPORT.app.store(if app.is_some() { at as u32 + 1 } else { 0 }, Relaxed);
        }
        if let State::ComparesCodes(..) = bluetooth.now()
            && (ok || back)
        {
            bluetooth.order(Order::Answer(ok));
            continue;
        }
        let Some(app) = &mut app else { continue };
        app.set_key(true);
        if left {
            has_begun = false;
            tell(timed(|| app.forget()));
        }
        if right {
            has_beacon = !has_beacon;
            match beacon().filter(|_| has_beacon) {
                Some(beacon) => tell(timed(|| app.beacon(&beacon))),
                None => app.stop(Part::Beacon),
            }
        }
        if back {
            has_begun &= at != CLICKER;
            timed(|| app.leave(Leaves::Back));
        }
        if ok && !has_begun {
            has_begun = true;
            tell(timed(|| begin_as(app, at)));
        } else if ok && at == CLICKER {
            let mut pressed = Keyboard::default();
            pressed.keys.press(Key::A);
            for keyboard in [pressed, Keyboard::default()] {
                tell(timed(|| app.press(Pressed::Keyboard(keyboard))));
            }
        } else if ok {
            value += 1;
            tell(timed(|| app.send(0, &[value])).map(drop));
        }
        app.set_key(false);
    }
}

const fn part(number: u128, properties: Properties, size: Size) -> Characteristic {
    let uuid = Uuid::Long(0x0123_4567_89AB_CDEF_0123_4567_89AB_0000 + number);
    Characteristic { uuid, properties, security: Security::Authenticated, size, report: None }
}

const WRITE: Properties = Properties::WRITE.and(Properties::WRITE_WITHOUT_RESPONSE);
const VALUE: Characteristic = part(1, Properties::READ.and(Properties::NOTIFY), Size::UpTo(20));
const WISH: Characteristic = part(2, WRITE, Size::UpTo(512));
const ANSWER: Characteristic = part(3, Properties::READ.and(Properties::INDICATE), Size::UpTo(512));
const LARGE: Characteristic = part(4, Properties::READ.and(WRITE), Size::Always(512));

fn begin_as(app: &mut App, at: usize) -> Result<(), Refusal> {
    let who = AppIdentity::default();
    let (service, sensor, giant) = (Uuid::Short(0xAA00), [VALUE, WISH, ANSWER], [LARGE; 4]);
    let own = |services| BluetoothProfile { who, service, appearance: 0x0540, services };
    let of_sensor = [BluetoothService { uuid: service, parts: &sensor }];
    let of_giant = [BluetoothService { uuid: service, parts: &giant }; 4];
    match at {
        SENSOR => app.be(BluetoothRole::Profile(&own(&of_sensor))),
        1 => app.be(BluetoothRole::Serial(who)),
        CLICKER => app.be(BluetoothRole::Controls(who)),
        _ => app.be(BluetoothRole::Profile(&own(&of_giant))),
    }
}

/// The next news that has bytes: their channel, and how many there are. The rest is counted.
fn hear(app: &mut App, cx: &mut Context<'_>, bytes: &mut [u8; 512]) -> Poll<(u8, usize)> {
    let how = |ending| match ending {
        Ending::Whole | Ending::Stopped => 1,
        Ending::Refused(why) => 1 + refusal(why),
    };
    while let Poll::Ready(news) = app.poll_news(cx) {
        match news {
            News::Connected(_, true) => _ = REPORT.came.fetch_add(1, Relaxed),
            News::Connected(_, false) => _ = REPORT.left.fetch_add(1, Relaxed),
            News::Broken(..) => _ = REPORT.broken.fetch_add(1, Relaxed),
            News::Lamps(lamps) => REPORT.lamps.store(u32::from(lamps.caps_lock), Relaxed),
            News::Ended(Part::Beacon, ending) => REPORT.beacon_ended.store(how(ending), Relaxed),
            News::Ended(_, ending) => REPORT.ended.store(how(ending), Relaxed),
            News::Lost(_, why) => REPORT.ended.store(1 + refusal(why), Relaxed),
            News::Bytes(_, channel, new) => {
                REPORT.packets.fetch_add(1, Relaxed);
                REPORT.received.fetch_add(new.len() as u32, Relaxed);
                REPORT.sum.fetch_add(new.iter().map(|byte| u32::from(*byte)).sum(), Relaxed);
                bytes.iter_mut().zip(new).for_each(|(to, byte)| *to = *byte);
                return Poll::Ready((channel, new.len()));
            }
            _ => {}
        }
    }
    Poll::Pending
}

fn tell(told: Result<(), Refusal>) {
    REPORT.told.store(told.map_or_else(refusal, |()| 0), Relaxed);
}

fn timed<T>(work: impl FnOnce() -> T) -> T {
    let start = DWT::cycle_count();
    let result = work();
    REPORT.longest.fetch_max(DWT::cycle_count().wrapping_sub(start), Relaxed);
    result
}

fn me() -> Me {
    Me { address: Address::of_chip(bluetooth::chip()), name: Name::new("Oxi"), case: None }
}

fn about() -> About {
    About {
        software: information::software_revision("0123abcd", "app-test", "1", "26-12-2026"),
        protocol: Name::new("0.25"),
    }
}

/// One that says who made it, with the number that Bluetooth keeps for tests, and nothing else.
fn beacon() -> Option<Beacon> {
    let address = Address([0xC0, 0x01, 0x02, 0x03, 0x04, 0x05]);
    let data = [4, 0xFF, 0xFF, 0xFF, 0x01];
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
            State::Connected(_) => state::CONNECTED,
            State::ShowsCode(_, code) | State::ComparesCodes(_, code) => {
                REPORT.code.store(code.value(), Relaxed);
                state::COMPARES_CODES
            }
            State::Paired(_) => state::PAIRED,
            State::Broken(_) => state::BROKEN,
        };
        REPORT.state.store(state, Relaxed);
    }
}
