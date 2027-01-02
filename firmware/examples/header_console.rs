// SPDX-License-Identifier: GPL-3.0-only

//! The drivers of the header, told what to do over TX and RX, one line for each thing. scripts/header-test/run.py puts them
//! on trial with it, in the emulator. A new line drops what the one before it is doing, wherever that is, which is how a
//! job of the firmware ends too.

#![no_std]
#![no_main]

use core::{
    cell::{Cell, RefCell},
    fmt::Write,
    future::poll_fn,
    pin::{Pin as Pinned, pin},
    task::Poll,
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::{
    select::{Either, select},
    yield_now,
};
use embassy_stm32::{
    gpio::{Level, Pull},
    i2c::Error,
    interrupt,
    interrupt::InterruptExt,
    pac, spi,
};
use embassy_time::{Duration, Timer, with_timeout};
use embedded_hal::i2c::Operation;
use oxiflipper_header::{Divider, Duty, Line, Parity, Pin, Scale, Source, Stop};
use oxiflipper_ports::{
    Broken, Bus, ByteFormat, HeardByte, Modules, Receiving, SerialEar, SerialLine, SerialListening, SerialPins, Taken,
    Uart, Wires,
};
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/bluetooth.rs"]
#[allow(dead_code, reason = "the board has it")]
mod bluetooth;
#[path = "../src/board.rs"]
#[allow(dead_code, reason = "this takes only some of it")]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/calendar.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod calendar;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/display.rs"]
#[allow(dead_code, reason = "the board has its wires")]
mod display;
#[path = "../src/feedback.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod feedback;
#[path = "../src/flash.rs"]
#[allow(dead_code, reason = "the board has it")]
mod flash;
#[path = "../src/gauge.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/keys.rs"]
#[allow(dead_code, reason = "the board has its wires")]
mod keys;
#[path = "../src/light.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod light;
#[path = "../src/log.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/ports"]
mod ports {
    pub mod gps;
    pub mod modules;
    pub mod pins;
    pub mod serial_ear;
    pub mod wires;
}
#[path = "../src/power.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod power;
#[path = "../src/random.rs"]
#[allow(dead_code, reason = "the board has it")]
mod random;
#[path = "../src/restart.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod restart;
#[path = "../src/second_core.rs"]
#[allow(dead_code, reason = "the board has it")]
mod second_core;
#[path = "../src/secrets.rs"]
#[allow(dead_code, reason = "the board has it")]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod shared;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod sleep;
#[path = "../src/speaker.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod speaker;
#[path = "../src/strip.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod urgent;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

use header::{
    Header,
    clock_out::ClockOut,
    converter::{Converter, Inside},
    edges::{Change, Edges, News, Watch},
    five_volts, modules,
    one_wire::Asks,
    owner::{Ask, Brings, Loan, Parts},
    pulses::Beats,
    serial::{Came, Port, Ways, Which, Wiring},
    wires::{ADDRESSES, Chip, Chips, Format, Words},
};
use shared::Shared;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let board = board::Board::take();
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    let arena: &arena::Arena =
        defmt::unwrap!(cortex_m::singleton!(: arena::Arena = defmt::unwrap!(arena::Arena::take())));
    arena.share();
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    for port in Which::ALL {
        tasks.spawn(defmt::unwrap!(modules::run(port, shared)));
    }
    tasks.spawn(defmt::unwrap!(console(shared)));
    loop {
        asm::wfi();
    }
}

type Text = heapless::String<160>;
type Why = heapless::String<64>;

/// Puts what was heard together until the end of a line. What comes after that is for the next one.
struct Lines {
    text: Text,
    bytes: [u8; 64],
    waiting: core::ops::Range<usize>,
}

impl Lines {
    const fn new() -> Self {
        Self { text: Text::new(), bytes: [0; 64], waiting: 0..0 }
    }

    async fn next(&mut self, port: &Spoken<'_>) -> Text {
        loop {
            for place in self.waiting.by_ref() {
                match self.bytes[place] {
                    b'\n' => return core::mem::take(&mut self.text),
                    byte => _ = self.text.push(byte.into()),
                }
            }
            match port.hear(&mut self.bytes).await {
                Came::Bytes(count) => self.waiting = 0..count,
                Came::Quiet => {}
                Came::Late(_) | Came::Wrong(_) => self.text.clear(),
            }
        }
    }
}

