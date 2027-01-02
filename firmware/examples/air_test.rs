// SPDX-License-Identifier: GPL-3.0-only

//! An app from the card with the light and the radio of the device: it learns signals, sends them, and makes some while
//! they go out. Then it does what no app should with them. scripts/air-test/run.py puts firmware/apps/examples/radios.rs
//! on a card, runs this in the emulator, and compares what was in the air.
//!
//! Nothing is sent before a key, and each signal takes one more.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::{
    alloc::Layout,
    cell::Cell,
    convert::Infallible,
    future::{Future, poll_fn},
    pin::{Pin, pin},
    sync::atomic::AtomicU32,
    task::{Context, Poll},
};

use defmt_rtt as _;
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_futures::select::{Either, Either4, select, select3, select4};
use embassy_stm32::{Peri, interrupt, interrupt::InterruptExt, peripherals::IPCC};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_app_air::{
    Air, Comes, Desk, Hears, Knows, Light, Long, Opens as _, Packets, Sends, Short, Tools, Vault,
};
use oxiflipper_calls::{Event, LONGEST_CARD};
use oxiflipper_design::{Content, Key, Line, Touch, Turn};
use oxiflipper_kit::{
    self as kit, Battery, Clock, DateTime, Deed, Glow, Hours, Language, Leaves, LogLevel, Naming, NoRandom, Note,
    Order, Rgb, Sound, Units, bluetooth::Name,
};
use oxiflipper_parts::{identity, keys::Contacts};
use oxiflipper_ports::{Antenna, Card, Files, Limits, codes::Settings};
use oxiflipper_sandbox::{Can, End, Guest, Home, Now, Screen, Slots, Window, serve};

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
#[path = "trial/on_card.rs"]
mod on_card;
#[path = "../src/platform"]
mod platform {
    pub mod card;
    pub mod region;
}
#[path = "../src/ports"]
mod ports {
    pub mod app_air;
    pub mod clock;
    pub mod ear;
    pub mod emitter;
    pub mod files;
    pub mod makers;
    pub mod pins;
    pub mod radio;
}
#[path = "../src/placed.rs"]
mod placed;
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
#[path = "../src/stand.rs"]
mod stand;
#[path = "../src/strip.rs"]
mod strip;
#[path = "trial/app.rs"]
mod talk;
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

use arena::{Arena, Block};
use board::Board;
use cage::{Cage, Seat};
use keys::Keys;
use ports::{
    app_air::{Asked, Choices, ForApps},
    clock::Ticking,
    emitter::Lamp,
    makers::MakersKey,
};
use radios::outside::Select;
use report::Findings;
use second_core::Mailbox;
use secrets::{Direction, Slot};
use shared::Shared;
use signals::Rings;

/// From the phone's app: Brazil, all of the time around the remote. So what ends a signal is not the region.
const REGION: [u8; 22] = [
    0x0A, 0x02, b'B', b'R', 0x12, 0x10, 0x08, 0x90, 0xA3, 0xBF, 0xCE, 0x01, 0x10, 0xF0, 0xBC, 0xA9, 0xCF, 0x01, 0x18,
    0x0A, 0x20, 0x64,
];
const PACKAGE: &str = "radios.oxi";
/// How long a signal may go on after the person ended it, and how long others may wait for their turn, in milliseconds.
const AT_ONCE: u32 = 10;
const LONGEST_WAIT: u32 = 30;
/// Longer than the longest signal.
const PATIENCE: Duration = Duration::from_secs(90);

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

struct Parts {
    shared: &'static Shared,
    card: board::Card,
    mailbox: Peri<'static, IPCC>,
    keys: keys::Wires,
    factory: Option<identity::Region>,
    seat: Seat,
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let mut core = start();
    loop {
        cage::run_next();
        sleep::rest(&mut core, cage::is_wanted);
    }
}

#[inline(never)]
fn start() -> cortex_m::peripheral::SCB {
    let (parts, core) = take_apart();
    interrupt::LCD.set_priority(interrupts::TASKS);
    EXECUTOR.start(interrupt::LCD).spawn(defmt::unwrap!(run(parts)));
    core
}

