// SPDX-License-Identifier: GPL-3.0-only

//! The date, the registers that are kept with it while the device is off, and the alarm, which also turns the device on.

use core::{
    convert::Infallible,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use embassy_futures::select::{Either, select};
use embassy_stm32::{
    Peri, interrupt,
    interrupt::InterruptExt,
    pac::{
        EXTI, PWR, RCC, RTC,
        rtc::{
            regs::{Alrmr, Dr, Tr},
            vals::{AlarmType, AlrmrMsk, Fmt, Key, Osel, Pol},
        },
    },
    peripherals,
};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Instant, Timer};
use oxiflipper_design::Signal as Says;
use oxiflipper_rescue::Notes;
use oxiflipper_services::{
    alarm::{Alarm, Alarms, Bell, COUNT, Days},
    calendar::{DAY, Registers, Stamp, at, digits, number, seconds},
    kept::{System, register, repair},
    log::Level,
};

use crate::{
    clock::{self, Saved},
    feedback, light, log,
};

/// The line that wakes the chip when the alarm rings.
const LINE: usize = 17;

/// The chip slept, and the copy of the date that a program reads is from before that.
static IS_STALE: AtomicBool = AtomicBool::new(false);
static RANG_OR_CHANGED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// For the app that is open.
static SET: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static STATE: CriticalSectionMutex<State> = CriticalSectionMutex::new(State {
    alarms: Alarms::new([None; COUNT], 0),
    bell: Bell::Quiet,
    rang: Alarm { hour: 0, minute: 0, days: Days::NONE, is_on: false },
    armed: None,
});

struct State {
    alarms: Alarms,
    bell: Bell,
    /// The one that rang last. It says nothing before the first.
    rang: Alarm,
    /// What the chip was last told to ring for, unless the date changed since then.
    armed: Option<Option<(u32, Alarm)>>,
}

/// Lets a program read and write all of it. The clocks do not have to be set.
pub fn open() {
    RCC.apb1enr1().modify(|w| w.set_rtcapben(true));
    // A first write needs the clock of the bus to have come.
    while !RCC.apb1enr1().read().rtcapben() {}
    PWR.cr1().modify(|w| w.set_dbp(true));
    while !PWR.cr1().read().dbp() {}
}

/// One of the registers that are kept.
pub fn kept(register: usize) -> u32 {
    RTC.bkpr(register).read().0
}

pub fn keep(register: usize, value: u32) {
    RTC.bkpr(register).write(|w| w.0 = value);
}

pub fn system() -> System {
    System(kept(register::SYSTEM))
}

pub fn keep_system(system: System) {
    keep(register::SYSTEM, system.0);
}

/// Every setting that is kept with the date is as on a new device, and no alarm turns this one on. The date stays, and so
/// does what the resident part counts of the starts of this firmware.
pub fn forget() {
    set_alarms([None; COUNT]);
    arm(moment(), None);
    // A header that means nothing asks for all of them.
    let new = repair(0).into_iter().flatten().enumerate();
    new.filter(|(register, _)| *register != Notes::WORD).for_each(|(register, value)| keep(register, value));
}

/// `saved` is what was there before the slow crystal had to start from nothing.
pub fn start(_clock: Peri<'static, peripherals::RTC>, saved: Option<Saved>) {
    open();
    if saved.is_some() {
        log::say!(Level::Error, "date", "the slow crystal had stopped, so the date is late");
    }
    if !clock::is_exact() {
        log::say!(Level::Error, "date", "the slow crystal does not start, so the clock is not exact");
        light::say(Some(Says::Failed.pattern()));
    }
    for (register, value) in saved.iter().flat_map(|saved| saved.kept.iter().enumerate()) {
        keep(register, *value);
    }
    if let Some(registers) = repair(kept(register::HEADER)) {
        log::say!(Level::Warning, "date", "what was kept means nothing, so all of it starts anew");
        registers.iter().enumerate().for_each(|(register, value)| keep(register, *value));
    }
    // Upstream leaves the address of a message here when it crashes, and shows what is there after the start.
    keep(register::FAULT, 0);

    let rate = RTC.prer().read();
    let is_fresh = RTC.cr().read().fmt() != Fmt::TwentyFourHour || (rate.prediv_a(), rate.prediv_s()) != beats();
    let saved = saved.and_then(|saved| Registers { time: saved.time, date: saved.date }.stamp());
    if is_fresh || saved.is_some() {
        put(saved);
    }
    unlocked(|| {
        RTC.cr().modify(|w| {
            w.set_osel(Osel::Disabled);
            // Upstream waits forever for a copy of the date that this keeps from coming.
            w.set_bypshad(false);
        });
    });
    // The crystal had to start, or the chip was reset: the copy may not be there yet.
    IS_STALE.store(true, Relaxed);
    let now = moment();

    let alarm = RTC.alrmr(0).read();
    let alarm = Alarm {
        hour: digits_of(alarm.ht(), alarm.hu()),
        minute: digits_of(alarm.mnt(), alarm.mnu()),
        // The only one that upstream has rings every day.
        days: Days::ALL,
        is_on: RTC.cr().read().alre(0),
    };
    let first = alarm.is_on && alarm.hour < 24 && alarm.minute < 60;
    let is_due = first && RTC.isr().read().alrf(0) && {
        /// It turned the device on, or rang while it started.
        const JUST_NOW: u32 = 5 * 60;
        let today = u32::from(alarm.hour) * 3600 + u32::from(alarm.minute) * 60;
        (now % DAY + DAY - today) % DAY < JUST_NOW
    };
    STATE.lock(|state| {
        let mut list = [None; COUNT];
        list[0] = first.then_some(alarm);
        *state = State {
            alarms: Alarms::new(list, now),
            bell: if is_due { Bell::ring(millis()) } else { Bell::Quiet },
            rang: alarm,
            armed: None,
        };
    });

    EXTI.rtsr(0).modify(|w| w.set_line(LINE, true));
    cortex_m::interrupt::free(|_| EXTI.cpu(0).imr(0).modify(|w| w.set_line(LINE, true)));
    // SAFETY: its handler is below, and shares nothing with the rest.
    unsafe { interrupt::RTC_ALARM.enable() };
}

