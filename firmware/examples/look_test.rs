// SPDX-License-Identifier: GPL-3.0-only

//! The first screen and the themes as the person has them: the keys, the shell, the works of both areas over the drivers of
//! the firmware, and the owner of the theme. scripts/look-test/run.py puts a card with themes in the emulator, presses the
//! keys, and says if all of it held.
//!
//! It writes the pages of the theme, so it must not run on a device that somebody uses.

#![no_std]
#![no_main]

use core::{
    alloc::Layout,
    cell::{Cell, UnsafeCell},
    future::{Future, pending},
    mem::MaybeUninit,
    pin::pin,
    ptr,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either3, Either4, select3, select4};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_animations::{Piece, Play};
use oxiflipper_app::{Job, Needs, News, Progress, Runner, Tell, Why};
use oxiflipper_area_home as home;
use oxiflipper_area_look as look;
use oxiflipper_card::Seen;
use oxiflipper_design::{Key, Text};
use oxiflipper_firmware_modules::Marked;
use oxiflipper_parts::{
    glass::Glass,
    identity::Panel,
    keys::{BOUNCE, Contacts},
};
use oxiflipper_ports::{Files, Pool};
use oxiflipper_services::colors::{LIGHTS, Look, Rgb};
use oxiflipper_ui::{
    Arrow, BadCard, Cases as _, Ending, Order, SdCard, Settings, Shell, Target, Told, Work as _,
    oxi::ProblemCode,
    settings::{LockAfter, OpensOn},
    sort,
};
use panic_probe as _;

#[path = "../src/arena.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod arena;
#[path = "../src/bench.rs"]
mod bench;
#[path = "../src/bluetooth.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod bluetooth;
#[allow(dead_code, reason = "this needs only some of it")]
#[path = "../src/board.rs"]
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
#[path = "../src/display.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod display;
#[path = "../src/errand.rs"]
mod errand;
#[path = "../src/feedback.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod feedback;
#[path = "../src/flash.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod flash;
#[path = "../src/from_card.rs"]
mod from_card;
#[path = "../src/gauge.rs"]
mod gauge;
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
    pub mod dolphin;
    pub mod look;
}
#[path = "../src/kept.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[allow(dead_code, unfulfilled_lint_expectations, reason = "this needs only some of it")]
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod loader;
#[path = "../src/log.rs"]
#[allow(dead_code, reason = "nobody reads the log here")]
mod log;
#[path = "../src/platform"]
mod platform {
    pub mod card;
    pub mod theme;
}
#[path = "../src/ports"]
mod ports {
    pub mod backlight;
    pub mod clock;
    #[expect(dead_code, reason = "the others have no work here")]
    pub mod files;
    pub mod random;
    #[allow(dead_code, reason = "this needs only some of it")]
    pub mod store;
}
#[path = "../src/piece.rs"]
mod piece;
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/power.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod power;
#[path = "../src/random.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod random;
#[path = "../src/restart.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod restart;
#[path = "../src/rooms.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod rooms;
#[path = "../src/second_core.rs"]
#[allow(dead_code, reason = "it is off here")]
mod second_core;
#[path = "../src/secrets.rs"]
#[allow(dead_code, reason = "it has no job here")]
mod secrets;
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/shared.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod shared;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod sleep;
#[path = "../src/slips.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod slips;
#[path = "../src/speaker.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod speaker;
#[path = "../src/stand.rs"]
mod stand;
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
#[allow(dead_code, reason = "nothing here has to be quick")]
mod urgent;
#[path = "../src/usb.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod usb;
#[path = "../src/watch.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod watch;

use arena::{Arena, Block};
use board::Board;
use in_flash::{InFlash, in_flash};
use keys::Keys;
use light::Wish;
use placed::Placed;
use platform::theme::{self, Tools, Wardrobe};
use ports::{
    clock::Ticking,
    files::{Desks, OwnDesk},
    store::{self, Store},
};
use semaphore::Semaphore;
use shared::{DisplayAndCard, Shared};
use turns::Turns;

/// In the place of the wire of the three LEDs, which nobody can read back: what was sent there last.
mod strip {
    use core::sync::atomic::Ordering::Relaxed;

    use oxiflipper_services::colors::{LIGHTS, Rgb};

