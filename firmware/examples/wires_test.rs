// SPDX-License-Identifier: GPL-3.0-only

//! Apps from their packages with the pins on top: `wires.rs` and `rows.rs` in `firmware/apps/examples`, which use all of
//! them, and `greedy.rs`, which asks for what no app may. What drives the pins for them comes from the card when they first
//! ask for one, as in the finished firmware. TX and RX say what the app is to do, one line for each thing, and what came of
//! it. `cargo apps --example wires_test` builds it, and scripts/wires-test/run.py puts it on trial in the emulator, with
//! chips on the pins.

#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    convert::Infallible,
    fmt::Write,
    future::{Future, pending},
    pin::{Pin, pin},
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use oxiflipper_calls::{Answer, Event, LONGEST_CARD};
use oxiflipper_design::{Content, Key, Touch, Turn};
use oxiflipper_header::{Line, Pin as Wire};
use oxiflipper_kit::{
    self as kit, Battery, Clock, DateTime, Deed, Entry, Glow, Hours, Language, LogLevel, Naming, NoRandom, Note, Order,
    Over, Rgb, Rights, Sound, Space, Trouble, Units, bluetooth::Name,
};
use oxiflipper_modules::Bytes;
use oxiflipper_sandbox::{Can, Checked, End, Files, Guest, Now, Pieces, Screen, Slots, Window, load};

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
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/calendar.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod calendar;
#[path = "../src/card.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/crash.rs"]
#[allow(dead_code, unfulfilled_lint_expectations, reason = "nothing crashes here")]
mod crash;
#[path = "../src/display.rs"]
#[allow(dead_code, reason = "the board has its wires")]
mod display;
#[path = "whole/drivers.rs"]
mod drivers;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/feedback.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod feedback;
#[path = "../src/flash.rs"]
#[allow(dead_code, reason = "the board has it")]
mod flash;
#[path = "../src/from_card.rs"]
mod from_card;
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
#[path = "../src/kept.rs"]
#[allow(dead_code, reason = "nothing here keeps any")]
mod kept;
#[path = "../src/keys.rs"]
#[allow(dead_code, reason = "the board has its wires")]
mod keys;
#[path = "../src/light.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod light;
#[path = "../src/loader.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod loader;
#[path = "../src/log.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod log;
#[path = "../src/piece.rs"]
mod piece;
#[path = "../src/ports"]
mod ports {
    pub mod app_wires;
    pub mod pins;
}
#[path = "../src/placed.rs"]
mod placed;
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
#[path = "../src/signals/mod.rs"]
#[allow(dead_code, reason = "this needs only one of them")]
mod signals;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod sleep;
#[path = "../src/speaker.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod speaker;
#[path = "../src/stand.rs"]
mod stand;
#[path = "../src/strip.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

use arena::Arena;
use cage::{Cage, Seat};
use card::Keeper;
use header::{
    modules,
    owner::{Ask, Loan, Parts},
    serial::{Came, Port, Ways, Which, Wiring},
    spy,
};
use piece::{Piece, piece};
use shared::Shared;

mod made {
    include!(concat!(env!("OUT_DIR"), "/packages.rs"));
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = start();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}

/// Apart from `main`, whose stack is never free again.
#[inline(never)]
fn start() -> cortex_m::peripheral::SCB {
    let mut board = board::Board::take();
    crash::protect(&mut board.memory_protection);
    let mut core = board.services.core;
    let seat = cage::start(&mut core, board.memory_protection);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(modules::run(Which::Lpuart, shared)));
    modules::listen(Some(Which::Lpuart));
    // What the driver leaves behind is with these.
    spy::stays();
    ports::pins::stays();
    tasks.spawn(defmt::unwrap!(others()));
    tasks.spawn(defmt::unwrap!(front(shared, board.card, seat)));
    core
}

/// The app that is open, as its driver knows it.
#[derive(Clone, Copy)]
struct Open<'a> {
    window: &'a Window,
    shared: &'static Shared,
    arena: &'static Arena,
}

struct Wires;
piece!(Wires, "app-wires.piece", owns "firmware/src/ports/app_wires.rs");

// SAFETY: what stays is in the window and with what the firmware has of the hardware, which both are numbers, bytes and
// wakers of the executor.
unsafe impl Piece for Wires {
    type Job<'j> = Open<'j>;
    type Done = ();

    async fn perform(Open { window, shared, arena }: Self::Job<'_>) {
        let Err(why) = drivers::wires("Wires", window, shared, arena).await;
        window.cannot(why);
    }
}

