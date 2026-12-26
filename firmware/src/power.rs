// SPDX-License-Identifier: GPL-3.0-only

//! The battery and its charger, the 5 V of the header, and turning off. The rules are in `crates/services`.

use core::{
    future::pending,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use embassy_futures::select::select3;
use embassy_stm32::{i2c::Error, pac::GPIOA};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Instant, Timer};
use oxiflipper_design::Signal as Says;
use oxiflipper_header::{Do, Seen, State as Supply};
use oxiflipper_parts::charger::{self, ADDRESS, Change, MOST_CHARGE, STARTS_WITHIN, STATE, State};
use oxiflipper_services::{
    battery::{Alone, Answer, Cap, Empty, Limit, Low, Notice, Reading, Use},
    log::Level,
};

use crate::{
    bus::Bus,
    calendar, feedback, gauge,
    header::five_volts,
    held::{Count, Held},
    light, log, sleep,
};

/// What the person chose.
#[derive(Clone, Copy)]
pub struct Choice {
    /// Up to where the cable fills the battery.
    pub limit: Limit,
    /// Up to which voltage of the battery, in millivolts. A lower one is kinder to it, and leaves it less full.
    pub charge_up_to: u16,
    /// Turn off when nobody used it for this long, in milliseconds.
    pub off_after: Option<u64>,
}

static CHOICE: CriticalSectionMutex<Choice> =
    CriticalSectionMutex::new(Choice { limit: Limit::NONE, charge_up_to: MOST_CHARGE, off_after: None });
static NEWEST: Signal<CriticalSectionRawMutex, Option<(Reading, Use)>> = Signal::new();
static NOTICE: CriticalSectionMutex<Notice> = CriticalSectionMutex::new(Notice::None);
static ANSWER: Signal<CriticalSectionRawMutex, Answer> = Signal::new();
static IS_LOW: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static NO_CHARGING: Count = Count::new();
static IS_ENDING: AtomicBool = AtomicBool::new(false);
/// When a key was last pressed, in seconds since the start.
static USED: AtomicU32 = AtomicU32::new(0);
/// Somebody wants something, so the next look comes at once.
static ASKED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// How the battery is, and what it does, when that was read again since the last time. Inside is none when nobody knows.
pub fn news() -> Option<Option<(Reading, Use)>> {
    NEWEST.try_take()
}

/// Whether little was left, since the last time that somebody asked. It is said once, until a cable was there.
#[expect(dead_code, reason = "the screen that says it comes later")]
pub fn is_low() -> bool {
    IS_LOW.try_take().is_some()
}

/// What to show about an empty battery. While it counts down, it is up to date once a second.
#[expect(dead_code, reason = "the screen that says it comes later")]
pub fn notice() -> Notice {
    NOTICE.lock(|notice| *notice)
}

/// What the person says to that.
#[expect(dead_code, reason = "the screen that says it comes later")]
pub fn answer(answer: Answer) {
    ANSWER.signal(answer);
    ASKED.signal(());
}

#[expect(dead_code, reason = "the settings come later")]
pub fn choose(choice: Choice) {
    CHOICE.lock(|old| *old = choice);
    ASKED.signal(());
}

/// The battery does not charge until this is dropped. The charger is a source of noise for a radio.
#[expect(dead_code, reason = "no radio has a driver yet")]
pub fn pause_charging() -> Held {
    let held = NO_CHARGING.hold();
    ASKED.signal(());
    held
}

/// Somebody pressed a key.
pub fn used() {
    USED.store(Instant::now().as_secs() as u32, Relaxed);
}

/// Turns the device off. While a cable feeds it, that is when the cable leaves.
pub fn turn_off() {
    IS_ENDING.store(true, Relaxed);
    ASKED.signal(());
}

/// Whether it turns off, whoever asked for that.
pub fn is_ending() -> bool {
    IS_ENDING.load(Relaxed)
}

/// How often to try to start each part, as upstream does. After that something is broken.
const TRIES: usize = 2;

#[embassy_executor::task]
pub async fn run(bus: &'static Bus) {
    for _ in 0..TRIES {
        let Err(error) = start_charger(bus).await else { break };
        log::say!(Level::Error, "power", "the charger does not answer: {error:?}");
        Timer::after_secs(2).await;
    }
    let mut keeper = Keeper { has_gauge: start_gauge(bus).await, ..Keeper::default() };
    loop {
        if is_ending() {
            end(bus).await;
        }
        let known = keeper.look(bus).await.unwrap_or_else(|error| {
            log::say!(Level::Warning, "power", "the battery could not be read: {error:?}");
            None
        });
        light::battery(known.map(|(_, does)| does));
        NEWEST.signal(known);
        // The charger stops the 5 V by itself at a fault, so a look at them is only how soon the person hears of it. How
        // long it takes to do what it was told is Assumed: if it is longer, it is told again.
        let pause = match five_volts::state() {
            _ if keeper.is_unsure => 50,
            Supply::FromBattery => 500,
            _ if keeper.is_counting => 1000,
            _ => 2000,
        };
        select3(ASKED.wait(), five_volts::asked(), Timer::after_millis(pause)).await;
    }
}

async fn start_charger(bus: &Bus) -> Result<(), Error> {
    bus.write(ADDRESS, &charger::RESET).await?;
    for part in charger::START {
        change(bus, part).await?;
    }
    Ok(())
}

/// A gauge that does not know the battery says any number, so then the person sees none.
async fn start_gauge(bus: &Bus) -> bool {
    for left in (0..TRIES).rev() {
        let Err(fault) = gauge::start(bus).await else { return true };
        log::say!(Level::Error, "power", "the gauge is not ready: {fault:?}");
        if left != 0 {
            // Upstream found that it does not answer for as long as this after something went wrong.
            Timer::after_secs(4).await;
        }
    }
    false
}

