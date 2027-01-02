// SPDX-License-Identifier: GPL-3.0-only

//! The firmware without Bluetooth and modules, and with it an app that is made up and is something at the cable.
//! scripts/app-cable-test/run.py plays the computer in the emulator. A packet of one letter to the command line says what
//! the app has to be, and another one asks what the app heard.
//!
//! It formats a card that has no file system, so it must not run on a device whose card somebody needs.

#![allow(dead_code, reason = "the board needs every driver, and few of them have a job here")]
#![no_std]
#![no_main]

use core::{
    cell::{Cell, RefCell},
    fmt::Write as _,
    future::{pending, poll_fn},
    pin::pin,
};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use heapless::String;
use oxiflipper_app_cable::{AppCommands, NEWS, TerminalDesk, Use as _};
use oxiflipper_console::{Greeting, LONGEST_LINE, List, Running, Shell, Trust, Work};
use oxiflipper_hid::{DiskIdentity, Key, Keyboard, Name, Report, UsbIdentity};
use oxiflipper_kit::{
    Endpoint, EndpointKind, Leaves, News, Part, Request, SmartCard, Terminal as _, Usb as _, UsbClass, UsbInterface,
    UsbRole, Way,
    ccid::{Atr, Status},
    terminal::Key as Pressed,
};
use oxiflipper_parts::charger::{self, ADDRESS, STATE};
use oxiflipper_ports::{Files, Folder, Path};
use oxiflipper_usb::{CardRooms, Gone, Serial};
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
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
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
#[path = "../src/gauge.rs"]
mod gauge;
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
    pub mod at_cable;
    pub mod cable;
    pub mod card;
}
#[path = "../src/ports"]
mod ports {
    pub mod app_cable;
    pub mod card_reader;
    pub mod clock;
    pub mod disk;
    pub mod files;
}
#[path = "../src/power.rs"]
mod power;
#[path = "../src/random.rs"]
mod random;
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
#[path = "../src/sleep.rs"]
mod sleep;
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

use arena::Arena;
use board::Board;
use placed::Placed;
use platform::{
    at_cable::{AtCable, at_cable},
    cable::{CommandLine, Guest, Role, Stage, Users},
};
use ports::{
    app_cable::{self, AppAtCable, Desks, Roles},
    card_reader::CardRole,
    clock::Ticking,
    disk::DiskRole,
    files::OwnDesk,
};
use shared::Shared;

const NAME: Option<&str> = Some("usbmom-1");
const FOLDER: Folder = Folder::new("apps_data/cable_test");
const SIZE: u64 = 4 << 20;
const STARTING: &str = "starting";

at_cable! {
    Controls, "app-controls.piece", AppAtCable<Console> as app_cable::Controls, owns;
    Ports, "app-ports.piece", AppAtCable<Console> as app_cable::Ports, owns;
    Class, "app-class.piece", AppAtCable<Console> as app_cable::Class, owns;
    Card, "app-card.piece", AppAtCable<Console> as app_cable::Card, owns;
}

/// An instrument of the app's own: what comes in goes out turned round.
const PARTS: [UsbInterface<'static>; 1] = [UsbInterface {
    is_for_winusb: true,
    ..UsbInterface::new(
        [0xFF, 0, 0],
        &[],
        &[
            Endpoint::new(1, Way::ToComputer, EndpointKind::Bulk),
            Endpoint::new(1, Way::FromComputer, EndpointKind::Bulk),
        ],
    )
}];

type Commands = AppCommands<app_cable::Shared<TerminalDesk>>;
const LIST: &List = &<Commands as oxiflipper_console::Commands>::LIST.with_ours();

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// What all of it shares.
pub struct Bench {
    users: Users,
    desks: Desks,
    wish: Signal<NoopRawMutex, u8>,
    /// What the last app heard, and what it was refused. Until apps can open it is [`STARTING`].
    log: RefCell<String<200>>,
    shell: RefCell<Shell>,
    /// How much of the arena there is, and how much of it the app and its role took.
    all: usize,
    took: Cell<usize>,
}

/// The console, alone and on the first of two ports.
#[derive(Clone, Copy)]
pub struct Console(&'static Bench);

struct Parts {
    shared: &'static Shared,
    card: board::Card,
}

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

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(Parts { shared, card: board.card })));
}

