// SPDX-License-Identifier: GPL-3.0-only

//! Puts the loader on trial: files that are not of this build, modules that work at once, and the memory after them.
//! `cargo modules --example module_test` builds it, and scripts/module-test/run.py runs it in the emulator.
//!
//! There is no driver of the card and none of infrared yet. So the files are in flash, and signals only go to memory.

#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    cell::{RefCell, UnsafeCell},
    future::{Future, poll_fn},
    pin::Pin,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    task::{Context, Poll, ready},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::{
    join::join,
    select::{Either, select},
    yield_now,
};
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{Canvas, Frame, Key, Moment, Touch, Turn};
use oxiflipper_firmware_modules::{
    badusb::BadUsb,
    door::Door,
    entry::Entry,
    infrared::Infrared as Remote,
    ports::{Files, Infrared, Lost, Ports, Unread},
};
use oxiflipper_infrared::{Decoder, Encoder, Message, Protocol};
use oxiflipper_modules::{Bytes, HEADER, Refusal};
use oxiflipper_signal::{Carrier, Decoder as _, Pulse};
use oxiflipper_ui::Change;
use panic_probe as _;

#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/time.rs"]
mod time;

use loader::{Arena, Module, Open};

mod made {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

const REMOTE: &str = "Filetype: IR signals file
Version: 1
#
name: Power
type: parsed
protocol: NEC
address: 04 00 00 00
command: 08 00 00 00
#
name: Volume up
type: parsed
protocol: RC6
address: 00 00 00 00
command: 10 00 00 00
#
name: Fan
type: raw
frequency: 36000
duty_cycle: 0.330000
data: 9000 4500 560 560 560 1690 560 39000 9000 2250 560
";
/// What `Fan` has in that file.
const FAN: [u32; 11] = [9000, 4500, 560, 560, 560, 1690, 560, 39000, 9000, 2250, 560];
const SCRIPT: &str = "REM It opens the notes\nDELAY 500\nGUI r\nSTRING notepad\nENTER\nNOTHING LIKE THIS\nSTRING Hi\n";

/// What run.py finds in the memory, by its mark. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    is_over: AtomicU32,
    check_count: AtomicU32,
    picture_count: AtomicU32,
    more: UnsafeCell<More>,
}