async fn change(bus: &Bus, change: Change) -> Result<(), Error> {
    let [old] = bus.read(ADDRESS, change.register).await?;
    let new = change.over(old);
    if new == old { Ok(()) } else { bus.write(ADDRESS, &[change.register, new]).await }
}

async fn charger(bus: &Bus) -> Result<State, Error> {
    Ok(State::read(bus.read::<{ State::LENGTH }>(ADDRESS, STATE).await?))
}

#[derive(Default)]
struct Keeper {
    has_gauge: bool,
    cap: Cap,
    low: Low,
    empty: Empty,
    is_counting: bool,
    /// The charger was told something about the 5 V, or did not answer who wants them.
    is_unsure: bool,
    alone: Alone,
    /// What the charger last complained about.
    faults: Option<charger::Faults>,
}

impl Keeper {
    async fn look(&mut self, bus: &Bus) -> Result<Option<(Reading, Use)>, Error> {
        // Until it says something else, nobody knows how the 5 V are.
        self.is_unsure = !five_volts::is_done();
        let state = charger(bus).await.inspect_err(|_| {
            if self.is_unsure {
                five_volts::look(None);
            }
        })?;
        if self.faults != Some(state.faults) {
            self.tell_faults(state.faults);
        }
        self.is_unsure = self.supply(bus, &state).await?;
        let reading = if self.has_gauge { Some(gauge::read(bus, state).await?) } else { None };

        let choice = CHOICE.lock(|choice| *choice);
        let level = reading.map_or(0, |reading| reading.level);
        let may_charge = self.cap.may_charge(level, choice.limit, NO_CHARGING.is_held());
        change(bus, Change::charge_up_to(choice.charge_up_to)).await?;
        change(bus, Change::charge(may_charge)).await?;

        let has_cable = state.has_cable();
        let now = Instant::now().as_millis();
        let used = u64::from(USED.load(Relaxed)) * 1000;
        if self.alone.look(now, used, has_cable || sleep::has_work(), choice.off_after) {
            log::say!(Level::Info, "power", "nobody used it for a while");
            turn_off();
        }
        let Some(reading) = reading else { return Ok(None) };
        if self.low.look(reading.level, has_cable) {
            log::say!(Level::Warning, "power", "{} % are left", reading.level);
            feedback::play(Says::Attention.pattern());
            IS_LOW.signal(());
        }
        if has_cable {
            IS_LOW.reset();
        }
        if let Some(answer) = ANSWER.try_take() {
            self.empty.answer(answer, now);
        }
        let notice = self.empty.look(now, reading.is_empty, has_cable);
        match notice {
            Notice::None => {}
            Notice::Show(seconds) if !self.is_counting => {
                let voltage = reading.millivolts;
                log::say!(Level::Warning, "power", "empty at {voltage} mV, so it turns off in {seconds} s");
                feedback::play(Says::Attention.pattern());
            }
            Notice::Show(_) => {}
            Notice::TurnOff => turn_off(),
        }
        NOTICE.lock(|old| *old = notice);
        self.is_counting = notice != Notice::None;
        Ok(Some((reading, reading.in_use(may_charge))))
    }

    /// Turns the 5 V on or off, a step at a look. It says whether it did something, so whoever wants to know how that
    /// went looks again soon.
    async fn supply(&mut self, bus: &Bus, state: &State) -> Result<bool, Error> {
        if five_volts::is_done() {
            return Ok(false);
        }
        let before = five_volts::state();
        let told = five_volts::look(Some(Seen {
            feeds: state.has_five_volts,
            has_cable: state.has_cable(),
            has_fault: state.faults.five_volts(),
            millivolts: state.battery,
        }));
        match told {
            None => {}
            Some(Do::Stop) => change(bus, Change::five_volts(false)).await?,
            Some(Do::Feed) => {
                change(bus, Change::five_volts_limit(true)).await?;
                let fed = change(bus, Change::five_volts(true)).await;
                Timer::after_millis(STARTS_WITHIN).await;
                // Also when the other one failed: the higher limit is not for longer.
                change(bus, Change::five_volts_limit(false)).await.and(fed)?;
            }
        }
        let now = five_volts::state();
        if let Supply::Failed(why) = now
            && now != before
        {
            log::say!(Level::Error, "power", "no 5 V on the header: {why:?}");
        }
        Ok(told.is_some())
    }

    fn tell_faults(&mut self, faults: charger::Faults) {
        let names = [
            (faults.five_volts(), "the 5 V broke down"),
            (faults.battery(), "the battery has too high a voltage"),
            (faults.charging(), "charging failed"),
            (faults.temperature(), "the battery is too cold or too hot to charge"),
        ];
        for (_, name) in names.into_iter().filter(|(is_there, _)| *is_there) {
            log::say!(Level::Warning, "power", "the charger says: {name}");
        }
        self.faults = Some(faults);
    }
}

/// The last thing that runs. Only a cable keeps the device going after this, until the interface sees a key and starts it
/// again.
async fn end(bus: &Bus) {
    log::say!(Level::Info, "power", "turns off");
    calendar::turn_on_with_the_alarm();
    light::turn_off();
    feedback::say_goodbye();
    // Upstream found that the slow crystal stops when the 3.3 V of the header are off now, and with it the date.
    GPIOA.bsrr().write(|w| w.set_bs(3, true));
    // The lights fade meanwhile.
    Timer::after_millis(150).await;
    while let Err(error) = change(bus, Change::cut_off(true)).await {
        log::say!(Level::Error, "power", "the charger does not turn off: {error:?}");
        Timer::after_secs(1).await;
    }
    pending().await
}
