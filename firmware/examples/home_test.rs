// SPDX-License-Identifier: GPL-3.0-only

//! What the person has at home, over a card that is pulled out and over four starts: one that crashes without a card, one
//! that hangs, and one that somebody asked for. In the second one it says that it is other hardware, and that the keys of
//! the factory are missing. It says what is to be done with the card, scripts/home-test/run.py does that in the emulator,
//! and it writes down whether each thing held. It is the firmware without its display, its keys and Bluetooth.
//!
//! It writes the favorites, the dolphin and the reports of crashes, so it must not run on a device that somebody uses.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    alloc::Layout,
    fmt,
    mem::{self, MaybeUninit},
    ops::ControlFlow,
    ptr::addr_of_mut,
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    Peri, interrupt,
    interrupt::InterruptExt,
    peripherals::{IPCC, IWDG},
};
use embassy_sync::blocking_mutex::CriticalSectionMutex as Mutex;
use embassy_time::{Instant, Timer};
use oxiflipper_catalog::System;
use oxiflipper_design::{Action, Content, Frame, Icon, Key, Line, Message, Picture, View};
use oxiflipper_parts::identity::{Identity, Make};
use oxiflipper_ports::{Files, Folder, KeyDesk, Keys, Listed, NoCipher};
use oxiflipper_rescue::Mode;
use oxiflipper_services::{Text, calendar::Stamp};
use oxiflipper_storage::{Error, Place};
use oxiflipper_ui::{
    Arrival, Arrow, AtHome, Deed, Group, Guest, Language, Rank, Settings, Shell, Shown, Target, settings::LockAfter,
};

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/beside.rs"]
mod beside;
#[path = "../src/bluetooth.rs"]
mod bluetooth;
#[path = "../src/board.rs"]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/calendar.rs"]
mod calendar;
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/crash.rs"]
mod crash;
#[path = "../src/display.rs"]
mod display;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/feedback.rs"]
mod feedback;
#[path = "../src/flash.rs"]
mod flash;
#[path = "../src/from_card.rs"]
mod from_card;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/piece.rs"]
mod piece;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod card;
    pub mod factory_keys;
    pub mod home;
}
#[path = "../src/ports"]
mod ports {
    pub mod cipher;
    pub mod clock;
    pub mod files;
}
#[path = "../src/random.rs"]
mod random;
#[path = "../src/restart.rs"]
mod restart;
#[path = "../src/rooms.rs"]
mod rooms;
#[path = "../src/second_core.rs"]
mod second_core;
#[path = "../src/secrets.rs"]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
mod shared;
#[path = "../src/sleep.rs"]
mod sleep;
#[path = "../src/slips.rs"]
mod slips;
#[path = "../src/speaker.rs"]
mod speaker;
#[path = "../src/stand.rs"]
mod stand;
#[path = "../src/strip.rs"]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
#[expect(dead_code, reason = "no radio is a card here")]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

mod made {
    #![allow(dead_code, reason = "nothing here opens a part")]
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

use arena::Arena;
use beside::beyond;
use board::Board;
use platform::home::{Guests, Home, Why};
use ports::files::OwnDesk;
use rooms::{Rooms, Shelves};
use second_core::{Mailbox, SecondCore};
use shared::Shared;

/// What run.py finds in the memory, by its mark. It outlives each restart. The order is the one there.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    length: u32,
    /// A line for each thing that held or did not, and for each thing that run.py is to do.
    said: [u8; 2560],
    starts: u32,
}

const MARK: [u8; 16] = *b"oxi home test 1\0";

#[unsafe(link_section = ".uninit.report")]
static mut REPORT: MaybeUninit<Report> = MaybeUninit::uninit();

