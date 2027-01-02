// SPDX-License-Identifier: GPL-3.0-only

//! The areas whose code is on the card, opened by a person who goes everywhere: how long each takes to come, what makes
//! room for it, and what is said when it does not come. scripts/rooms-test/run.py runs it in the emulator, and pulls the
//! card out when this asks for that.
//!
//! It is the shell, the shelves and the card of the firmware, without its display and its keys. What an update left to be
//! read comes from the card by the code of its part. No other work of an area is done: each is said to go on until it is
//! stopped, but for the key that an iButton reader is said to have found. It writes on the card, so it must not run on a
//! device whose card somebody needs.

#![no_std]
#![no_main]
// The parts of the firmware that this does not need.
#![allow(dead_code, unused_macros, unfulfilled_lint_expectations)]

use core::{
    alloc::Layout,
    cell::RefCell,
    hint::black_box,
    mem::MaybeUninit,
    sync::atomic::{AtomicU32, Ordering::Relaxed},
    task::{Context, Poll},
};

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, select};
use embassy_stm32::{interrupt, interrupt::InterruptExt};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app::{Hears, Progress, Tell};
use oxiflipper_area_home as home;
use oxiflipper_area_ibutton as ibutton;
use oxiflipper_card::Seen;
use oxiflipper_catalog::System;
use oxiflipper_design::{Action, Content, Icon, Key, Message, Picture, Text, View};
use oxiflipper_firmware_modules::{Errand, Marked, MinePorts};
use oxiflipper_hash::Sha256;
use oxiflipper_ibutton::{Dallas, Rom};
use oxiflipper_modules::FOLDER;
use oxiflipper_ports::{Files, Stop, mods};
use oxiflipper_protocol::oxi::ScreenContent;
use oxiflipper_storage::Error;
use oxiflipper_ui::{
    Arrival, Cases as _, Ending, Guest, Language, Order, Rank, SdCard, Settings, Shell, Shown, Spot, Told,
    settings::LockAfter, sort,
};
use oxiflipper_update::UNTOLD;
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
#[allow(dead_code, reason = "this needs only some of it")]
mod kept;
#[path = "../src/keys.rs"]
mod keys;
#[path = "../src/light.rs"]
mod light;
#[path = "../src/loader.rs"]
mod loader;
#[path = "../src/log.rs"]
mod log;
#[path = "../src/platform"]
mod platform {
    pub mod card;
    pub mod rooms;
    pub mod trash;
}
#[path = "../src/ports"]
mod ports {
    pub mod clock;
    pub mod files;
}
#[path = "../src/placed.rs"]
mod placed;
#[path = "../src/power.rs"]
mod power;
#[path = "../src/random.rs"]
mod random;
#[path = "trial/report.rs"]
mod report;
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
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/watch.rs"]
mod watch;

mod made {
    include!(concat!(env!("OUT_DIR"), "/modules.rs"));
}

use arena::Arena;
use platform::rooms::Slot;
use ports::{clock::Ticking, files::OwnDesk};
use report::Findings;
use rooms::{Rooms, Shelves};
use shared::Shared;
use slips::{Found, OnLine, Work};

/// The card is to be out while this is 1. run.py sees to that.
#[repr(C)]
struct Wish {
    mark: [u8; 16],
    is_out: AtomicU32,
}

// Nothing here reads its mark, and without this it would not be there.
#[used]
static WISH: Wish = Wish { mark: *b"oxi rooms' card\0", is_out: AtomicU32::new(0) };

/// The areas that are on the card, or a screen of one that has none by its own name. Files is not one of them, because it
/// takes more than the arena has in this trial, which is 32 KB smaller than the one of the firmware.
const AREAS: [&str; 14] = [
    "infrared",
    "ibutton",
    "badusb",
    "computer",
    "login",
    "mods",
    "find",
    "look",
    "diagnostics",
    "pins",
    "subghz",
    "update",
    "mine.passport",
    LARGE,
];
/// A large one of them that needs nothing of the card once it is open.
const LARGE: &str = "rfid";
/// Another one, where the person has something that is not saved.
const UNSAVED: &str = "ibutton";

/// What an update left to be read, which run.py put on the card.
const NEWS: &str = "mine.news";

