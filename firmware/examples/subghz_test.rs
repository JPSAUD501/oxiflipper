// SPDX-License-Identifier: GPL-3.0-only

//! The radio of a job, with the Sub-GHz chip inside, over the bench and the speaker. scripts/subghz-test/run.py runs it in
//! the emulator, puts things on the air, presses the keys that it waits for, and looks from outside at what the chip does.
//!
//! It checks the chip by itself and then waits: Right, Up and Down make it listen, and only OK makes it send. Back stops
//! what it sends.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    cell::Cell,
    convert::Infallible,
    sync::atomic::{AtomicU16, AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_chat::{self as chat, Around, Chat};
use oxiflipper_design::{Key, Signal};
use oxiflipper_parts::{identity, keys::Contacts};
use oxiflipper_ports::{
    Antenna, Barred, Copies, Exchange, Heard, LONGEST_PACKET, Limits, Listening, Permit, Radio, Sender, Stop, Tuning,
    Unheard, Unsent, Untuned,
};
use oxiflipper_services::log::{LONGEST, Level as LogLevel, Read};
use oxiflipper_signal::{Carrier, Encoder, Level, Pulse, Repeat, Source};
use oxiflipper_subghz::{Preset, SILENCE};
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/board.rs"]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod region;
}
#[path = "../src/ports"]
mod ports {
    pub mod clock;
    pub mod radio;
}
#[path = "../src/power.rs"]
mod power;
#[path = "../src/radios/mod.rs"]
mod radios;
#[path = "../src/random.rs"]
mod random;
#[path = "trial/report.rs"]
mod report;
#[path = "../src/restart.rs"]
mod restart;
#[path = "../src/second_core.rs"]
mod second_core;
#[path = "../src/secrets.rs"]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
mod shared;
#[path = "../src/signals/mod.rs"]
mod signals;
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

use board::Board;
use keys::Keys;
use platform::region;
use ports::radio::{
    SubGhz,
    half::Half,
    wire::{DataWire, Outlets},
};
use radios::{
    spi::Wires,
    subghz::{Data, inside},
};
use report::Findings;
use shared::Shared;
use signals::{Dma, Lane, Rings};
use speaker::{Hears, Parts};

/// The remote that run.py puts on the air, and a file that lets the device send there for 1 percent of an hour.
const REMOTE: u32 = 433_940_000;
const FILE: [u8; 22] = [
    0x0A, 0x02, b'B', b'R', 0x12, 0x10, 0x08, 0x90, 0xA3, 0xBF, 0xCE, 0x01, 0x10, 0xF0, 0xBC, 0xA9, 0xCF, 0x01, 0x18,
    0x0A, 0x20, 0x01,
];
/// More than that is, in microseconds.
const TOO_LONG: u32 = 40_000_000;
/// What the chat says, in three packets, and what run.py answers in two.
const SAID: &[u8] = b"\x1b[0;33mOxi\x1b[0m: a text that is longer than two of the packets that go out for it, so that \
                      the other side has to put it together again\r\n";
const ANSWER: &[u8] = b"\x1b[0;33mMomentum\x1b[0m: and one that came in two of them, with nothing before or after\r\n";
/// In tenths of a dBm. What run.py puts on the air is louder.
const LOUD: i16 = -600;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let board = Board::take();
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(try_all(shared, board.identity.region, board.keys)));
    loop {
        asm::wfi();
    }
}

/// By the fields of the bench, because each goes to somebody else.
macro_rules! chip {
    ($bench:expr) => {
        inside(
            Wires {
                spi: $bench.spi.reborrow(),
                clock: $bench.spi_clock.reborrow(),
                input: $bench.spi_in.reborrow(),
                output: $bench.spi_out.reborrow(),
            }
            .for_subghz(),
            &mut $bench.subghz_select,
            &mut $bench.subghz_antenna,
        )
    };
}

