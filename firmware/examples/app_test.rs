// SPDX-License-Identifier: GPL-3.0-only

//! Puts the cage on trial: our apps from their packages, and one that tries every way out. `cargo apps --example app_test`
//! builds it, and scripts/app-test/run.py runs it in the emulator.
//!
//! There is no driver of the card yet. So the packages are in flash, and an app has its files in memory.

#![no_std]
#![no_main]

use core::{alloc::Layout, cell::Cell, convert::Infallible, fmt::Write as _, future::Future};

use cortex_m::{asm, interrupt::free};
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::{Either, select};
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_barcode::Barcode;
use oxiflipper_calls::{Answer, Did, Event, LONGEST_CARD};
use oxiflipper_counter::Counter;
use oxiflipper_design::{Canvas, Frame, Key, Line, Moment, Touch, Turn, View};
use oxiflipper_kit::{
    self as kit, Answer as Known, App, Battery, Clock, DateTime, Deed, Entry, Files, Glow, Hours, Language, Naming,
    NoHardware, NoRandom, Note, Order, Over, Random, Rgb, Sound, Space, Trouble, Units, With, bluetooth::Name,
};
use oxiflipper_modules::Bytes;
use oxiflipper_qrcode::QrCode;
use oxiflipper_sandbox::{Checked, End, Fault, Guest, Now, Piece, Pieces, Refusal, Screen, load};
use oxiflipper_tetris::Tetris;
use panic_probe as _;

#[path = "../src/arena.rs"]
mod arena;
#[path = "../src/cage.rs"]
mod cage;
#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "trial/report.rs"]
mod report;
#[expect(dead_code, reason = "nobody asks who has it here")]
#[path = "../src/semaphore.rs"]
mod semaphore;
#[path = "../src/time.rs"]
mod time;

use arena::Arena;
use cage::{Cage, Seat};
use report::Findings;

mod made {
    include!(concat!(env!("OUT_DIR"), "/packages.rs"));
}

/// The one file that there is, whatever app it is for.
const FILE: &str = "Book";
const BOOK: &str = "Filetype: Barcode\nVersion: 1\nType: EAN-13\nData: 9780306406157\n";
const LINK: &str = "Filetype: QRCode\nVersion: 0\nMessage: https://flipperzero.one\n";
/// What both hear of the time of day.
const NAME: &str = "Flipper";
const CLOCK: Clock =
    Clock { time: DateTime::from_seconds(0), millisecond: 0, hours: Hours::Day, order: Order::DayMonthYear };
/// Where the numbers of both an app here and its twin in a package start.
const RANDOM: u32 = 2026;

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
    // SAFETY: nobody else here has them.
    let mut core = unsafe { cortex_m::Peripherals::steal() };
    let seat = cage::start(&mut core.SCB, core.MPU);
    interrupt::LCD.set_priority(Priority::P15);
    let spawner = EXECUTOR.start(interrupt::LCD);
    spawner.spawn(defmt::unwrap!(run(seat)));
    loop {
        cage::run_next();
        // An interrupt that comes after the question still ends the sleep.
        free(|_| {
            if !cage::is_wanted() {
                asm::wfi();
            }
        });
    }
}

#[embassy_executor::task]
async fn run(mut seat: Seat) {
    let mut found = Findings;
    let (screen, seat) = (&Screen::new(), &mut seat);
    let arena = defmt::unwrap!(Arena::take());
    let all = arena.free();
    let whole = defmt::unwrap!(Layout::from_size_align(all, 8).ok());
    defmt::unwrap!(arena.block(whole)).bytes().fill(0xA5);

    let keys = [Key::Left, Key::Up, Key::Right, Key::Down, Key::Down];
    let play = |at: usize| match at % 3 {
        0 => Event::Touch { touch: Touch::Press(keys[at / 3 % keys.len()]), is_ok: false },
        1 => Event::Touch { touch: Touch::Release(keys[at / 3 % keys.len()]), is_ok: false },
        _ => Event::Wake,
    };
    compare::<Tetris>(&arena, seat, screen, &mut found, "a game of Tetris, step by step", 100, play).await;
    let count = |at: usize| Event::Touch { touch: Touch::Press(keys[at % keys.len()]), is_ok: false };
    compare::<Counter>(&arena, seat, screen, &mut found, "Counter, key by key", 12, count).await;
    // The person chooses a file, and looks at what is in it.
    let show = |at: usize| match at {
        0 => OK,
        1 => Event::Answered(Answer::File(FILE)),
        2 => Event::Touch { touch: Touch::Press(Key::Right), is_ok: false },
        _ => Event::Touch { touch: Touch::Press(Key::Down), is_ok: false },
    };
    compare::<QrCode>(&arena, seat, screen, &mut found, "QR code opens a file and shows it", 4, show).await;
    compare::<Barcode>(&arena, seat, screen, &mut found, "Barcode opens a file and shows it", 2, show).await;
    found.check("bytes free after all four", arena.free() as u32, all as u32);

    refuse(&arena, &mut found).await;
    attack(&arena, seat, screen, &mut found).await;
    hold(&arena, seat, screen, &mut found).await;
    compare::<Tetris>(&arena, seat, screen, &mut found, "Tetris after all of that", 30, play).await;
    found.check("bytes free at the end", arena.free() as u32, all as u32);
    found.is("they are in one piece", arena.block(whole).is_some());
    found.end();
}