/// Whole copies of the parts. The ones that the firmware reads are made from these, and spoiled.
const SPARE: &str = "spare";
/// What fills the card.
const REST: &str = "rest";

/// A yes to it opens the place that it is about, over whatever is on. It is how anything that comes by itself does that.
struct Guide;

static GUIDE: Guide = Guide;

impl Guest for Guide {
    fn area(&self) -> &'static str {
        "guide"
    }

    fn rank(&self) -> Rank {
        Rank::Notice
    }

    fn show(&self, _: &Arrival, _: usize, to: &mut Shown<'_>, _: Language) {
        let message = Message { picture: Picture::Icon(Icon::Warning), heading: "Go there", body: "", progress: None };
        to.view("", &View { action: Some(Action::press("Go")), ..View::new("Guide", Content::Message(message)) });
    }

    fn opens(&self, arrival: &Arrival) -> Option<Spot> {
        Some(Spot::new(arrival.thing.as_str()))
    }

    fn scene(&'static self) -> Arrival {
        Arrival::new(self)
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
    start();
    loop {
        asm::wfi();
    }
}

struct Parts {
    shared: &'static Shared,
    card: board::Card,
}

/// What this takes of the stack is free again after it, as in the firmware.
#[inline(never)]
fn start() {
    let board = board::Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(begin(Parts { shared, card: board.card })));
}

/// Made in the first task, because only what shares its executor may share this.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

/// The first task, which starts the others: what they share is only made for one executor.
#[embassy_executor::task]
async fn begin(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card } = parts;
    let keeper = keeper(card, shared);
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let arena: &Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let shelves = Shelves::start(arena, &made::MANIFEST);
    tasks.spawn(defmt::unwrap!(platform::rooms::run(shelves, keeper)));
    tasks.spawn(defmt::unwrap!(says_of_trash(keeper)));
    let desk = platform::card::start(tasks, keeper, &Ticking).front;
    tasks.spawn(defmt::unwrap!(walk(shelves, keeper, desk)));
}

/// Whoever reads the settings says it in the firmware. No card here has anything in its trash.
#[embassy_executor::task]
async fn says_of_trash(keeper: &'static card::Keeper) {
    let mut listener = defmt::unwrap!(keeper.listen());
    loop {
        if let Seen::Ready { serial } = listener.next().await {
            platform::trash::tell(serial, false);
        }
    }
}

#[embassy_executor::task]
async fn walk(shelves: &'static Shelves, keeper: &'static card::Keeper, desk: OwnDesk) {
    let mut person = person(shelves, keeper, desk);
    person.until_card(true).await;
    let mut found = Findings;
    let free = shelves.0.ground.free() as u32;

    person.reads_the_news(&mut found).await;
    person.home().await;
    person.goes_everywhere(&mut found).await;
    person.home().await;
    person.has_two_parts(&mut found).await;
    person.leaves_something_open(&mut found).await;
    person.home().await;
    person.has_bad_files(&mut found).await;
    person.pulls_the_card(&mut found).await;
    person.fills_the_card(&mut found).await;
    person.home().await;

    shelves.0.forget_codes();
    found.check("bytes free at the end, as at the start", shelves.0.ground.free() as u32, free);
    found.end();
}

/// Not in the task, which would need the room for it on the stack each time that it runs.
#[inline(never)]
fn person(shelves: &'static Shelves, keeper: &'static card::Keeper, desk: OwnDesk) -> Person {
    let mut settings = Settings::default();
    settings.lock.after = LockAfter::Never;
    let place = defmt::unwrap!(cortex_m::singleton!(: MaybeUninit<Shell<System<Rooms>>> = MaybeUninit::uninit()));
    let shell = Shell::new_in(place, || System::new(Rooms(shelves)), settings);
    let (now, slot) = (Instant::now(), Slot::new(keeper));
    Person {
        shell,
        shelves,
        keeper,
        desk,
        slot,
        card: SdCard::Reading,
        now,
        orders: 0,
        going: None,
        drawn: now,
        left: usize::MAX,
    }
}