const fn digits_of(tens: u8, ones: u8) -> u8 {
    number((tens as u32) << 4 | ones as u32)
}

/// How the beats of a second are divided, less one each: 32,768 of the crystal, or 32,000 without it.
fn beats() -> (u8, u16) {
    (127, if clock::is_exact() { 255 } else { 249 })
}

/// Called right after a deep sleep, with the interrupts off.
pub fn slept() {
    IS_STALE.store(true, Relaxed);
}

fn unlocked<R>(act: impl FnOnce() -> R) -> R {
    cortex_m::interrupt::free(|_| {
        RTC.wpr().write(|w| w.set_key(Key::Deactivate1));
        RTC.wpr().write(|w| w.set_key(Key::Deactivate2));
        let result = act();
        RTC.wpr().write(|w| w.set_key(Key::Activate));
        result
    })
}

/// The date and the time of day.
pub fn now() -> Stamp {
    if IS_STALE.swap(false, Relaxed) {
        // A new copy takes two beats of the crystal at most, about 60 µs.
        unlocked(|| RTC.isr().modify(|w| w.set_rsf(false)));
        while !RTC.isr().read().rsf() {}
    }
    // Reading the time holds the date until that is read too.
    let registers = cortex_m::interrupt::free(|_| Registers { time: RTC.tr().read().0, date: RTC.dr().read().0 });
    registers.stamp().unwrap_or(at(0))
}

fn moment() -> u32 {
    seconds(now()).unwrap_or_default()
}

/// Changes the date, and says whether the chip can. It knows the years from 2000 to 2099.
#[allow(dead_code, reason = "only a program sets it yet")]
pub fn set(stamp: Stamp) -> bool {
    let Some(moment) = seconds(stamp) else { return false };
    put(Some(stamp));
    STATE.lock(|state| {
        state.alarms.moved(moment);
        state.armed = None;
    });
    RANG_OR_CHANGED.signal(());
    SET.signal(());
    true
}

/// Does this each time that somebody sets the clock from here on.
pub async fn when_set(act: impl Fn()) -> Infallible {
    SET.reset();
    loop {
        SET.wait().await;
        act();
    }
}

fn put(stamp: Option<Stamp>) {
    unlocked(|| RTC.isr().modify(|w| w.set_init(true)));
    // Two beats of the crystal at most, too long to keep the interrupts off.
    while !RTC.isr().read().initf() {}
    let beats = beats();
    unlocked(|| {
        // The first of these divides by less, and the chip wants two writes.
        RTC.prer().modify(|w| w.set_prediv_s(beats.1));
        RTC.prer().modify(|w| w.set_prediv_a(beats.0));
        RTC.cr().modify(|w| w.set_fmt(Fmt::TwentyFourHour));
        if let Some(registers) = stamp.and_then(Registers::from_stamp) {
            RTC.tr().write_value(Tr(registers.time));
            RTC.dr().write_value(Dr(registers.date));
        }
        RTC.isr().modify(|w| w.set_init(false));
    });
    IS_STALE.store(true, Relaxed);
}

