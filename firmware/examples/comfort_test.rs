// SPDX-License-Identifier: GPL-3.0-only

//! Has the light, the display, the motor and the speaker follow what the person chose, and plays tones, samples and what
//! a radio heard. It reads back what the light and the motor were told, and what the speaker gave is for
//! scripts/comfort-test/run.py, which runs this in the emulator and says whether all of it was right.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use core::sync::atomic::AtomicU16;

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::select::select;
use embassy_stm32::{interrupt, interrupt::InterruptExt, pac};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{Color, Frame, Light, Pattern, Signal};
use oxiflipper_kit::{Note, Pitch, SAMPLES, Sound as _};
use oxiflipper_parts::{
    engine::{self, Program},
    identity::Panel,
    light::{ADDRESS, mix},
};
use oxiflipper_ports::{Backlight as _, Person as _};
use oxiflipper_services::{
    colors::{Look, ORANGE},
    glow,
};
use oxiflipper_signal::Pulse;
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
#[path = "../src/clock.rs"]
mod clock;
#[path = "../src/display.rs"]
mod display;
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
#[path = "../src/platform"]
mod platform {
    pub mod comfort;
}
#[path = "../src/ports"]
mod ports {
    pub mod backlight;
    pub mod person;
}
#[path = "../src/placed.rs"]
mod placed;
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
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
mod turns;
#[path = "../src/urgent.rs"]
mod urgent;
#[path = "../src/usb.rs"]
mod usb;
#[path = "../src/voice.rs"]
mod voice;
#[path = "../src/watch.rs"]
mod watch;

use board::Board;
use feedback::Touch;
use platform::comfort::{Comfort, apply};
use report::Findings;
use shared::{Shared, Speaker};
use speaker::{Hears, Parts};
use turns::Turns;
use voice::{PLACES, Voice};

/// In the place of the wire of the three LEDs, which nobody can read back: what was sent there last.
mod strip {
    use embassy_sync::blocking_mutex::CriticalSectionMutex;
    use oxiflipper_services::colors::{LIGHTS, Rgb};

    use crate::{shared::Motor, turns::Turns};

    pub static SENT: CriticalSectionMutex<Option<[Rgb; LIGHTS]>> = CriticalSectionMutex::new(None);

    pub async fn send(_: &Turns<Motor>, lights: [Rgb; LIGHTS]) -> bool {
        SENT.lock(|sent| *sent = Some(lights));
        true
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
    let board = Board::take();
    calendar::start(board.services.clock, board.services.saved);
    let shared: &Shared = defmt::unwrap!(cortex_m::singleton!(: Shared = board.shared));
    interrupt::LCD.set_priority(interrupts::TASKS);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(light::run(&shared.bus, &shared.motor)));
    tasks.spawn(defmt::unwrap!(feedback::run(&shared.motor, &shared.speaker)));
    tasks.spawn(defmt::unwrap!(try_all(shared, board.display, board.identity.panel)));
    loop {
        asm::wfi();
    }
}

#[embassy_executor::task]
async fn try_all(shared: &'static Shared, wires: display::Wires, panel: Panel) {
    let mut found = Findings;
    see(shared, &mut found).await;
    darken(shared, wires, panel, &mut found).await;
    feel(shared, &mut found).await;
    color(shared, &mut found).await;
    apply(&Comfort::default());
    hear_app(&shared.speaker, &mut found).await;
    hear_radio(&shared.speaker).await;
    found.is("the speaker is free again", shared.speaker.try_take().is_some());
    found.end();
}

/// Long enough for the light to get anywhere.
const SETTLED: Duration = Duration::from_millis(300);

/// Long enough for what was shown before to have stayed as long as it has to, and for the part to learn the next.
const SEEN: Duration = Duration::from_millis(150);

/// Whether the engines of the part have this pattern, with so much of its color in percent, and are at it.
async fn says(shared: &Shared, pattern: Pattern, strength: u16) -> bool {
    let [mode] = defmt::unwrap!(shared.bus.read(ADDRESS, 0x01).await);
    let [by] = defmt::unwrap!(shared.bus.read(ADDRESS, 0x70).await);
    let mut is_right = [[0x01, mode], [0x70, by]] == [engine::READY, engine::BY_ENGINE];
    for (engine, part) in (0..).zip(mix(pattern.color)) {
        let program = Program::of(pattern.light, (u16::from(part) * strength / 100) as u8).unwrap_or(Program::DARK);
        let ([register, commands @ ..], length) = program.bytes(engine);
        let there: [u8; 32] = defmt::unwrap!(shared.bus.read(ADDRESS, register).await);
        is_right &= there[..length - 1] == commands[..length - 1];
    }
    is_right
}