struct Person {
    shell: &'static mut Shell<System<Rooms>>,
    shelves: &'static Shelves,
    keeper: &'static card::Keeper,
    desk: OwnDesk,
    slot: Slot,
    card: SdCard,
    now: Instant,
    orders: u32,
    /// The work that is said to go on.
    going: Option<u32>,
    /// When the last picture was there.
    drawn: Instant,
    /// What the largest area leaves of the arena when it is alone.
    left: usize,
}

/// Tells the shell at once what a part found.
struct Ear<'s> {
    shell: RefCell<&'s mut Shell<System<Rooms>>>,
    number: u32,
}

impl Hears<Found> for Ear<'_> {
    fn poll_fact(&self, _: &mut Context<'_>, fact: &mut Option<Found>) -> Poll<()> {
        if let Some(found) = fact.take() {
            self.shell.borrow_mut().tell(self.number, Told::Found(found));
        }
        Poll::Ready(())
    }

    fn progress(&self, _: Progress) {}
}

/// Nobody installs a mod here.
struct NoMods;

impl mods::Shelf for NoMods {
    fn poll_ask(&self, _: &mut Context<'_>, _: &mut mods::Ask<'_>) -> Poll<Result<mods::Answer, mods::Trouble>> {
        Poll::Ready(Err(mods::Trouble::NotFound))
    }

    fn give_up(&self) {}
}

/// The screen that is on, its title and its selected row.
#[derive(Clone, PartialEq, Eq, Default)]
struct Sees {
    screen: Text<40>,
    title: Text<40>,
    row: Option<u32>,
}

/// What came of a way to a place.
struct Went {
    sees: Sees,
    /// From the key to the first picture of it, in milliseconds.
    took: u32,
}

/// What is wrong with the file of a part.
#[derive(Clone, Copy)]
enum File {
    Whole,
    Cut,
    Changed,
    OtherBuild,
    Missing,
}

fn millis(now: Instant) -> u32 {
    now.as_millis() as u32
}

impl Person {
    /// One turn of the loop that the firmware has for its screens.
    async fn turn(&mut self) {
        let look = Timer::at(self.now + Duration::from_millis(10));
        let news = match select(select(self.shelves.news(), self.slot.next()), look).await {
            Either::First(news) => Some(news),
            Either::Second(()) => None,
        };
        self.now = Instant::now();
        self.shell.tick(millis(self.now));
        match news {
            Some(Either::First(how)) => self.shell.arrived(how),
            Some(Either::Second(card)) => {
                self.card = card;
                self.shell.sd_card(card);
            }
            None => {}
        }
        self.answer().await;
        if self.shell.picture().is_some() {
            self.drawn = Instant::now();
        }
    }

    /// Whoever does the works.
    async fn answer(&mut self) {
        if let Some((number, work)) = self.next() {
            let ending = self.does(number, &work).await;
            self.shell.tell(number, Told::Over(ending));
        }
    }

    /// By the code of its part, while nobody presses a key.
    async fn does(&mut self, number: u32, work: &Work) -> Ending {
        let (Some(part), Some(seen)) = (work.part(), work.seen()) else { return Ending::Stopped };
        let ear = Ear { shell: RefCell::new(&mut *self.shell), number };
        let (stop, mut held) = (Stop::new(), ());
        let line = OnLine { work, tell: Tell::new(&ear), change: &|| None };
        let held = Marked::lend::<home::Mine, sort::Held>(&mut held);
        let errand = Errand { work: seen, held, permit: None, stop: &stop, line: &line };
        let ports = MinePorts { files: Files::new(self.desk.card()), shelf: &NoMods, has: &|_| true };
        let begun = self.shelves.begin::<home::Mine>(part.part, errand, ports);
        defmt::unwrap!(begun, "there is no memory for the work").await
    }