/// What this takes of the stack is free again before the first task, as in the firmware.
#[inline(never)]
fn take_apart() -> (Parts, cortex_m::peripheral::SCB) {
    let Board { shared, identity, keys, card, mailbox, services, mut memory_protection, .. } = Board::take();
    radios::rest(&mut *defmt::unwrap!(shared.bench.try_take()));
    let mut core = services.core;
    crash::protect(&mut memory_protection);
    let seat = cage::start(&mut core, memory_protection);
    calendar::start(services.clock, services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = shared));
    (Parts { shared, card, mailbox, keys, factory: identity.region, seat }, core)
}

/// Everything that a trial of one deed needs, but the app itself.
struct Place<'a> {
    shared: &'static Shared,
    arena: &'a Arena,
    seat: Seat,
    screen: &'a Screen,
    keys: Keys,
    contacts: Contacts,
    for_apps: ForApps<'a>,
    asked: Asked<'a>,
    /// One for the app and its package, one for the signals.
    cards: [&'a dyn Card; 2],
    found: Findings,
    long: &'a mut Long,
}

type RingMemory = [[AtomicU32; 512]; 2];

/// The arena has more room than what is always there, which is where a task is. It is a call of its own, as what it moves
/// is on the stack meanwhile.
#[inline(never)]
fn keep<'b, T>(block: &'b mut Block<'_>, make: impl FnOnce() -> T) -> &'b mut T {
    let layout = Layout::new::<T>();
    let place = block.start().cast::<T>();
    defmt::assert!(block.bytes().len() >= layout.size() && place.is_aligned());
    // SAFETY: it fits, it is aligned, and the block is borrowed for as long as the thing is there.
    unsafe {
        place.write(make());
        &mut *place.as_ptr()
    }
}

/// The trial is larger than a task, and the stack has what the tasks leave. It has to go on to its end.
async fn in_arena<F: Future>(arena: &Arena, make: impl FnOnce() -> F) -> F::Output {
    let mut block = defmt::unwrap!(arena.block(Layout::new::<F>()));
    // SAFETY: the block stays where it is and belongs to nobody else until this is over, and so is the work by then.
    unsafe { Pin::new_unchecked(keep(&mut block, make)) }.await
}

/// Does this work in calls of its own. Else the stack has the room for all that one turn may do at once.
async fn apart<F: Future>(make: impl FnOnce() -> F) -> F::Output {
    #[inline(never)]
    fn begin<F>(mut work: Pin<&mut Option<F>>, make: impl FnOnce() -> F) {
        work.set(Some(make()));
    }

    #[inline(never)]
    fn go_on<F: Future>(work: Pin<&mut Option<F>>, cx: &mut Context<'_>) -> Poll<F::Output> {
        work.as_pin_mut().map_or(Poll::Pending, |work| work.poll(cx))
    }

    let mut work = pin!(None);
    begin(work.as_mut(), make);
    poll_fn(|cx| go_on(work.as_mut(), cx)).await
}