    use crate::{REPORT, shared::Motor, turns::Turns};

    pub async fn send(_: &Turns<Motor>, lights: [Rgb; LIGHTS]) -> bool {
        for (place, light) in REPORT.lights.iter().zip(lights) {
            let [red, green, blue] = light.into();
            place.store(u32::from_be_bytes([0, red, green, blue]), Relaxed);
        }
        true
    }
}

/// The areas as crates/catalog has them. There the last one is only begun, and not on the device yet.
mod system {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        mine: Mine = oxiflipper_area_home::Mine;
        look: Look = oxiflipper_area_look::Look;
    }
}
use slips::{Found, Work};

type System = system::System<InFlash>;

/// What run.py finds in the memory, by its mark. The order is the one there. Times are in milliseconds since the start.
#[repr(C)]
struct Report {
    mark: [u8; 16],
    now: AtomicU32,
    /// How often a key went down, and when the last one did.
    keys: AtomicU32,
    key_at: AtomicU32,
    /// How many pictures the display had, and since when it has the one that is there.
    pictures: AtomicU32,
    picture_at: AtomicU32,
    /// What was free of the arena when each of the last keys went down, and after how many microseconds the display had the
    /// next picture. Each in the place of its number, which `keys` counts.
    answers: [Answer; ANSWERS],
    /// How often the screens got another theme, or ours again, and when they did last. Whether it is a theme.
    dressed: AtomicU32,
    dressed_at: AtomicU32,
    is_themed: AtomicU32,
    /// How often a theme was taken from them.
    lost: AtomicU32,
    /// 0 for none, 1 for one that is looked at, 2 for one that works and 3 for one that does not.
    card: AtomicU32,
    /// The number of the last job, and what became of the last ones, each in the place of its number.
    job: AtomicU32,
    jobs: [Past; JOBS],
    /// How many screens there were, and since when each of the last ones, in the place of its number.
    screens: AtomicU32,
    screen_at: [AtomicU32; SCREENS],
    /// Pictures of animations that were due, and the last of these moments.
    shows: AtomicU32,
    shown_at: [AtomicU32; SHOWS],
    lights: [AtomicU32; LIGHTS],
    /// How long everything else had to wait at most.
    stood_still: AtomicU32,
    /// The largest futures: of the jobs of a look, of those of the dolphin, and of the task that does both.
    futures: [AtomicU32; 3],
    texts: UnsafeCell<Texts>,
}

#[repr(C)]
struct Answer {
    free: AtomicU32,
    after: AtomicU32,
}

/// When a job began and ended, and how: [`GOES_ON`], [`DONE`], [`STOPPED`] or the code of the problem.
#[repr(C)]
struct Past {
    began_at: AtomicU32,
    ended_at: AtomicU32,
    ending: AtomicU32,
}

#[repr(C)]
struct Texts {
    theme: [u8; 32],
    /// The animation that plays.
    plays: [u8; 32],
    screens: [[u8; 32]; SCREENS],
    works: [[u8; 32]; JOBS],
    picture: [[u8; 128]; 8],
}

const ANSWERS: usize = 16;
const SHOWS: usize = 32;
const SCREENS: usize = 16;
const JOBS: usize = 8;
const GOES_ON: u32 = 1000;
const DONE: u32 = 1001;
const STOPPED: u32 = 1002;

// SAFETY: only tasks write the texts, through `texts`, and they take turns in one interrupt.
unsafe impl Sync for Report {}

static REPORT: Report = Report {
    mark: *b"oxi look test 1\0",
    now: AtomicU32::new(0),
    keys: AtomicU32::new(0),
    key_at: AtomicU32::new(0),
    pictures: AtomicU32::new(0),
    picture_at: AtomicU32::new(0),
    answers: [const { Answer { free: AtomicU32::new(0), after: AtomicU32::new(0) } }; _],
    dressed: AtomicU32::new(0),
    dressed_at: AtomicU32::new(0),
    is_themed: AtomicU32::new(0),
    lost: AtomicU32::new(0),
    card: AtomicU32::new(0),
    job: AtomicU32::new(0),
    jobs: [const { Past { began_at: AtomicU32::new(0), ended_at: AtomicU32::new(0), ending: AtomicU32::new(0) } }; _],
    screens: AtomicU32::new(0),
    screen_at: [const { AtomicU32::new(0) }; _],
    shows: AtomicU32::new(0),
    shown_at: [const { AtomicU32::new(0) }; SHOWS],
    lights: [const { AtomicU32::new(0) }; LIGHTS],
    stood_still: AtomicU32::new(0),
    futures: [const { AtomicU32::new(0) }; 3],
    texts: UnsafeCell::new(Texts {
        theme: [0; _],
        plays: [0; _],
        screens: [[0; _]; _],
        works: [[0; _]; _],
        picture: [[0; _]; _],
    }),
};