/// A package that is there at once.
struct Stored {
    file: &'static [u8],
    at: usize,
    /// This byte has another value.
    wrong: Option<usize>,
}

impl Stored {
    fn new(name: &str) -> Self {
        let file = made::FILES.iter().find(|(other, _)| *other == name).map_or(&[][..], |(_, file)| file);
        Self { file, at: 0, wrong: None }
    }
}

impl Bytes for Stored {
    type Error = Infallible;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Infallible> {
        let count = into.len().min(self.file.len() - self.at);
        for (place, at) in into[..count].iter_mut().zip(self.at..) {
            *place = self.file[at] ^ u8::from(self.wrong == Some(at));
        }
        self.at += count;
        Ok(count)
    }
}

async fn open<'a>(
    arena: &'a Arena,
    seat: &'a mut Seat,
    name: &str,
    files: Memory,
    screen: &'a Screen,
) -> Guest<'a, Cage<'a>, Memory, Mute, Mute> {
    let mut room = [0; LONGEST_CARD];
    let checked = defmt::unwrap!(Checked::new(&mut Stored::new(name), &mut room).await.ok());
    let mut block = defmt::unwrap!(arena.block(checked.package().memory()));
    let base = block.start().addr().get() as u32;
    let allowed = checked.allow(checked.package().card.rights);
    let placed = defmt::unwrap!(load(&mut Stored::new(name), &allowed, block.bytes(), base).await.ok());
    // The trial is where it can go wrong, so it says why and does not go on.
    Guest::new(defmt::unwrap!(Cage::new(seat, block, &placed)), files, Mute, Mute, screen)
}

async fn refuse(arena: &Arena, found: &mut Findings) {
    let mut room = [0; LONGEST_CARD];
    let length = Stored::new("tetris").file.len();
    let before = Instant::now();
    let checked = Checked::new(&mut Stored::new("tetris"), &mut room).await;
    let took = before.elapsed().as_micros() as u32;
    found.is("a whole package is known to be whole, in 200 ms at most", took < 200_000);
    let Ok(checked) = checked else { return };
    let allowed = checked.allow(checked.package().card.rights);
    let mut block = defmt::unwrap!(arena.block(checked.package().memory()));
    let base = block.start().addr().get() as u32;
    let changed = &mut Stored { wrong: Some(length / 2), ..Stored::new("tetris") };
    let answer = load(changed, &allowed, block.bytes(), base).await;
    found.is("one that changed after the question", answer == Err(Refusal::Changed));
    let answer = load(&mut Stored::new("counter"), &allowed, block.bytes(), base).await;
    found.is("another one than the person allowed", answer == Err(Refusal::NotAllowed));
}

