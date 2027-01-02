// SPDX-License-Identifier: GPL-3.0-only

//! The area of the key to log in with all that it needs of the device, for scripts/usb-test/login.py, which plays the
//! computer and the person in the emulator. Its card, its cable, its random numbers and the keys of its chip are the
//! ones of the drivers. It fills no slot of the chip, so what it does with an empty one is all that a device does now.
//!
//! The command line sends back what it gets, except for a letter that asks what only the device knows, or for all the
//! memory. Up on the first screen opens the area. While the key is on the cable, two keys
//! that it does not use do what has no screen here: Left locks the device, and Right is somebody else who takes the cable.

#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    cell::Cell,
    fmt::Write as _,
    mem,
    pin::pin,
    task::{Context, Poll, Waker},
};

use cortex_m::{asm, singleton};
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::select;
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::{Instant, Timer};
use heapless::{String, Vec};
use oxiflipper_app::{Job, Needs, News, Runner, Tell, Why};
use oxiflipper_area_home as home;
use oxiflipper_area_login as login;
use oxiflipper_card::{Seen, Step};
use oxiflipper_design::{Key, Text};
use oxiflipper_firmware_modules::Marked;
use oxiflipper_parts::{
    charger::{self, ADDRESS, Change, STATE},
    identity::Panel,
    keys::Contacts,
};
use oxiflipper_ports::{self as desks, Asking, Desk, KeyDesk, Pool, Sheet, serve};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_u2f::Hid;
use oxiflipper_ui::{
    Arrow, BadCard, Cases as _, Ending, Lets, Order, Permit, SdCard, Settings, Shell, Target, Told,
    options::Number,
    settings::{LockAfter, OpensOn, StaysLit},
    sort,
};
use oxiflipper_usb::{By, Gone, Serial};
use panic_probe as _;

/// The areas as the catalog has them, but only two: this one shows there once a slot of the chip can be filled.
mod areas {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        login: Login = oxiflipper_area_login::Login;
    }
}
#[path = "../src/arena.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/beside.rs"]
mod beside;
#[path = "../src/bluetooth.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod bluetooth;
#[path = "../src/board.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod board;
#[path = "../src/bus.rs"]
mod bus;
#[path = "../src/calendar.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod calendar;
#[path = "../src/card.rs"]
mod card;
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/curve/mod.rs"]
mod curve;
#[path = "../src/display.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod display;
#[path = "../src/feedback.rs"]
#[allow(dead_code, reason = "it makes no sound here")]
mod feedback;
#[path = "../src/flash.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod flash;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod held;
#[path = "trial/in_flash.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod in_flash;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/jobs"]
mod jobs {
    pub mod login;
}
#[path = "../src/kept.rs"]
mod kept;
#[path = "../src/keys.rs"]
#[allow(dead_code, reason = "this looks at them all the time")]
mod keys;
#[path = "../src/light.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod light;
#[path = "../src/loader.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod loader;
#[path = "../src/log.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod log;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/platform"]
mod platform {
    pub mod cable;
}
#[path = "../src/ports"]
mod ports {
    pub mod cipher;
    pub mod clock;
    pub mod curve;
    pub mod key_cable;
    pub mod random;
}
#[path = "../src/random.rs"]
#[allow(dead_code, reason = "nobody pairs here")]
mod random;
#[path = "../src/restart.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod restart;
#[path = "../src/rooms.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod rooms;
#[path = "../src/second_core.rs"]
#[allow(dead_code, reason = "there is no Bluetooth here")]
mod second_core;
#[path = "../src/secrets.rs"]
#[allow(dead_code, reason = "the port says whether there is a key")]
mod secrets;
#[path = "../src/semaphore.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod semaphore;
#[path = "../src/shared.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod shared;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this one never sleeps")]
mod sleep;
#[path = "../src/slips.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod slips;
#[path = "../src/speaker.rs"]
#[allow(dead_code, reason = "it makes no sound here")]
mod speaker;
#[path = "../src/stand.rs"]
mod stand;
#[path = "../src/strip.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod strip;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod turns;
#[path = "../src/urgent.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod urgent;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "only two roles are played here")]
mod usb;
#[path = "../src/wait_room.rs"]
mod wait_room;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "nobody watches here")]
mod watch;

use arena::{Arena, Block};
use beside::{beside, beyond};
use board::Board;
use bus::{Bus, Error};
use in_flash::{InFlash, in_flash};
use jobs::login::Login;
use keys::Keys;
use placed::Placed;
use platform::cable::{Guest, Role, Stage, Users};
use ports::{clock::Ticking, key_cable::LoginKey};
use second_core::{Mailbox, SecondCore};
use shared::{DisplayAndCard, Shared};
use turns::Turns;