fn texts(write: impl FnOnce(&mut Texts)) {
    // SAFETY: nothing here waits, and only tasks call it. So nobody else has it until this ends.
    write(unsafe { &mut *REPORT.texts.get() });
}

fn put(place: &mut [u8; 32], text: &str) {
    *place = [0; _];
    place.iter_mut().zip(text.bytes()).for_each(|(place, letter)| *place = letter);
}

fn count(place: &AtomicU32, at: &AtomicU32) {
    at.store(millis(Instant::now()), Relaxed);
    place.fetch_add(1, Relaxed);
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
    card: board::Card,
    display: display::Wires,
    panel: Panel,
    keys: keys::Wires,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let Board { shared, identity, display, keys, card, services, .. } = Board::take();
    calendar::start(services.clock, services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = shared));
    let parts = Parts { shared, card, display, panel: identity.panel, keys };
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(parts)));
}

type Jobs = Runner<Order<Work>, Found, 4>;

/// What the tasks share. They take turns in one interrupt, so it does not have to be `Sync`.
struct Between {
    arena: Arena,
    jobs: Jobs,
    /// How the last job ended, unless it was dropped.
    ended: Cell<Option<Ending>>,
    /// Somebody takes what the next job needs.
    rival: Signal<NoopRawMutex, Rival>,
    wardrobe: Wardrobe,
    random: Pool,
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, display, panel, keys } = parts;
    let keeper: &card::Keeper =
        defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)));
    let Shared { flash, second_core: core, .. } = shared;
    let store: &Store = defmt::unwrap!(cortex_m::singleton!(: Store = Store::new(flash, core)));
    let between: &Between = defmt::unwrap!(cortex_m::singleton!(: Between = Between {
        arena: defmt::unwrap!(Arena::take()),
        jobs: Runner::new(),
        ended: Cell::new(None),
        rival: Signal::new(),
        wardrobe: theme::wardrobe(Text::default()),
        random: Pool::new(),
    }));

    // Somebody put LEDs behind the display, and they are green.
    light::set_colors(Some(Look::Still([Rgb::from([0, 255, 0]); LIGHTS])));
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let Desks { front, device, .. } = platform::card::start(tasks, keeper, &Ticking);
    let desk = defmt::unwrap!(cortex_m::singleton!(: Mutex<NoopRawMutex, OwnDesk> = Mutex::new(device)));
    tasks.spawn(defmt::unwrap!(store::run(store)));
    tasks.spawn(defmt::unwrap!(ports::random::run(&between.random, &shared.random)));
    let tools = Tools { flash, core, store, desk, arena: &between.arena, keeper };
    tasks.spawn(defmt::unwrap!(theme::run(&between.wardrobe, tools)));
    tasks.spawn(defmt::unwrap!(works(between, front, keeper)));
    tasks.spawn(defmt::unwrap!(rival(between, keeper)));
    tasks.spawn(defmt::unwrap!(tick()));
    let wires = Screens { display, panel, bus: &shared.display_and_card, keys, keeper, store };
    tasks.spawn(defmt::unwrap!(person(between, wires)));
}

/// The same closure. How large what it makes is goes to this place.
fn measured<T>(place: &AtomicU32, make: impl FnOnce() -> T) -> impl FnOnce() -> T {
    place.store(size_of::<T>() as u32, Relaxed);
    make
}