async fn display(shared: &Shared) -> u32 {
    let [display] = defmt::unwrap!(shared.bus.read(ADDRESS, 0x0e).await);
    u32::from(display)
}

/// Red, green, blue and the display, as the part has them.
async fn lights(shared: &Shared) -> [u8; 4] {
    let [blue, green, red] = defmt::unwrap!(shared.bus.read(ADDRESS, 0x02).await);
    let [display] = defmt::unwrap!(shared.bus.read(ADDRESS, 0x0e).await);
    [red, green, blue, display]
}

fn number(lights: [u8; 4]) -> u32 {
    u32::from_be_bytes(lights)
}

fn is_vibrating() -> bool {
    pac::GPIOA.odr().read().odr(8) == pac::gpio::vals::Odr::High
}

fn dimmer() -> Comfort {
    Comfort { likes: glow::Comfort { display: 50, status: 40, ..glow::Comfort::MOST }, ..Comfort::default() }
}

async fn see(shared: &Shared, found: &mut Findings) {
    apply(&Comfort::default());
    let green = Pattern { color: Color::Green, light: Light::Steady, vibration: &[], tones: &[], insists: false };
    light::wish(light::Wish::of(Some((green, 0)), true));
    Timer::after(SETTLED).await;
    found.is("the light at the start", says(shared, green, 100).await);
    found.check("and the display", display(shared).await, 255);
    apply(&dimmer());
    Timer::after(SETTLED).await;
    found.is("the light dimmed", says(shared, green, 40).await);
    found.check("and the display too", display(shared).await, 127);

    let person = ports::person::Person::new();
    person.signal(Signal::Done);
    Timer::after_millis(50).await;
    found.is("a job vibrates", is_vibrating());
    person.signal(Signal::Failed);
    Timer::after(SEEN).await;
    found.is("a job says it over the screen", says(shared, Signal::Failed.pattern(), 40).await);
    person.quiet();
    Timer::after(SEEN).await;
    found.is("and all is quiet when it says no more", !is_vibrating());
    found.is("with the light of the screen", says(shared, green, 40).await);
    person.signal(Signal::Done);
    Timer::after_millis(500).await;
    let is_said = says(shared, Signal::Done.pattern(), 40).await;
    Timer::after_millis(300).await;
    found.is("what is over gives the light back", is_said && says(shared, green, 40).await);
    let still = held::keep_still();
    person.signal(Signal::Failed);
    Timer::after_millis(30).await;
    let is_quiet = !is_vibrating() && shared.speaker.try_take().is_some();
    drop(still);
    Timer::after_millis(30).await;
    found.is("it is still while a radio needs that, and says it after", is_quiet && is_vibrating());
    drop(person);

    // It comes and goes before anybody could see it, and stays long enough all the same.
    Timer::after(SETTLED).await;
    let red = Pattern { color: Color::Red, ..green };
    light::wish(light::Wish::of(Some((red, 0)), true));
    light::wish(light::Wish::of(Some((green, 0)), true));
    Timer::after_millis(80).await;
    found.is("a color that was only there for a moment", says(shared, red, 40).await);
    Timer::after_millis(60).await;
    found.is("and the one after it", says(shared, green, 40).await);

    light::lend(glow::Guest { color: Some([9, 8, 7].into()), display: Some(10), is_alone: true });
    Timer::after(SETTLED).await;
    found.check("a test has both lights to itself", number(lights(shared).await), number([9, 8, 7, 10]));
    light::lend(light::NO_GUEST);
    Timer::after(SETTLED).await;
    found.is("and gives them back", says(shared, green, 40).await && display(shared).await == 127);
}

/// What the display was told goes nowhere from where it could be read, so this is about when it is told.
async fn darken(shared: &Shared, wires: display::Wires, panel: Panel, found: &mut Findings) {
    let bus = &shared.display_and_card;
    let mut display = defmt::unwrap!(display::Display::start(wires, bus, panel).await);
    let start = display.is_behind();
    apply(&Comfort { contrast: 3, ..dimmer() });
    let changed = display.is_behind();
    defmt::unwrap!(display.adjust(bus.take().await));
    found.is("another contrast without a picture", !start && changed && !display.is_behind());
    apply(&dimmer());
    let changed = display.is_behind();
    defmt::unwrap!(display.show(bus.take().await, &Frame::new()));
    found.is("and the one before with a picture", changed && !display.is_behind());
}