/// Made in the first task, because only what shares its executor may share this.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    let Parts { shared, card } = parts;
    let keeper = keeper(card, shared);
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let arena: &Arena = defmt::unwrap!(singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let line = defmt::unwrap!(singleton!(: [u8; LONGEST_LINE] = [0; _]));
    let bench: &Bench = defmt::unwrap!(singleton!(: Bench = Bench {
        users: Users::new(),
        desks: Desks::new(arena),
        wish: Signal::new(),
        log: RefCell::new(defmt::unwrap!(String::try_from(STARTING).ok())),
        shell: RefCell::new(Shell::new(LIST, line)),
        all: arena.free(),
        took: Cell::new(0),
    }));
    let usual: &Console = defmt::unwrap!(singleton!(: Console = Console(bench)));
    let disk: &DiskRole = defmt::unwrap!(singleton!(: DiskRole = DiskRole::new(keeper, NAME)));
    let rooms = defmt::unwrap!(singleton!(: CardRooms = CardRooms::new()));
    let card: &CardRole = defmt::unwrap!(singleton!(: CardRole = CardRole::new(rooms)));
    let app: &AppAtCable<Console> = defmt::unwrap!(singleton!(
        : AppAtCable<Console> = AppAtCable::new(&bench.users, arena, disk, card, NAME, Console(bench))
    ));
    macro_rules! role {
        ($Piece:ident) => {
            &defmt::unwrap!(singleton!(: AtCable<$Piece, AppAtCable<Console>> = AtCable::new(app, keeper))).role
        };
    }
    let (controls, ports, class, card) = (role!(Controls), role!(Ports), role!(Class), role!(Card));
    let roles = Roles { controls, ports, class, card, disk };

    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let desks = platform::card::start(tasks, keeper, &Ticking);
    tasks.spawn(defmt::unwrap!(platform::cable::run(&bench.users, &shared.cable, arena, usual)));
    tasks.spawn(defmt::unwrap!(look_at_the_cable(bench, shared)));

    if keeper.files().await.system().is_none() {
        defmt::unwrap!(keeper.format(&mut |_| {}).await.ok());
    }
    tasks.spawn(defmt::unwrap!(apps(bench, (app, roles), desks.front, arena)));
}

#[embassy_executor::task]
async fn look_at_the_cable(bench: &'static Bench, shared: &'static Shared) {
    loop {
        if let Ok(state) = shared.bus.read(ADDRESS, STATE).await {
            bench.users.plugged(charger::State::read(state).has_cable());
        }
        select(Timer::after_secs(2), bench.users.doubted()).await;
    }
}

impl Role for Console {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || {
            usb::command_line(stage, NAME, async |port: &mut Serial<'_>, guest: &Guest<'_>| {
                self.session(port, guest).await;
            })
        })
    }
}

impl CommandLine for Console {
    async fn session(&self, port: &mut Serial<'_>, guest: &Guest<'_>) {
        let is_over = {
            let mut answering = pin!(answer(self.0, port));
            matches!(select(guest.recalled(), answering.as_mut()).await, Either::Second(_))
        };
        if !is_over {
            let _: Result<(), Gone> = port.writer.write(b"bye").await;
        }
    }
}

async fn answer(bench: &'static Bench, port: &mut Serial<'_>) -> Result<(), Gone> {
    let mut packet = [0; 64];
    loop {
        let length = port.reader.read(&mut packet).await?;
        match packet[..length] {
            [b'?'] => {
                let mut answer = String::<200>::new();
                let _: core::fmt::Result = write!(answer, "{} {}", bench.took.get(), *bench.log.borrow());
                port.writer.write(answer.as_bytes()).await?;
            }
            [b't'] => {
                port.writer.write(b"yes").await?;
                bench.wish.signal(b't');
                return types(bench, port).await;
            }
            [wish] => {
                port.writer.write(b"yes").await?;
                bench.wish.signal(wish);
            }
            _ => port.writer.write(&packet[..length]).await?,
        }
    }
}

/// The command line of the firmware, which has no command but that of the app.
#[expect(clippy::await_holding_refcell_ref, reason = "one session is there at a time")]
async fn types(bench: &'static Bench, port: &mut Serial<'_>) -> Result<(), Gone> {
    let mut commands = Running::new(Commands::new(&bench.desks.terminal));
    let mut shell = bench.shell.borrow_mut();
    let now = || Instant::now().as_millis();
    shell.open(Greeting::default(), Trust::Yes, now());
    let mut packet = [0; 64];
    let mut came = 0..0;
    loop {
        came.start += shell.feed(&packet[came.clone()]);
        let work = shell.work(&mut commands, now()).await;
        let mut said = [0; 64];
        let length = shell.take(&mut said);
        if length > 0 {
            port.writer.write(&said[..length]).await?;
        } else if let Work::Wait(until) = work {
            let time = async {
                match until {
                    Some(at) => Timer::at(Instant::from_millis(at) + Duration::from_ticks(1)).await,
                    None => pending().await,
                }
            };
            if !came.is_empty() {
                time.await;
            } else if let Either::First(length) = select(port.reader.read(&mut packet), time).await {
                came = 0..length?;
            }
        }
    }
}

/// An app with a command of its own, until that is `close`.
async fn answers(bench: &'static Bench, arena: &Arena) {
    let mut terminal = bench.desks.terminal(|name| LIST.knows(name));
    defmt::unwrap!(terminal.open("turn").ok());
    bench.took.set(bench.all - arena.free());
    let mut into = [0; NEWS];
    let mut line = String::<100>::new();
    loop {
        let is_whole = poll_fn(|cx| {
            terminal.poll_news(cx, &mut into).map(|news| {
                line.clear();
                match news {
                    News::Command("keys") => return None,
                    News::Command("close") => return Some(true),
                    News::Command("wait") => _ = line.push_str("..."),
                    News::Command(text) => text.chars().rev().for_each(|letter| _ = line.push(letter)),
                    News::Key(key) if key.key == Pressed::Enter => _ = line.push('!'),
                    News::Key(key) => _ = write!(line, "{:?} ", key.key),
                    News::Interrupted => _ = bench.log.borrow_mut().push_str("Interrupted"),
                    _ => {}
                }
                Some(false)
            })
        })
        .await;
        match is_whole {
            None => _ = terminal.take_keys(),
            Some(true) => return,
            Some(false) => {
                _ = terminal.print(&line);
                if !line.is_empty() && !line.ends_with(['.', ' ']) {
                    _ = terminal.done();
                }
            }
        }
    }
}