    /// The one that a part does. All others are over, or go on, with this.
    #[inline(never)]
    fn next(&mut self) -> Option<(u32, Work)> {
        if let Some(number) = self.going.take_if(|number| !self.shell.wants(*number)) {
            self.shell.tell(number, Told::Over(Ending::Stopped));
        }
        if self.going.is_some() {
            return None;
        }
        let number = self.orders + 1;
        let order = self.shell.order(|_| Some(number))?;
        self.orders = number;
        let work = match self.shell.whole(order) {
            Ok(Order { work, .. }) => work,
            Err(ending) => {
                self.shell.tell(number, Told::Over(ending));
                return None;
            }
        };
        if work.look::<home::Mine>().is_some() {
            return Some((number, work));
        }
        let found = if let Some(of_home) = work.look::<home::Home>() {
            work.found::<home::Home>(match of_home {
                home::Work::Things => home::Found::Things(false),
                _ => home::Found::Row(home::Seen::Count(0)),
            })
        } else if let Some(ibutton::Work::Read(_)) = work.look::<ibutton::Ibutton>() {
            let key = Dallas::of(Rom([0x01, 0x2F, 0x3A, 0x4B, 0x5C, 0x00, 0x00, 0x22]));
            let key = ibutton::Found::Key { key: oxiflipper_ibutton::Key::Dallas(key), at: 1, of: 1 };
            work.found::<ibutton::Ibutton>(key)
        } else {
            // It goes on until somebody stops it.
            self.going = Some(number);
            return None;
        };
        if let Some(found) = found {
            self.shell.tell(number, Told::Found(found));
        }
        self.shell.tell(number, Told::Over(Ending::Done));
        None
    }

    fn is_opening(&self) -> bool {
        self.shell.loading().is_some_and(|loading| loading.failed.is_none())
    }

    async fn wait(&mut self, milliseconds: u32) {
        let end = self.now + Duration::from_millis(milliseconds.into());
        while self.now < end {
            self.turn().await;
        }
    }

    async fn press(&mut self, key: Key) {
        self.shell.down(key, millis(self.now));
        self.wait(50).await;
        self.shell.up(key, millis(self.now));
        self.comes().await;
        // For what comes with the screen, and for a second tap.
        self.wait(600).await;
    }

    async fn hold(&mut self, key: Key) {
        self.shell.down(key, millis(self.now));
        self.wait(900).await;
        self.shell.up(key, millis(self.now));
        self.wait(600).await;
    }

    /// Until nothing is on its way any more, and the picture of that is there.
    async fn comes(&mut self) {
        while self.is_opening() || self.shell.is_due() {
            self.turn().await;
        }
    }

    #[inline(never)]
    fn sees(&mut self) -> Sees {
        let look = self.shell.look(0);
        let mut sees = Sees { screen: Text::of(look.name()), ..Sees::default() };
        look.lend(|screen| {
            if let Some(title) = screen.title {
                sees.title = Text::of(title.text);
            }
            if let ScreenContent::Rows(rows) = &screen.content {
                sees.row = rows.rows.iter().find(|row| row.is_selected).map(|row| row.node);
            }
        });
        sees
    }

    fn is_at(&mut self, place: &str) -> bool {
        self.sees().screen.as_str().starts_with(place)
    }

    /// Over what is on, whatever that is. `pulls` is whether the card goes out as soon as it begins to come.
    async fn way_to(&mut self, place: &str, pulls: bool) -> Went {
        let arrival = defmt::unwrap!(Arrival::new(&GUIDE).about(place));
        defmt::assert!(self.shell.come(arrival).is_ok());
        // A key that comes with the screen is not for it.
        self.wait(1500).await;
        self.shell.down(Key::Ok, millis(self.now));
        self.wait(50).await;
        // It counts as the key comes up.
        let start = Instant::now();
        self.shell.up(Key::Ok, millis(start));
        if pulls {
            WISH.is_out.store(1, Relaxed);
        }
        self.comes().await;
        let took = self.drawn.saturating_duration_since(start).as_millis() as u32;
        self.wait(300).await;
        Went { sees: self.sees(), took }
    }

    async fn goes(&mut self, place: &str) -> Went {
        self.way_to(place, false).await
    }

    /// Closes everything, as long as it asks for nothing.
    async fn home(&mut self) {
        for _ in 0..24 {
            if self.is_at("home") {
                break;
            }
            self.press(Key::Back).await;
        }
        defmt::assert!(self.is_at("home"), "{}", self.sees().screen.as_str());
    }

    async fn until_card(&mut self, is_in: bool) {
        while matches!(self.card, SdCard::Ready { .. }) != is_in {
            self.turn().await;
        }
    }