struct Pen(&'static mut Report);

impl Pen {
    fn say(&mut self, text: fmt::Arguments<'_>) {
        let text = Text::<120>::from_format(format_args!("{text}\n"));
        let room = &mut self.0.said[self.0.length as usize..];
        let length = text.as_str().len().min(room.len());
        room[..length].copy_from_slice(&text.as_str().as_bytes()[..length]);
        self.0.length += length as u32;
    }

    fn check(&mut self, what: &str, holds: bool) {
        self.say(format_args!("{} {what}", if holds { "ok" } else { "BAD" }));
    }
}

/// A screen of what is to be said, as an area has them.
struct Made(&'static str);

static CRASH: Made = Made("crash");
static HARDWARE: Made = Made("hardware");
static KEYS: Made = Made("keys");

/// The one that was drawn last, and why the device started again.
static DRAWN: Mutex<&'static str> = Mutex::new("");
static WHY: Mutex<Option<(Why, bool)>> = Mutex::new(None);

fn get<T: Copy>(of: &Mutex<T>) -> T {
    of.lock(|it| *it)
}

fn set<T>(of: &Mutex<T>, to: T) {
    of.lock(|it| *it = to);
}

impl Guest for Made {
    fn area(&self) -> &'static str {
        "test"
    }

    fn rank(&self) -> Rank {
        Rank::Notice
    }

    fn show(&self, _: &Arrival, _: usize, to: &mut Shown<'_>, _: Language) {
        set(&DRAWN, self.0);
        let content = Message { picture: Picture::Icon(Icon::Warning), heading: self.0, body: "", progress: None };
        to.view(self.0, &View { action: Some(Action::press("Yes")), ..View::new("Test", Content::Message(content)) });
    }

    fn scene(&'static self) -> Arrival {
        Arrival::new(self)
    }
}

const GATE: &str = "/ext/subghz/Gate.sub";
const HELD_UP: Arrow = Arrow { key: Key::Up, is_held: true };

fn learn() -> Target {
    Target::Place(oxiflipper_design::Text::of("infrared.learn"))
}

struct Device {
    shell: &'static mut Shell<System<Rooms>>,
    at_home: AtHome,
    home: Home,
    /// What is said right now.
    on: &'static str,
    trouble: Option<Error>,
    pen: Pen,
    desk: OwnDesk,
}

impl Device {
    /// One turn of the loop that the firmware has for its screens.
    async fn turn(&mut self) {
        Timer::after_millis(20).await;
        self.trouble = self.trouble.or(self.home.look(&mut self.shell.favorites, &mut self.at_home));
        self.home.tell(self.shell);
        self.shell.tick(millis());
        set(&DRAWN, "");
        if self.shell.show_on(&mut Frame::new()) {
            self.on = get(&DRAWN);
        }
    }

    async fn turns(&mut self, seconds: u32) {
        let start = millis();
        while millis() - start < seconds * 1000 {
            self.turn().await;
        }
    }

    async fn wait(&mut self, what: &str, holds: impl Fn(&Self) -> bool) {
        let start = millis();
        while !holds(self) && millis() - start < 20_000 {
            self.turn().await;
        }
        let holds = holds(self);
        self.pen.check(what, holds);
    }

    fn say_what_is_left(&mut self) {
        self.pen.say(format_args!("{} bytes of the stack were never used", crash::stack_left()));
    }

    /// Says yes to what is on.
    async fn answer(&mut self) {
        // A key that comes with the screen is not for it.
        self.turns(2).await;
        self.shell.down(Key::Ok, millis());
        self.turn().await;
        self.shell.up(Key::Ok, millis());
        self.turns(1).await;
    }

    async fn wait_for_the_card(&mut self) {
        self.wait("the lists come from the card", |device| {
            device.shell.favorites.is_there() && device.at_home.menu.is_there()
        })
        .await;
    }

    /// The last report on the card, and how many there are.
    async fn last_report(&mut self) -> Result<(Line, usize), Error> {
        const CRASHES: Folder = Folder::new("oxiflipper/crashes");
        let mut files = Files::new(self.desk.card());
        let (mut last, mut count) = (Line::default(), 0);
        let add = |one: Listed<'_>| {
            count += 1;
            if one.name > last.as_str() {
                last = Line::of(one.name);
            }
            ControlFlow::Continue(())
        };
        files.list(CRASHES.itself(), Place::START, add).await?;
        Ok((last, count))
    }

    /// Whether that report has this in it.
    async fn check_report(&mut self, wanted_count: usize, wanted: &[&str]) {
        let found = async {
            let (name, count) = self.last_report().await?;
            let mut text = [0; 512];
            let mut files = Files::new(self.desk.card());
            let mut file = files.open(Folder::new("oxiflipper/crashes").path(name.as_str())?).await?;
            let length = files.read(&mut file, 0, &mut text).await?;
            Ok::<_, Error>((name, count, text, length))
        };
        match found.await {
            Ok((name, count, text, length)) => {
                self.pen.say(format_args!("as {}", name.as_str()));
                self.pen.check("there are as many reports as crashes", count == wanted_count);
                let text = core::str::from_utf8(&text[..length]).unwrap_or_default();
                for line in text.lines() {
                    self.pen.say(format_args!("   {line}"));
                }
                self.pen.check("it says what happened", wanted.iter().all(|line| text.contains(line)));
            }
            Err(error) => self.pen.say(format_args!("BAD the report cannot be read: {error:?}")),
        }
    }

    async fn first(&mut self) {
        self.wait_for_the_card().await;
        self.turns(3).await;
        self.pen.check("nothing is wrong, so nothing is said", self.on.is_empty() && get(&WHY).is_none());
        let has_all =
            [self.shell.favorites.add(Target::Thing(Line::of(GATE)), None), self.shell.favorites.add(learn(), None)];
        self.at_home.arrows.set(HELD_UP, Some(learn()));
        self.at_home.dolphin.did(Deed::Saved(Group::Radio), 1_798_268_340);
        self.pen.check("two favorites", has_all == [Ok(0), Ok(1)]);
        self.wait("the card has them", |device| device.shell.favorites.next().is_none()).await;
        self.turns(2).await;
        self.pen.check("the card took all of it", self.trouble.is_none());

        self.pen.say(format_args!("do card off"));
        self.wait("they go with the card", |device| !device.shell.favorites.is_there()).await;
        self.pen.check("and cannot be changed then", self.shell.favorites.remove(&learn()).is_err());
        self.pen.check("the dolphin stays", self.at_home.dolphin.points() == 3);
        self.say_what_is_left();
        crash::doing("home.trial");
        panic!("on purpose");
    }

    async fn after_the_crash(&mut self) {
        let mut said = [false; 3];
        for _ in 0..said.len() {
            self.wait("something is wrong", |device| !device.on.is_empty()).await;
            for (said, one) in said.iter_mut().zip([&CRASH, &HARDWARE, &KEYS]) {
                *said |= self.on == one.0;
            }
            self.answer().await;
        }
        self.pen.check("each of the three was said", said == [true; 3]);
        self.pen.check("no report without a card", get(&WHY) == Some((Why::Broke, false)));
        self.pen.check("it waits for one", crash::waiting().is_some());
        self.turns(2).await;
        self.pen.check("nothing is said twice", self.on.is_empty());

        self.pen.say(format_args!("do card on"));
        self.wait_for_the_card().await;
        let favorites = &self.shell.favorites;
        let rows = [Target::Thing(Line::of(GATE)), learn()].map(|target| favorites.row(&target));
        self.pen.check("the favorites are there", rows == [Some(0), Some(1)]);
        let is_there = self.at_home.arrows.get(HELD_UP) == Some(&learn()) && self.at_home.dolphin.points() == 3;
        self.pen.check("so are the arrows and the dolphin", is_there);
        self.wait("the report is on the card", |_| crash::waiting().is_none()).await;
        self.check_report(1, &["Doing: home.trial\n", "Reason: panic\n", "Where: 08"]).await;

        let moved = Line::of("/ext/subghz/Home/Gate.sub");
        let is_moved = self.shell.favorites.moved(&Line::of(GATE), &moved, false).is_ok();
        self.wait("a favorite follows its file", move |device| {
            is_moved
                && device.shell.favorites.next().is_none()
                && device.shell.favorites.row(&Target::File(moved.clone())) == Some(0)
        })
        .await;
    }

    async fn after_the_hang(&mut self) {
        self.wait("something is wrong", |device| device.on == CRASH.0).await;
        self.pen.check("it hung, and the card has the report", get(&WHY) == Some((Why::Hung, true)));
        self.answer().await;
        self.check_report(2, &["Reason: a task hung\n"]).await;
        self.turns(2).await;
        self.pen.check("nothing else is said", self.on.is_empty());
    }

    async fn after_a_restart(&mut self) {
        self.wait_for_the_card().await;
        let moved = Target::File(Line::of("/ext/subghz/Home/Gate.sub"));
        self.pen.check("the favorite is still where it went", self.shell.favorites.row(&moved) == Some(0));
        self.turns(4).await;
        self.pen.check("who asked for a restart is told nothing", self.on.is_empty() && get(&WHY).is_none());
        self.pen.check("the card took all of it", self.trouble.is_none());
    }
}