/// What happens to an app here and to the same one in a cage, and whether both show the same after each step.
async fn compare<A: App>(
    arena: &Arena,
    seat: &mut Seat,
    screen: &Screen,
    found: &mut Findings,
    what: &str,
    steps: usize,
    step: impl Fn(usize) -> Event<'static>,
) {
    let text = if A::ABOUT.id == QrCode::ABOUT.id { LINK } else { BOOK };
    let mut guest = open(arena, seat, A::ABOUT.id, Memory { text }, screen).await;
    let (mut random, mut files, mut sound, mut device) = (Random::new(RANDOM), Memory { text }, Mute, Mute);
    let mut hardware = NoHardware;
    let mut now = u32::MAX - 3_000;
    let mut here = A::open(None, &mut with(now, &mut random, &mut files, &mut sound, &mut device, &mut hardware));
    let mut opened = guest.tell(Event::Open { file: None, random: RANDOM }, at(now), |_| ()).await;
    let mut same = 0;
    for number in 0..steps {
        same += u32::from(opened.is_ok() && picture(screen) == picture_of(&here) && is_as(&here, screen));
        now = now.wrapping_add(170);
        let event = step(number);
        let with = &mut with(now, &mut random, &mut files, &mut sound, &mut device, &mut hardware);
        match event {
            Event::Touch { touch, is_ok } => drop(here.touch(touch, is_ok, with)),
            Event::Wake => drop(here.wake(with)),
            Event::Answered(Answer::File(name)) => {
                let mut file = Line::default();
                let _ = file.write_str(name);
                here.answered(Known::File(&file), with);
            }
            _ => {}
        }
        opened = guest.tell(event, at(now), |_| ()).await;
    }
    same += u32::from(opened.is_ok() && picture(screen) == picture_of(&here));
    found.check(what, same, steps as u32 + 1);
    found.keep(&picture(screen));
}

fn is_as(here: &impl App, screen: &Screen) -> bool {
    (here.is_playing(), here.keeps_light()) == (screen.is_playing(), screen.keeps_light())
}

fn at(time: u32) -> Now {
    let (language, units, turn) = (Language::Portuguese, Units::Metric, Turn::Landscape);
    let (battery, naming) = (Battery::default(), Naming::default());
    Now { time, language, units, name: Name::new(NAME), turn, clock: CLOCK, battery, naming }
}

/// The same for the app that runs here.
fn with<'a>(
    now: u32,
    random: &'a mut Random,
    files: &'a mut Memory,
    sound: &'a mut Mute,
    device: &'a mut Mute,
    hardware: &'a mut NoHardware,
) -> With<'a> {
    let Now { language, units, turn, clock, battery, naming, .. } = at(now);
    With { now, language, units, name: NAME, turn, clock, battery, naming, random, files, sound, device, hardware }
}

fn picture(screen: &Screen) -> Frame {
    let mut frame = Frame::new();
    screen.show(&mut |view| draw(view, &mut frame));
    frame
}

fn picture_of(app: &impl App) -> Frame {
    let mut frame = Frame::new();
    app.show(Language::Portuguese, &mut |view| draw(view, &mut frame));
    frame
}

fn draw(view: &View<'_>, frame: &mut Frame) {
    view.draw(&mut Canvas::new(frame, Turn::Landscape, Moment::default()));
}