/// The port of the console, which hears the next line while a job still speaks.
struct Spoken<'h>(RefCell<Port<'h>>);

impl Spoken<'_> {
    async fn hear(&self, bytes: &mut [u8]) -> Came {
        poll_fn(|context| self.0.borrow_mut().poll_hear(context, bytes)).await
    }

    async fn say(&self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let count = self.0.borrow_mut().say(bytes).unwrap_or(bytes.len());
            bytes = &bytes[count..];
            poll_fn(|context| self.0.borrow_mut().poll_out(context)).await;
        }
    }
}

macro_rules! say {
    ($speaks:expr, $($what:tt)*) => {{
        let mut text = Text::new();
        _ = writeln!(text, $($what)*);
        $speaks.say(text.as_bytes()).await;
    }};
}

#[embassy_executor::task]
async fn console(shared: &'static Shared) {
    let mut lines = Lines::new();
    loop {
        let away = {
            // A module may be there, and this is the only way to talk to the console.
            let ask = Ask::new("console", Parts::SERIAL).taking_over(true);
            let header = lend(ask).await;
            let away = {
                let port = Port::new(&header, Which::Usart, Line::at(115_200), Wiring::plain(Ways::Both));
                let port = Spoken(RefCell::new(defmt::unwrap!(port.ok())));
                say!(port, "ready");
                talk(shared, &mut lines, &port).await
            };
            match away {
                Away::For(seconds) => seconds,
                Away::ToBeAClock => {
                    be_a_clock(&header, &mut lines).await;
                    0
                }
            }
        };
        // A module or the log may have the port meanwhile, and the log waits for this line.
        if let Some(rest) = away.checked_sub(1) {
            Timer::after_secs(1).await;
            log::say!(oxiflipper_services::log::Level::Info, "test", "a line while nobody talks");
            Timer::after_secs(rest).await;
        }
    }
}

async fn lend(ask: Ask<'_>) -> Loan {
    defmt::unwrap!(defmt::unwrap!(ask.lend().ok()).await.ok())
}

/// All that one line may need.
const REST: Parts = Parts::LOW_POWER_SERIAL
    .and(Parts::pins([Pin::A7, Pin::A6, Pin::A4, Pin::B3, Pin::B2, Pin::C3, Pin::Swc, Pin::Sio]))
    .and(Parts::pins([Pin::OneWire]))
    .and(Parts::CONVERTER)
    .and(Parts::LOW_POWER_TIMER_2)
    .and(Parts::I2C)
    .and(Parts::CHANGES)
    .and(Parts::line(0))
    .and(Parts::line(1))
    .and(Parts::line(4));

/// Why the console lets go of TX and RX.
enum Away {
    /// This many seconds.
    For(u64),
    /// TX is needed for that.
    ToBeAClock,
}

/// Each line on RX is a clock for TX, by its place in the list and by that of its divider, until one says `end`.
async fn be_a_clock(header: &Header<'_>, lines: &mut Lines) {
    let wiring = Wiring::plain(Ways::Hears);
    let port = Spoken(RefCell::new(defmt::unwrap!(Port::new(header, Which::Usart, Line::at(115_200), wiring).ok())));
    let mut clock: Option<ClockOut<'_>> = None;
    loop {
        let line = lines.next(&port).await;
        let mut numbers = line.split_ascii_whitespace().map_while(|word| word.parse::<usize>().ok());
        let (Some(source), Some(divider)) = (
            numbers.next().and_then(|place| Source::ALL.get(place)),
            numbers.next().and_then(|place| Divider::ALL.get(place)),
        ) else {
            return;
        };
        if let Some(clock) = &mut clock {
            defmt::unwrap!(clock.change(*source, *divider).await);
        } else {
            clock = Some(defmt::unwrap!(ClockOut::new(header, *source, *divider).await));
        }
    }
}