fn millis() -> u32 {
    Instant::now().as_millis() as u32
}

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    start();
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    identity: Identity,
    card: board::Card,
    mailbox: Peri<'static, IPCC>,
    watchdog: Peri<'static, IWDG>,
}

fn start() {
    let parts = take_apart();
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

/// What this takes of the stack is free again before any task runs, as in the firmware.
#[inline(never)]
fn take_apart() -> Parts {
    let mut board = Board::take();
    crash::protect(&mut board.memory_protection);
    crash::look_back();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    Parts {
        shared,
        identity: board.identity,
        card: board.card,
        mailbox: board.mailbox,
        watchdog: board.services.watchdog,
    }
}

#[inline(never)]
fn report() -> &'static mut Report {
    // SAFETY: nothing else has it, this runs once, and any bits are a report.
    let report = unsafe { (*addr_of_mut!(REPORT)).assume_init_mut() };
    if report.mark != MARK {
        (report.length, report.starts) = (0, 0);
        report.said.fill(0);
        report.mark = MARK;
        calendar::set(Stamp { year: 2026, month: 12, day: 26, hour: 14, minute: 2, second: 7 });
    }
    report.starts += 1;
    report
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, mut identity, card, mailbox, watchdog } = parts;
    let report = report();
    let start = report.starts;
    crash::tell();
    tasks.spawn(defmt::unwrap!(calendar::run()));
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let keeper = card_keeper(card, shared, arena);
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { asked, device, .. } = platform::card::start(tasks, keeper, &ports::clock::Ticking);
    let keys: &KeyDesk = defmt::unwrap!(cortex_m::singleton!(: KeyDesk = KeyDesk::new()));
    if start == 2 {
        identity.make = Some(Make { target: 9, ..identity.make.unwrap_or(Make { target: 7, body: 0, connect: 0 }) });
        tasks.spawn(defmt::unwrap!(have_no_keys(keys)));
    } else {
        tasks.spawn(defmt::unwrap!(ports::cipher::run(keys, &shared.secrets, &shared.second_core)));
        tasks.spawn(defmt::unwrap!(second_core(mailbox, &shared.second_core)));
    }
    let guests = Guests { crash: made, hardware: &HARDWARE, keys: &KEYS };
    let home = platform::home::start(tasks, keeper, device, Keys::new(keys), &identity, guests, arena);
    tasks.spawn(defmt::unwrap!(walk(home, asked, arena, report, watchdog)));
    if start == 1 {
        tasks.spawn(defmt::unwrap!(look_at_the_keys(keys)));
    }
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    defmt::unwrap!(beyond!(card::Keeper, arena)).write(card::keeper(card.detect, shared))
}