    /// The words come from the card by the code of a part that came from there too.
    async fn reads_the_news(&mut self, found: &mut Findings) {
        let went = self.goes(NEWS).await;
        found.note("the news, from OK to their picture, ms", went.took);
        found.is("the news are there", went.sees.screen.as_str() == NEWS && went.sees.title.as_str().ends_with(" 0.2"));
        found.keep(&self.shell.draw());
        found.is("they stay for who did not read them", self.has(UNTOLD).await);
        self.press(Key::Ok).await;
        found.is("without pictures that is all", self.is_at("home"));
    }

    /// Each area by itself from the card, and once more while its code is still there.
    async fn goes_everywhere(&mut self, found: &mut Findings) {
        for place in AREAS {
            self.shelves.0.forget_codes();
            let went = self.goes(place).await;
            if place == LARGE || place == UNSAVED {
                self.left = self.left.min(self.shelves.0.ground.free());
                found.note("bytes that the large ones leave", self.left as u32);
            }
            let sees = went.sees.screen;
            found.is(
                Text::<56>::from_format(format_args!("{place} opens: {}", sees.as_str())).as_str(),
                is_in(&sees, place),
            );
            found
                .note(Text::<56>::from_format(format_args!("{place}, from OK to its picture, ms")).as_str(), went.took);
            self.home().await;
            if place == "look" {
                let again = self.goes(place).await;
                found.is("what is still there comes at once", again.took < 40);
                self.home().await;
            }
        }
        self.keys(found).await;
        self.measures(found).await;
    }

    /// From a key to its picture, on a screen of the flash and on one of a part.
    async fn keys(&mut self, found: &mut Findings) {
        let took = self.moves().await;
        found.note("us from Down to its picture, home", took);
        self.goes("pins").await;
        let took = self.moves().await;
        found.note("us from Down to its picture, pins", took);
        self.home().await;
    }

    async fn moves(&mut self) -> u32 {
        self.wait(600).await;
        let start = Instant::now();
        self.now = start;
        self.shell.down(Key::Down, millis(start));
        self.answer().await;
        while self.shell.picture().is_none() {
            self.turn().await;
        }
        let took = (Instant::now() - start).as_micros() as u32;
        self.wait(50).await;
        self.shell.up(Key::Down, millis(self.now));
        self.wait(600).await;
        took
    }

    /// Where the time goes, for one part: its file, and the hash of as many bytes.
    async fn measures(&mut self, found: &mut Findings) {
        let buffer = defmt::unwrap!(cortex_m::singleton!(: [u8; 4096] = [0; 4096]));
        let mut files = self.keeper.files().await;
        let start = Instant::now();
        let mut file = defmt::unwrap!(files.open("oxiflipper/parts/pins.mod").await.ok());
        found.note("us to open a file", (Instant::now() - start).as_micros() as u32);
        let start = Instant::now();
        let mut at = 0;
        loop {
            let count = defmt::unwrap!(files.read(&mut file, at, buffer).await.ok());
            at += count as u64;
            if count == 0 {
                break;
            }
        }
        found.note("us to read pins.mod", (Instant::now() - start).as_micros() as u32);
        let start = Instant::now();
        let mut hash = Sha256::new();
        for _ in 0..at / 4096 {
            hash.update(&buffer[..]);
        }
        black_box(hash.finish());
        found.note("us to hash as many bytes", (Instant::now() - start).as_micros() as u32);
    }

    /// The code of the parts of one area changes under what it knows.
    async fn has_two_parts(&mut self, found: &mut Findings) {
        self.shelves.0.forget_codes();
        self.goes("ibutton").await;
        found.is("a key is there", self.is_at("ibutton.found"));
        self.press(Key::Down).await;
        self.press(Key::Down).await;
        self.press(Key::Ok).await;
        let menu = self.sees();
        self.press(Key::Ok).await;
        found.is("the screen of the other part is there", self.is_at("ibutton.copy.ready"));
        self.shelves.0.forget_codes();
        self.press(Key::Back).await;
        found.is("the first part goes on where it was", self.sees() == menu);
    }