/// Until somebody sends it away.
async fn talk(shared: &'static Shared, lines: &mut Lines, port: &Spoken<'_>) -> Away {
    let mut line = lines.next(port).await;
    loop {
        let mut words = line.split_ascii_whitespace();
        match words.next() {
            Some("leave") => {
                say!(port, "bye");
                return Away::For(number(words.next()).into());
            }
            Some("be-a-clock") => {
                say!(port, "bye");
                return Away::ToBeAClock;
            }
            // What came on this very port.
            Some("order-here") => {
                say!(port, "sleeps");
                let heard = order(port).await;
                say!(port, "{heard}");
                line = lines.next(port).await;
                continue;
            }
            _ => {}
        }
        let next = {
            let job = async {
                if let Some(ask) = line.strip_prefix("port ") {
                    if let Err(why) = use_port(shared, ask, port).await {
                        say!(port, "no: {why}");
                    }
                    return core::future::pending().await;
                }
                let mut bench = shared.bench.take().await;
                let loan = lend(Ask::new("console", REST).taking_over(true)).await;
                let header = loan.with(Brings::bench(&mut bench));
                if let Err(why) = act(&header, &line, port).await {
                    say!(port, "no: {why}");
                }
                core::future::pending::<()>().await;
            };
            match select(lines.next(port), job).await {
                Either::First(line) => line,
                Either::Second(()) => return Away::For(0),
            }
        };
        line = next;
    }
}

/// How long the bus waits for a chip that holds it.
const PATIENCE: Duration = Duration::from_millis(50);

/// The addresses that answer, one bit for each, and those of which that is unclear.
async fn scan(chips: &mut Chips<'_>) -> (u128, u128) {
    let (mut found, mut unclear) = (0, 0);
    for address in ADDRESSES {
        match chips.talk(address.into(), &mut [Operation::Write(&[])], PATIENCE).await {
            Ok(()) => found |= 1 << address,
            Err(Error::Nack) => {}
            Err(_) => unclear |= 1 << address,
        }
    }
    (found, unclear)
}

/// All that came while nobody read for some seconds, in the order in which it is told.
async fn order(port: &Spoken<'_>) -> Text {
    Timer::after_secs(3).await;
    let mut text = Text::new();
    let mut bytes = [0; 16];
    while let Some(came) = port.0.borrow_mut().look(&mut bytes) {
        _ = match came {
            Came::Bytes(count) => write!(text, "{} ", bytes[..count].escape_ascii()),
            came => write!(text, "{came:?} "),
        };
    }
    text
}

fn number(word: Option<&str>) -> u32 {
    word.and_then(|word| match word.strip_prefix("0x") {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => word.parse().ok(),
    })
    .unwrap_or(0)
}

fn pull(word: Option<&str>) -> Pull {
    match word {
        Some("up") => Pull::Up,
        Some("down") => Pull::Down,
        _ => Pull::None,
    }
}

fn level(word: Option<&str>) -> Level {
    if word == Some("high") { Level::High } else { Level::Low }
}

fn why(error: impl core::fmt::Debug) -> Why {
    let mut text = Why::new();
    _ = write!(text, "{error:?}");
    text
}