fn made(why: Why, is_kept: bool) -> Arrival {
    set(&WHY, Some((why, is_kept)));
    Arrival::new(&CRASH)
}

#[embassy_executor::task]
async fn have_no_keys(desk: &'static KeyDesk) {
    loop {
        _ = desk.next().await;
        desk.answer(Err(NoCipher::NoKey));
    }
}

/// It stays on without its Bluetooth, so nothing is ever in the air.
#[embassy_executor::task]
async fn second_core(mailbox: Peri<'static, IPCC>, core: &'static SecondCore) {
    let mut mailbox = Mailbox::new(mailbox, core);
    if let Err(fault) = mailbox.start().await {
        defmt::error!("the second core did not start: {}", fault);
    }
    core::future::pending().await
}

static HAS_KEYS: Mutex<Option<bool>> = Mutex::new(None);

/// Once the one of home is done with them, because one asks at a time.
#[embassy_executor::task]
async fn look_at_the_keys(desk: &'static KeyDesk) {
    Timer::after_secs(2).await;
    let work = platform::factory_keys::are_there(Keys::new(desk));
    if let Either::First(Ok(all)) = select(work, Timer::after_secs(5)).await {
        set(&HAS_KEYS, Some(all));
    }
}

/// Not in the task, which would need the room for it on the stack each time that it runs. The shell is in the arena,
/// because the stack needs the room beside all that is always there.
#[inline(never)]
fn device(home: Home, desk: OwnDesk, arena: &'static Arena, report: &'static mut Report) -> Device {
    let mut settings = Settings::default();
    settings.lock.after = LockAfter::Never;
    let block = defmt::unwrap!(arena.block(Layout::new::<Shell<System<Rooms>>>()));
    let mut place = block.start().cast::<MaybeUninit<Shell<System<Rooms>>>>();
    mem::forget(block);
    // SAFETY: the block has room for a shell and lies as one has to. It is never given back, so nobody else gets it.
    let place = unsafe { place.as_mut() };
    Device {
        shell: Shell::new_in(place, || System::new(Rooms(Shelves::start(arena, &made::MANIFEST))), settings),
        at_home: AtHome::default(),
        home,
        on: "",
        trouble: None,
        pen: Pen(report),
        desk,
    }
}

#[embassy_executor::task]
async fn walk(
    home: Home,
    desk: OwnDesk,
    arena: &'static Arena,
    report: &'static mut Report,
    watchdog: Peri<'static, IWDG>,
) {
    let mut device = device(home, desk, arena, report);
    let start = device.pen.0.starts;
    device.pen.say(format_args!("start {start}"));
    match start {
        1 => {
            device.wait("the keys of the factory are all there", |_| get(&HAS_KEYS) == Some(true)).await;
            device.first().await;
        }
        2 => {
            device.after_the_crash().await;
            device.say_what_is_left();
            watch::start(watchdog);
            loop {
                asm::nop();
            }
        }
        3 => {
            device.after_the_hang().await;
            restart::at_once(Mode::Normal);
        }
        _ => {
            device.after_a_restart().await;
            device.pen.say(format_args!("end"));
            loop {
                device.turn().await;
            }
        }
    }
}