type System = areas::System<InFlash>;

const NAME: Option<&str> = Some("usbmom-1");
/// What the program on the command line is called, and whoever takes the cable with Right.
const SOMEBODY: &str = "oxi on laptop";
/// In milliseconds.
const LOOKS: u64 = 10;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

/// Who gets no memory.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Crowd {
    Everybody,
    /// Whoever comes after the packets of the key.
    TheCable,
}

/// What all of it shares.
struct Bench {
    users: Users,
    arena: Arena,
    jobs: Runner<Order<slips::Work>, slips::Found, 2>,
    asking: Asking,
    files: Desk,
    sheet: Sheet,
    keys: KeyDesk,
    numbers: Pool,
    crowd: Signal<NoopRawMutex, Crowd>,
    opened: Signal<NoopRawMutex, ()>,
    /// The last job was one of the key to log in, and not one of the first screen, which nobody does here.
    is_key: Cell<bool>,
    /// Why the last job could not begin.
    problem: Cell<Option<ProblemCode>>,
    /// How much of the arena is there for anybody, and how much was free at least while the last job went on, in bytes.
    all: usize,
    least: Cell<usize>,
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

struct Parts {
    shared: &'static Shared,
    card: board::Card,
    mailbox: Peri<'static, IPCC>,
    wires: Wires,
}

struct Wires {
    display: display::Wires,
    panel: Panel,
    bus: &'static Turns<DisplayAndCard>,
    keys: keys::Wires,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(singleton!(: Shared = board.shared));
    let panel = board.identity.panel;
    let wires = Wires { display: board.display, panel, bus: &shared.display_and_card, keys: board.keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    let parts = Parts { shared, card: board.card, mailbox: board.mailbox, wires };
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, mailbox, wires } = parts;
    let bench = bench();
    let keeper = card_keeper(card, shared, &bench.arena);
    let key: &LoginKey = defmt::unwrap!(singleton!(: LoginKey = LoginKey::new()));
    let console: &Console = defmt::unwrap!(singleton!(: Console = Console(bench)));
    let Bench { users, arena, keys, numbers, asking, .. } = bench;
    let login = Login { users, key, arena, keys, numbers, asking };

    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    tasks.spawn(defmt::unwrap!(files(bench, keeper)));
    tasks.spawn(defmt::unwrap!(second_core(Mailbox::new(mailbox, &shared.second_core))));
    tasks.spawn(defmt::unwrap!(ports::random::run(numbers, &shared.random)));
    let core: &SecondCore = &shared.second_core;
    tasks.spawn(defmt::unwrap!(ports::cipher::run(keys, &shared.secrets, core)));
    tasks.spawn(defmt::unwrap!(platform::cable::run(users, &shared.cable, arena, console)));
    tasks.spawn(defmt::unwrap!(charger(bench, &shared.bus)));
    tasks.spawn(defmt::unwrap!(work(bench, login)));
    tasks.spawn(defmt::unwrap!(crowd(bench)));
    tasks.spawn(defmt::unwrap!(interface(bench, keeper, console, wires)));
}

/// Apart from the first task, as in the firmware.
#[inline(never)]
fn card_keeper(card: board::Card, shared: &'static Shared, arena: &'static Arena) -> &'static card::Keeper {
    defmt::unwrap!(beyond!(card::Keeper, arena)).write(card::keeper(card.detect, shared))
}

#[inline(never)]
fn bench() -> &'static Bench {
    let arena = defmt::unwrap!(Arena::take());
    let all = arena.free();
    defmt::unwrap!(singleton!(: Bench = Bench {
        users: Users::new(),
        arena,
        jobs: Runner::new(),
        asking: Asking::new(),
        files: Desk::new(),
        sheet: Sheet::new(),
        keys: KeyDesk::new(),
        numbers: Pool::new(),
        crowd: Signal::new(),
        opened: Signal::new(),
        is_key: Cell::new(false),
        problem: Cell::new(None),
        all,
        least: Cell::new(all),
    }))
}

#[embassy_executor::task]
async fn files(bench: &'static Bench, keeper: &'static card::Keeper) {
    serve(async || keeper.files().await, &[&bench.files], &bench.sheet, &Ticking).await;
}

/// It has the keys of the chip, and says no word of Bluetooth.
#[embassy_executor::task]
async fn second_core(mut mailbox: Mailbox) {
    if let Err(fault) = mailbox.start().await {
        defmt::error!("the second core did not start: {}", fault);
    }
    core::future::pending().await
}

/// As `power.rs` starts it, and looks at it.
#[embassy_executor::task]
async fn charger(bench: &'static Bench, bus: &'static Bus) {
    defmt::unwrap!(start_charger(bus).await);
    loop {
        let state = charger::State::read(defmt::unwrap!(bus.read(ADDRESS, STATE).await));
        bench.users.plugged(state.has_cable());
        select(Timer::after_secs(2), bench.users.doubted()).await;
    }
}