/// The radio of one job, which is over with the block.
macro_rules! radio {
    ($radio:ident = $bench:expr, $rings:expr, $law:expr, $speaker:expr) => {
        let bench = &mut *$bench;
        let lane = Lane::new(Dma {
            first: bench.dma2_channel_1.reborrow(),
            second: bench.dma2_channel_2.reborrow(),
            rings: $rings.reborrow(),
        });
        let outlets = Outlets { speaker: $speaker, pin_17: None };
        let wire = DataWire::new(bench.timer_2.reborrow(), bench.subghz_data.reborrow(), &lane, &outlets);
        let mut half = Half::new("inside", chip!(bench), wire, $law);
        let mut $radio = SubGhz::new(&mut half, None, $law);
    };
}

fn at(hertz: u32, registers: &[u8]) -> Tuning<'_> {
    Tuning { hertz, registers, from: Antenna::Automatic, is_isolated: false, copies: Copies::default() }
}

fn am650() -> &'static [u8] {
    static AM650: Preset = Preset::Am650;
    AM650.registers().bytes()
}

const fn carrier(frequency: u32) -> Carrier {
    Carrier { frequency, duty: 1_000_000 }
}

#[embassy_executor::task]
async fn try_all(shared: &'static Shared, factory: Option<identity::Region>, wires: keys::Wires) {
    let mut found = Findings;
    let mut person = Person { keys: Keys::new(wires), contacts: Contacts::default() };
    let memory: Option<&'static mut _> = cortex_m::singleton!(
        : [[AtomicU32; 512]; 2] = [const { [const { AtomicU32::new(0) }; 512] }; 2]
    );
    let rings = &mut Rings::new(defmt::unwrap!(memory));
    let samples: Option<&'static mut _> = cortex_m::singleton!(: [AtomicU16; 512] = [const { AtomicU16::new(0) }; 512]);
    let samples: &[AtomicU16; 512] = defmt::unwrap!(samples);
    let law = &region::law(factory);
    found.is("the file of the phone is one", law.follow(Some(&FILE)).is_ok());

    {
        let bench = &mut *shared.bench.take().await;
        let mut radio = chip!(bench);
        let checked = radio.check(&mut Data::new(bench.subghz_data.reborrow()));
        found.check("the chip and its data pin answer, version", checked.map_or(0, |chip| chip.version.into()), 20);
    }
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let radio: &mut dyn Radio = &mut radio;
        found.is(
            "the file of the phone gives the country",
            radio.region().is_some_and(|region| region.country == *b"BR"),
        );
        found.is("there is no module", !radio.has_module());
        let outside = radio.tune(&Tuning { from: Antenna::Outside, ..at(REMOTE, am650()) });
        found.is("and none is made up", outside == Err(Untuned::NoModule));
        found.is("nor a frequency", radio.tune(&at(500_000_000, am650())) == Err(Untuned::OutOfReach));
        log::take_up_to(LogLevel::Debug as u8);
        found.is("it can be tuned", radio.tune(&at(REMOTE, am650())).is_ok());
        found.is(
            "the log has the settings of the chip",
            is_told("inside: ") && is_told(" 08=32") && is_told("power [00, C0"),
        );
    }

    found.is("it waits for Right", true);
    person.press(Key::Right).await;
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        found.check("of 31 hops around a remote, so many hear it", scan(&mut radio).await, 31);
    }

    found.is("it waits for Up", true);
    person.press(Key::Up).await;
    {
        // First the bench, and then the speaker.
        let mut bench = shared.bench.take().await;
        let mut speaker = shared.speaker.take().await;
        let speaker = &mut *speaker;
        let mut pin = speaker.pin.lend();
        let parts = Parts { timer: speaker.timer.reborrow(), pin: pin.pin(), dma: speaker.dma.reborrow() };
        let hears = Hears::new(parts, samples);
        let say = |pulse| hears.hear(pulse);
        radio!(radio = bench, rings, law, Some(&say));
        let job = async {
            let heard = listen(&mut radio).await;
            (heard, samples.iter().filter(|sample| sample.load(Relaxed) > 0).count())
        };
        let (Listened { right, wrong, loud }, sounds) = match select(job, hears.tend()).await {
            Either::First(done) => done,
            Either::Second(never) => match never {},
        };
        found.check("pulses that came as they were given", right, 200);
        found.check("and others", wrong, 0);
        found.is("it says meanwhile how loud it is", loud);
        found.is("the speaker has it too", sounds > 0);
        // The job is dropped while the chip listens.
        let _ = select(listen(&mut radio), Timer::after_millis(5)).await;
    }

    found.is("it waits for Down", true);
    person.press(Key::Down).await;
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let mut exchange = defmt::unwrap!(Exchange::new(&mut radio, at(REMOTE, &chat::REGISTERS)).ok());
        let mut buffer = [0; LONGEST_PACKET];
        let heard = select(exchange.hear(&mut buffer), Timer::after_secs(5)).await;
        let Either::First(Ok(packet)) = heard else { return found.is("a packet comes", false) };
        found.is("a packet comes", &buffer[..packet.length] == b"from the other side");
        found.check("under 0 dBm, in tenths", packet.strength.unsigned_abs().into(), 400);
    }

    found.is("it waits for OK", true);
    person.press(Key::Ok).await;
    let permit = &Pressed;
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let outside = 315_000_000;
        found.is("it says where it may not send", radio.may_send(outside, Limits::Region) == Err(Barred::Region));
        let _ = Radio::tune(&mut radio, &at(outside, am650()));
        let sent = Sender::new(radio.emitter(), permit, &Stop::new()).play(carrier(outside), &mut Ten::new()).await;
        found.is("and does not", sent == Err(Unsent::Late));
        let _ = Radio::tune(&mut radio, &at(REMOTE, am650()));
        let sent = Sender::new(radio.emitter(), permit, &Stop::new()).play(carrier(outside), &mut Ten::new()).await;
        found.is("nor on another frequency than it was tuned to", sent == Err(Unsent::Late));
    }
    found.is("OK once it looked: nothing went out", true);
    person.press(Key::Ok).await;
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let _ = Radio::tune(&mut radio, &at(REMOTE, am650()));
        let mut source = Repeat::new(Ten::new(), 3, || false);
        let sent = Sender::new(radio.emitter(), permit, &Stop::new()).play(carrier(REMOTE), &mut source).await;
        found.is("a code goes out three times", sent == Ok(()));
        found.is("OK once it looked: three codes are out", true);
        person.press(Key::Ok).await;

        // It listens again with nobody tuning it, and hears nothing of what it said.
        let (ear, meter) = Radio::listen(&mut radio);
        let _listening = Listening::new(ear, SILENCE);
        Timer::after_millis(5).await;
        found.is("and it listens again", meter.strength().is_some());
    }
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let _ = Radio::tune(&mut radio, &at(REMOTE, am650()));
        let stop = Stop::new();
        let count = Cell::new(0);
        let mut source = Repeat::new(Ten::new(), 1, || {
            count.set(count.get() + 1);
            stop.is_wanted()
        });
        let mut sender = Sender::new(radio.emitter(), permit, &stop);
        let key = async {
            Timer::after_millis(200).await;
            stop.let_go();
            core::future::pending::<Infallible>().await
        };
        let sent = select(sender.play(carrier(REMOTE), &mut source), key).await;
        found.is("the key is let go, and the code ends whole", matches!(sent, Either::First(Ok(()))));
        found.check("OK once it looked: so many codes are out", count.get(), count.get());
        person.press(Key::Ok).await;
    }
    found.is("it waits for Back", true);
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let _ = Radio::tune(&mut radio, &at(REMOTE, am650()));
        let stop = Stop::new();
        let asked = Cell::new(Instant::MIN);
        let key = async {
            person.press(Key::Back).await;
            asked.set(Instant::now());
            stop.stop();
            core::future::pending::<Infallible>().await
        };
        let mut sender = Sender::new(radio.emitter(), permit, &stop);
        let sent = select(sender.play(carrier(REMOTE), &mut Made::new()), key).await;
        found.is("Back stops one that is made meanwhile", matches!(sent, Either::First(Err(Unsent::Stopped))));
        found.is("within a millisecond", asked.get().elapsed() < Duration::from_millis(1));
        // The job is dropped in the middle of the next one.
        let stop = Stop::new();
        let mut sender = Sender::new(radio.emitter(), permit, &stop);
        let sent = select(sender.play(carrier(REMOTE), &mut Made::new()), Timer::after_millis(100)).await;
        found.is("a job is dropped while it sends", matches!(sent, Either::Second(())));
    }
    found.is("OK once it looked: it is stopped", true);
    person.press(Key::Ok).await;
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let stop = Stop::new();
        let mut exchange = defmt::unwrap!(Exchange::new(&mut radio, at(REMOTE, &chat::REGISTERS)).ok());
        let sent = exchange.send(b"and back to it", Limits::Region, permit, &stop).await;
        found.is("a packet goes out", sent == Ok(()));
        let long = exchange.send(&[0; LONGEST_PACKET + 1], Limits::Region, permit, &stop).await;
        found.is("one that is too long does not", long == Err(Unheard::Length));
        let half =
            select(exchange.send(&[0x55; LONGEST_PACKET], Limits::Region, permit, &stop), Timer::after_millis(20));
        found.is("one is dropped halfway", matches!(half.await, Either::Second(())));
        let nothing = select(exchange.hear(&mut [0; LONGEST_PACKET]), Timer::after_millis(20)).await;
        found.is("and it listens again for packets", matches!(nothing, Either::Second(())));
    }
    found.is("OK once it looked: the packets are out", true);
    person.press(Key::Ok).await;
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let (chat, messages, stop) = (Chat::new(), Messages(Cell::new(0)), Stop::new());
        let around =
            Around { clock: &ports::clock::Ticking, person: &messages, permit, limits: Limits::Wider, stop: &stop };
        let talk = async {
            found.is("the chat starts", chat.starts().await);
            found.is("it takes a text", chat.say(SAID));
            found.is("it waits for an answer", true);
            let (mut heard, mut length) = ([0; 200], 0);
            while !heard[..length].ends_with(b"\n") {
                Timer::after_millis(5).await;
                length += chat.hear(&mut heard[length..]);
            }
            found.is("the answer is whole", &heard[..length] == ANSWER);
            found.is("a new message is felt", messages.0.get() > 0);
            chat.say(SAID);
            chat.leave().await;
            found.is("nothing went wrong", chat.trouble().is_none());
        };
        let (ran, ()) = join(chat.run(&mut radio, REMOTE, Antenna::Automatic, around), talk).await;
        found.is("the chat is over", ran == Ok(()));
    }
    found.is("OK once it looked: all that was said is out", true);
    person.press(Key::Ok).await;
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let _ = Radio::tune(&mut radio, &at(REMOTE, am650()));
        let mut source = [Pulse::high(100), Pulse::low(TOO_LONG), Pulse::high(100)].into_iter();
        let sent = Sender::new(radio.emitter(), permit, &Stop::new()).play(carrier(REMOTE), &mut source).await;
        found.is("the time ends in the middle of a signal", sent == Err(Unsent::Late));
        let barred = radio.may_send(REMOTE, Limits::Region);
        found.is("it says when there is more", matches!(barred, Err(Barred::TimeUp { minutes: 1..=65 })));
    }
    {
        let mut bench = shared.bench.take().await;
        radio!(radio = bench, rings, law, None);
        let _ = Radio::tune(&mut radio, &at(REMOTE, am650()));
        let sent = Sender::new(radio.emitter(), permit, &Stop::new()).play(carrier(REMOTE), &mut Ten::new()).await;
        found.is("and the next job is refused", sent == Err(Unsent::Late));
        let mut exchange = defmt::unwrap!(Exchange::new(&mut radio, at(REMOTE, &chat::REGISTERS)).ok());
        let sent = exchange.send(b"Hi", Limits::Region, permit, &Stop::new()).await;
        found.is("a packet too", matches!(sent, Err(Unheard::Barred(Barred::TimeUp { .. }))));
    }
    found.end();
}

