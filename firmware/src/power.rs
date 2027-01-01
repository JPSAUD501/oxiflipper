// SPDX-License-Identifier: GPL-3.0-only

//! The battery and its charger, the 5 V of the header, and the cut at the end. The rules are in `crates/services`, and
//! what comes before the cut in `platform/ending.rs`.

use core::{
    future::poll_fn,
    sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    task::Poll,
};

use embassy_futures::select::select3;
use embassy_stm32::pac::GPIOA;
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
    waitqueue::MultiWakerRegistration,
};
use embassy_time::{Instant, Timer};
use oxiflipper_header::{Do, Seen, State as Supply};
use oxiflipper_parts::charger::{self, ADDRESS, Change, MOST_CHARGE, STARTS_WITHIN, STATE, State};
use oxiflipper_services::{
    battery::{Alone, Answer, Cap, Empty, Limit, Low, Notice, Reading, Use},
    log::Level,
};

use crate::{
    bus::{Bus, Error},
    calendar, feedback,
    gauge::{self, Fault},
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

/// What is known about the power. It stays until something else is known, so any number can look at it.
#[derive(Clone, Copy)]
pub struct Known {
    /// None while the gauge does not answer, or does not know this battery.
    pub battery: Option<(Reading, Use)>,
    /// Why there is no `battery`, once that was looked at.
    pub trouble: Option<Trouble>,
    /// What the charger last complained about. Whoever reads that takes it from the charger.
    pub faults: Option<charger::Faults>,
    /// Power comes from outside. A charger that does not answer any more leaves it as it was.
    pub has_cable: bool,
    /// The charger answered when it was asked last.
    pub is_heard: bool,
    /// The person chose that it never charges to its end.
    pub is_limited: bool,
    /// Little was left, and no cable came since then.
    pub is_low: bool,
    /// What to show about an empty battery. While it counts down, it is up to date once a second.
    pub empty: Notice,
}

impl Known {
    /// Whether a computer may be there. A role that nobody sees only takes energy, and a cable that does nothing is of no
    /// use to anyone.
    fn may_have_cable(&self) -> bool {
        self.has_cable || !self.is_heard
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// The charger or the gauge does not answer.
    NoAnswer,
    /// Something else answers in the place of the gauge.
    IsNotTheGauge(u16),
    /// The gauge answers, and does not get to where it knows this battery.
    DoesNotLearn,
}

/// How many can wait for a cable: whoever has it, a session, and a job of each kind.
const WAITING: usize = 4;

struct Watched {
    known: Known,
    waiting: MultiWakerRegistration<WAITING>,
}

static KNOWN: CriticalSectionMutex<Watched> = CriticalSectionMutex::new(Watched {
    known: Known {
        battery: None,
        trouble: None,
        faults: None,
        has_cable: false,
        is_heard: true,
        is_limited: false,
        is_low: false,
        empty: Notice::None,
    },
    waiting: MultiWakerRegistration::new(),
});
static CHOICE: CriticalSectionMutex<Choice> =
    CriticalSectionMutex::new(Choice { limit: Limit::NONE, charge_up_to: MOST_CHARGE, off_after: None });
static ANSWER: Signal<CriticalSectionRawMutex, Answer> = Signal::new();
static NO_CHARGING: Count = Count::new();
/// The device should turn off.
static OFF: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// The charger was told to cut the battery off.
static IS_CUT: AtomicBool = AtomicBool::new(false);
/// When somebody last used the device, in seconds since the start.
static USED: AtomicU32 = AtomicU32::new(0);
/// Somebody wants something, so the next look comes at once.
static ASKED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

pub fn known() -> Known {
    KNOWN.lock(|state| state.known)
}

/// What is known is new right after this, for who shows it as it changes.
#[expect(dead_code, reason = "no test is opened yet")]
pub fn look_now() {
    ASKED.signal(());
}

fn learn(change: impl FnOnce(&mut Known)) {
    KNOWN.lock(|state| {
        let (had_cable, had_plug) = (state.known.has_cable, state.known.may_have_cable());
        change(&mut state.known);
        if (state.known.has_cable, state.known.may_have_cable()) != (had_cable, had_plug) {
            state.waiting.wake();
        }
    });
}

/// Waits until a cable is there, or until none is. The charger is only asked now and then, so this can come two seconds
/// late.
#[allow(dead_code, reason = "only the one who has the cable waits for it")]
pub async fn cable(is_there: bool) {
    poll_fn(|context| {
        KNOWN.lock(|state| {
            if state.known.has_cable == is_there {
                return Poll::Ready(());
            }
            state.waiting.register(context.waker());
            Poll::Pending
        })
    })
    .await;
}

/// Whether a cable may be in, as soon as that is not `known` any more.
pub async fn may_have_cable(known: Option<bool>) -> bool {
    poll_fn(|context| {
        KNOWN.lock(|state| {
            let may_have = state.known.may_have_cable();
            if Some(may_have) != known {
                return Poll::Ready(may_have);
            }
            state.waiting.register(context.waker());
            Poll::Pending
        })
    })
    .await
}

/// Has the charger asked at once, and not when its time comes.
pub fn look_again() {
    ASKED.signal(());
}

/// What the person says to an empty battery.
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
pub fn pause_charging() -> Held {
    let held = NO_CHARGING.hold();
    ASKED.signal(());
    held
}

/// Somebody used the device then: with a key, from a computer, or by waiting for what it does.
pub fn used(at: Instant) {
    USED.fetch_max(at.as_secs() as u32, Relaxed);
}

/// Asks to turn the device off. `platform/ending.rs` hears it, and calls [`cut`] when all else rests.
pub fn turn_off() {
    OFF.signal(());
}

/// Waits until somebody asked for that: the person, a battery that is empty, or the time that nobody used the device.
pub async fn wants_off() {
    OFF.wait().await;
}

/// Whether the battery is cut off, so that only a cable keeps the device on.
pub fn is_cut() -> bool {
    IS_CUT.load(Relaxed)
}

/// How often to try to start each part, as upstream does. After that something is broken.
const TRIES: usize = 2;

#[embassy_executor::task(name = "power")]
pub async fn run(bus: &'static Bus) {
    for _ in 0..TRIES {
        let Err(error) = start_charger(bus).await else { break };
        log::say!(Level::Error, "power", "the charger does not answer: {error:?}");
        Timer::after_secs(2).await;
    }
    let mut keeper = Keeper::default();
    // A gauge that has to learn the battery takes seconds, and the charger knows about the cable now.
    keeper.look(bus).await;
    keeper.gauge = Some(start_gauge(bus).await);
    loop {
        if is_cut() {
            return;
        }
        keeper.look(bus).await;
        // The charger stops the 5 V by itself at a fault, so a look at them is only how soon the person hears of it. How
        // long it takes to do what it was told is Assumed: if it is longer, it is told again.
        let pause = match five_volts::state() {
            _ if keeper.is_unsure => 50,
            // The battery takes over when the cable goes, and whoever they feed waits for that.
            Supply::FromBattery | Supply::FromCable => 500,
            _ if keeper.is_counting => 1000,
            _ => 2000,
        };
        select3(ASKED.wait(), five_volts::asked(), Timer::after_millis(pause)).await;
    }
}

async fn start_charger(bus: &Bus) -> Result<(), Error> {
    bus.write(ADDRESS, &charger::RESET).await?;
    change(bus, &charger::START).await
}

/// A gauge that does not know the battery says any number, so then the person sees none.
async fn start_gauge(bus: &Bus) -> Result<(), Trouble> {
    let mut trouble = Trouble::NoAnswer;
    for left in (0..TRIES).rev() {
        let Err(fault) = gauge::start(bus).await else { return Ok(()) };
        log::say!(Level::Error, "power", "the gauge is not ready: {fault:?}");
        trouble = match fault {
            Fault::Bus(_) => Trouble::NoAnswer,
            Fault::IsNot(number) => Trouble::IsNotTheGauge(number),
            Fault::Late(_) | Fault::Forgot => Trouble::DoesNotLearn,
        };
        if left != 0 {
            // Upstream found that it does not answer for as long as this after something went wrong.
            Timer::after_secs(4).await;
        }
    }
    Err(trouble)
}

/// One after another, and none after one that failed.
async fn change(bus: &Bus, changes: &[Change]) -> Result<(), Error> {
    for change in changes {
        let [old] = bus.read(ADDRESS, change.register).await?;
        let new = change.over(old);
        if new != old {
            bus.write(ADDRESS, &[change.register, new]).await?;
        }
    }
    Ok(())
}

/// Up to which voltage the cable fills the battery, in millivolts.
#[allow(dead_code, reason = "only a program asks")]
pub fn charges_up_to() -> u16 {
    CHOICE.lock(|choice| choice.charge_up_to)
}

/// What the charger says at this moment.
pub async fn charger(bus: &Bus) -> Result<State, Error> {
    Ok(State::read(bus.read::<{ State::LENGTH }>(ADDRESS, STATE).await?))
}

#[derive(Default)]
struct Keeper {
    /// None until it was started.
    gauge: Option<Result<(), Trouble>>,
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
    async fn look(&mut self, bus: &Bus) {
        let (battery, trouble) = match self.read(bus).await {
            Ok(battery) => (battery, self.gauge.and_then(Result::err)),
            Err(error) => {
                log::say!(Level::Warning, "power", "the battery could not be read: {error:?}");
                (None, Some(Trouble::NoAnswer))
            }
        };
        light::battery(battery.map(|(_, does)| does));
        learn(|known| (known.battery, known.trouble) = (battery, trouble));
    }

    async fn read(&mut self, bus: &Bus) -> Result<Option<(Reading, Use)>, Error> {
        // Until it says something else, nobody knows how the 5 V are.
        self.is_unsure = !five_volts::is_done();
        let state = charger(bus).await;
        learn(|known| known.is_heard = state.is_ok());
        let state = state.inspect_err(|_| {
            if self.is_unsure {
                five_volts::look(None, None);
            }
        })?;
        if self.faults != Some(state.faults) {
            self.tell_faults(state.faults);
        }
        let (has_cable, choice) = (state.has_cable(), CHOICE.lock(|choice| *choice));
        learn(|known| {
            known.faults = Some(state.faults);
            known.has_cable = has_cable;
            known.is_limited = choice.limit != Limit::NONE || choice.charge_up_to < MOST_CHARGE;
            if has_cable {
                // Also when the gauge does not answer any more.
                (known.is_low, known.empty) = (false, Notice::None);
            }
        });
        self.is_unsure = self.supply(bus, &state).await?;
        let reading = if self.gauge == Some(Ok(())) { Some(gauge::read(bus, state).await?) } else { None };

        let level = reading.map_or(0, |reading| reading.level);
        let may_charge = self.cap.may_charge(level, choice.limit, NO_CHARGING.is_held());
        change(bus, &[Change::charge_up_to(choice.charge_up_to), Change::charge(may_charge)]).await?;

        let now = Instant::now().as_millis();
        let used = u64::from(USED.load(Relaxed)) * 1000;
        if self.alone.look(now, used, has_cable || sleep::has_work(), choice.off_after) {
            log::say!(Level::Info, "power", "nobody used it for a while");
            turn_off();
        }
        let Some(reading) = reading else { return Ok(None) };
        if self.low.look(reading.level, has_cable) {
            log::say!(Level::Warning, "power", "{} % are left", reading.level);
            learn(|known| known.is_low = true);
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
            }
            Notice::Show(_) => {}
            Notice::TurnOff => turn_off(),
        }
        learn(|known| known.empty = notice);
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
        let seen = Seen {
            feeds: state.has_five_volts,
            has_cable: state.has_cable(),
            has_fault: state.faults.five_volts(),
            millivolts: state.battery,
        };
        let told = five_volts::look(Some(seen), state.cable);
        match told {
            None => {}
            Some(Do::Stop) => change(bus, &[Change::five_volts(false)]).await?,
            Some(Do::Feed) => {
                let fed = change(bus, &[Change::five_volts_limit(true), Change::five_volts(true)]).await;
                Timer::after_millis(STARTS_WITHIN).await;
                // Also when the other one failed: the higher limit is not for longer.
                change(bus, &[Change::five_volts_limit(false)]).await.and(fed)?;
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

/// Cuts the battery off. Only a cable keeps the device going after this, until the interface sees a key and starts it
/// again. It does not wait for [`run`], which may be teaching the gauge for seconds.
pub async fn cut(bus: &Bus) {
    IS_CUT.store(true, Relaxed);
    calendar::turn_on_with_the_alarm();
    light::turn_off();
    feedback::say_goodbye();
    // Upstream found that the slow crystal stops when the 3.3 V of the header are off now, and with it the date.
    GPIOA.bsrr().write(|w| w.set_bs(3, true));
    // The lights fade meanwhile.
    Timer::after_millis(150).await;
    while let Err(error) = change(bus, &[Change::cut_off(true)]).await {
        log::say!(Level::Error, "power", "the charger does not turn off: {error:?}");
        Timer::after_secs(1).await;
    }
}
