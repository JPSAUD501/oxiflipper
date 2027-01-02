// SPDX-License-Identifier: GPL-3.0-only

//! Puts all that needs the second core on trial: Bluetooth and its owner, the keys that nobody can read, random numbers,
//! and the flash.
//! scripts/bluetooth-test/run.py runs it in the emulator, plays the phone and the computer, and says if it held.
//!
//! Nothing is in the air until somebody presses a key:
//!
//! - Up: a device for the phone apps, that sends back whatever it gets.
//! - Down: a keyboard, which takes the radio from the phones until Up.
//! - Right: a beacon, on and off, beside whatever else there is.
//! - Left: nothing of all that.
//! - OK: the codes are the same. A keyboard types a letter. Otherwise, the flash and the keys are tried.
//! - Back: the codes are not the same, or the link ends. When nobody is there, it forgets all that paired.

#![no_std]
#![no_main]

use core::{
    array,
    future::poll_fn,
    ops::Range,
    sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
    task::{Context, Poll},
};

use cortex_m::asm;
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
use embassy_time::{Duration, Ticker};
use oxiflipper_bluetooth::{Address, AddressKind, Beacon, Name, Pace, Pairings, Power, battery, information};
use oxiflipper_hid::{BluetoothIdentity, Key, Keyboard, Report as Pressed};
use oxiflipper_ports::{Deed, Desk, LinkTrouble, Links, Peer, Permit, Which};
use oxiflipper_second_core::{About, BeaconOf, Book, Kind, Me, Shelf, Use, Why};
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
#[path = "../src/flash.rs"]
#[expect(dead_code, reason = "only the store writes it here")]
mod flash;
#[path = "../src/held.rs"]
#[expect(dead_code, reason = "nobody asks who holds it here")]
mod held;
#[expect(dead_code, reason = "it does not try all that there is")]
#[path = "../src/ports/links.rs"]
mod links;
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
#[path = "../src/secrets.rs"]
mod secrets;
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
    pub(crate) use crate::roles;
}

use arena::Arena;
use bluetooth::{Bluetooth, Order, State};
use flash::{Change, Flash, Page};
use links::{Everybody, Programs};
use ports::store::{
    self, Store,
    table::{Item, PHONES, REMOTE},
};
use random::Random;
use roles::Roles;
use second_core::SecondCore;
use secrets::{Block, Direction, Secrets, Slot};

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    /// One of [`state`], and the place of the [`Why`] in its list, from 1.
    state: AtomicU32,
    why: AtomicU32,
    /// What the person would read on the display.
    code: AtomicU32,
    /// 1.20.0 is 0x01140000, and the kind as ST counts it.
    version: AtomicU32,
    kind: AtomicU32,
    /// Bytes from the phone, and their sum.
    received: AtomicU32,
    sum: AtomicU32,
    lamps: AtomicU32,
    /// How often the flash and the keys were tried, and in how many ways they were not right.
    trials: AtomicU32,
    flash_faults: AtomicU32,
    key_faults: AtomicU32,
    has_own_key: AtomicU32,
    /// [`SEALED`] under the key of the first slot.
    sealed: [AtomicU32; 8],
    random: [AtomicU32; 4],
    /// The pairings that the store of the device has, as `.bt.keys` has them.
    phones: Record<{ Pairings::LONGEST }>,
    /// And as `.bt_hid.keys` of the remote.
    remote: Record<{ Pairings::LONGEST }>,
    /// run.py can leave a `.bt.keys` here before the first key.
    given: Record<{ Pairings::LONGEST }>,
}

/// One value of the store.
#[repr(C)]
struct Record<const MOST: usize> {
    length: AtomicU32,
    bytes: [AtomicU8; MOST],
}

static REPORT: Report = Report {
    mark: *b"oxi bluetooth t1",
    state: AtomicU32::new(0),
    why: AtomicU32::new(0),
    code: AtomicU32::new(0),
    version: AtomicU32::new(0),
    kind: AtomicU32::new(0),
    received: AtomicU32::new(0),
    sum: AtomicU32::new(0),
    lamps: AtomicU32::new(0),
    trials: AtomicU32::new(0),
    flash_faults: AtomicU32::new(0),
    key_faults: AtomicU32::new(0),
    has_own_key: AtomicU32::new(0),
    sealed: [const { AtomicU32::new(0) }; 8],
    random: [const { AtomicU32::new(0) }; 4],
    phones: Record::new(),
    remote: Record::new(),
    given: Record::new(),
};