/// What one line asks for. All that it has is let go of when the next line comes.
async fn act(header: &Header<'_>, line: &str, speaks: &Spoken<'_>) -> Result<(), Why> {
    let mut words = line.split_ascii_whitespace();
    let what = words.next().unwrap_or("");
    let pin = |words: &mut core::str::SplitAsciiWhitespace<'_>| {
        words.next().and_then(Pin::find).ok_or_else(|| why("which pin?"))
    };
    match what {
        "rest" => say!(speaks, "rests"),
        "hear" => {
            let mut wire = header.pin(pin(&mut words)?).map_err(why)?;
            wire.hear(pull(words.next()));
            Timer::after_millis(1).await;
            say!(speaks, "{:?}", wire.level());
            core::future::pending().await
        }
        "drive" | "open" => {
            let mut wire = header.pin(pin(&mut words)?).map_err(why)?;
            let level = level(words.next());
            if what == "drive" {
                wire.drive(level);
            } else {
                wire.drive_open(level, pull(words.next()));
            }
            Timer::after_millis(1).await;
            say!(speaks, "is {:?}", wire.level());
            core::future::pending().await
        }
        // Two that want the same, in one job.
        "twice" => {
            let which = pin(&mut words)?;
            let _first = header.pin(which).map_err(why)?;
            header.pin(which).map_err(why)?;
        }
        "watch" => {
            let news = News::new();
            // SAFETY: both are of this command, which drops them.
            let mut watch = unsafe { Watch::new(header, &news) }.map_err(why)?;
            let first = pin(&mut words)?;
            watch.add(first, pull(words.next()), Edges::Both).map_err(why)?;
            say!(speaks, "watching");
            let mut last = header::edges::now();
            loop {
                match watch.next().await {
                    Change::To { is_high, at, .. } => {
                        say!(speaks, "{} after {}", if is_high { "high" } else { "low" }, at.since(last));
                        last = at;
                    }
                    Change::Missed(_) => say!(speaks, "missed some"),
                }
            }
        }
        // Nobody reads until the second pin is high, and then all that is there.
        "storm" => {
            let news = News::new();
            // SAFETY: both are of this command, which drops them.
            let mut watch = unsafe { Watch::new(header, &news) }.map_err(why)?;
            watch.add(pin(&mut words)?, Pull::None, Edges::Both).map_err(why)?;
            let mut enough = header.pin(pin(&mut words)?).map_err(why)?;
            enough.hear(Pull::Down);
            say!(speaks, "watching");
            while enough.level() == Level::Low {
                Timer::after_millis(1).await;
            }
            let mut heard = 0;
            while let Change::To { .. } = watch.next().await {
                heard += 1;
            }
            say!(speaks, "{heard} heard, and too late for more");
            _ = watch.next().await;
            say!(speaks, "and it goes on");
        }
        "volts" => {
            let which = pin(&mut words)?;
            let scale = if words.next() == Some("wide") { Scale::Wide } else { Scale::Fine };
            let mut converter = Converter::new(header, scale).await.map_err(why)?;
            let mut wire = header.pin(which).map_err(why)?;
            let steps = converter.read(&mut wire).await.map_err(why)?;
            say!(speaks, "{steps} steps, {} mV", scale.millivolts(steps));
        }
        "inside" => {
            let mut converter = Converter::new(header, Scale::Wide).await.map_err(why)?;
            let factory = Converter::factory();
            let reference = converter.read_inside(Inside::Reference).await;
            let heat = converter.read_inside(Inside::Heat).await;
            let backup = converter.read_inside(Inside::Backup).await;
            say!(
                speaks,
                "compares with {:?} mV, {:?} tenths of a degree, {} mV",
                factory.compares_with(reference),
                factory.heat(heat, Scale::Wide),
                Scale::Wide.millivolts(backup) * 3
            );
        }
        // Again and again, to be dropped in the middle of one.
        "volts-on" => {
            let mut converter = Converter::new(header, Scale::Fine).await.map_err(why)?;
            say!(speaks, "on");
            loop {
                converter.read_inside(Inside::Reference).await;
                // In the emulator this one and the two buses are done before anybody waits for them.
                yield_now().await;
            }
        }
        "pulses" => {
            let which = pin(&mut words)?;
            let (hertz, percent) = (number(words.next()), number(words.next()));
            let duty = Duty::percent(percent as u8).ok_or_else(|| why("how much?"))?;
            let beats = Beats::new(header, which, hertz, duty).map_err(why)?;
            say!(speaks, "{} mHz", beats.now().millihertz());
            core::future::pending().await
        }
        "scan" => {
            let mut chips = Chips::new(header, 100_000).map_err(why)?;
            let (chips, unclear) = scan(&mut chips).await;
            say!(speaks, "found {chips:#x}, unclear {unclear:#x}");
        }
        "scan-on" => {
            let mut chips = Chips::new(header, 100_000).map_err(why)?;
            say!(speaks, "on");
            loop {
                scan(&mut chips).await;
                yield_now().await;
            }
        }
        "chip" => {
            let (address, register) = (number(words.next()) as u8, number(words.next()) as u8);
            let mut chips = Chips::new(header, 400_000).map_err(why)?;
            if let Some(value) = words.next() {
                let bytes = [register, number(Some(value)) as u8];
                chips.talk(address.into(), &mut [Operation::Write(&bytes)], PATIENCE).await.map_err(why)?;
                Timer::after_millis(10).await;
            }
            let mut bytes = [0; 2];
            let steps = &mut [Operation::Write(&[register]), Operation::Read(&mut bytes)];
            chips.talk(address.into(), steps, PATIENCE).await.map_err(why)?;
            say!(speaks, "{:02x} {:02x}", bytes[0], bytes[1]);
        }
        // What a CC1101 says that it is.
        "radio" => {
            let mut chip = Chip::new(header, Format::bytes(4_000_000, spi::MODE_0)).map_err(why)?;
            let bytes = who(&mut chip).await.map_err(why)?;
            say!(speaks, "{:02x} {:02x}", bytes[1], bytes[3]);
        }
        "radio-on" => {
            let mut chip = Chip::new(header, Format::bytes(250_000, spi::MODE_0)).map_err(why)?;
            say!(speaks, "on");
            chip.select();
            loop {
                let mut words = Words::new();
                words.0.as_chunks_mut().0.iter_mut().for_each(|words| *words = WHO);
                chip.swap(&mut words, Words::MOST).await.map_err(why)?;
                yield_now().await;
            }
        }
        // Says back what comes on C0, and tells what was wrong with it.
        "echo" => {
            let speed = number(words.next());
            let (bits, parity, stop) = match words.next() {
                Some("8E1") => (8, Parity::Even, Stop::One),
                Some("7O2") => (7, Parity::Odd, Stop::Two),
                _ => (8, Parity::None, Stop::One),
            };
            let format = Line { speed, bits, parity, stop };
            // So that the reader comes too late.
            let sleeps = number(words.next());
            let mut wiring = Wiring::plain(Ways::Both);
            if let Some(word) = words.next() {
                wiring.turns = Some((Pin::find(word).ok_or_else(|| why("which pin?"))?, Level::Low));
            }
            let mut port = Port::new(header, Which::Lpuart, format, wiring).map_err(why)?;
            say!(speaks, "open at {}", port.speed());
            let mut bytes = [0; 128];
            loop {
                if sleeps > 0 {
                    Timer::after_millis(sleeps.into()).await;
                }
                match port.hear(&mut bytes).await {
                    Came::Bytes(count) => port.send(&bytes[..count]).await,
                    Came::Quiet => {}
                    came => say!(speaks, "{came:?}"),
                }
            }
        }
        "order" => {
            let port = Port::new(header, Which::Lpuart, Line::at(115_200), Wiring::plain(Ways::Hears)).map_err(why)?;
            say!(speaks, "sleeps");
            let heard = order(&Spoken(RefCell::new(port))).await;
            say!(speaks, "{heard}");
        }
        "clock" => {
            ClockOut::new(header, Source::Crystal, Divider::One).await.map_err(why)?;
        }
        // Says so much that the next line comes in the middle of it.
        "chatter" => {
            let mut port =
                Port::new(header, Which::Lpuart, Line::at(1_200), Wiring::plain(Ways::Speaks)).map_err(why)?;
            say!(speaks, "on");
            loop {
                port.send(&[b'x'; 200]).await;
            }
        }
        "key" => {
            let mut wire = Asks::new(header, Pin::OneWire).map_err(why)?;
            // The times are upstream's normal ones.
            let is_nobody = wire.slot(480, 70, 410).await;
            if is_nobody {
                return Err(why("nobody is there"));
            }
            for bit in 0..8 {
                let (low, rest) = if 0x33 >> bit & 1 == 1 { (9, 64) } else { (64, 14) };
                wire.slot(low, 0, rest).await;
            }
            let mut number = 0_u64;
            for bit in 0..64 {
                number |= u64::from(wire.slot(9, 6, 55).await) << bit;
            }
            say!(speaks, "key {:016x}", number.swap_bytes());
        }
        "five" => {
            match words.next() {
                Some("on") => five_volts::switch(true),
                Some("off") => five_volts::switch(false),
                _ => {}
            }
            Timer::after_millis(300).await;
            say!(speaks, "{:?}", five_volts::state());
        }
        // For as long as this runs, and one of two goes at once.
        "feed" => {
            let _feed = five_volts::Feed::new();
            drop(five_volts::Feed::new());
            Timer::after_millis(300).await;
            say!(speaks, "{:?}", five_volts::state());
            core::future::pending().await
        }
        "listen" => {
            modules::listen(match words.next() {
                Some("usart") => Some(Which::Usart),
                Some("lpuart") => Some(Which::Lpuart),
                _ => None,
            });
            say!(speaks, "listens");
        }
        "log" => {
            let place = (words.next() == Some("on")).then_some((Which::Usart, Line::at(230_400)));
            modules::log_to(place).map_err(why)?;
            log::say!(oxiflipper_services::log::Level::Info, "test", "a line of the log");
            say!(speaks, "logs");
        }
        _ => return Err(why("what?")),
    }
    Ok(())
}