/// Has the chip ring at this moment, also with the device off.
fn arm(now: u32, next: Option<(u32, Alarm)>) {
    unlocked(|| RTC.cr().modify(|w| w.set_alre(0, false)));
    while !RTC.isr().read().alrwf(0) {}
    unlocked(|| {
        // What rang before was heard already.
        RTC.isr().modify(|w| w.set_alrf(0, false));
        let Some((moment, alarm)) = next else { return };
        let stamp = at(moment);
        let is_soon = moment - now <= DAY;
        let mut register = Alrmr(digits(alarm.hour) << 16 | digits(alarm.minute) << 8 | digits(stamp.day) << 24);
        // Without the date it is an alarm as upstream has it, so that one goes on with it. With it, the device does not
        // turn on days too early.
        register.set_msk4(if is_soon { AlrmrMsk::NotMatch } else { AlrmrMsk::ToMatch });
        RTC.alrmr(0).write_value(register);
        RTC.cr().modify(|w| {
            w.set_alrie(0, true);
            w.set_alre(0, true);
        });
    });
}

/// The wire of the alarm turns the device on once it is off. While it is on, it stays out of the way.
pub fn turn_on_with_the_alarm() {
    unlocked(|| {
        RTC.or().modify(|w| w.set_rtc_alarm_type(AlarmType::OpenDrain));
        RTC.cr().modify(|w| {
            w.set_pol(Pol::Low);
            w.set_osel(Osel::AlarmA);
        });
    });
}

#[interrupt]
fn RTC_ALARM() {
    EXTI.pr(0).write(|w| w.set_line(LINE, true));
    // The copy of the time may still say the second before.
    IS_STALE.store(true, Relaxed);
    RANG_OR_CHANGED.signal(());
}

/// All the alarms of the person, instead of the ones before.
pub fn set_alarms(list: [Option<Alarm>; COUNT]) {
    let now = moment();
    STATE.lock(|state| state.alarms = Alarms::new(list, now));
    RANG_OR_CHANGED.signal(());
}

/// All of them as they are now. One for a single time is off after it rang, and whoever keeps the settings looks for that.
#[expect(dead_code, reason = "the clock app comes later")]
pub fn alarms() -> [Option<Alarm>; COUNT] {
    STATE.lock(|state| *state.alarms.list())
}

pub fn bell() -> Bell {
    STATE.lock(|state| state.bell)
}

/// The alarm that rings, and since when, in milliseconds since the start. That tells one time from the next.
pub fn ringing() -> Option<(u64, Alarm)> {
    STATE.lock(|state| match state.bell {
        Bell::Ringing { since } => Some((since, state.rang)),
        Bell::Quiet | Bell::Snoozed { .. } => None,
    })
}

/// The person is awake.
pub fn stop() {
    answer(false);
}

/// The person sleeps a little more.
pub fn snooze() {
    answer(true);
}

fn answer(is_later: bool) {
    STATE.lock(|state| state.bell = state.bell.key(is_later, millis()));
    RANG_OR_CHANGED.signal(());
}

fn millis() -> u64 {
    Instant::now().as_millis()
}

#[embassy_executor::task(name = "date")]
pub async fn run() {
    /// The lights of an alarm are on for so long, and off for as long. The last time of a round goes on to its end.
    const BLINK: u64 = 250;

    // When the melody begins again, while it rings.
    let (mut round, mut is_lit) = (None, false);
    let mut is_told = true;
    loop {
        let now = moment();
        let (bell, order) = STATE.lock(|state| {
            state.bell = match state.alarms.due(now) {
                Some(place) => {
                    state.rang = state.alarms.list()[place].unwrap_or(state.rang);
                    Bell::ring(millis())
                }
                None => state.bell.look(millis()),
            };
            let next = state.alarms.next();
            let is_new = state.armed != Some(next);
            state.armed = Some(next);
            (state.bell, is_new.then_some(next))
        });
        if let Some(next) = order {
            arm(now, next);
        }
        let now = millis();
        let wait = bell.wait(now);
        let look_again = if bell.is_ringing() {
            if round.is_none() {
                log::say!(Level::Info, "alarm", "rings");
            }
            let end = match round.filter(|end| now < *end && !is_told) {
                Some(end) => end,
                None => {
                    feedback::ring();
                    is_lit = false;
                    wait.unwrap_or(now)
                }
            };
            (round, is_lit) = (Some(end), !is_lit);
            light::alarm(Some(is_lit));
            Some(if now + BLINK >= end { end } else { now + BLINK })
        } else {
            if round.take().is_some() {
                feedback::hush();
            }
            light::alarm(None);
            wait
        };
        let moment = look_again.map_or(Instant::MAX, Instant::from_millis);
        is_told = matches!(select(RANG_OR_CHANGED.wait(), Timer::at(moment)).await, Either::First(()));
    }
}