impl<const MOST: usize> Record<MOST> {
    const fn new() -> Self {
        Self { length: AtomicU32::new(0), bytes: [const { AtomicU8::new(0) }; MOST] }
    }
}

impl<const MOST: usize> Record<MOST> {
    /// Puts there what the store has, which changes nothing when it is the same.
    fn show(&self, store: &Store, item: &Item) {
        let mut bytes = [0; MOST];
        let length = store.read(item, &mut bytes).unwrap_or(0);
        self.bytes.iter().zip(bytes).for_each(|(to, from)| to.store(from, Relaxed));
        self.length.store(length as u32, Relaxed);
    }

    /// What run.py left there, once.
    fn take(&self) -> Option<([u8; MOST], usize)> {
        let length = self.length.swap(0, Relaxed) as usize;
        (length > 0).then(|| (array::from_fn(|at| self.bytes[at].load(Relaxed)), length.min(MOST)))
    }
}

/// No program talks to this one.
struct Nobody;

impl Programs for Nobody {
    fn program(&self, _: usize) -> Option<Peer> {
        None
    }

    fn at_the_cable(&self) -> Option<Peer> {
        None
    }

    fn changes(&self, _: &Context<'_>) -> u32 {
        0
    }

    fn ask_again(&self) {}

    fn poll_deed(&self, _: &mut Context<'_>, _: Option<&str>, _: usize, _: &mut dyn FnMut(Deed)) -> Poll<usize> {
        Poll::Ready(0)
    }

    fn poll_forget(&self, _: &mut Context<'_>, which: Which) -> Poll<Result<(), LinkTrouble>> {
        Poll::Ready(if which == Which::All { Ok(()) } else { Err(LinkTrouble::NotFound) })
    }

    fn poll_free(&self, _: &mut Context<'_>, _: &str) -> Poll<Result<(), LinkTrouble>> {
        Poll::Ready(Err(LinkTrouble::NotFound))
    }
}

/// The person pressed Back for it.
struct Asked;

impl Permit for Asked {}