/// The ports that a job asks through, over the same drivers. Only the console has anything else of the header meanwhile.
async fn use_port(shared: &'static Shared, line: &str, speaks: &Spoken<'_>) -> Result<(), Why> {
    let mut words = line.split_ascii_whitespace();
    let what = words.next().unwrap_or("");
    let taken = |taken: Taken| {
        let mut text = Why::new();
        _ = write!(text, "taken by {:?}", taken.by.as_str());
        text
    };
    match what {
        "module" => {
            let module = ports::modules::Plugged;
            match (module.connected(), module.last_end()) {
                (Some(there), _) => say!(speaks, "there at {}", there.speed),
                (None, end) => say!(speaks, "nobody, {end:?}"),
            }
        }
        // Says what it hears, and says it back once there is a `!` in it.
        "ear" => {
            let mut ear = ports::serial_ear::Ear::default();
            let line = second(number(words.next()));
            let mut listening = SerialListening::begin(&mut ear, &line, words.next() == Some("over")).map_err(taken)?;
            say!(speaks, "listens");
            let mut bytes = [0; 128];
            loop {
                match listening.hear(&mut bytes).await {
                    HeardByte::Bytes(count) => {
                        let bytes = &bytes[..count];
                        if bytes.contains(&b'!') {
                            listening.send(bytes, &OnAWire).await.map_err(taken)?;
                        }
                        say!(speaks, "{}", bytes.escape_ascii());
                    }
                    HeardByte::Broken(Broken::Quiet) => {}
                    HeardByte::Broken(what) => say!(speaks, "{what:?}"),
                    HeardByte::Taken(by) => say!(speaks, "{}", taken(by)),
                }
            }
        }
        // Another one that asks hears who has it, and one that takes over has it for a second.
        "lose" => {
            let line = second(115_200);
            let mut ear = ports::serial_ear::Ear::default();
            let mut listening = SerialListening::begin(&mut ear, &line, false).map_err(taken)?;
            say!(speaks, "listens");
            let heard = Cell::new(0);
            let hears = async {
                let mut bytes = [0; 128];
                loop {
                    if let HeardByte::Bytes(count) = listening.hear(&mut bytes).await {
                        let refused = ports::serial_ear::Ear::default().begin(&line, false).err().map(taken);
                        say!(speaks, "{}, {}", bytes[..count].escape_ascii(), refused.unwrap_or_default());
                        heard.set(heard.get() + 1);
                    }
                }
            };
            select(hears, once_heard(&heard, |by| Ask::new(by, Parts::LOW_POWER_SERIAL).taking_over(true))).await;
        }
        "lose-chip" => {
            let mut wires = ports::wires::TwoWires::default();
            let mut bus = Bus::take(&mut wires, false).map_err(taken)?;
            let read = Cell::new(0);
            let reads = async {
                let mut last = embassy_time::Instant::now();
                loop {
                    let mut bytes = [0; 2];
                    // Until the job asks again it does not notice that it lost them.
                    let done = bus.read(0x30, &[5], &mut bytes).await;
                    if last.elapsed() > Duration::from_millis(900) {
                        break say!(speaks, "back, {done:?} {:02x}", bytes[0]);
                    }
                    last = embassy_time::Instant::now();
                    read.set(read.get() + 1);
                    Timer::after_millis(5).await;
                }
            };
            select(reads, once_heard(&read, |by| Ask::new(by, Parts::pin(Pin::C0)).taking_over(true))).await;
        }
        // Lets go of the port as soon as all is sent, after one that it drops halfway.
        "send" => {
            let mut ear = ports::serial_ear::Ear::default();
            ear.begin(&second(number(words.next())), true).map_err(taken)?;
            if words.next() == Some("dropped") {
                once(poll_fn(|context| ear.poll_send(context, b"dropped "))).await;
            }
            let bytes: [u8; 200] = core::array::from_fn(|place| b'a' + (place % 26) as u8);
            let mut left = &bytes[..];
            while !left.is_empty() {
                left = &left[poll_fn(|context| ear.poll_send(context, left)).await.map_err(taken)?..];
            }
            ear.rest();
            say!(speaks, "sent");
        }
        // Pin 4 before it sends, while it does and after. Then RTS and DTR on 3 and 5, before they are told and once the
        // first one is raised.
        "turns" => {
            let level = |port: pac::gpio::Gpio, pin: usize| match port.moder().read().moder(pin) {
                pac::gpio::vals::Moder::Output if port.idr().read().idr(pin) == pac::gpio::vals::Idr::High => "high",
                pac::gpio::vals::Moder::Output => "low",
                _ => "free",
            };
            let turn = || level(pac::GPIOA, 4);
            let lines = || [level(pac::GPIOA, 6), level(pac::GPIOB, 3)];
            let lines_at = Some([oxiflipper_ports::Pin::A6, oxiflipper_ports::Pin::B3]);
            let line = SerialLine { sends_high: Some(true), lines: lines_at, ..second(1_200) };
            let mut ear = ports::serial_ear::Ear::default();
            ear.begin(&line, false).map_err(taken)?;
            let mut byte = [0];
            // It has the port once it was asked for something.
            _ = with_timeout(Duration::from_millis(50), poll_fn(|context| ear.poll_hear(context, &mut byte))).await;
            let (before, untold) = (turn(), lines());
            ear.tell(true, false);
            once(poll_fn(|context| ear.poll_send(context, &[0x55; 40]))).await;
            Timer::after_millis(100).await;
            let (sends, told) = (turn(), lines());
            Timer::after_millis(500).await;
            let after = turn();
            ear.rest();
            say!(speaks, "{before} {sends} {after} {untold:?} {told:?} {} {:?}", turn(), lines());
        }
        // While a radio works, which is what the CC1101 stands for here. After the first words of the GPS another job wants
        // its pins for a second.
        "gps" => {
            let mut bench = shared.bench.take().await;
            let loan = lend(Ask::new("radio", Parts::pins([Pin::A7, Pin::A6, Pin::B3, Pin::A4]))).await;
            let header = loan.with(Brings::bench(&mut bench));
            let mut radio = Chip::new(&header, Format::bytes(4_000_000, spi::MODE_0)).map_err(why)?;
            let mut receiver = ports::gps::Receiver::new(shared);
            let mut gps = Receiving::new(&mut receiver, SerialPins::Pins15And16, 9_600);
            gps.set_speed(number(words.next()));
            say!(speaks, "listens");
            let heard = Cell::new(0);
            let hears = async {
                let mut text = Text::new();
                loop {
                    Timer::after_millis(100).await;
                    let mut bytes = [0; 64];
                    let count = gps.read(&mut bytes);
                    let who = who(&mut radio).await.map_err(why)?;
                    for byte in &bytes[..count] {
                        match byte {
                            b'\n' => {
                                heard.set(heard.get() + 1);
                                say!(speaks, "{} by radio {:02x}, {:?}", text, who[3], five_volts::state());
                                text.clear();
                            }
                            byte => _ = text.push((*byte).into()),
                        }
                    }
                }
            };
            let other = once_heard(&heard, |by| Ask::new(by, Parts::LOW_POWER_SERIAL));
            match select(hears, other).await {
                Either::First(done) => return done,
                Either::Second(()) => {}
            }
        }
        // A read, or a write with a value. `dropped` leaves one halfway before it.
        "chip" | "dropped" => {
            let mut wires = ports::wires::TwoWires::default();
            wires.take(words.next() == Some("over")).map_err(taken)?;
            if what == "dropped" {
                once(poll_fn(|context| wires.poll_talk(context, 0x55, &[0], &mut [0; 32]))).await;
            }
            let mut bus = Bus::take(&mut wires, false).map_err(taken)?;
            let (address, register) = (number(words.next()) as u8, number(words.next()) as u8);
            if let Some(value) = words.next() {
                bus.write(address, &[register, number(Some(value)) as u8], &OnAWire).await.map_err(why)?;
            }
            let mut bytes = [0; 2];
            bus.read(address, &[register], &mut bytes).await.map_err(why)?;
            let is_there = bus.is_there(address + 1).await.map_err(why)?;
            say!(speaks, "{:02x} {:02x}, next {is_there}", bytes[0], bytes[1]);
        }
        "scan" => {
            let mut wires = ports::wires::TwoWires::default();
            let mut bus = Bus::take(&mut wires, true).map_err(taken)?;
            let mut text = Text::new();
            for address in 0x08..=0x77 {
                if bus.is_there(address).await.map_err(why)? {
                    _ = write!(text, " {address:#x}");
                }
            }
            say!(speaks, "found{text}");
        }
        "sizes" => {
            say!(
                speaks,
                "ear {}, gps {}, wires {}",
                size_of::<ports::serial_ear::Ear>(),
                size_of::<ports::gps::Receiver>(),
                size_of::<ports::wires::TwoWires>()
            );
        }
        _ => return Err(why("which port?")),
    }
    Ok(())
}