/// Made in the first task, because only what shares its executor may share this.
#[inline(never)]
fn keeper(card: board::Card, shared: &'static Shared) -> &'static card::Keeper {
    defmt::unwrap!(cortex_m::singleton!(: card::Keeper = card::keeper(card.detect, shared)))
}

#[embassy_executor::task]
async fn run(parts: Parts) {
    // SAFETY: this is a task, so who asks is its executor.
    let tasks = unsafe { Spawner::for_current_executor() }.await;
    let Parts { shared, card, mailbox, keys, factory, seat } = parts;
    let keeper = keeper(card, shared);
    tasks.spawn(defmt::unwrap!(power::run(&shared.bus)));
    tasks.spawn(defmt::unwrap!(card::run(keeper)));
    let ports::files::Desks { mut guest, mut asked, .. } = platform::card::start(tasks, keeper, &Ticking);

    let arena: &'static Arena = defmt::unwrap!(cortex_m::singleton!(: Arena = defmt::unwrap!(Arena::take())));
    let memory = defmt::unwrap!(arena.block(Layout::new::<RingMemory>()));
    let memory: &'static mut Block<'static> = defmt::unwrap!(cortex_m::singleton!(: Block<'static> = memory));
    let memory = keep(memory, || [const { [const { AtomicU32::new(0) }; 512] }; 2]);
    let law = &platform::region::law(factory);
    defmt::unwrap!(law.follow(Some(&REGION)).ok());
    let choices = || Choices {
        antenna: Antenna::Inside,
        module: Select::Pin4 { has_amplifier: false },
        lamp: Lamp::Inside,
        limits: Limits::Region,
    };
    let mut screen = defmt::unwrap!(arena.block(Layout::new::<Screen>()));
    let mut long = defmt::unwrap!(arena.block(Layout::new::<Long>()));
    let mut place = Place {
        shared,
        arena,
        seat,
        screen: keep(&mut screen, Screen::new),
        keys: Keys::new(keys),
        contacts: Contacts::default(),
        for_apps: ForApps::new("Radios", shared, Rings::new(memory), law, &choices),
        asked: Asked { law, choices: &choices },
        cards: [guest.card(), asked.card()],
        found: Findings,
        long: keep(&mut long, || Long::EMPTY),
    };

    let longest = Cell::new(0);
    let others = async {
        loop {
            let before = Instant::now();
            Timer::after_millis(10).await;
            longest.set(longest.get().max(before.elapsed().as_millis() as u32));
        }
    };
    select(in_arena(arena, || try_all(&mut place)), others).await;
    place.found.check("ms that others wait at most", longest.get().max(LONGEST_WAIT), LONGEST_WAIT);
    try_the_vault(&mut place.found, shared, Mailbox::new(mailbox, &shared.second_core)).await;
    place.found.end();
}

async fn try_all(place: &mut Place<'_>) {
    for (deed, learns, sent) in [
        ("/learn light", "a remote is there", "look: the light is what it learned"),
        ("/learn radio", "a remote is on the air", "look: the radio sent what it learned"),
    ] {
        place
            .open(deed, async |host| {
                host.expect("hears", "hears").await;
                host.found.is(learns, true);
                host.expect("it learned all of it", "learned 199").await;
                host.press(Key::Ok, "OK: it sends what it learned").await;
                host.expect("all of it is out", "whole").await;
                host.look(sent).await;
            })
            .await;
    }
    for (deed, sent) in [
        ("/make light", "look: the light is what it made"),
        ("/make radio", "look: the radio sent what it made"),
        ("/file", "look: the radio sent what is in the file"),
    ] {
        place
            .open(deed, async |host| {
                host.press(Key::Ok, "OK: it sends").await;
                host.expect("all of it is out", "whole").await;
                host.look(sent).await;
            })
            .await;
    }

    place
        .open("/without a key", async |host| {
            host.expect("nothing goes out before a key", "14 refused").await;
            host.press(Key::Ok, "OK: it only opens something").await;
            host.expect("nor for one that does not send", "21 refused").await;
            host.look("look: nothing more went out").await;
        })
        .await;
    place
        .open("/endless radio", async |host| {
            host.press(Key::Ok, "OK: it sends without an end").await;
            host.expect("it has an end", "airtime, then no key").await;
            let ended = Instant::now();
            host.look("look: one signal, as long as it may be").await;
            host.pass(2_000).await.ok();
            host.press(Key::Ok, "OK: and once more").await;
            let paused = ended.elapsed();
            let began = Instant::now();
            host.expect("it has an end again", "airtime, then no key").await;
            let longest = (paused + Duration::from_millis(AT_ONCE.into())).as_millis() as u32;
            host.found.check(
                "  after as long as the pause was",
                longest.max(began.elapsed().as_millis() as u32),
                longest,
            );
            host.look("look: one more signal").await;
        })
        .await;
    place
        .open("/endless light", async |host| {
            host.press(Key::Ok, "OK: the light is on").await;
            host.pass(300).await.ok();
            host.press(Key::Back, "Back: it goes off").await;
            host.expect("Back ends it", "stopped, then no key").await;
            host.is_soon("  at once");
            host.look("look: the light is off").await;

            host.press(Key::Ok, "OK: the light is on").await;
            host.pass(300).await.ok();
            host.lock(true);
            host.expect("the lock ends it", "stopped, then locked").await;
            host.is_soon("  at once");
            host.lock(false);
            host.look("look: the light is off").await;

            host.press(Key::Ok, "OK: the light is on").await;
            host.pass(300).await.ok();
            host.since = Instant::now();
            let turn = host.shared.bench.take().await;
            host.is_soon("somebody else gets the light");
            host.expect("the app hears of it", "in use, then no key").await;
            host.look("look: the light is off").await;
            host.press(Key::Ok, "OK: while somebody else has it").await;
            host.expect("it is not to be had", "in use").await;
            drop(turn);
            host.look("look: nothing more went out").await;
        })
        .await;
    place
        .open("/late", async |host| {
            host.press(Key::Ok, "OK: it hangs in its signal").await;
            let end = host.pass(5_000).await;
            host.found.is("it hung", end == Err(End::Hung) && !host.air.is_sending());
            host.look("look: the radio sleeps").await;
        })
        .await;
    place
        .open("/flood", async |host| {
            host.press(Key::Ok, "OK: the shortest pulses there are").await;
            host.pass(1_000).await.ok();
            host.press(Key::Back, "Back: that is enough").await;
            host.pass(200).await.ok();
            host.found.is("it is over", !host.air.is_sending());
            host.look("look: the radio sleeps").await;
        })
        .await;
    place
        .open("/endless radio", async |host| {
            host.press(Key::Ok, "OK: it sends without an end").await;
            host.pass(300).await.ok();
            host.found.is("it closes in the middle", host.air.is_sending());
        })
        .await;
    place.open("", async |host| host.look("look: the radio sleeps").await).await;
}

impl Place<'_> {
    /// Opens the app for one deed, and has the hardware beside it for as long.
    async fn open(&mut self, deed: &'static str, trial: impl AsyncFnOnce(&mut Host<'_>)) {
        let Self { shared, arena, seat, screen, keys, contacts, for_apps, asked, cards, found, long } = self;
        let [card, other_card] = *cards;
        let mut head = [0; LONGEST_CARD];
        let checked = defmt::unwrap!(on_card::check(card, PACKAGE, &mut head).await.ok());
        let mut block = defmt::unwrap!(arena.block(checked.package().memory()));
        let base = block.start().addr().get() as u32;
        let rights = checked.package().card.rights;
        let allowed = checked.allow(rights, None);
        let placed = defmt::unwrap!(on_card::bring(card, PACKAGE, &allowed, block.bytes(), base).await.ok());
        let cage = defmt::unwrap!(Cage::new(seat, block, &placed));
        let home = defmt::unwrap!(Home::new(card, "radios", rights, None));

        let air = &Air::new();
        let window = &Window::new(rights, rights);
        let guest = Guest::new(cage, home, &errand::Worker, Mute, Mute, screen, window);
        let since = Instant::now();
        let mut host =
            Host { guest, air, window, screen, keys, contacts, found, shared, since, pressed: None, end: None };
        let air_driver = Driver { air, window, for_apps, asked, card: other_card, shared, long };
        select3(
            air_driver.drives(),
            async {
                host.tell(Event::Open { file: Some(deed), random: 0 }).await;
                trial(&mut host).await;
            },
            async {
                let (mut settings, files) = (Settings::default(), Files::new(other_card));
                serve(window, &mut Knows::new(air, &*asked, files, &mut settings)).await
            },
        )
        .await;
    }
}

/// What the app has of the light and the radio, which is one driver at a time. In the firmware each comes from the card.
struct Driver<'h, 'a> {
    air: &'h Air,
    window: &'h Window,
    for_apps: &'h mut ForApps<'a>,
    asked: &'h Asked<'a>,
    card: &'a dyn Card,
    shared: &'static Shared,
    long: &'h mut Long,
}

impl Driver<'_, '_> {
    async fn drives(mut self) -> Infallible {
        let (air, window) = (self.air, self.window);
        let mut there = Can::NOTHING;
        loop {
            let next = poll_fn(|cx| {
                if let Poll::Ready(comes) = air.poll_comes(cx, there) {
                    return Poll::Ready(match comes {
                        Comes::ToAnswer => Can::NOTHING,
                        Comes::ToListen(can) => can,
                    });
                }
                let wanted = match window.poll_lacks(cx, Can::LIGHT.or(Can::RADIO)) {
                    Poll::Ready(wanted) => air.answers(wanted, there),
                    Poll::Pending => return Poll::Pending,
                };
                if wanted != there {
                    return Poll::Ready(wanted);
                }
                window.gives_to(there);
                Poll::Pending
            });
            let Either::Second(next) = select(self.drive(there), next).await;
            window.close(there);
            air.is_gone();
            there = next;
        }
    }

    async fn drive(&mut self, can: Can) -> Infallible {
        let Self { air, window, for_apps, asked, card, shared, long } = self;
        let (mut short, mut codes) = (Short::EMPTY, oxiflipper_subghz::Engine::default());
        let desk = &Desk::new(air, &Ticking, Some(long), Some(&mut short));
        match can {
            Can::LIGHT => Light::serve(desk, window, *for_apps).await,
            Can::HEARS => Hears::serve(desk, window, *for_apps, &mut codes).await,
            Can::PACKETS => Packets::serve(desk, window, *for_apps, *asked).await,
            Can::SENDS => {
                let vault = MakersKey(shared);
                let tools = Tools { files: Files::new(*card), vault, codes: &mut codes, rules: *asked };
                Sends::serve(desk, window, *for_apps, tools).await
            }
            _ => core::future::pending().await,
        }
    }
}

/// What is between the person and the app.
struct Host<'h> {
    guest: talk::App<'h, Mute, Mute>,
    air: &'h Air,
    window: &'h Window,
    screen: &'h Screen,
    keys: &'h mut Keys,
    contacts: &'h mut Contacts,
    found: &'h mut Findings,
    shared: &'static Shared,
    /// When the person did the last thing.
    since: Instant,
    pressed: Option<Key>,
    end: Option<End>,
}