/// Somebody pressed OK.
struct Pressed;

impl Permit for Pressed {}

/// How often something was said to the person.
struct Messages(Cell<u32>);

impl oxiflipper_ports::Person for Messages {
    fn signal(&self, _: Signal) {
        self.0.set(self.0.get() + 1);
    }

    fn own(&self, _: oxiflipper_ports::Sign) {}

    fn quiet(&self) {}
}

/// Ten pulses, which are a code here.
#[derive(Clone)]
struct Ten {
    step: u32,
}

fn is_told(what: &str) -> bool {
    let (mut lines, mut room) = (log::reader(), [0; LONGEST]);
    while let Some(line) = log::read(&mut lines, &mut room) {
        if matches!(line, Read::Line(line) if line.text.contains(what)) {
            return true;
        }
    }
    false
}

impl Ten {
    const fn new() -> Self {
        Self { step: 0 }
    }
}

impl Iterator for Ten {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        self.step += 1;
        let level = if self.step % 2 == 1 { Level::High } else { Level::Low };
        (self.step <= 10).then_some(Pulse::new(level, self.step * 100))
    }
}

impl Encoder for Ten {
    fn again(&mut self) {
        self.step = 0;
    }
}

/// A signal without an end, of which each piece takes a while to make.
struct Made {
    codes: Repeat<Ten, fn() -> bool>,
}

