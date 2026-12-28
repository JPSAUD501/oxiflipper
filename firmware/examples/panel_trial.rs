// SPDX-License-Identifier: GPL-3.0-only

//! For whoever has a device in their hand and looks for what makes motion clean on its display. Something moves over the
//! picture, and the row at the bottom has one value of the display at a time. Up and Down go to the next value, and Left and
//! Right change it, which counts at once. OK takes the row away and brings it back, and Back gives the values of the
//! firmware back.
//!
//! In the row there is also how many pictures the last second had, and the longest time between two of them in
//! milliseconds.
//!
//! The scan is how often the controller goes over all rows. Only an ST7567A has commands for it, and nobody can ask the
//! controller what it is, so it takes a held OK to send them. To another controller they may be commands of its factory: when
//! the picture goes away, a restart of the device brings it back.

#![no_std]
#![no_main]
#![allow(dead_code, unfulfilled_lint_expectations, reason = "it takes the files of the firmware, and not all in them")]

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_stm32::{
    gpio::{Level, Output, Speed},
    interrupt,
    interrupt::InterruptExt,
    peripherals,
    spi::{Config, Spi},
    time::Hertz,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{
    Align, Area, Canvas, FRAME, Frame, HEIGHT, HOLD, Ink, Key, LINE, Line, Moment, Turn, WIDTH, Weight,
};
use oxiflipper_parts::{
    identity::{Panel, Voltages},
    keys::{BOUNCE, Contacts},
};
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
#[path = "../src/placed.rs"]
mod placed;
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

use board::Board;
use keys::Keys;
use shared::{DisplayAndCard, Shared};
use turns::Turns;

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
    let panel = board.identity.panel;
    display::start(board.display, &shared.display_and_card, panel);
    tasks.spawn(defmt::unwrap!(run(&shared.display_and_card, panel, board.keys)));
    loop {
        asm::wfi();
    }
}

/// How long after the last picture the next one is due, in milliseconds.
const PAUSES: [u32; 8] = [16, 25, FRAME, 40, 50, 66, 80, 100];
/// How often the controller goes over its rows in a second, in the order of its command.
const SCANS: [u32; 7] = [75, 110, 150, 190, 220, 250, 300];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pattern {
    /// Rows that go by, with a gap between two pages of them.
    Page,
    /// The dark bar of a list, which goes from row to row.
    Bar,
    /// A disc, whose edge shows what a dot leaves behind.
    Disc,
    /// Every other column is dark, and all of them go one dot further each time. Nothing asks more of a display.
    Comb,
}

impl Pattern {
    const ALL: [Self; 4] = [Self::Page, Self::Bar, Self::Disc, Self::Comb];

