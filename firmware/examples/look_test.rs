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
use oxiflipper_app::{Job, Needs, News, Progress, Runner, Why};
use oxiflipper_area_home as home;
use oxiflipper_area_look as look;
use oxiflipper_card::Seen;
use oxiflipper_design::{Key, Text};
use oxiflipper_parts::{
    identity::Panel,
    keys::{Contacts, Pace},
};
use oxiflipper_ports::{Files, Pool};
use oxiflipper_services::colors::{LIGHTS, Look, Rgb};
use oxiflipper_ui::{
    Arrow, BadCard, Ending, Order, SdCard, Settings, Shell, Target, Told, Work as _,
    oxi::ProblemCode,
    settings::{LockAfter, OpensOn},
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
#[path = "../src/feedback.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod feedback;
#[path = "../src/flash.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod flash;
#[path = "../src/gauge.rs"]
mod gauge;
#[path = "../src/header/mod.rs"]
mod header;
#[path = "../src/held.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod held;
#[path = "../src/interrupts.rs"]
mod interrupts;
#[path = "../src/jobs"]
mod jobs {
    pub mod dolphin;
    pub mod look;
}
#[path = "../src/keys.rs"]
mod keys;
#[allow(dead_code, unfulfilled_lint_expectations, reason = "this needs only some of it")]
#[path = "../src/light.rs"]
mod light;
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
mod shared;
#[path = "../src/sleep.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod sleep;
#[path = "../src/speaker.rs"]
#[allow(dead_code, reason = "this needs only some of it")]
mod speaker;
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
use display::Display;
use keys::Keys;
use light::Wish;
use placed::Placed;
use platform::theme::{self, Tools, Wardrobe};
use ports::{
    clock::Ticking,
    files::{Desks, OwnDesk},
    store::{self, Store},
};
use rooms::Rooms;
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

/// The two areas as crates/catalog has them. There the second is only begun, and not on the device yet.
mod system {
    oxiflipper_ui::areas! {
        first home: Home = oxiflipper_area_home::Home;
        look: Look = oxiflipper_area_look::Look;
    }

    impl From<oxiflipper_area_home::Found> for Found {
        fn from(found: oxiflipper_area_home::Found) -> Self {
            Self::Home(found)
        }
    }

    impl From<oxiflipper_area_look::Found> for Found {
        fn from(found: oxiflipper_area_look::Found) -> Self {
            Self::Look(found)
        }
    }
}
use system::{Found, Work};

type System = system::System<Rooms>;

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
    tasks.spawn(defmt::unwrap!(theme::run(&between.wardrobe, keeper, Tools { flash, core, store, desk })));
    tasks.spawn(defmt::unwrap!(works(between, front)));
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
async fn works(between: &'static Between, mut desk: OwnDesk) {
    loop {
        let (running, order) = between.jobs.next().await;
        let (running, order, card) = (&running, &order, desk.card());
        let (stop, permit) = (running.stop(), order.permit.as_ref());
        let does = || async move {
            let files = &mut Files::new(card);
            match &order.work {
                Work::Look(work) => {
                    let (wardrobe, tell) = (&between.wardrobe, running.tell::<look::Found>());
                    measured(&REPORT.futures[0], || jobs::look::work(work, permit, files, wardrobe, stop, &tell))()
                        .await
                }
                Work::Home(home::Work::Play(first)) => {
                    let takes = || match running.changes().take()?.work {
                        Work::Home(home::Work::Play(play)) => Some(play),
                        _ => None::<Play>,
                    };
                    let tell = running.tell::<home::Found>();
                    let random = &between.random;
                    measured(&REPORT.futures[1], || jobs::dolphin::work(first, &takes, files, random, stop, &tell))()
                        .await
                }
                // The lists of the first screen are not on trial.
                Work::Home(_) => Ending::Failed(ProblemCode::Unsupported),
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
        match work {
            Work::Look(look::Work::Use { theme }) if theme.as_str() == "Card held" => Some(Self::Card),
            Work::Look(look::Work::Use { theme }) if theme.as_str() == "Flash held" => Some(Self::Flash),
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
    let mut display = defmt::unwrap!(Display::start(display, bus, panel).await);
    let mut keys = Keys::new(keys);
    let mut cards = defmt::unwrap!(keeper.listen());
    let mut place = defmt::unwrap!(between.arena.block(Layout::new::<Shell<System>>()));
    let shell = shell(&mut place, &between.arena);
    let (mut contacts, mut pace, mut wish) = (Contacts::default(), Pace::default(), Wish::default());
    let (mut now, mut last_job) = (Instant::now(), 0);
    shell.start_up(millis(now));
    paint_stack();
    let mut turn = pin!(bus.take());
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

        let new = Wish { color: shell.light(), is_display_lit: shell.is_lit() };
        if new != wish {
            wish = new;
            light::wish(wish);
        }
        let is_busy = shell.started().is_some() || wish != Wish::default() || !contacts.is_at_rest();
        if !shell.is_due() {
            turn.set(bus.take());
        }
        let mut next = pin!(Timer::at(now + Duration::from_millis(pace.wait(millis(now), is_busy).into())));
        let news = loop {
            let hears = select3(jobs.news(), wardrobe.news(), cards.next());
            let first = select4(
                only_if(shell.is_due(), turn.as_mut()),
                only_if(contacts.is_at_rest(), keys.close()),
                next.as_mut(),
                hears,
            );
            let mine = match first.await {
                Either4::First(mine) => mine,
                Either4::Second(()) | Either4::Third(()) => break None,
                Either4::Fourth(news) => break Some(news),
            };
            if let Some(picture) = shell.picture() {
                texts(|texts| {
                    texts.picture.iter_mut().zip(picture.strips()).for_each(|(place, strip)| *place = *strip);
                });
                defmt::unwrap!(display.show(mine, picture));
                count(&REPORT.pictures, &REPORT.picture_at);
                name(shell);
            }
            turn.set(bus.take());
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
        if let Some(order) = shell.change(number).and_then(|order| shell.whole(order)) {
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
    let Some(order) = shell.whole(order) else {
        shell.tell(number, Told::Over(Ending::Stopped));
        return;
    };
    if let Some(who) = Rival::of(&order.work) {
        rival.signal(who);
    }
    let place = number as usize % JOBS;
    texts(|texts| put(&mut texts.works[place], order.work.name()));
    REPORT.jobs[place].ending.store(GOES_ON, Relaxed);
    REPORT.jobs[place].began_at.store(millis(Instant::now()), Relaxed);
    REPORT.job.store(number, Relaxed);
    let job = Job { number, effect, needs: Needs::NOTHING, work: order };
    if jobs.start(job).is_err() {
        shell.tell(number, Told::Over(Ending::Failed(ProblemCode::Busy)));
    }
}

fn hear(shell: &mut Shell<System>, between: &Between, number: u32, news: News<Found>) {
    let told = match news {
        News::Fact(found) => {
            match &found {
                Found::Home(home::Found::Piece(Piece::Shows { .. })) => {
                    let at = REPORT.shows.load(Relaxed) as usize % SHOWS;
                    count(&REPORT.shows, &REPORT.shown_at[at]);
                }
                Found::Home(home::Found::Piece(Piece::Begins(name))) => {
                    texts(|texts| put(&mut texts.plays, name.as_str()));
                }
                Found::Home(home::Found::Piece(Piece::Stands)) => texts(|texts| put(&mut texts.plays, "")),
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
    let shell = Shell::new_in(place, || System::new(Rooms(arena)), settings);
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