async fn start_charger(bus: &Bus) -> Result<(), Error> {
    let change = async |change: Change| {
        let [old] = bus.read(ADDRESS, change.register).await?;
        bus.write(ADDRESS, &[change.register, change.over(old)]).await
    };
    bus.write(ADDRESS, &charger::RESET).await?;
    for part in charger::START {
        change(part).await?;
    }
    Ok(())
}

/// The task that has the drivers.
#[embassy_executor::task]
async fn work(bench: &'static Bench, login: Login) {
    loop {
        let (running, Order { work, permit, .. }) = bench.jobs.next().await;
        let files = desks::Files::new(&bench.files);
        let result = match work.look::<login::Login>() {
            Some(on) => {
                let telling = work.telling::<login::Login>(running.tell());
                let tell = Tell::new(&telling);
                let work = || login.work(*on, permit.as_ref(), files, &Ticking, running.stop(), &tell);
                running.run(&Ticking, work).await.unwrap_or(Ok(()))
            }
            None => Err(ProblemCode::Unsupported),
        };
        bench.problem.set(result.err());
    }
}

/// Takes all the memory for some seconds.
#[embassy_executor::task]
async fn crowd(bench: &'static Bench) {
    let Bench { arena, .. } = bench;
    loop {
        let who = bench.crowd.wait().await;
        // The area has its own room first, as on a device. What it lacks is what its work needs.
        bench.opened.reset();
        bench.opened.wait().await;
        let before = arena.free();
        // The command line has its memory back by then, or it leaves it for the key a little later.
        while who == Crowd::TheCable && arena.free() + size_of::<Hid>() > before {
            Timer::after_millis(1).await;
        }
        let mut taken = Vec::<Block<'_>, 24>::new();
        for _ in 0..800 {
            take_all(arena, &mut taken);
            Timer::after_millis(LOOKS).await;
        }
    }
}

/// All but some bytes in the gaps.
fn take_all<'a>(arena: &'a Arena, taken: &mut Vec<Block<'a>, 24>) {
    let mut size = arena.free();
    while size > 64 {
        match Layout::from_size_align(size, 4).ok().and_then(|layout| arena.block(layout)) {
            Some(block) => size = if taken.push(block).is_ok() { arena.free() } else { 0 },
            None => size /= 2,
        }
    }
}

/// The command line, and nothing but that.
struct Console(&'static Bench);

impl Role for Console {
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || {
            usb::command_line(stage, NAME, async |port: &mut Serial<'_>, guest: &Guest<'_>| {
                let _: Result<(), Gone> = self.answer(port, guest).await;
            })
        })
    }
}

impl Console {
    async fn answer(&self, port: &mut Serial<'_>, guest: &Guest<'_>) -> Result<(), Gone> {
        let Self(bench) = self;
        guest.is_called(SOMEBODY);
        let mut packet = [0; 64];
        loop {
            let length = port.reader.read(&mut packet).await?;
            let packet = &packet[..length];
            let bytes = match packet {
                b"m" => bench.all - bench.least.get(),
                b"l" => bench.arena.free(),
                b"f" | b"t" => {
                    bench.crowd.signal(if packet == b"f" { Crowd::Everybody } else { Crowd::TheCable });
                    port.writer.write(b"yes").await?;
                    continue;
                }
                _ => {
                    port.writer.write(packet).await?;
                    continue;
                }
            };
            let mut answer = String::<8>::new();
            // It is always short enough.
            let _ = write!(answer, "{bytes}");
            port.writer.write(answer.as_bytes()).await?;
        }
    }
}

/// As `interface.rs`, without its light, its sounds and its pauses.
#[embassy_executor::task]
async fn interface(bench: &'static Bench, keeper: &'static card::Keeper, console: &'static Console, wires: Wires) {
    let Wires { display, panel, bus, keys } = wires;
    display::start(display, bus, panel);
    let keys = Keys::new(keys);
    let mut contacts = Contacts::default();
    let mut cards = defmt::unwrap!(keeper.listen());
    let shell = shell(&bench.arena);
    shell.start_up(millis());
    shell.sd_card(SdCard::Reading);
    let mut number = 0;
    let mut somebody = None;
    let mut is_open = false;
    loop {
        Timer::after_millis(LOOKS).await;
        if let Poll::Ready(seen) = pin!(cards.next()).poll(&mut Context::from_waker(Waker::noop())) {
            shell.sd_card(sd_card(seen));
        }
        let is_key = bench.is_key.get() && bench.jobs.front().is_some();
        match contacts.read(keys.closed()) {
            Some((Key::Left, true)) if is_key => shell.lock(),
            Some((Key::Right, true)) if is_key => {
                somebody = match somebody {
                    None => bench.users.claim(SOMEBODY, By::Person, console).ok(),
                    Some(_) => None,
                }
            }
            Some((key, true)) => shell.down(key, millis()),
            Some((key, false)) => shell.up(key, millis()),
            None => shell.tick(millis()),
        }
        let was_open = mem::replace(&mut is_open, shell.look(0).name().starts_with("login"));
        if is_open && !was_open {
            bench.opened.signal(());
            // Its work only begins in the next round.
            continue;
        }
        go_on(bench, shell, &mut number);
        bench.users.close(shell.is_locked());
        if shell.is_due()
            && let Some(picture) = shell.picture()
        {
            display::show(picture).await;
        }
    }
}