    const fn name(self) -> &'static str {
        match self {
            Self::Page => "Page",
            Self::Bar => "Bar",
            Self::Disc => "Disc",
            Self::Comb => "Comb",
        }
    }

    fn draw(self, canvas: &mut Canvas<'_>, now: u32, pause: u32) {
        /// How long it takes to go there, and to come back.
        const WAY: u32 = 900;
        let (width, height) = (canvas.width(), canvas.height());
        let along = {
            let at = now % (2 * WAY);
            let at = if at < WAY { at } else { 2 * WAY - at };
            // It begins and ends slowly, in 1024ths.
            let at = (at * 1024 / WAY) as i32;
            at * at / 1024 * (3 * 1024 - 2 * at) / 1024
        };
        match self {
            Self::Page => {
                let x = -along * width / 1024;
                for (page, first) in [(0, 1), (1, 6)] {
                    for row in 0..height / LINE {
                        let text = Line::from_format(format_args!("Row {} of a page", first + row));
                        let area = Area::new(x + page * width + 4, row * LINE, width - 8, LINE);
                        canvas.write_lines(text.as_str(), area, Align::Left, Weight::Regular);
                    }
                }
            }
            Self::Bar => {
                for row in 0..height / LINE {
                    let text = Line::from_format(format_args!("Row {} of a list", 1 + row));
                    let area = Area::new(4, row * LINE, width - 8, LINE);
                    canvas.write_lines(text.as_str(), area, Align::Left, Weight::Regular);
                }
                let y = along * (height - LINE) / 1024;
                canvas.fill(Area::new(0, y, width, LINE), Ink::Flip);
            }
            Self::Disc => {
                const RADIUS: i32 = 9;
                let x = RADIUS + along * (width - 2 * RADIUS - 1) / 1024;
                canvas.disc(x, height / 2, RADIUS, Ink::Dark);
            }
            Self::Comb => {
                let first = (now / pause % 2) as i32;
                (first..width).step_by(2).for_each(|x| canvas.fill(Area::new(x, 0, 1, height), Ink::Dark));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Value {
    Pattern,
    Pause,
    Contrast,
    Ratio,
    Bias,
    Scan,
}

impl Value {
    const ALL: [Self; 6] = [Self::Pattern, Self::Pause, Self::Contrast, Self::Ratio, Self::Bias, Self::Scan];
}

struct Trial {
    panel: Panel,
    /// In the order of [`Value::ALL`].
    shown: usize,
    pattern: usize,
    pause: usize,
    voltages: Voltages,
    scan: usize,
    /// What the controller was told.
    scans: usize,
    has_row: bool,
}

/// The next place, or the one before, and around at the end.
fn turn(place: usize, count: usize, steps: i32) -> usize {
    (place as i32 + steps).rem_euclid(count as i32) as usize
}

impl Trial {
    fn new(panel: Panel) -> Self {
        let pause = PAUSES.iter().position(|pause| *pause == FRAME).unwrap_or(0);
        Self { panel, shown: 0, pattern: 0, pause, voltages: panel.voltages(0), scan: 0, scans: 0, has_row: true }
    }

    fn change(&mut self, steps: i32) {
        let near = |now: u8, most: u8| (i32::from(now) + steps).clamp(0, most.into()) as u8;
        match Value::ALL[self.shown] {
            Value::Pattern => self.pattern = turn(self.pattern, Pattern::ALL.len(), steps),
            Value::Pause => self.pause = turn(self.pause, PAUSES.len(), steps),
            Value::Contrast => self.voltages.contrast = near(self.voltages.contrast, Voltages::MOST),
            Value::Ratio => self.voltages.ratio = near(self.voltages.ratio, 7),
            Value::Bias => self.voltages.is_bias_seventh = !self.voltages.is_bias_seventh,
            Value::Scan => self.scan = turn(self.scan, SCANS.len(), steps),
        }
        display::try_voltages(Some(self.voltages));
    }

    fn say(&self) -> Line {
        let Voltages { contrast, ratio, is_bias_seventh } = self.voltages;
        match Value::ALL[self.shown] {
            Value::Pattern => Line::from_format(format_args!("{}", Pattern::ALL[self.pattern].name())),
            Value::Pause => Line::from_format(format_args!("Every {} ms", PAUSES[self.pause])),
            Value::Contrast => Line::from_format(format_args!("Contrast {contrast}")),
            Value::Ratio => Line::from_format(format_args!("Ratio {ratio}")),
            Value::Bias => Line::from_format(format_args!("Bias 1/{}", if is_bias_seventh { 7 } else { 9 })),
            Value::Scan if self.scan == self.scans => Line::from_format(format_args!("Scan {} Hz", SCANS[self.scan])),
            Value::Scan => Line::from_format(format_args!("{} Hz? Hold OK", SCANS[self.scan])),
        }
    }

    fn draw(&self, now: u32, pictures: Pictures) -> Frame {
        let mut frame = Frame::new();
        let mut canvas = Canvas::new(&mut frame, Turn::Landscape, Moment { now, ..Moment::default() });
        let mut rest = canvas.area();
        let row = if self.has_row { rest.take_bottom(LINE + 1) } else { Area::new(0, 0, 0, 0) };
        Pattern::ALL[self.pattern].draw(&mut canvas.part(rest), now, PAUSES[self.pause]);
        if self.has_row {
            canvas.rule(row.y);
            let (value, count) =
                (self.say(), Line::from_format(format_args!("{}/s {}", pictures.count, pictures.longest)));
            let area = Area::new(1, row.y + 1, WIDTH as i32 - 2, HEIGHT as i32 - row.y - 1);
            canvas.write_lines(value.as_str(), area, Align::Left, Weight::Regular);
            canvas.write_lines(count.as_str(), area, Align::Right, Weight::Regular);
        }
        frame
    }
}

/// What a second had of them.
#[derive(Clone, Copy, Default)]
struct Pictures {
    count: u32,
    /// The longest time from one to the next, in milliseconds.
    longest: u32,
}

#[embassy_executor::task]
async fn run(bus: &'static Turns<DisplayAndCard>, panel: Panel, wires: keys::Wires) {
    let mut trial = Trial::new(panel);
    let (keys, mut contacts) = (Keys::new(wires), Contacts::default());
    light::wish(light::Wish { is_display_lit: true, ..light::Wish::default() });
    let mut ok_down = None::<Instant>;
    let start = Instant::now();
    let (mut look, mut due, mut last) = (start, start, start);
    let (mut counted, mut now_counting, mut since) = (Pictures::default(), Pictures::default(), start);
    loop {
        Timer::at(look.min(due)).await;
        let now = Instant::now();
        if now >= look {
            look = now + Duration::from_millis(BOUNCE.into());
            match contacts.read(keys.closed()) {
                Some((Key::Up, true)) => trial.shown = turn(trial.shown, Value::ALL.len(), -1),
                Some((Key::Down, true)) => trial.shown = turn(trial.shown, Value::ALL.len(), 1),
                Some((key @ (Key::Left | Key::Right), true)) => {
                    trial.change(if key == Key::Left { -1 } else { 1 });
                    if trial.scans != 0 && Value::ALL[trial.shown] == Value::Bias {
                        scan(bus, trial.scans, trial.voltages).await;
                    }
                }
                Some((Key::Ok, true)) => ok_down = Some(now),
                Some((Key::Ok, false)) => trial.has_row ^= ok_down.take().is_some(),
                Some((Key::Back, true)) => {
                    if trial.scans != 0 {
                        scan(bus, 0, trial.voltages).await;
                    }
                    trial = Trial::new(panel);
                    display::try_voltages(None);
                }
                _ => {}
            }
            let is_held = ok_down.is_some_and(|since| now >= since + Duration::from_millis(HOLD.into()));
            if is_held && Value::ALL[trial.shown] == Value::Scan {
                ok_down = None;
                scan(bus, trial.scan, trial.voltages).await;
                trial.scans = trial.scan;
            }
        }
        if now >= due {
            display::is_free().await;
            let now = Instant::now();
            display::show(&trial.draw(now.as_millis() as u32, counted)).await;
            let pause = Duration::from_millis(PAUSES[trial.pause].into());
            due = if now < due + pause { due + pause } else { now + pause };
            now_counting.count += 1;
            now_counting.longest = now_counting.longest.max((now - last).as_millis() as u32);
            last = now;
            if now >= since + Duration::from_secs(1) {
                (counted, now_counting, since) = (now_counting, Pictures::default(), now);
            }
        }
    }
}

/// Tells an ST7567A how often to go over its rows. The numbers are from its datasheet, version 1.1.
async fn scan(bus: &Turns<DisplayAndCard>, scan: usize, voltages: Voltages) {
    /// The rest is only heard between these two.
    const MORE: u8 = 0xff;
    const NO_MORE: u8 = 0xfe;
    /// The mode in which it takes the three values after these from here, and the usual one, which has none of them.
    const OURS: u8 = 0x72;
    const USUAL: u8 = 0x70;
    const ROWS_65: u8 = 0xd4;
    /// 1/9, or 1/7 with the last bit.
    const BIAS: u8 = 0x90;
    const SCAN: u8 = 0x98;
    let ours = [MORE, OURS, NO_MORE, ROWS_65, BIAS | u8::from(voltages.is_bias_seventh), SCAN | scan as u8];
    let bytes: &[u8] = if scan == 0 { &[MORE, USUAL, NO_MORE] } else { &ours };

    let mut turn = bus.take().await;
    let bus = &mut *turn;
    // SAFETY: the display only moves this pin while it has the bus, and that is taken here.
    let command = Output::new(unsafe { peripherals::PB1::steal() }, Level::Low, Speed::Low);
    let mut config = Config::default();
    config.frequency = Hertz::mhz(4);
    let mut spi =
        Spi::new_blocking_txonly(bus.spi.reborrow(), bus.spi_clock.reborrow(), bus.spi_out.reborrow(), config);
    bus.display.set_low();
    let sent = spi.blocking_write(bytes);
    bus.display.set_high();
    // The pin stays as it is.
    core::mem::forget(command);
    defmt::unwrap!(sent);
}