/// Another job, which wants what it asks for for a second, after the first one heard something.
async fn once_heard(heard: &Cell<u32>, ask: impl FnOnce(&'static str) -> Ask<'static>) {
    while heard.get() == 0 {
        Timer::after_millis(10).await;
    }
    {
        let loan = lend(ask("another job")).await;
        let port = Port::new(&loan, Which::Lpuart, Line::at(19_200), Wiring::plain(Ways::Both));
        if let Ok(mut port) = port {
            port.send(b"another job\n").await;
            Timer::after_secs(1).await;
            port.send(b"is done\n").await;
        } else {
            Timer::after_secs(1).await;
        }
    }
    core::future::pending().await
}

/// What is said here goes over a wire that somebody plugged in for this trial.
struct OnAWire;

impl oxiflipper_ports::Permit for OnAWire {}

/// The port on C1 and C0.
const fn second(speed: u32) -> SerialLine {
    let format = ByteFormat { bits: 8, parity: oxiflipper_ports::Parity::None, stop: oxiflipper_ports::StopBits::One };
    SerialLine { uart: Uart::Second, speed, format, sends_high: None, lines: None, inverts: false }
}

/// Lets it begin, and drops it.
async fn once(work: impl Future) {
    let mut work = pin!(work);
    let mut is_first = true;
    poll_fn(|context| {
        if core::mem::take(&mut is_first) && Pinned::as_mut(&mut work).poll(context).is_pending() {
            // Long enough for it to be somewhere in the middle.
            context.waker().wake_by_ref();
            return Poll::Pending;
        }
        Poll::Ready(())
    })
    .await;
}

/// Asks for two of its registers that cannot be written, each with a byte in which it answers.
const WHO: [u8; 4] = [0xf0, 0, 0xf1, 0];

async fn who(chip: &mut Chip<'_>) -> Result<[u8; 4], header::Refusal> {
    let mut words = Words::new();
    words.0[..WHO.len()].copy_from_slice(&WHO);
    chip.select();
    let done = chip.swap(&mut words, WHO.len()).await;
    chip.let_go();
    done.map(|()| core::array::from_fn(|place| words.0[place]))
}