/// How late somebody else was at most who wanted a turn each millisecond, in microseconds.
static LATE: AtomicU32 = AtomicU32::new(0);

#[embassy_executor::task]
async fn others() {
    const EACH: Duration = Duration::from_millis(1);
    loop {
        let start = Instant::now();
        Timer::after(EACH).await;
        LATE.fetch_max(start.elapsed().as_micros().saturating_sub(EACH.as_micros()) as u32, Relaxed);
    }
}

type Text = heapless::String<256>;
type Said = heapless::String<2048>;
type App<'a> = Guest<'a, Cage<'a>, Nothing, Nothing, Nothing>;

struct Console<'a> {
    port: Port<'a>,
    line: Text,
}

impl Console<'_> {
    /// Nothing of a line is lost when this is dropped.
    async fn next(&mut self) -> Text {
        next(&mut self.port, &mut self.line).await
    }

    async fn say(&mut self, said: &str) {
        self.port.send(said.as_bytes()).await;
        self.port.send(b"\n").await;
    }
}

async fn next(port: &mut Port<'_>, line: &mut Text) -> Text {
    loop {
        let mut byte = [0];
        match port.hear(&mut byte).await {
            Came::Bytes(_) if byte == *b"\n" => return core::mem::take(line),
            Came::Bytes(_) => _ = line.push(byte[0].into()),
            Came::Quiet => {}
            Came::Late(_) | Came::Wrong(_) => line.clear(),
        }
    }
}

/// Made in the first task, because only what shares its executor may share this.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared) -> &'static Keeper {
    defmt::unwrap!(cortex_m::singleton!(: Keeper = card::keeper(card.detect, shared)))
}

#[embassy_executor::task]
async fn front(shared: &'static Shared, card: board::Card, mut seat: Seat) {
    let keeper = keeper(card, shared);
    // SAFETY: this is a task, so who asks is its executor.
    unsafe { Spawner::for_current_executor() }.await.spawn(defmt::unwrap!(card::run(keeper)));
    let arena: &'static Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    // A serial port takes the room for what it hears from it.
    arena.share();
    let screen: &Screen = defmt::unwrap!(cortex_m::singleton!(: Screen = Screen::new()));
    let loan = defmt::unwrap!(Ask::new("console", Parts::SERIAL).lend().ok());
    let loan = defmt::unwrap!(loan.await.ok());
    let port = defmt::unwrap!(Port::new(&loan, Which::Usart, Line::at(115_200), Wiring::plain(Ways::Both)).ok());
    let mut console = Console { port, line: Text::new() };
    let mut said = Said::new();
    loop {
        let line = console.next().await;
        said.clear();
        match line.as_str() {
            "late" => _ = write!(said, "{}", LATE.swap(0, Relaxed)),
            "free" => _ = write!(said, "{}", arena.free()),
            "wires" | "wires without" | "rows" | "greedy" => {
                let name = line.split(' ').next().unwrap_or("");
                let (cage, rights) = open(arena, &mut seat, name, line.ends_with("without")).await;
                let window = Window::new(rights, rights);
                {
                    let mut guest = Guest::new(cage, Nothing, Nothing, Nothing, screen, &window);
                    let open = Open { window: &window, shared, arena };
                    // Each of these is some kilobytes, so it stays where it was made.
                    let brings = pin!(drivers::bring::<Wires, _>(&window, Can::WIRED, (arena, keeper), open));
                    let work = pin!(work(&mut guest, screen, arena, &mut console, &mut said));
                    select(brings, work).await;
                }
                said.clear();
                _ = write!(said, "left");
            }
            _ => _ = write!(said, "nothing is open"),
        }
        console.say(&said).await;
    }
}

async fn open<'a>(arena: &'a Arena, seat: &'a mut Seat, name: &str, has_no_rights: bool) -> (Cage<'a>, Rights) {
    let mut room = [0; LONGEST_CARD];
    let checked = defmt::unwrap!(Checked::new(&mut Stored::new(name), &mut room).await.ok());
    let mut block = defmt::unwrap!(arena.block(checked.package().memory()));
    let base = block.start().addr().get() as u32;
    let rights = if has_no_rights { Rights::NONE } else { checked.package().card.rights };
    let allowed = checked.allow(rights, None);
    let placed = defmt::unwrap!(load(&mut Stored::new(name), &allowed, block.bytes(), base).await.ok());
    (defmt::unwrap!(Cage::new(seat, block, &placed)), rights)
}