struct Parts {
    second_core: SecondCore,
    random: Random,
    secrets: Secrets,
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
    let (p, _) = clock::start();
    time::start(p.LPTIM1, |_| {});
    let parts: &Parts = defmt::unwrap!(cortex_m::singleton!(: Parts = Parts {
        second_core: SecondCore::new(),
        random: Random::new(p.RNG),
        secrets: Secrets::new(p.AES1),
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

mod state {
    pub const STARTING: u32 = 0;
    pub const RESTING: u32 = 1;
    pub const ALONE: u32 = 2;
    pub const CONNECTED: u32 = 3;
    pub const SHOWS_CODE: u32 = 4;
    pub const COMPARES_CODES: u32 = 5;
    pub const PAIRED: u32 = 6;
    pub const BROKEN: u32 = 7;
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
    spawner.spawn(defmt::unwrap!(watch(bluetooth)));
    spawner.spawn(defmt::unwrap!(answer(bluetooth)));
    let roles: &Roles =
        defmt::unwrap!(cortex_m::singleton!(: Roles = Roles::new(bluetooth, &parts.random, about(), me())));
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(&parts.flash, &parts.second_core)));
    spawner.spawn(defmt::unwrap!(store::run(store)));
    spawner.spawn(defmt::unwrap!(own(bluetooth, roles, store)));
    spawner.spawn(defmt::unwrap!(books(store)));
    spawner.spawn(defmt::unwrap!(person(keys, parts, roles)));
}

#[embassy_executor::task]
async fn own(bluetooth: &'static Bluetooth, roles: &'static Roles, store: &'static Store) {
    // Nobody says that there is a card, so nothing is asked here.
    let desk = Desk::new();
    let giver = defmt::unwrap!(bluetooth.giver());
    roles.run(giver, Shelf::new(store, &desk), &|| Stamp::EARLIEST).await
}

/// Between run.py and the store.
#[embassy_executor::task]
async fn books(store: &'static Store) {
    let mut look = Ticker::every(Duration::from_millis(100));
    loop {
        if let Some((bytes, length)) = REPORT.given.take() {
            defmt::unwrap!(store.keep(&PHONES, &bytes[..length]).ok());
        }
        REPORT.phones.show(store, &PHONES);
        REPORT.remote.show(store, &REMOTE);
        look.next().await;
    }
}

/// Carries out what the person asks for with the keys.
#[embassy_executor::task]
async fn person(keys: Keys, parts: &'static Parts, roles: &'static Roles) {
    let bluetooth = roles.bluetooth();
    let mut numbers = [0; 16];
    defmt::unwrap!(parts.random.fill(&mut numbers).await);
    for (to, word) in REPORT.random.iter().zip(numbers.as_chunks().0) {
        to.store(u32::from_le_bytes(*word), Relaxed);
    }

    roles.set_battery(42, battery::state(true, false));
    let mut keyboard = None;
    let mut has_beacon = false;
    let mut before = [false; 6];
    let mut look = Ticker::every(Duration::from_millis(20));
    loop {
        look.next().await;
        let now = [
            keys.up.is_low(),
            keys.down.is_low(),
            keys.left.is_low(),
            keys.right.is_low(),
            keys.ok.is_high(),
            keys.back.is_low(),
        ];
        let [up, down, left, right, ok, back] = array::from_fn(|key| now[key] && !before[key]);
        before = now;

        if up {
            roles.set_closed(false);
            roles.set_phones(true);
            keyboard = None;
        }
        if down {
            roles.set_closed(false);
            let profile = BluetoothIdentity::of_remote(me().address, me().name.as_str(), Name::EMPTY).profile();
            keyboard = roles.take("Remote", Use::Keyboard { book: Book::Remote, profile }, true).ok();
        }
        if left {
            roles.set_closed(true);
        }
        if right {
            has_beacon = !has_beacon;
            roles.set_beacon(BeaconOf::App, beacon().filter(|_| has_beacon));
        }
        if back {
            let state = bluetooth.now();
            if let State::ComparesCodes(..) = state {
                bluetooth.order(Order::Answer(false));
            } else if state.device().is_some() {
                bluetooth.order(Order::Disconnect);
            } else {
                let everybody = Everybody::new(roles, &Nobody);
                _ = poll_fn(|cx| everybody.poll_forget(cx, Which::All, &Asked)).await;
            }
        }
        if ok {
            match REPORT.state.load(Relaxed) {
                state::COMPARES_CODES => bluetooth.order(Order::Answer(true)),
                state::PAIRED if keyboard.is_some() => {
                    let mut pressed = Keyboard::default();
                    pressed.keys.press(Key::A);
                    for keyboard in [pressed, Keyboard::default()] {
                        if bluetooth.try_report(Pressed::Keyboard(keyboard)) {
                            poll_fn(|cx| bluetooth.poll_reported(cx)).await;
                        }
                    }
                }
                _ => {
                    try_the_flash(parts).await;
                    try_the_keys(parts).await;
                    REPORT.trials.fetch_add(1, Relaxed);
                }
            }
        }
    }
}

fn me() -> Me {
    Me { address: Address::of_chip(bluetooth::chip()), name: Name::new("Oxi"), case: None }
}

fn about() -> About {
    About {
        software: information::software_revision("0123abcd", "bluetooth-test", "1", "25-12-2026"),
        protocol: Name::new("0.25"),
    }
}

/// One that says who made it, with the number that Bluetooth keeps for tests, and nothing else.
fn beacon() -> Option<Beacon> {
    let address = Address([0xC0, 0x01, 0x02, 0x03, 0x04, 0x05]);
    let pace = Pace::between(200, 300);
    let data = [7, 0xFF, 0xFF, 0xFF, b'o', b'x', b'i', b'!'];
    Beacon::new(address, AddressKind::RandomStatic, pace, Power::up_to_dbm(-10), &data)
}

/// Shows what the person would see.
#[embassy_executor::task]
async fn watch(bluetooth: &'static Bluetooth) {
    let mut seen = 0;
    loop {
        let state = poll_fn(|cx| bluetooth.poll_state(cx, &mut seen));
        match select(state, bluetooth.hear(|said| said.lamps.take())).await {
            Either::First(now) => show(bluetooth, now),
            Either::Second(lamps) => {
                let bits =
                    u32::from(lamps.num_lock) | u32::from(lamps.caps_lock) << 1 | u32::from(lamps.scroll_lock) << 2;
                REPORT.lamps.store(bits, Relaxed);
            }
        }
    }
}

fn show(bluetooth: &Bluetooth, now: State) {
    if let Some(stack) = bluetooth.found().and_then(|found| found.stack) {
        let version = stack.version;
        REPORT.version.store(u32::from_be_bytes([version.major, version.minor, version.patch, 0]), Relaxed);
        let kind = match stack.kind {
            Kind::Full => 1,
            Kind::Light => 3,
            _ => 0,
        };
        REPORT.kind.store(kind, Relaxed);
    }
    let state = match now {
        State::Starting => state::STARTING,
        State::Resting => state::RESTING,
        State::Alone(why) => {
            let why = why.map_or(0, |why| match why {
                Why::Gone => 1,
                Why::NotPaired => 2,
                Why::Asked => 3,
                Why::Overrun => 4,
                Why::Restart => 5,
                Why::Silent => 6,
            });
            REPORT.why.store(why, Relaxed);
            state::ALONE
        }
        State::Connected(_) => state::CONNECTED,
        State::ShowsCode(_, code) => {
            REPORT.code.store(code.value(), Relaxed);
            state::SHOWS_CODE
        }
        State::ComparesCodes(_, code) => {
            REPORT.code.store(code.value(), Relaxed);
            state::COMPARES_CODES
        }
        State::Paired(_) => state::PAIRED,
        State::Broken(_) => state::BROKEN,
    };
    REPORT.state.store(state, Relaxed);
}

#[embassy_executor::task]
async fn answer(bluetooth: &'static Bluetooth) {
    let mut seen = 0;
    loop {
        let state = poll_fn(|cx| bluetooth.poll_state(cx, &mut seen)).await;
        if let State::Paired(_) = state {
            let mut same = seen;
            select(poll_fn(|cx| bluetooth.poll_state(cx, &mut same)), echo(bluetooth)).await;
        }
    }
}

/// Sends back what the phone sends.
async fn echo(bluetooth: &Bluetooth) {
    let mut bytes = [0; 200];
    loop {
        let length = bluetooth.hear(|_| Some(bluetooth.read(&mut bytes)).filter(|length| *length > 0)).await;
        let mut left = &bytes[..length];
        REPORT.sum.fetch_add(left.iter().map(|byte| u32::from(*byte)).sum(), Relaxed);
        REPORT.received.fetch_add(length as u32, Relaxed);
        while !left.is_empty() {
            let length = bluetooth.hear(|_| Some(bluetooth.try_write(left)).filter(|length| *length > 0)).await;
            left = &left[length..];
        }
    }
}

/// On the last page that nobody has.
async fn try_the_flash(parts: &Parts) {
    let faults = &REPORT.flash_faults;
    let Some(page) = Page::free().next_back() else {
        faults.fetch_add(1, Relaxed);
        return;
    };
    let Ok(mut writer) = parts.flash.take(&parts.second_core).await else {
        faults.fetch_add(1, Relaxed);
        return;
    };
    let check = |is_right: bool| _ = faults.fetch_add((!is_right).into(), Relaxed);
    let is_blank = |mut pieces: Range<usize>| {
        let mut there = [0; 8];
        pieces.all(|piece| page.read(piece * 8, &mut there).is_ok() && there == [0xFF; 8])
    };
    check(writer.make(Change::Erase(page)).await.is_ok());
    check(is_blank(0..512));
    let pieces: [flash::Piece; 32] = array::from_fn(|at| (0x0123_4567_89AB_CDEF ^ at as u64).to_le_bytes());
    for (piece, at) in pieces.iter().zip(8..) {
        check(writer.make(Change::Write(page, at, piece)).await.is_ok());
    }
    let mut there = [0; 256];
    check(page.read(64, &mut there).is_ok() && there == *pieces.as_flattened());
    check(is_blank(0..8));
    // What is there already cannot become something else.
    check(writer.make(Change::Write(page, 8, &[0x5A; 8])).await == Err(flash::Fault::NotWritten));
    check(writer.make(Change::Erase(page)).await.is_ok());
    check(is_blank(0..512));
}

/// The start, a block, and what the key of each slot of the factory makes of it, from upstream's `furi_hal_crypto.c`,
/// with the bytes in upstream's order.
#[rustfmt::skip]
const KNOWN: [(u128, u128, u128); 10] = [
    (0xac5d68b87974fc7f450282f1487e758a, 0x9f5cb1431753188c663d39459013a9de, 0xe99acee94de17f55cb8abff24d982767),
    (0x38e66a905e5b8aa670300472c242eaaf, 0xc598e917b8979e033314138fce740d54, 0x3427a7eaa898669bed43d393b5a2878e),
    (0x73d58efb0f4ba9790fde0e53447daafd, 0x34ba99599f7067e909ee640eb3bafb75, 0x6cf30178531b1132f0272fe37da6e2fd),
    (0x3c9af4432bfeeaae8cc6d160d29664a9, 0xdcfa6c9a6f0a3edc42f6ae0d3cf783af, 0xdf7f37652fdb7ccf5bb6e49c63c50fe0),
    (0x10ac7b63037f4318ec9d9cc401dc35a7, 0xea2de31f02991a7e6d934cb542f07a9b, 0x9b5cee440ed1cb5f289f1217596440bb),
    (0x262164e6d0f24749dc36cd680c910344, 0x535e04a249a0734956b0888c12a0e418, 0x94c2099862a72b93ed361f10bc26bd41),
    (0x7abdce9c247a2ab13c4f5a7d803efc0d, 0x7da7c5217f1295dd4d7701fa71882b7f, 0x4db22bc5964761f416e081c38eb99c9b),
    (0xcdddd30285654383f9ac752f21ef286b, 0xdc9bc5a76b845c377cec05a19f91173b, 0xc36b835590380fead165bf324f8e625b),
    (0xab7370e8e2560f58ab29a5b113475ee8, 0xeacfd99b86cd2b43544582c6fe731a1a, 0x8d5e27bc144f08a82b14895edf770431),
    (0x4f3c4377deed79a18d4c1ffddb96872e, 0x77b81b90b4b732768f8a5706c7dd0890, 0xc9f703f16c65ad4974be0054fda69c32),
];

/// It goes under a key and comes back. The start is what comes first.
const SEALED: ([u8; 16], [Block; 2]) = (*b"what comes first", [*b"two blocks, each", *b" after the other"]);

async fn try_the_keys(parts: &Parts) {
    /// Each four bytes the other way round, which is the order of the standard.
    fn turned(block: u128) -> Block {
        let mut block = block.to_be_bytes();
        block.as_chunks_mut::<4>().0.iter_mut().for_each(|word| word.reverse());
        block
    }
    let (secrets, core) = (&parts.secrets, &parts.second_core);
    for (at, (start, block, answer)) in (1..).zip(KNOWN) {
        let slot = defmt::unwrap!(Slot::new(at));
        let mut blocks = [turned(block)];
        let mut is_right = match secrets.open(core, slot, Direction::Encrypt, &turned(start)).await {
            Ok(mut cipher) => {
                cipher.go_on(&mut blocks);
                // Dropped with the key inside every other time, as when somebody goes back.
                (at % 2 == 0 || cipher.close().await.is_ok()) && blocks == [turned(answer)]
            }
            Err(_) => false,
        };
        let (start, mut blocks) = SEALED;
        for direction in [Direction::Encrypt, Direction::Decrypt] {
            match secrets.open(core, slot, direction, &start).await {
                // One at a time, because each depends on the one before.
                Ok(mut cipher) => blocks.chunks_mut(1).for_each(|block| cipher.go_on(block)),
                Err(_) => is_right = false,
            }
            if at == 1 && direction == Direction::Encrypt {
                for (to, word) in REPORT.sealed.iter().zip(blocks.as_flattened().as_chunks().0) {
                    to.store(u32::from_le_bytes(*word), Relaxed);
                }
            }
        }
        REPORT.key_faults.fetch_add((!is_right || blocks != SEALED.1).into(), Relaxed);
    }
    let has = async |number| secrets.has_key(core, defmt::unwrap!(Slot::new(number))).await;
    REPORT.key_faults.fetch_add((has(100).await != Ok(false)).into(), Relaxed);
    REPORT.has_own_key.store((has(11).await == Ok(true)).into(), Relaxed);
}
