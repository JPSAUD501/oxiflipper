// SPDX-License-Identifier: GPL-3.0-only

//! Puts all that needs the second core on trial: Bluetooth, the keys that nobody can read, random numbers, and the flash.
//! scripts/bluetooth-test/run.py runs it in the emulator, plays the phone and the computer, and says if it held.
//!
//! Nothing is in the air until somebody presses a key:
//!
//! - Up: a device for the phone apps, that sends back whatever it gets.
//! - Down: a keyboard.
//! - Right: a beacon, on and off, beside whatever else there is.
//! - Left: rest.
//! - OK: the codes are the same. A keyboard types a letter. Otherwise, the flash and the keys are tried.
//! - Back: the codes are not the same, or the link ends.

#![no_std]
#![no_main]

use core::{
    ops::Range,
    sync::atomic::{AtomicU8, AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::{Either3, select, select3};
use embassy_stm32::{
    gpio::{Input, Pull},
    interrupt,
    interrupt::{InterruptExt, Priority},
};
use embassy_time::{Duration, Ticker};
use oxiflipper_bluetooth::{
    Address, AddressKind, Beacon, Name, Pace, Pairings, Power, RootKeys, battery, information, serial,
};
use oxiflipper_hid::{BluetoothIdentity, Key, Keyboard, Report as Pressed};
use oxiflipper_second_core::{About, Kind, Role, Why};
use panic_probe as _;

#[expect(dead_code, reason = "it does not try all that there is")]
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[expect(dead_code, reason = "the store has a trial of its own")]
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/held.rs"]
#[expect(dead_code, reason = "nobody asks who holds it here")]
mod held;
#[path = "../src/random.rs"]
mod random;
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
#[path = "../src/time.rs"]
mod time;
#[expect(dead_code, reason = "only one part rests here")]
#[path = "../src/turns.rs"]
mod turns;

use bluetooth::{Bluetooth, Order, ROOM, State};
use flash::{Flash, Page};
use random::Random;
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
    /// The pairings as `.bt.keys` has them. run.py can leave one here before the first key.
    file_length: AtomicU32,
    file: [AtomicU8; Pairings::LONGEST],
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
    file_length: AtomicU32::new(0),
    file: [const { AtomicU8::new(0) }; Pairings::LONGEST],
};

struct Parts {
    second_core: SecondCore,
    random: Random,
    bluetooth: Bluetooth,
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
        bluetooth: Bluetooth::new(),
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
    spawner.spawn(defmt::unwrap!(bluetooth::run(p.IPCC, &parts.second_core, &parts.random, &parts.bluetooth)));
    spawner.spawn(defmt::unwrap!(watch(&parts.bluetooth)));
    spawner.spawn(defmt::unwrap!(answer(&parts.bluetooth)));
    spawner.spawn(defmt::unwrap!(person(keys, parts)));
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

/// Carries out what the person asks for with the keys.
#[embassy_executor::task]
async fn person(keys: Keys, parts: &'static Parts) {
    let bluetooth = &parts.bluetooth;
    let mut state = defmt::unwrap!(bluetooth.state());
    let mut numbers = [0; 16];
    defmt::unwrap!(parts.random.fill(&mut numbers).await);
    for (to, word) in REPORT.random.iter().zip(numbers.as_chunks().0) {
        to.store(u32::from_le_bytes(*word), Relaxed);
    }

    let mut is_keyboard = false;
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
        let [up, down, left, right, ok, back] = core::array::from_fn(|key| now[key] && !before[key]);
        before = now;

        if (up || down) && bluetooth.rest(&mut state).await {
            is_keyboard = down;
            let root_keys = load_the_file(parts).await;
            // It is still known in the role that begins after it.
            bluetooth.order(Order::Battery(42, battery::state(true, false))).await;
            bluetooth.order(Order::Be(role(is_keyboard), root_keys)).await;
        }
        if left {
            bluetooth.rest(&mut state).await;
        }
        if right {
            has_beacon = !has_beacon;
            bluetooth.order(Order::Beacon(beacon().filter(|_| has_beacon))).await;
        }
        if back {
            let is_comparing = REPORT.state.load(Relaxed) == state::COMPARES_CODES;
            bluetooth.order(if is_comparing { Order::Answer(false) } else { Order::Disconnect }).await;
        }
        if ok {
            match REPORT.state.load(Relaxed) {
                state::COMPARES_CODES => bluetooth.order(Order::Answer(true)).await,
                state::PAIRED if is_keyboard => {
                    let mut pressed = Keyboard::default();
                    pressed.keys.press(Key::A);
                    for keyboard in [pressed, Keyboard::default()] {
                        bluetooth.reports.send(Pressed::Keyboard(keyboard)).await;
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

fn role(is_keyboard: bool) -> Role {
    let flipper = Address::of_chip(bluetooth::chip());
    let about = About {
        software: information::software_revision("0123abcd", "bluetooth-test", "1", "25-12-2026"),
        protocol: Name::new("0.25"),
    };
    if is_keyboard {
        let profile = BluetoothIdentity::of_remote(flipper, "Oxi", Name::EMPTY).profile();
        Role::Keyboard { profile, about }
    } else {
        Role::Phone { profile: serial::profile(flipper, "Oxi", None), about, room: ROOM as u16 }
    }
}

/// One that says who made it, with the number that Bluetooth keeps for tests, and nothing else.
fn beacon() -> Option<Beacon> {
    let address = Address([0xC0, 0x01, 0x02, 0x03, 0x04, 0x05]);
    let pace = Pace::between(200, 300);
    let data = [7, 0xFF, 0xFF, 0xFF, b'o', b'x', b'i', b'!'];
    Beacon::new(address, AddressKind::RandomStatic, pace, Power::up_to_dbm(-10), &data)
}

/// The pairings that were kept, or none and new keys.
async fn load_the_file(parts: &Parts) -> RootKeys {
    let mut file = [0; Pairings::LONGEST];
    file.iter_mut().zip(&REPORT.file).for_each(|(to, from)| *to = from.load(Relaxed));
    let length = REPORT.file_length.load(Relaxed) as usize;
    match Pairings::read(&file[..length.min(file.len())]) {
        Ok(pairings) => {
            parts.bluetooth.load(pairings.devices).await;
            pairings.keys
        }
        Err(_) => {
            parts.bluetooth.load(&[]).await;
            let keys = defmt::unwrap!(parts.random.root_keys().await);
            keep(&keys, &[]);
            keys
        }
    }
}

fn keep(keys: &RootKeys, devices: &[u8]) {
    let start = Pairings { keys: *keys, devices }.start();
    let bytes = start.iter().chain(devices);
    REPORT.file.iter().zip(bytes).for_each(|(to, from)| to.store(*from, Relaxed));
    REPORT.file_length.store((start.len() + devices.len()) as u32, Relaxed);
}

/// Shows what the person would see, and keeps the pairings when they change.
#[embassy_executor::task]
async fn watch(bluetooth: &'static Bluetooth) {
    let mut state = defmt::unwrap!(bluetooth.state());
    let mut devices = [0; Pairings::MOST_DEVICE_BYTES];
    loop {
        match select3(state.changed(), bluetooth.changed(&mut devices), bluetooth.lamps.wait()).await {
            Either3::First(now) => show(bluetooth, now),
            Either3::Second(()) => {
                let mut file = [0; Pairings::LONGEST];
                file.iter_mut().zip(&REPORT.file).for_each(|(to, from)| *to = from.load(Relaxed));
                let file = &file[..REPORT.file_length.load(Relaxed) as usize];
                if let Ok(Pairings { keys, .. }) = Pairings::read(file) {
                    keep(&keys, &devices);
                }
            }
            Either3::Third(lamps) => {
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
    let mut state = defmt::unwrap!(bluetooth.state());
    loop {
        state.get_and(|state| matches!(state, State::Paired(_))).await;
        select(state.changed(), echo(bluetooth)).await;
    }
}

/// Sends back what the phone sends.
async fn echo(bluetooth: &Bluetooth) {
    let mut bytes = [0; 200];
    loop {
        let length = bluetooth.read(&mut bytes).await;
        let mut left = &bytes[..length];
        REPORT.sum.fetch_add(left.iter().map(|byte| u32::from(*byte)).sum(), Relaxed);
        REPORT.received.fetch_add(length as u32, Relaxed);
        while !left.is_empty() {
            left = &left[bluetooth.write(left).await..];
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
    check(writer.erase([page]).await.is_ok());
    check(is_blank(0..512));
    let pieces: [flash::Piece; 32] = core::array::from_fn(|at| (0x0123_4567_89AB_CDEF ^ at as u64).to_le_bytes());
    check(writer.write(page, 8, &pieces).await.is_ok());
    let mut there = [0; 256];
    check(page.read(64, &mut there).is_ok() && there == *pieces.as_flattened());
    check(is_blank(0..8));
    // What is there already cannot become something else.
    check(writer.write(page, 8, &[[0x5A; 8]]).await == Err(flash::Fault::NotWritten));
    check(writer.erase([page]).await.is_ok());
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