/// What one line has the app hear. All of them go the same way, because each place that tells an app something takes room on
/// the stack for all of it.
struct Job<'l> {
    events: [Option<Event<'l>>; 2],
    /// All of it is dropped after so many microseconds, wherever the app is, or what it began.
    stops: Option<u64>,
    /// Somebody who needs the pin with this number more asks for it after so many microseconds.
    takes: Option<(u64, u8)>,
}

/// All that is done with one app, until it is dropped.
async fn work(guest: &mut App<'_>, screen: &Screen, arena: &Arena, console: &mut Console<'_>, said: &mut Said) {
    const OK: Event<'static> = Event::Touch { touch: Touch::Release(Key::Ok), is_ok: true };
    /// The app does the same with it, and nothing on the screen says that it sends.
    const UP: Event<'static> = Event::Touch { touch: Touch::Press(Key::Up), is_ok: false };
    let window = guest.window();
    let mut other: Option<Loan> = None;
    let mut taken = None;
    let mut line = Text::new();
    let mut is_open = false;
    loop {
        said.clear();
        let mut words = line.splitn(2, ' ');
        let (what, rest) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
        let does = |file, has_key| Job {
            events: [Some(Event::Answered(Answer::File(file))), Some(if has_key { OK } else { UP })],
            stops: None,
            takes: None,
        };
        let number = |word: Option<&str>| word.and_then(|word| word.parse().ok()).unwrap_or(0);
        let job = match what {
            _ if !is_open => {
                Some(Job { events: [Some(Event::Open { file: None, random: 0 }), None], stops: None, takes: None })
            }
            "do" | "try" => Some(does(rest, what == "do")),
            "half" => {
                let mut words = rest.splitn(2, ' ');
                let time = number(words.next());
                Some(Job { stops: Some(time), ..does(words.next().unwrap_or(""), true) })
            }
            "taken" => {
                let mut words = rest.splitn(3, ' ');
                let takes = (number(words.next()), number(words.next()) as u8);
                Some(Job { takes: Some(takes), ..does(words.next().unwrap_or(""), true) })
            }
            _ => None,
        };
        if let Some(Job { events, stops, takes }) = job {
            // What an app says goes over the stack of whoever hears it. So each of the two is a call of its own.
            let hear: Pin<&mut dyn Future<Output = Result<(), End>>> = pin!(async {
                let mut end = Ok(());
                for event in events {
                    let Some(event) = event else { continue };
                    end = pin!(guest.tell(event, now(), |_| ())).await;
                }
                if stops.is_some() { pending().await } else { end }
            });
            let take = async {
                let (time, pin) = takes?;
                Timer::after_micros(time).await;
                let pin = Wire::ALL.into_iter().find(|other| other.number() == pin)?;
                let wish = Ask::new("other", Parts::pin(pin)).taking_over(true).lend().ok()?;
                with_timeout(Duration::from_secs(1), wish).await.ok()?.ok()
            };
            let stop = async {
                match stops {
                    Some(time) => Timer::after_micros(time).await,
                    None => pending().await,
                }
            };
            let Either::First((end, loan)) = select(join(hear, take), stop).await else { return };
            match end {
                Ok(()) if !is_open => _ = said.push_str("open"),
                Ok(()) => tell(screen, said, |[body, _]| body),
                Err(End::Failed(at)) => _ = write!(said, "Failed at {at:#x}"),
                Err(end) => _ = write!(said, "{end:?}"),
            }
            if takes.is_some() {
                _ = write!(said, ", and {}", if loan.is_some() { "it was given" } else { "it was not given" });
                other = loan;
            }
            is_open = true;
        } else {
            match what {
                // What the app heard since it was last told to do something.
                "heard" => tell(screen, said, |[_, heading]| heading),
                "other-ends" => {
                    other = None;
                    _ = write!(said, "ok");
                }
                // Somebody has all of the memory but for so much, or nobody has it any more.
                "leaves" => {
                    let rest = arena.make_widest().saturating_sub(number(Some(rest)) as usize);
                    taken = Layout::from_size_align(rest, 32).ok().and_then(|layout| arena.block(layout));
                    _ = write!(said, "{}", if taken.is_some() { "ok" } else { "no" });
                }
                "frees" => {
                    drop(taken.take());
                    _ = write!(said, "ok");
                }
                "lock" | "unlock" => {
                    window.lock(what == "lock");
                    _ = write!(said, "ok");
                }
                "up" => {
                    window.key_up();
                    _ = write!(said, "ok");
                }
                "late" => _ = write!(said, "{}", LATE.swap(0, Relaxed)),
                "leave" => return drop(other),
                _ => _ = write!(said, "what?"),
            }
        }
        console.say(said).await;
        line = loop {
            match select(window.comes(), console.next()).await {
                Either::Second(line) => break line,
                Either::First(()) => {
                    let hear: Pin<&mut dyn Future<Output = Result<Option<()>, End>>> = pin!(guest.come(now(), |_| ()));
                    _ = hear.await;
                }
            }
        };
    }
}