/// Every deed of firmware/apps/examples/hostile.rs, and how it has to end.
async fn attack(arena: &Arena, seat: &mut Seat, screen: &Screen, found: &mut Findings) {
    const RAM: End = End::Broke(Fault::Memory(Some(0x2000_0000)));
    let deeds: [(&str, Option<End>); 19] = [
        ("/loop", Some(End::Hung)),
        ("/write outside", Some(RAM)),
        // Where that is depends on where the app is.
        ("/write its code", None),
        ("/read a register", Some(End::Broke(Fault::Memory(Some(0x4800_0010))))),
        ("/read the core", Some(End::Broke(Fault::Memory(Some(0xE000_E100))))),
        ("/jump out", Some(End::Broke(Fault::Code))),
        ("/jump to its data", Some(End::Broke(Fault::Code))),
        ("/bad length", Some(End::Nonsense)),
        ("/bad call", Some(End::Nonsense)),
        ("/bad stack", Some(End::Broke(Fault::Stack))),
        ("/fill the stack", None),
        ("/ask forever", Some(End::Hung)),
        ("/panic", Some(End::Failed)),
        ("/panic in a save", Some(End::Failed)),
        ("/panic later in a save", Some(End::Failed)),
        ("/long save", Some(End::Hung)),
        // It goes on where it was, whatever is there by then, and says something that is no call.
        ("/frame under a list", Some(End::Nonsense)),
        ("/frame under what is read", Some(End::Nonsense)),
        ("/place under what is read", Some(End::Nonsense)),
    ];
    let all = arena.free();
    for (deed, wanted) in deeds {
        let asked = Cell::new(0);
        let mut guest = open(arena, seat, "hostile", Memory { text: BOOK }, screen).await;
        let opened = guest.tell(Event::Open { file: Some(deed), random: 0 }, at(0), |_| ()).await;
        let before = picture(screen);
        let start = Instant::now();
        let (end, ticks, is_shown) =
            beside(guest.tell(OK, at(20), |_| asked.set(1)), || picture(screen) == before).await;
        let took = start.elapsed().as_millis() as u32;
        let is_right = match (end, wanted) {
            (Err(End::Broke(Fault::Memory(Some(_)) | Fault::Stack)), None) => true,
            (end, wanted) => end.err() == wanted,
        };
        found.is(deed, opened.is_ok() && is_right && asked.get() == 0);
        if end == Err(End::Hung) {
            // It gets two seconds, and everything else goes on for all of them.
            found.is("  others had their turn, and its screen was there", ticks >= took / 10 / 2 && is_shown);
            found.is("  it was stopped in time", took <= 2_600);
        }
        if end == Err(End::Failed) {
            let mut is_named = false;
            screen.place(&mut |place| is_named = place.contains("hostile.rs:"));
            found.is("  it says where", is_named);
        }
        // Nothing gets it to go on.
        let after = guest.tell(Event::Wake, at(40), |_| ()).await;
        let is_over = after == end;
        drop(guest);
        if !is_over || arena.free() != all {
            found.check("  it was over, and its memory is free", arena.free() as u32, all as u32 + 1);
        }
    }

    // One that wants its turn again at once, for ever, does not get it more often than the display has pictures.
    let mut guest = open(arena, seat, "hostile", Memory { text: BOOK }, screen).await;
    let file = Some("/say forever");
    let opened = guest.tell(Event::Open { file, random: 0 }, at(1000), |_| ()).await;
    found.is("one that says it has more to do is asked 10 ms later", opened.is_ok() && screen.wakes() == Some(1010));
    drop(guest);

    // The person leaves in the middle, and another app comes at once.
    let mut guest = open(arena, seat, "hostile", Memory { text: BOOK }, screen).await;
    let _ = guest.tell(Event::Open { file: Some("/loop"), random: 0 }, at(0), |_| ()).await;
    let left = select(guest.tell(OK, at(20), |_| ()), Timer::after_millis(30)).await;
    drop(guest);
    found.is("Back stops one in the middle", matches!(left, Either::Second(())) && arena.free() == all);
    let mut guest = open(arena, seat, "hostile", Memory { text: BOOK }, screen).await;
    let opened = guest.tell(Event::Open { file: None, random: 0 }, at(0), |_| ()).await;
    let did = guest.tell(OK, at(20), |did| did == Did::Moved).await;
    found.is("the next one runs", opened.is_ok() && did == Ok(true));
    let left = guest.tell(Event::Back, at(40), |did| did == Did::Closed).await;
    found.is("it closes by itself", left == Ok(true) && guest.tell(OK, at(60), |_| ()).await == Err(End::Stopped));
}

/// The longest that a picture of an app may keep everything else waiting, in milliseconds. The two are the hardest ones for
/// what draws them, which was looked for among the texts that a message has room for.
const LONGEST_WAIT: u32 = 130;

async fn hold(arena: &Arena, seat: &mut Seat, screen: &Screen, found: &mut Findings) {
    for (file, what) in [
        ("/long details", "ms that others wait for the longest details"),
        ("/long page", "ms that others wait for the longest page"),
    ] {
        let mut guest = open(arena, seat, "hostile", Memory { text: "" }, screen).await;
        let mut is_right = guest.tell(Event::Open { file: Some(file), random: 0 }, at(0), |_| ()).await.is_ok();
        let longest = Cell::new(0);
        let others = async {
            loop {
                let before = Instant::now();
                Timer::after(Duration::from_millis(10)).await;
                longest.set(longest.get().max(before.elapsed().as_millis() as u32));
            }
        };
        let app = async {
            for (turn, now) in Turn::ALL.into_iter().cycle().zip(1..=6) {
                let mut frame = Frame::new();
                is_right &= screen.show(&mut |view| view.draw(&mut Canvas::new(&mut frame, turn, Moment::default())));
                is_right &= screen.wakes() == Some(now * 10);
                Timer::after_millis(10).await;
                is_right &= guest.tell(Event::Wake, at(now * 10), |_| ()).await.is_ok();
            }
        };
        let _ = select(app, others).await;
        found.is(file, is_right);
        found.check(what, longest.get().max(LONGEST_WAIT), LONGEST_WAIT);
    }
}

const OK: Event<'static> = Event::Touch { touch: Touch::Release(Key::Ok), is_ok: true };