/// Does what the screen wants, one after the other. What a work keeps is in the arena, and gone when it ends.
#[embassy_executor::task]
async fn works(between: &'static Between, mut desk: OwnDesk, keeper: &'static card::Keeper) {
    loop {
        let (running, order) = between.jobs.next().await;
        let (running, order, card) = (&running, &order, desk.card());
        let (stop, permit) = (running.stop(), order.permit.as_ref());
        let does = || async move {
            match (order.work.look::<look::Look>(), order.work.look::<home::Home>()) {
                (Some(work), _) => {
                    let telling = order.work.telling::<look::Look>(running.tell());
                    let (files, wardrobe, tell) = (&mut Files::new(card), &between.wardrobe, Tell::new(&telling));
                    measured(&REPORT.futures[0], || jobs::look::work(work, permit, files, wardrobe, stop, &tell))()
                        .await
                }
                (_, Some(home::Work::Play(first))) => {
                    let takes = || match running.changes().take()?.work.look::<home::Home>() {
                        Some(home::Work::Play(play)) => Some(play.clone()),
                        _ => None::<Play>,
                    };
                    let telling = order.work.telling::<home::Home>(running.tell());
                    let job = jobs::dolphin::Job {
                        first,
                        takes: &takes,
                        card,
                        random: &between.random,
                        stop,
                        tell: Tell::new(&telling),
                    };
                    measured(&REPORT.futures[1], || jobs::dolphin::work(job, &between.arena, keeper))().await
                }
                // The lists of the first screen are not on trial.
                _ => Ending::Failed(ProblemCode::Unsupported),
            }
        };
        let all = async || between.ended.set(running.run(&Ticking, does).await);
        defmt::unwrap!(Placed::new(&between.arena, measured(&REPORT.futures[2], all))).await;
    }
}

/// Who takes the hardware from under a job.
#[derive(Clone, Copy)]
enum Rival {
    /// Something that keeps the card for long, such as a computer that has it over USB.
    Card,
    /// The second core, which does not give the flash back.
    Flash,
}

impl Rival {
    /// The themes of run.py with these names have one.
    fn of(work: &Work) -> Option<Self> {
        match work.look::<look::Look>() {
            Some(look::Work::Use { theme }) if theme.as_str() == "Card held" => Some(Self::Card),
            Some(look::Work::Use { theme }) if theme.as_str() == "Flash held" => Some(Self::Flash),
            _ => None,
        }
    }
}

#[embassy_executor::task]
async fn rival(between: &'static Between, keeper: &'static card::Keeper) {
    const LONG: Duration = Duration::from_secs(8);
    loop {
        match between.rival.wait().await {
            Rival::Card => {
                let _files = keeper.files().await;
                Timer::after(LONG).await;
            }
            Rival::Flash => {
                let _registers = Semaphore::Flash.try_take();
                Timer::after(LONG).await;
            }
        }
    }
}

struct Screens {
    display: display::Wires,
    panel: Panel,
    bus: &'static Turns<DisplayAndCard>,
    keys: keys::Wires,
    keeper: &'static card::Keeper,
    store: &'static Store,
}