/// Each letter is an app that opens, has one role and is over.
#[embassy_executor::task]
async fn apps(
    bench: &'static Bench,
    at_cable: (&'static AppAtCable<Console>, Roles),
    mut desk: OwnDesk,
    arena: &'static Arena,
) {
    let (cable, roles) = at_cable;
    let name = |name| -> Path<'_> { defmt::unwrap!(FOLDER.path(name).ok()) };
    let made = Files::new(desk.card()).create_image(name("a.img"), SIZE, 0x1234_5678).await;
    defmt::info!("the image: {}", defmt::Debug2Format(&made));
    bench.log.borrow_mut().clear();
    loop {
        let wish = bench.wish.wait().await;
        bench.log.borrow_mut().clear();
        if wish == b't' {
            answers(bench, arena).await;
            continue;
        }
        let mut app = cable.open(roles, "Cable test");
        let log = |what: core::fmt::Arguments<'_>| {
            let _: core::fmt::Result = bench.log.borrow_mut().write_fmt(what);
        };
        let identity = UsbIdentity { name: Name::new("Many things"), ..UsbIdentity::default() };
        let card = SmartCard { reader: Some(identity), hello: Atr::SHORTEST };
        let disk = DiskIdentity::default();
        let class = UsbClass::new(identity, &PARTS);
        let role = match wish {
            b'k' => UsbRole::Controls(Some(identity)),
            b'1' | b'r' => UsbRole::Serial,
            b'2' => UsbRole::TwoSerials,
            b'o' => UsbRole::Class(&class),
            b'c' => UsbRole::SmartCard(&card),
            _ => UsbRole::Disk { file: "apps_data/cable_test/a.img", is_read_only: false, identity: &disk },
        };
        if wish != b'r' {
            app.take_over();
        }
        if let Err(refusal) = app.be(role) {
            log(format_args!("{refusal:?}"));
            continue;
        }
        let (mut mine, mut room) = ([0; 512], [0; NEWS]);
        loop {
            let does = poll_fn(|cx| app.poll_news(cx, &mut room).map(|news| does(news, &mut mine, &log))).await;
            match does {
                Does::Nothing => {}
                Does::Looks => bench.took.set(bench.all - arena.free()),
                Does::Presses => {
                    let mut keys = Keyboard::default();
                    keys.keys.press(Key::A);
                    let _: Result<(), _> = app.press(Report::Keyboard(keys));
                }
                Does::Sends(channel, length) => {
                    let _: Result<_, _> = app.send(channel, &mine[..length]);
                }
                Does::Answers(length) => _ = app.answer(length.map(|length| &mine[..length])),
                Does::AnswersCard(length) => _ = app.answer_card(&mine[..length], Status::DONE),
                Does::Leaves => app.leave(Leaves::Back),
                Does::Closes => break,
            }
        }
    }
}

enum Does {
    Nothing,
    /// It just began, so all of its memory is taken.
    Looks,
    /// And stays down.
    Presses,
    Sends(u8, usize),
    Answers(Option<usize>),
    AnswersCard(usize),
    Leaves,
    Closes,
}

/// What the app does when it hears this. Its own bytes for that go into `mine`.
fn does(news: News<'_>, mine: &mut [u8; 512], log: &impl Fn(core::fmt::Arguments<'_>)) -> Does {
    let turned = |bytes: &[u8], mine: &mut [u8; 512]| {
        for (to, from) in mine.iter_mut().zip(bytes) {
            *to = !from;
        }
        bytes.len()
    };
    match news {
        News::Connected(Part::Usb, is_there) => {
            log(format_args!("{}", if is_there { '+' } else { '-' }));
            if is_there { Does::Looks } else { Does::Nothing }
        }
        News::Lamps(lamps) if lamps.caps_lock => Does::Leaves,
        News::Lamps(_) => Does::Presses,
        News::Bytes(_, _, b"q") => Does::Closes,
        News::Bytes(_, channel, bytes) => Does::Sends(channel, turned(bytes, mine)),
        News::Request(Request { request: 1, value, .. }, _) => {
            mine[..2].copy_from_slice(&value.to_be_bytes());
            Does::Answers(Some(2))
        }
        News::Request(..) => Does::Answers(None),
        News::CardAsked(command) if command.instruction == 0xFF => Does::Closes,
        News::CardAsked(command) => Does::AnswersCard(turned(command.data, mine)),
        News::Ended(Part::Usb, how) => {
            log(format_args!("{how:?}"));
            Does::Closes
        }
        _ => Does::Nothing,
    }
}