/// All that goes between the shell and the job.
fn go_on(bench: &Bench, shell: &mut Shell<System>, last: &mut u32) {
    while let Poll::Ready((number, news)) = bench.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
        match news {
            News::Fact(found) => {
                let is_question = matches!(&found, slips::Found::Of(fact)
                    if matches!(Marked::look::<login::Login, sort::Found>(fact.seen()), Some(login::Found::Asks(_))));
                shell.tell(number, Told::Found(found));
                if is_question {
                    bench.asking.seen();
                }
            }
            News::Progress { .. } => {}
            News::Ended(end) => {
                let ending = match bench.problem.take() {
                    Some(problem) => Ending::Failed(problem),
                    None if end.why.is_some() => Ending::Stopped,
                    None => Ending::Done,
                };
                shell.tell(number, Told::Over(ending));
            }
        }
    }
    if let Some(number) = bench.jobs.front() {
        bench.least.set(bench.least.get().min(bench.arena.free()));
        if !shell.wants(number) {
            bench.jobs.stop(number, Why::Person);
        }
        if bench.asking.is_open() {
            match shell.lets(number, Effect::Changes) {
                Lets::NotYet => {}
                answer => bench.asking.give(matches!(answer, Lets::Yes(_))),
            }
        }
        return;
    }
    let next = shell.order(|_| {
        *last += 1;
        Some(*last)
    });
    if let Some(order) = next {
        let number = order.number;
        let Ok(order) = shell.whole(order) else {
            shell.tell(number, Told::Over(Ending::Stopped));
            return;
        };
        // It looks for its rows each time that it is on, and has none here.
        if let Some(work) = order.work.look::<home::Home>() {
            let is_first_start = matches!(work, home::Work::Things);
            let found =
                if is_first_start { home::Found::Things(false) } else { home::Found::Row(home::Seen::Count(0)) };
            if let Some(found) = order.work.found::<home::Home>(found) {
                shell.tell(number, Told::Found(found));
            }
            shell.tell(number, Told::Over(Ending::Done));
            return;
        }
        bench.is_key.set(order.work.look::<login::Login>().is_some());
        if bench.is_key.get() {
            bench.least.set(bench.arena.free());
        }
        let effect = order.permit.as_ref().map_or(Effect::Listens, Permit::effect);
        let job = Job { number: order.number, effect, needs: Needs::NOTHING, work: order };
        defmt::unwrap!(bench.jobs.start(job).ok());
    }
}

#[inline(never)]
#[expect(clippy::mut_from_ref, reason = "it is in a place of its own")]
fn shell(arena: &'static Arena) -> &'static mut Shell<System> {
    let place = defmt::unwrap!(beside!(Shell<System>, arena));
    let mut settings = Settings::default();
    // The first start is over.
    settings.home.start = Number::near(i32::MAX);
    (settings.home.opens_on, settings.home.knows_arrows) = (OpensOn::Dolphin, true);
    // On a busy computer, the script can be slower than any person.
    (settings.display.stays_lit, settings.lock.after) = (StaysLit::Minutes10, LockAfter::Never);
    let shell = Shell::new_in(place, || System::new(in_flash(arena)), settings);
    let up = Arrow { key: Key::Up, is_held: false };
    shell.home.arrows.bring(up, Some(Target::Place(Text::of("login"))));
    shell
}

fn sd_card(seen: Seen) -> SdCard {
    match seen {
        Seen::Missing => SdCard::Missing,
        Seen::Reading => SdCard::Reading,
        Seen::Ready { serial } => SdCard::Ready { serial, has_trash: false },
        Seen::Bad(step) => SdCard::Bad(match step {
            Step::Start => BadCard::Start,
            Step::Read => BadCard::Read,
            Step::FileSystem => BadCard::FileSystem,
        }),
    }
}

fn millis() -> u32 {
    Instant::now().as_millis() as u32
}