    /// The key is nowhere but in the room of its area, and everything else needs the memory.
    async fn leaves_something_open(&mut self, found: &mut Findings) {
        let others = self.takes_what_is_left().await;
        self.goes("ibutton").await;
        self.press(Key::Down).await;
        let before = self.sees();
        let took = self.goes(LARGE).await;
        let sees = took.sees.screen;
        found.is(
            Text::<56>::from_format(format_args!("over what is not saved: {}", sees.as_str())).as_str(),
            is_in(&sees, LARGE),
        );
        found.note("ms, when a room goes to the card first", took.took);
        found.is("the room is on the card", self.has("oxiflipper/away/0").await);
        self.shell.down(Key::Back, millis(self.now));
        self.wait(50).await;
        let start = Instant::now();
        self.shell.up(Key::Back, millis(start));
        self.comes().await;
        found.note("ms, until it is back", self.drawn.saturating_duration_since(start).as_millis() as u32);
        let after = self.sees();
        let what = Text::<56>::from_format(format_args!("as it was: {}", after.screen.as_str()));
        found.is(what.as_str(), after == before);
        self.wait(600).await;
        drop(others);

        // Deeper than there are rooms, and more than there is memory for.
        let mut is_right = true;
        for place in ["look", "pins", "computer"] {
            is_right &= is_in(&self.goes(place).await.sees.screen, place);
        }
        found.is("three more open over it", is_right);
        for place in ["pins", "look", "ibutton"] {
            self.back_to(place).await;
            is_right &= self.is_at(place);
        }
        found.is("and each comes back", is_right);
        found.is("what was not saved is still as it was", self.sees() == before);
    }