#[repr(C)]
struct More {
    checks: [Check; 48],
    pictures: [[u8; 1024]; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Check {
    what: [u8; 56],
    got: u32,
    wanted: u32,
}

// SAFETY: only `Findings` reaches what is not an atomic, and `run` has the only one.
unsafe impl Sync for Report {}

static REPORT: Report = Report {
    mark: *b"oxi module test1",
    is_over: AtomicU32::new(0),
    check_count: AtomicU32::new(0),
    picture_count: AtomicU32::new(0),
    more: UnsafeCell::new(More { checks: [Check { what: [0; _], got: 0, wanted: 0 }; _], pictures: [[0; _]; _] }),
};

struct Findings;

impl Findings {
    fn more(&mut self) -> &mut More {
        // SAFETY: there is one `Findings`, and it is borrowed for as long.
        unsafe { &mut *REPORT.more.get() }
    }

    fn check(&mut self, what: &str, got: u32, wanted: u32) {
        let at = REPORT.check_count.load(Relaxed);
        let check = &mut self.more().checks[at as usize];
        check.what.iter_mut().zip(what.bytes()).for_each(|(place, letter)| *place = letter);
        (check.got, check.wanted) = (got, wanted);
        REPORT.check_count.store(at + 1, Relaxed);
    }

    fn is(&mut self, what: &str, holds: bool) {
        self.check(what, holds.into(), 1);
    }

    fn keep(&mut self, picture: &Frame) {
        let at = REPORT.picture_count.load(Relaxed);
        let places = self.more().pictures[at as usize].as_chunks_mut().0;
        places.iter_mut().zip(picture.strips()).for_each(|(place, strip)| *place = *strip);
        REPORT.picture_count.store(at + 1, Relaxed);
    }
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let (peripherals, _) = clock::start();
    time::start(peripherals.LPTIM1, |_| {});
    interrupt::LCD.set_priority(Priority::P15);
    let spawner = EXECUTOR.start(interrupt::LCD);
    spawner.spawn(defmt::unwrap!(run()));
    loop {
        asm::wfi();
    }
}

#[embassy_executor::task]
async fn run() {
    let mut found = Findings;
    let arena = defmt::unwrap!(Arena::take());
    let all = arena.free();
    found.check("bytes in the arena", all as u32, 140 * 1024);
    let whole = defmt::unwrap!(Layout::from_size_align(all, 8).ok());
    if let Some(block) = arena.block(whole) {
        // In the emulator it starts as zeros, and on the chip as anything.
        // SAFETY: the block has this many bytes, and nobody else has it.
        unsafe { block.start().write_bytes(0xA5, all) };
    }
    refuse(&arena, &mut found).await;
    found.check("bytes free after all that was refused", arena.free() as u32, all as u32);
    use_some(&arena, &mut found).await;
    found.check("bytes free after all modules", arena.free() as u32, all as u32);
    found.is("they are in one piece", arena.block(whole).is_some());
    REPORT.is_over.store(1, Relaxed);
}

/// A file that is there at once, however much of it is asked for, and may be damaged.
struct Stored {
    file: &'static [u8],
    at: usize,
    /// It ends here. It may be after the end of the right file.
    end: usize,
    /// This byte has another value.
    wrong: Option<usize>,
}

impl Stored {
    fn new(name: &str) -> Self {
        let file = made::FILES.iter().find(|(other, _)| *other == name).map_or(&[][..], |(_, file)| file);
        Self { file, at: 0, end: file.len(), wrong: None }
    }
}

impl Bytes for Stored {
    type Error = Unread;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Unread> {
        let count = into.len().min(self.end - self.at);
        for (place, at) in into[..count].iter_mut().zip(self.at..) {
            *place = self.file.get(at).copied().unwrap_or(0) ^ u8::from(self.wrong == Some(at));
        }
        self.at += count;
        Ok(count)
    }
}

/// What a person would be told, or 0 when it is good.
async fn refusal(arena: &Arena, name: &str, mut file: Stored) -> u32 {
    match arena.load(&made::MANIFEST, name, &mut file).await {
        Ok(_) => 0,
        Err(Refusal::Unknown) => 1,
        Err(Refusal::NoRoom) => 2,
        Err(Refusal::OtherBuild) => 3,
        Err(Refusal::Cut) => 4,
        Err(Refusal::Changed) => 5,
        Err(Refusal::Unread(_)) => 6,
    }
}

async fn refuse(arena: &Arena, found: &mut Findings) {
    let name = "infrared";
    let file = || Stored::new(name);
    let length = file().file.len();
    found.check("the right file", refusal(arena, name, file()).await, 0);
    found.check("a name that this build does not have", refusal(arena, "nfc", file()).await, 1);
    let mut longest = Duration::MIN;
    for (name, _) in made::FILES {
        longest = longest.max(longest_wait(refusal(arena, name, Stored::new(name))).await);
    }
    found.is("while a module loads, all else waits for 1 ms at most", longest <= Duration::from_millis(1));
    let stop = async {
        for _ in 0..20 {
            yield_now().await;
        }
    };
    let stopped = select(refusal(arena, name, file()), stop).await;
    found.is("loading stops halfway", matches!(stopped, Either::Second(())));
    let other = Stored { wrong: Some(HEADER - 1), ..file() };
    found.check("another build", refusal(arena, name, other).await, 3);
    found.check("one byte more", refusal(arena, name, Stored { end: length + 1, ..file() }).await, 5);

    let places = || (0..length).step_by(length / 41).chain([length - 1]);
    let (mut cut, mut changed) = (0, 0);
    for at in places() {
        cut += u32::from(refusal(arena, name, Stored { end: at, ..file() }).await == 4);
        changed += u32::from(refusal(arena, name, Stored { wrong: Some(at), ..file() }).await == 5);
    }
    let count = places().count() as u32;
    found.check("files that end too early", cut, count);
    found.check("files with one byte changed", changed, count);

    let wide = defmt::unwrap!(Layout::from_size_align(arena.free() - 10_000, 8).ok());
    let wide = arena.block(wide);
    found.check("too little memory beside something else", refusal(arena, name, file()).await, 2);
    drop(wide);
}

/// For how long this keeps everything else from its turn, at the longest.
async fn longest_wait(work: impl Future) -> Duration {
    let (mut longest, mut last) = (Duration::MIN, Instant::now());
    select(work, async {
        loop {
            yield_now().await;
            longest = longest.max(last.elapsed());
            last = Instant::now();
        }
    })
    .await;
    longest.max(last.elapsed())
}

async fn use_some(arena: &Arena, found: &mut Findings) {
    let logs = [const { RefCell::new(Log::new()) }; 2];
    let [log, other_log] = &logs;
    let mut cards = [const { Card::new() }; 3];
    let [card, other_card, third_card] = &mut cards;
    let (mut air, mut other_air, mut third_air) = (Air::new(log), Air::new(other_log), Air::new(other_log));

    // What the same areas show when their code is in flash.
    let ports = Ports { files: card, infrared: &mut air };
    let mut remote = defmt::unwrap!(Open::from_flash(arena, Entry::of::<Remote>(), ports));
    let wanted = walk(remote.door()).await;
    drop(remote);
    let ports = Ports { files: card, infrared: &mut air };
    let mut script = defmt::unwrap!(Open::from_flash(arena, Entry::of::<BadUsb>(), ports));
    next_screen(script.door()).await;
    let wanted_script = picture(script.door());
    drop(script);

    let mut air = Air::new(log);
    let module = load(arena, "infrared").await;
    let first_start = module.start();
    let mut remote = defmt::unwrap!(module.open(Ports { files: card, infrared: &mut air }));
    let pictures = walk(remote.door()).await;
    found.is("a remote from a module shows what it does from flash", pictures == wanted);
    pictures.iter().for_each(|picture| found.keep(picture));

    // A second module and a copy of the first beside it, all at work at once.
    let module = load(arena, "badusb").await;
    let mut script = defmt::unwrap!(module.open(Ports { files: other_card, infrared: &mut other_air }));
    let module = load(arena, "infrared").await;
    found.is("a second copy has a place of its own", module.start() != first_start);
    let mut copy = defmt::unwrap!(module.open(Ports { files: third_card, infrared: &mut third_air }));
    join(send_all(remote.door(), log), join(next_screen(script.door()), next_screen(copy.door()))).await;
    found.is("a script from a second module, read meanwhile", picture(script.door()) == wanted_script);
    found.keep(&picture(script.door()));
    judge(found, &log.borrow());

    // The first one goes, and the others do not notice.
    drop(remote);
    send_all(copy.door(), other_log).await;
    judge(found, &other_log.borrow());
    let module = load(arena, "infrared").await;
    found.is("the place of the one that went is used again", module.start() == first_start);

    // Back, in the middle of a signal.
    let door = copy.door();
    press(door, Key::Ok);
    let before = other_log.borrow().count;
    poll_fn(|context| match door.poll(context) {
        Poll::Pending if other_log.borrow().count == before => Poll::Pending,
        _ => Poll::Ready(()),
    })
    .await;
    let (count, rests) = (other_log.borrow().count, other_log.borrow().rests);
    press(door, Key::Back);
    poll_fn(|context| Poll::Ready(door.poll(context).is_ready())).await;
    Timer::after_millis(20).await;
    found.check("times that Back put the light out", other_log.borrow().rests - rests, 1);
    found.check("pulses after Back", (other_log.borrow().count - count) as u32, 0);
}

/// The list, a button that is being sent, and a key that was heard.
async fn walk(door: &mut dyn Door) -> [Frame; 3] {
    next_screen(door).await;
    let list = picture(door);
    press(door, Key::Ok);
    let sending = picture(door);
    press(door, Key::Back);
    press(door, Key::Up);
    press(door, Key::Ok);
    next_screen(door).await;
    let heard = picture(door);
    press(door, Key::Back);
    press(door, Key::Down);
    [list, sending, heard]
}

/// Each button of the file, from the first on, and then the first is selected again.
async fn send_all(door: &mut dyn Door, log: &RefCell<Log>) {
    for _ in 0..3 {
        press(door, Key::Ok);
        next_screen(door).await;
        log.borrow_mut().at += 1;
        press(door, Key::Down);
    }
    press(door, Key::Down);
}

fn judge(found: &mut Findings, log: &Log) {
    let [power, volume, fan] = &log.signals;
    found.is("Power goes out as it is in the file", power.code() == Message::new(Protocol::Nec, 4, 8));
    found.is("Volume up goes out as it is in the file", volume.code() == Message::new(Protocol::Rc6, 0, 0x10));
    let lengths = fan.pulses().iter().map(|pulse| pulse.length());
    found.is("Fan goes out as it is in the file", lengths.rev().take(FAN.len()).eq(FAN.into_iter().rev()));
    found.check("the carrier of Fan", fan.carrier, 36_000);
}

fn picture(door: &dyn Door) -> Frame {
    let mut frame = Frame::new();
    door.show(&mut |view| view.draw(&mut Canvas::new(&mut frame, Turn::Landscape, Moment::default())));
    frame
}

/// Lets an area work until that opens another screen.
async fn next_screen(door: &mut dyn Door) {
    while poll_fn(|context| door.poll(context)).await != Change::Opened {
        yield_now().await;
    }
}

fn press(door: &mut dyn Door, key: Key) {
    let touch = Touch::Press(key);
    let is_ok = picture(door).offers(touch);
    door.touch(touch, is_ok);
}

async fn load<'a>(arena: &'a Arena, name: &str) -> Module<'a> {
    let module = arena.load(&made::MANIFEST, name, &mut Stored::new(name)).await;
    defmt::unwrap!(module.ok(), "{} is refused", name)
}