/// One of the two texts on the screen.
fn tell(screen: &Screen, said: &mut Said, which: impl for<'t> Fn([&'t str; 2]) -> &'t str) {
    screen.show(&mut |view| {
        if let Content::Message(message) = &view.content {
            _ = said.push_str(which([message.body, message.heading]).trim_end());
        }
    });
}

fn now() -> Now {
    let clock =
        Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear };
    Now {
        time: Instant::now().as_millis() as u32,
        language: Language::English,
        units: Units::Metric,
        name: Name::new("Flipper"),
        turn: Turn::Landscape,
        clock,
        battery: Battery::default(),
        naming: Naming::default(),
    }
}

/// A package that is there at once.
struct Stored {
    file: &'static [u8],
}

impl Stored {
    fn new(name: &str) -> Self {
        Self { file: made::FILES.iter().find(|(other, _)| *other == name).map_or(&[], |(_, file)| file) }
    }
}

impl Bytes for Stored {
    type Error = Infallible;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Infallible> {
        let count = into.len().min(self.file.len());
        let (now, rest) = self.file.split_at(count);
        into[..count].copy_from_slice(now);
        self.file = rest;
        Ok(count)
    }
}

/// The apps here have no files and no sound, and do nothing else with the device.
struct Nothing;

impl Sound for Nothing {
    fn play(&mut self, _: &[Note]) -> usize {
        0
    }

    fn add(&mut self, _: &[Note]) -> usize {
        0
    }

    fn stream(&mut self, _: u32) -> bool {
        false
    }

    fn stop(&mut self) {}
}

impl Slots for Nothing {}

impl kit::Device for Nothing {
    fn light(&mut self, _: Option<Glow>) {}

    fn blink(&mut self, _: Rgb, _: u16) {}

    fn vibrate(&mut self, _: &[u16]) -> usize {
        0
    }

    fn backlight(&mut self, _: Option<u8>) {}

    fn random_bytes(&mut self, _: &mut [u8]) -> Result<(), NoRandom> {
        Err(NoRandom)
    }

    fn did(&mut self, _: Deed) {}

    fn log_level(&mut self) -> Option<LogLevel> {
        None
    }

    fn log(&mut self, _: LogLevel, _: &str) {}

    fn micros(&mut self) -> u32 {
        Instant::now().as_micros() as u32
    }
}

const NONE: Trouble = Trouble::NoCard;

impl Files for Nothing {
    async fn list(&mut self, _: &str, _: u32, _: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        Err(NONE)
    }

    async fn read(&mut self, _: &str, _: u32, _: &mut [u8]) -> Result<usize, Trouble> {
        Err(NONE)
    }

    async fn save(&mut self, _: &str, _: Over, _: &mut impl Pieces) -> Result<(), Trouble> {
        Err(NONE)
    }

    async fn size(&mut self, _: &str) -> Result<u32, Trouble> {
        Err(NONE)
    }

    async fn write(&mut self, _: &str, _: u32, _: &[u8]) -> Result<usize, Trouble> {
        Err(NONE)
    }

    async fn add(&mut self, _: &str, _: &[u8]) -> Result<(), Trouble> {
        Err(NONE)
    }

    async fn add_from(&mut self, _: &str, _: &str, _: u32, _: u16) -> Result<u16, Trouble> {
        Err(NONE)
    }

    async fn shorten(&mut self, _: &str, _: u32) -> Result<(), Trouble> {
        Err(NONE)
    }

    async fn lengthen(&mut self, _: &str, _: u32) -> Result<u32, Trouble> {
        Err(NONE)
    }

    async fn make_folder(&mut self, _: &str) -> Result<(), Trouble> {
        Err(NONE)
    }

    async fn space(&mut self) -> Result<Space, Trouble> {
        Err(NONE)
    }

    async fn replace(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
        Err(NONE)
    }

    async fn rename(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
        Err(NONE)
    }

    async fn delete(&mut self, _: &str) -> Result<(), Trouble> {
        Err(NONE)
    }
}