impl Made {
    fn new() -> Self {
        Self { codes: Repeat::new(Ten::new(), 1, || true) }
    }
}

impl Source for Made {
    type Error = Infallible;

    async fn fill(&mut self, pulses: &mut [Pulse]) -> Result<usize, Infallible> {
        Timer::after_micros(200).await;
        self.codes.fill(pulses).await
    }
}

struct Person {
    keys: Keys,
    /// They outlive each press, so that a key that is still down is not a new one.
    contacts: Contacts,
}

impl Person {
    async fn press(&mut self, wanted: Key) {
        loop {
            if self.contacts.is_at_rest() {
                self.keys.close().await;
            } else {
                Timer::after_millis(5).await;
            }
            if self.contacts.read(self.keys.closed()) == Some((wanted, true)) {
                return;
            }
        }
    }
}

/// The second look of the frequency analyzer, as its job does it. How many of its hops hear the remote, and none when it
/// hears one far from there.
async fn scan(radio: &mut dyn Radio) -> u32 {
    let mut loud = 0;
    for hertz in (REMOTE - 300_000..=REMOTE + 300_000).step_by(20_000).chain([868_350_000]) {
        if radio.tune(&at(hertz, am650())).is_err() {
            return 0;
        }
        let (ear, meter) = radio.listen();
        let _listening = Listening::new(ear, SILENCE);
        Timer::after_millis(2).await;
        let is_loud = meter.strength().is_some_and(|strength| strength > LOUD);
        if hertz < 500_000_000 {
            loud += u32::from(is_loud);
        } else if is_loud {
            return 0;
        }
    }
    loud
}