    /// Something else has the memory that the largest area leaves, and that one needs all of the rest. Nothing is open as it
    /// is taken, so that the rest is in one piece.
    async fn takes_what_is_left(&mut self) -> arena::Block<'static> {
        self.home().await;
        self.shelves.0.forget_codes();
        let layout = defmt::unwrap!(Layout::from_size_align((self.left - 64) & !7, 8).ok());
        defmt::unwrap!(self.shelves.0.ground.block(layout))
    }

    /// Back until what is on is of that area, or nothing is left.
    async fn back_to(&mut self, area: &str) {
        for _ in 0..4 {
            self.press(Key::Back).await;
            if self.is_at(area) || self.is_at("home") {
                break;
            }
        }
    }

    async fn has(&mut self, path: &str) -> bool {
        self.keeper.files().await.stat(path).await.is_ok()
    }

    async fn has_bad_files(&mut self, found: &mut Findings) {
        const PART: &str = "find.mod";
        for (what, file, screen) in [
            ("a file that is cut", File::Cut, "opening.damaged"),
            ("a file with another byte", File::Changed, "opening.damaged"),
            ("a file of another build", File::OtherBuild, "opening.other-version"),
            ("a file that is not there", File::Missing, "opening.missing"),
        ] {
            self.shelves.0.forget_codes();
            defmt::assert!(self.put(PART, file).await.is_ok());
            let sees = self.goes("find").await.sees.screen;
            let what = Text::<56>::from_format(format_args!("{what}: {}", sees.as_str()));
            found.is(what.as_str(), sees.as_str() == screen);
            if matches!(file, File::Cut | File::Missing) {
                found.keep(&self.shell.draw());
            }
            // OK is for the repair, which is not here.
            self.home().await;
            defmt::assert!(self.put(PART, File::Whole).await.is_ok());
            let sees = self.goes("find").await.sees.screen;
            found.is("with the right one it opens", is_in(&sees, "find"));
            self.home().await;
        }
    }

    /// The file of the part, as it is or spoiled.
    async fn put(&mut self, part: &str, how: File) -> Result<(), Error> {
        let path = |folder: &str| Text::<48>::from_format(format_args!("{folder}/{part}"));
        let mut files = self.keeper.files().await;
        let mut from = files.open(path(SPARE).as_str()).await?;
        match files.delete(path(FOLDER).as_str()).await {
            Ok(()) | Err(Error::NotFound) => {}
            Err(error) => return Err(error),
        }
        if matches!(how, File::Missing) {
            return Ok(());
        }
        let mut to = files.create(path(FOLDER).as_str()).await?;
        let size = if matches!(how, File::Cut) { from.size() / 2 } else { from.size() };
        let mut bytes = [0; 512];
        let mut at = 0;
        while at < size {
            let count = files.read(&mut from, at, &mut bytes).await?.min((size - at) as usize);
            match how {
                File::Changed if at == 512 * 20 => bytes[7] ^= 1,
                // Its number is behind the mark.
                File::OtherBuild if at == 0 => bytes[8] ^= 1,
                _ => {}
            }
            files.write(&mut to, at, &bytes[..count]).await?;
            at += count as u64;
        }
        Ok(())
    }

    async fn pulls_the_card(&mut self, found: &mut Findings) {
        let mut hits = 0;
        for time in 0..4 {
            self.shelves.0.forget_codes();
            let went = self.way_to(LARGE, true).await;
            let is_hit = is_in(&went.sees.screen, "opening");
            hits += u32::from(is_hit);
            self.until_card(false).await;
            self.wait(300).await;
            if is_hit {
                found.is("a card that goes out while a part comes", self.is_at("opening.no-card"));
                found.keep(&self.shell.draw());
                WISH.is_out.store(0, Relaxed);
                self.until_card(true).await;
                self.comes().await;
                self.wait(300).await;
                found.is("it goes on by itself with the card", self.is_at(LARGE));
            }
            WISH.is_out.store(0, Relaxed);
            self.until_card(true).await;
            self.home().await;
            if hits > 0 {
                found.note("pulls until one was in time", time + 1);
                break;
            }
        }
        found.is("the card went out while a part came", hits > 0);

        // What is not saved is on the card that goes out, and this is the same one when it is back.
        let others = self.takes_what_is_left().await;
        self.goes("ibutton").await;
        let before = self.sees();
        self.goes(LARGE).await;
        self.pull().await;
        self.press(Key::Back).await;
        found.is("a room without its card", self.is_at("opening.no-card"));
        self.put_in().await;
        found.is("it is back with the card", self.sees() == before);

        // Somebody else had it.
        self.goes(LARGE).await;
        let is_gone = self.keeper.files().await.delete("oxiflipper/away/0").await.is_ok();
        found.is("the room was on the card", is_gone);
        self.press(Key::Back).await;
        found.is("a room that is gone from it", self.is_at("opening.failed"));
        found.keep(&self.shell.draw());
        self.home().await;
        drop(others);

        // From the start without one.
        self.shelves.0.forget_codes();
        self.pull().await;
        found.is("no card", self.goes("find").await.sees.screen.as_str() == "opening.no-card");
        self.put_in().await;
        found.is("then there is one", self.is_at("find"));
        self.home().await;
    }

    async fn pull(&mut self) {
        WISH.is_out.store(1, Relaxed);
        self.until_card(false).await;
    }

    async fn put_in(&mut self) {
        WISH.is_out.store(0, Relaxed);
        self.until_card(true).await;
        self.comes().await;
        self.wait(300).await;
    }

    /// There is no place on it for what makes room.
    async fn fills_the_card(&mut self, found: &mut Findings) {
        let _others = self.takes_what_is_left().await;
        defmt::assert!(matches!(self.fill().await, Err(Error::Full)));
        // The light went out meanwhile, and this turns it on.
        self.press(Key::Up).await;
        self.goes("ibutton").await;
        let before = self.sees();
        let sees = self.goes(LARGE).await.sees.screen;
        found.is(
            Text::<56>::from_format(format_args!("a full card: {}", sees.as_str())).as_str(),
            sees.as_str() == "opening.full",
        );
        found.keep(&self.shell.draw());
        defmt::assert!(self.keeper.files().await.delete(REST).await.is_ok());
        self.press(Key::Ok).await;
        found.is("with room on it, it opens", self.is_at(LARGE));
        self.press(Key::Back).await;
        found.is("nothing was lost with that", self.sees() == before);
    }

    async fn fill(&mut self) -> Result<(), Error> {
        let mut files = self.keeper.files().await;
        let mut file = files.create(REST).await?;
        let mut at = 0;
        loop {
            at += files.write(&mut file, at, &[0; 512]).await? as u64;
        }
    }
}

fn is_in(screen: &Text<40>, area: &str) -> bool {
    screen.as_str().starts_with(area)
}