/// Does something each 10 ms until the work is done. It says how often that was, and whether it always held.
async fn beside<T>(work: impl Future<Output = T>, holds: impl Fn() -> bool) -> (T, u32, bool) {
    let (mut ticks, mut held) = (0, true);
    let others = async {
        loop {
            Timer::after(Duration::from_millis(10)).await;
            held &= holds();
            ticks += 1;
        }
    };
    match select(work, others).await {
        Either::First(done) => (done, ticks, held),
        Either::Second(never) => never,
    }
}

/// None of the apps here plays anything, or does more with the device.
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
}

/// A folder with one file, that takes whatever is saved and keeps none of it.
struct Memory {
    text: &'static str,
}

impl Memory {
    fn text(&self, name: &str) -> Result<&[u8], Trouble> {
        if name == FILE { Ok(self.text.as_bytes()) } else { Err(Trouble::Gone) }
    }
}

/// For the app that runs here.
impl Files for Memory {
    fn list(&mut self, _: &str, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        each(Entry { name: FILE, is_folder: false, size: self.text.len() as u32, changed: None, place: 0 });
        Ok(())
    }

    fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        let left = self.text(name)?.get(from as usize..).unwrap_or_default();
        let count = left.len().min(into.len());
        into[..count].copy_from_slice(&left[..count]);
        Ok(count)
    }

    fn save(&mut self, _: &str, _: Over, fill: &mut dyn FnMut(&mut [u8]) -> usize) -> Result<(), Trouble> {
        while fill(&mut [0; 64]) > 0 {}
        Ok(())
    }

    fn size(&mut self, name: &str) -> Result<u32, Trouble> {
        self.text(name).map(|text| text.len() as u32)
    }

    fn write(&mut self, _: &str, _: u32, _: &[u8]) -> Result<usize, Trouble> {
        Err(Trouble::Protected)
    }

    fn add(&mut self, _: &str, _: &[u8]) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn make(&mut self, _: &str, _: u32) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn replace(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn rename(&mut self, _: &str, _: &str) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        self.text(name).map(drop)
    }

    fn shorten(&mut self, _: &str, _: u32) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn make_folder(&mut self, _: &str) -> Result<(), Trouble> {
        Err(Trouble::Protected)
    }

    fn space(&mut self) -> Result<Space, Trouble> {
        Err(Trouble::NoCard)
    }
}

/// For the one in a cage.
impl oxiflipper_sandbox::Files for Memory {
    async fn list(&mut self, folder: &str, from: u32, each: &mut dyn FnMut(Entry<'_>) -> bool) -> Result<(), Trouble> {
        Files::list_from(self, folder, from, each)
    }

    async fn read(&mut self, name: &str, from: u32, into: &mut [u8]) -> Result<usize, Trouble> {
        Files::read(self, name, from, into)
    }

    async fn save(&mut self, _: &str, _: Over, pieces: &mut impl Pieces) -> Result<(), Trouble> {
        loop {
            match pieces.next().await {
                Piece::Bytes(_) => {}
                Piece::End => return Ok(()),
                Piece::Nobody => return Err(Trouble::Gone),
            }
        }
    }

    async fn size(&mut self, name: &str) -> Result<u32, Trouble> {
        Files::size(self, name)
    }

    async fn write(&mut self, name: &str, at: u32, bytes: &[u8]) -> Result<usize, Trouble> {
        Files::write(self, name, at, bytes)
    }

    async fn add(&mut self, name: &str, bytes: &[u8]) -> Result<(), Trouble> {
        Files::add(self, name, bytes)
    }

    async fn make(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        Files::make(self, name, size)
    }

    async fn replace(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        Files::replace(self, name, to)
    }

    async fn rename(&mut self, name: &str, to: &str) -> Result<(), Trouble> {
        Files::rename(self, name, to)
    }

    async fn delete(&mut self, name: &str) -> Result<(), Trouble> {
        Files::delete(self, name)
    }

    async fn add_from(&mut self, name: &str, from: &str, at: u32, most: u16) -> Result<u16, Trouble> {
        Files::add_from(self, name, from, at, most.into()).map(|count| count as u16)
    }

    async fn shorten(&mut self, name: &str, size: u32) -> Result<(), Trouble> {
        Files::shorten(self, name, size)
    }

    async fn make_folder(&mut self, name: &str) -> Result<(), Trouble> {
        Files::make_folder(self, name)
    }

    async fn space(&mut self) -> Result<Space, Trouble> {
        Files::space(self)
    }
}