/// Files that take their time, so that whoever reads them has to wait and to be woken.
struct Card {
    waits: Option<Timer>,
}

impl Card {
    const fn new() -> Self {
        Self { waits: None }
    }
}

impl Files for Card {
    fn poll_read(
        &mut self,
        path: &str,
        from: u32,
        into: &mut [u8],
        context: &mut Context<'_>,
    ) -> Poll<Result<usize, Unread>> {
        ready!(wait(&mut self.waits, 2, context));
        let file = match path {
            "infrared/tv.ir" => REMOTE,
            "badusb/demo.txt" => SCRIPT,
            _ => return Poll::Ready(Err(Unread::NoFile)),
        };
        let left = file.as_bytes().get(from as usize..).unwrap_or_default();
        let count = left.len().min(into.len()).min(100);
        into[..count].copy_from_slice(&left[..count]);
        Poll::Ready(Ok(count))
    }
}

/// The light and the receiver of a Flipper that nobody can see.
struct Air<'a> {
    waits: Option<Timer>,
    /// What another remote sends to it.
    other: Encoder,
    log: &'a RefCell<Log>,
}

/// What went out.
struct Log {
    signals: [Sent; 3],
    /// Which one is being sent. After the last one, only their number is kept.
    at: usize,
    count: usize,
    rests: u32,
}