/// Has the shell, as `interface.rs` does.
#[embassy_executor::task]
async fn person(between: &'static Between, screens: Screens) {
    let Screens { display, panel, bus, keys, keeper, store } = screens;
    let Between { jobs, wardrobe, .. } = between;
    display::start(display, bus, panel);
    let mut keys = Keys::new(keys);
    let mut cards = keeper.listen();
    let mut place = defmt::unwrap!(between.arena.block(Layout::new::<Shell<System>>()));
    let shell = shell(&mut place, &between.arena);
    let (mut contacts, mut wish) = (Contacts::default(), Wish::default());
    let (mut now, mut last_job) = (Instant::now(), 0);
    let mut asked = None::<(usize, Instant)>;
    shell.start_up(millis(now));
    paint_stack();
    loop {
        wardrobe.dress(|theme| {
            count(&REPORT.dressed, &REPORT.dressed_at);
            let was_themed = REPORT.is_themed.swap(theme.is_some().into(), Relaxed) != 0;
            REPORT.lost.fetch_add((was_themed && theme.is_none()).into(), Relaxed);
            shell.wear(theme);
        });
        round(shell, between, &mut last_job);
        wardrobe.choose(&shell.settings.look.theme);
        texts(|texts| put(&mut texts.theme, shell.settings.look.theme.as_str()));

        let new = Wish::of(shell.says_now(), shell.is_lit());
        if new != wish {
            wish = new;
            light::wish(wish);
        }
        _ = shell.started();
        let mut next = pin!(Timer::at(now + Duration::from_millis(BOUNCE.into())));
        let news = loop {
            let hears = select3(jobs.news(), wardrobe.news(), cards.next());
            let first = select4(
                only_if(shell.is_due(), display::is_free()),
                only_if(contacts.is_at_rest(), keys.close()),
                next.as_mut(),
                hears,
            );
            match first.await {
                Either4::First(()) => {}
                Either4::Second(()) | Either4::Third(()) => break None,
                Either4::Fourth(news) => break Some(news),
            }
            let show = |glass: &mut Glass| {
                let is_new = shell.show_on(glass);
                texts(|texts| texts.picture.as_flattened_mut().copy_from_slice(glass.picture()));
                is_new
            };
            if display::change(show).await {
                count(&REPORT.pictures, &REPORT.picture_at);
                if let Some((number, at)) = asked.take() {
                    let after = at.elapsed();
                    REPORT.answers[number].after.store(after.as_micros() as u32, Relaxed);
                }
                name(shell);
            }
        };
        match news {
            Some(Either3::First((number, news))) => hear(shell, between, number, news),
            // It is dressed for that before anything else.
            Some(Either3::Second(())) => {}
            Some(Either3::Third(seen)) => {
                let (number, card) = match seen {
                    Seen::Missing => (0, SdCard::Missing),
                    Seen::Reading => (1, SdCard::Reading),
                    Seen::Ready { serial } => (2, SdCard::Ready { serial, has_trash: false }),
                    Seen::Bad(_) => (3, SdCard::Bad(BadCard::Read)),
                };
                REPORT.card.store(number, Relaxed);
                shell.sd_card(card);
            }
            None => {
                now = Instant::now();
                let touch = contacts.read(keys.closed());
                if touch.is_some() {
                    store.key_pressed();
                }
                match touch {
                    Some((key, true)) => {
                        shell.down(key, millis(now));
                        let number = REPORT.keys.load(Relaxed) as usize % ANSWERS;
                        REPORT.answers[number].free.store(between.arena.free() as u32, Relaxed);
                        REPORT.answers[number].after.store(u32::MAX, Relaxed);
                        asked = Some((number, Instant::now()));
                        count(&REPORT.keys, &REPORT.key_at);
                    }
                    Some((key, false)) => shell.up(key, millis(now)),
                    None => shell.tick(millis(now)),
                }
            }
        }
    }
}

/// Stops the job that nobody wants any more, gives the one that goes on its new value, and begins the next.
fn round(shell: &mut Shell<System>, between: &Between, last: &mut u32) {
    let Between { jobs, rival, .. } = between;
    if let Some(number) = jobs.front() {
        if let Some(order) = shell.change(number).and_then(|order| shell.whole(order).ok()) {
            jobs.change(number, order);
        }
        if !shell.wants(number) {
            jobs.stop(number, Why::Person);
        }
    }
    let number = *last + 1;
    let Some(order) = shell.order(|_| jobs.front().is_none().then_some(number)) else { return };
    *last = number;
    let effect = order.work.effect();
    let place = number as usize % JOBS;
    texts(|texts| put(&mut texts.works[place], order.work.name()));
    let Ok(order) = shell.whole(order) else {
        shell.tell(number, Told::Over(Ending::Stopped));
        return;
    };
    if let Some(who) = Rival::of(&order.work) {
        rival.signal(who);
    }
    REPORT.jobs[place].ending.store(GOES_ON, Relaxed);
    REPORT.jobs[place].began_at.store(millis(Instant::now()), Relaxed);
    REPORT.job.store(number, Relaxed);
    let job = Job { number, effect, needs: Needs::NOTHING, work: order };
    if jobs.start(job).is_err() {
        shell.tell(number, Told::Over(Ending::Failed(ProblemCode::Busy)));
    }
}

/// What the first screen heard of what plays there.
fn piece(found: &Found) -> Option<&Piece> {
    let Found::Of(fact) = found else { return None };
    match Marked::look::<home::Home, sort::Found>(fact.seen())? {
        home::Found::Piece(piece) => Some(piece),
        _ => None,
    }
}