struct Listened {
    right: u32,
    wrong: u32,
    loud: bool,
}

/// 200 pulses, high for 500 us and low for 1000 us in turns, after the one that it came into the middle of. It asks each
/// time how loud it is.
async fn listen(radio: &mut dyn Radio) -> Listened {
    let mut heard = Listened { right: 0, wrong: 0, loud: true };
    if radio.tune(&Tuning { copies: Copies { on_speaker: true, on_pin: false }, ..at(REMOTE, am650()) }).is_err() {
        return heard;
    }
    let (ear, meter) = radio.listen();
    let mut listening = Listening::new(ear, SILENCE);
    let mut pulses = [Pulse::low(0); 32];
    let mut is_first = true;
    while heard.right + heard.wrong < 200 {
        let Heard::Pulses(count) = listening.hear(&mut pulses).await else {
            heard.wrong += 1;
            continue;
        };
        for pulse in &pulses[..count] {
            if core::mem::take(&mut is_first) || heard.right + heard.wrong == 200 {
                continue;
            }
            let wanted = if pulse.level() == Level::High { 500 } else { 1000 };
            let is_right = pulse.length().abs_diff(wanted) <= 2;
            *(if is_right { &mut heard.right } else { &mut heard.wrong }) += 1;
        }
        heard.loud &= meter.strength().is_some_and(|strength| strength > LOUD);
    }
    heard
}