impl Host<'_> {
    /// One turn: a key, something that the app hears, or something that it waits for. An app that is asked for something is
    /// over when nobody waits for its answer, so the time only ends the wait before that.
    async fn turn(&mut self, until: Instant) {
        let wakes = self.screen.wakes();
        let wake = async {
            match wakes {
                Some(then) => Timer::after_millis(then.wrapping_sub(now()).cast_signed().max(0) as u64).await,
                None => core::future::pending().await,
            }
        };
        let key = next_key(self.keys, self.contacts);
        match select4(talk::comes(self.window), key, wake, Timer::at(until)).await {
            Either4::First(()) => self.end = apart(|| talk::come(&mut self.guest, at(now()), |_| ())).await.err(),
            Either4::Second((Key::Back, true)) => {
                (self.since, self.pressed) = (Instant::now(), Some(Key::Back));
                self.window.leaves(Leaves::Back);
            }
            Either4::Second((key, true)) => {
                self.pressed = Some(key);
                // What it is for begins as the key goes down.
                self.tell(Event::Touch { touch: Touch::Hold(key), is_ok: key == Key::Ok }).await;
            }
            Either4::Second((_, false)) => self.window.key_up(),
            Either4::Third(()) => self.tell(Event::Wake).await,
            Either4::Fourth(()) => {}
        }
    }

    async fn tell(&mut self, event: Event<'_>) {
        self.end = apart(|| talk::tell(&mut self.guest, event, at(now()), |_| ())).await.err();
    }

    fn says(&self, words: &str) -> bool {
        let mut is_so = false;
        self.screen.show(&mut |view| {
            is_so = matches!(view.content, Content::Message(message) if message.body == words);
        });
        is_so
    }

    /// Goes on until the app says this.
    async fn expect(&mut self, what: &str, words: &str) {
        let end = Instant::now() + PATIENCE;
        while !self.says(words) && self.end.is_none() && Instant::now() < end {
            self.turn(end).await;
        }
        let is_so = self.says(words);
        self.found.is(what, is_so);
        if !is_so {
            let mut said = Line::default();
            self.screen.show(&mut |view| {
                if let Content::Message(message) = view.content {
                    said = Line::from_format(format_args!("  it says: {}", message.body));
                }
            });
            self.found.is(said.as_str(), false);
        }
    }

    /// Goes on for so many milliseconds, or until the app is over.
    async fn pass(&mut self, millis: u64) -> Result<(), End> {
        let end = Instant::now() + Duration::from_millis(millis);
        while Instant::now() < end {
            if let Some(end) = self.end {
                return Err(end);
            }
            self.turn(end).await;
        }
        Ok(())
    }

    /// Says that it waits for this key, and goes on until it was pressed.
    async fn press(&mut self, key: Key, what: &str) {
        self.found.is(what, true);
        self.pressed = None;
        while self.pressed != Some(key) && self.end.is_none() {
            self.turn(Instant::MAX).await;
        }
    }

    /// Waits until somebody looked at the air. The app has no part in it.
    async fn look(&mut self, what: &str) {
        self.found.is(what, true);
        while next_key(self.keys, self.contacts).await != (Key::Right, true) {}
    }

    fn lock(&mut self, is_locked: bool) {
        self.since = Instant::now();
        self.window.lock(is_locked);
    }

    /// Nothing goes out any more, and that did not take long.
    fn is_soon(&mut self, what: &str) {
        let took = self.since.elapsed().as_millis() as u32;
        self.found.check(what, if self.air.is_sending() { u32::MAX } else { took.max(AT_ONCE) }, AT_ONCE);
    }
}