fn hear(shell: &mut Shell<System>, between: &Between, number: u32, news: News<Found>) {
    let told = match news {
        News::Fact(found) => {
            match piece(&found) {
                Some(Piece::Shows { .. }) => {
                    let at = REPORT.shows.load(Relaxed) as usize % SHOWS;
                    count(&REPORT.shows, &REPORT.shown_at[at]);
                }
                Some(Piece::Begins(name)) => {
                    texts(|texts| put(&mut texts.plays, name.as_str()));
                }
                Some(Piece::Stands) => texts(|texts| put(&mut texts.plays, "")),
                _ => {}
            }
            Told::Found(found)
        }
        News::Progress(Progress { done, total }) => Told::Progress { done, total },
        News::Ended(_) => {
            let ending = between.ended.take().unwrap_or(Ending::Stopped);
            let past = &REPORT.jobs[number as usize % JOBS];
            past.ended_at.store(millis(Instant::now()), Relaxed);
            let code = match ending {
                Ending::Done => DONE,
                Ending::Stopped => STOPPED,
                Ending::Failed(code) => code as u32,
            };
            past.ending.store(code, Relaxed);
            Told::Over(ending)
        }
    };
    shell.tell(number, told);
}

/// As a program reads it.
#[inline(never)]
fn name(shell: &mut Shell<System>) {
    let look = shell.look(0);
    let count = REPORT.screens.load(Relaxed);
    let place = count as usize % SCREENS;
    texts(|texts| {
        let mut name = [0; _];
        put(&mut name, look.name());
        if name != texts.screens[(place + SCREENS - 1) % SCREENS] {
            texts.screens[place] = name;
            REPORT.screen_at[place].store(millis(Instant::now()), Relaxed);
            REPORT.screens.store(count + 1, Relaxed);
        }
    });
}

/// It is in the arena, because the areas are on the stack for a moment while it is made, and need room there.
#[inline(never)]
fn shell<'a>(place: &'a mut Block<'_>, arena: &'static Arena) -> &'a mut Shell<System> {
    // SAFETY: the block was made for one, and is lent for as long as this.
    let place = unsafe { place.start().cast::<MaybeUninit<Shell<System>>>().as_mut() };
    let mut settings = Settings { sound: Some(false), ..Settings::default() };
    settings.lock.after = LockAfter::Never;
    (settings.home.opens_on, settings.home.knows_arrows) = (OpensOn::Dolphin, true);
    settings.look.has_color = true;
    let shell = Shell::new_in(place, || System::new(in_flash(arena)), settings);
    // Up opens the page of the looks, and Left does nothing but wake the dolphin.
    let arrow = |key| Arrow { key, is_held: false };
    shell.home.arrows.bring(arrow(Key::Up), Some(Target::Place(Text::of("look"))));
    shell.home.arrows.bring(arrow(Key::Left), None);
    shell
}

/// The start needs the most of the stack. From here on run.py sees what the screens and the works take.
#[inline(never)]
fn paint_stack() {
    const PAINT: u32 = 0xCCCC_CCCC;
    unsafe extern "C" {
        // The linker says where it is. Only its address means something.
        static _stack_end: u32;
    }
    let end = cortex_m::register::msp::read() - 256;
    for address in ((&raw const _stack_end).addr()..end as usize).step_by(size_of::<u32>()) {
        // SAFETY: it is below what this function has of the stack, so nobody has anything there. An interrupt that comes
        // in between is over before the next one is written.
        unsafe { ptr::with_exposed_provenance_mut::<u32>(address).write_volatile(PAINT) };
    }
}

/// What does not count is never done.
async fn only_if<T>(counts: bool, future: impl Future<Output = T>) -> T {
    if counts { future.await } else { pending().await }
}

fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}

#[embassy_executor::task]
async fn tick() {
    const EVERY: Duration = Duration::from_millis(5);
    let mut last = Instant::now();
    loop {
        Timer::after(EVERY).await;
        let late = last.elapsed().as_millis().saturating_sub(EVERY.as_millis());
        REPORT.stood_still.fetch_max(late as u32, Relaxed);
        last = Instant::now();
        REPORT.now.store(millis(last), Relaxed);
    }
}