struct Sent {
    pulses: [Pulse; 160],
    count: usize,
    carrier: u32,
}

impl Log {
    const fn new() -> Self {
        let signals = [const { Sent { pulses: [Pulse::low(0); _], count: 0, carrier: 0 } }; _];
        Self { signals, at: 0, count: 0, rests: 0 }
    }
}

impl Sent {
    fn pulses(&self) -> &[Pulse] {
        &self.pulses[..self.count]
    }

    fn code(&self) -> Option<Message> {
        let mut decoder = Decoder::default();
        let found = self.pulses().iter().find_map(|pulse| decoder.feed(*pulse));
        found.or_else(|| decoder.silence()).map(|found| found.message)
    }
}

impl<'a> Air<'a> {
    fn new(log: &'a RefCell<Log>) -> Self {
        let other = defmt::unwrap!(Message::new(Protocol::Samsung32, 0x0E, 0x0C));
        Self { waits: None, other: Encoder::new(&other, false), log }
    }
}

impl Infrared for Air<'_> {
    fn poll_hear(&mut self, into: &mut [Pulse], context: &mut Context<'_>) -> Poll<Result<usize, Lost>> {
        ready!(wait(&mut self.waits, 3, context));
        let heard = into.iter_mut().zip(self.other.by_ref().take(5));
        Poll::Ready(Ok(heard.map(|(place, pulse)| *place = pulse).count()))
    }

    fn poll_play(&mut self, carrier: Carrier, pulses: &[Pulse], context: &mut Context<'_>) -> Poll<usize> {
        ready!(wait(&mut self.waits, 1, context));
        let log = &mut *self.log.borrow_mut();
        let pulses = &pulses[..pulses.len().min(8)];
        if let Some(sent) = log.signals.get_mut(log.at) {
            sent.carrier = carrier.frequency;
            for pulse in pulses {
                sent.pulses[sent.count] = *pulse;
                sent.count += 1;
            }
        }
        log.count += pulses.len();
        Poll::Ready(pulses.len())
    }

    fn rest(&mut self) {
        self.log.borrow_mut().rests += 1;
        self.waits = None;
    }
}

fn wait(waits: &mut Option<Timer>, milliseconds: u64, context: &mut Context<'_>) -> Poll<()> {
    let timer = waits.get_or_insert_with(|| Timer::after_millis(milliseconds));
    ready!(Pin::new(timer).poll(context));
    *waits = None;
    Poll::Ready(())
}