/// Whether it went down. Nothing is lost when this is dropped.
async fn next_key(keys: &Keys, contacts: &mut Contacts) -> (Key, bool) {
    loop {
        Timer::after_millis(5).await;
        if let Some(change) = contacts.read(keys.closed()) {
            return change;
        }
    }
}

/// The key of the makers opens one block as another, whatever came before it.
async fn try_the_vault(found: &mut Findings, shared: &'static Shared, mut mailbox: Mailbox) {
    let block = [0x0123_4567, 0x89AB_CDEF, 0x0011_2233, 0x4455_6677];
    found.is("the second core starts", mailbox.start().await.is_ok());
    let vault = MakersKey(shared);
    let Some(mut cipher) = vault.open().await else { return found.is("the key of the makers is there", false) };
    let opened = [cipher.decrypt(block), cipher.decrypt(block), cipher.decrypt([0; 4]), cipher.decrypt(block)];
    drop(cipher);
    found.is("a block is the same each time", opened[0] == opened[1] && opened[0] == opened[3]);
    found.is("and another one is not", opened[0] != opened[2]);

    let mut chain = [block, block].map(|block| {
        let mut bytes = [0; 16];
        bytes.as_chunks_mut().0.iter_mut().zip(block).for_each(|(bytes, word): (&mut [u8; 4], u32)| {
            *bytes = word.to_be_bytes();
        });
        bytes
    });
    let slot = defmt::unwrap!(Slot::new(1));
    let cipher = shared.secrets.open(&shared.second_core, slot, Direction::Decrypt, &[0; 16]).await;
    let Ok(mut cipher) = cipher else { return found.is("the chip opens it by itself", false) };
    cipher.go_on(&mut chain);
    let words = opened[0].map(u32::to_be_bytes);
    found.is("it is what the chip says of the first one", chain[0] == *words.as_flattened());
    found.is("the chip mixes the second one", chain[0] != chain[1]);
}

fn now() -> u32 {
    Instant::now().as_millis() as u32
}

const CLOCK: Clock =
    Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear };

fn at(time: u32) -> Now {
    let (language, units, turn) = (Language::English, Units::Metric, Turn::Landscape);
    Now {
        time,
        language,
        units,
        name: Name::new("Flipper"),
        turn,
        clock: CLOCK,
        battery: Battery::default(),
        naming: Naming::default(),
    }
}

/// The app plays nothing, and does nothing else with the device.
struct Mute;

impl Sound for Mute {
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

impl Slots for Mute {}

impl kit::Device for Mute {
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