async fn feel(shared: &Shared, found: &mut Findings) {
    let keys = Touch { milliseconds: 30, when_pressed: true, when_let_go: false };
    feedback::key(true);
    Timer::after_millis(10).await;
    let is_felt_at_first = is_vibrating();
    apply(&Comfort { keys, ..dimmer() });
    feedback::key(true);
    Timer::after_millis(10).await;
    let is_felt = is_vibrating();
    Timer::after_millis(50).await;
    found.is("a key is felt once that is chosen", !is_felt_at_first && is_felt && !is_vibrating());
    feedback::key(false);
    Timer::after_millis(10).await;
    found.is("and not when it is let go", !is_vibrating());

    apply(&Comfort { is_silent: true, keys, ..dimmer() });
    feedback::play(Signal::Done.pattern());
    feedback::key(true);
    Timer::after_millis(20).await;
    let is_quiet = !is_vibrating() && shared.speaker.try_take().is_some();
    found.is("a silent device neither vibrates nor sounds", is_quiet);
}

async fn color(shared: &Shared, found: &mut Findings) {
    let look = Look::Still([ORANGE, [0, 0, 255].into(), [255, 255, 255].into()]);
    apply(&Comfort { colors: Some(look), ..dimmer() });
    Timer::after(SETTLED).await;
    let sent = || strip::SENT.lock(|sent| *sent);
    let dimmed = look.shown(0, 127);
    found.is("the three LEDs show what was chosen", sent() == Some(dimmed));
    found.check("in the place of the white one", display(shared).await, 0);
    feedback::play(Signal::Done.pattern());
    Timer::after_millis(20).await;
    found.is("and their wire does not vibrate", !is_vibrating());
    feedback::hush();

    let backlight = ports::backlight::Backlight::new();
    backlight.show([[255, 0, 0]; 3]);
    Timer::after(SETTLED).await;
    found.is("a job shows others", sent() == Some([[127, 0, 0].into(); 3]));
    drop(backlight);
    Timer::after(SETTLED).await;
    found.is("which are gone with it", sent() == Some(dimmed));
}

/// The sample that makes a pulse this wide, where `half` is that of silence.
fn sample(width: i32, half: i32) -> i16 {
    let height = (width * (1 << 15) + half - 1) / half;
    (height - (1 << 15)) as i16
}

/// The tones and the two streams that run.py waits for.
async fn hear_app(speaker: &Turns<Speaker>, found: &mut Findings) {
    let person = ports::person::Person::new();
    person.signal(Signal::Done);
    Timer::after_millis(400).await;

    let voice = Voice::new();
    let memory = [const { AtomicU16::new(0) }; PLACES];
    let app = async {
        let mut sound = &voice;
        found.check("nothing plays before the app is on", sound.play(&[Note::held(Pitch::hertz(100))]) as u32, 0);
        voice.set_on(true);
        sound.play(&[Note::new(Pitch::hertz(440), 100), Note::rest(50), Note::new(Pitch::hertz(880), 100)]);
        Timer::after_millis(20).await;
        // One more that comes in time, while the firmware wants the speaker too.
        sound.add(&[Note::new(Pitch::hertz(1760), 50)]);
        person.signal(Signal::Done);
        Timer::after_millis(400).await;

        found.is("a stream begins", sound.stream(16_000));
        feed(&voice, 3000, 1000, None).await;
        found.is("and another one", sound.stream(8_000));
        feed(&voice, 3000, 1333, Some(3)).await;
        found.is("and no stream at a rate that is none", !sound.stream(200));
    };
    select(app, voice.run(speaker, &memory)).await;
}

/// Samples whose pulses are wider than silence by 1 to 900 beats, again and again. `late` is before which piece the app
/// takes longer than all that waits.
async fn feed(voice: &Voice, count: usize, half: i32, late: Option<usize>) {
    let mut piece = [0; SAMPLES];
    for at in 0..=count / SAMPLES {
        let number = voice.hungry().await;
        if late == Some(at) {
            Timer::after_millis(500).await;
        }
        let start = at * SAMPLES;
        for (place, index) in piece.iter_mut().zip(start..) {
            *place = sample(half + 1 + (index % 900) as i32, half);
        }
        voice.feed(number, &piece[..SAMPLES.min(count - start)]);
    }
    Timer::after_millis(400).await;
}

/// A signal as it comes, 0.5 ms high and 1 ms low, a hundred times.
async fn hear_radio(speaker: &Turns<Speaker>) {
    let memory = [const { AtomicU16::new(0) }; 512];
    let mut turn = speaker.take().await;
    let parts = &mut *turn;
    let mut pin = parts.pin.lend();
    let hears = Hears::new(Parts { timer: parts.timer.reborrow(), pin: pin.pin(), dma: parts.dma.reborrow() }, &memory);
    let start = Instant::now();
    let mut over = 0;
    for pulse in [Pulse::high(500), Pulse::low(1000)].into_iter().cycle().take(200) {
        over += u64::from(pulse.length());
        select(hears.tend(), Timer::at(start + Duration::from_micros(over))).await;
        hears.hear(pulse);
    }
    select(hears.tend(), Timer::after_millis(20)).await;
}
