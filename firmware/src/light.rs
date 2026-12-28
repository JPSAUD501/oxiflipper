// SPDX-License-Identifier: GPL-3.0-only

//! The light of three colors and the one behind the display, or the three LEDs that a person put in its place.

use core::convert::Infallible;

use embassy_futures::select::select;
use embassy_stm32::i2c::Error;
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{Color, Pattern, Text};
use oxiflipper_parts::light::{self, ADDRESS};
use oxiflipper_ports::bench::{Refused, Wrong};
use oxiflipper_services::{
    battery::Use,
    colors::{LIGHTS, Look, Rgb, Told},
    glow::{Comfort, Guest, Layers, Seen, Shown},
    log::Level,
};

use crate::{bus::Bus, calendar, log, shared::Motor, strip, turns::Turns};

/// How the screen wants both to be.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Wish {
    pub color: Option<Color>,
    pub is_display_lit: bool,
}

struct State {
    layers: Layers,
    /// What a job says over the screen, since when.
    said: Option<(Pattern, Instant)>,
    /// What both of these have shown.
    seen: Seen,
    comfort: Comfort,
    /// What the LEDs that the person put there show.
    colors: Option<Look>,
    /// Whether the pin of the motor is their wire. It still is when the person no longer has them, until they are off.
    has_wire: bool,
    /// The same as `colors`, while the person tries colors out.
    trial: Option<[Rgb; LIGHTS]>,
}

static STATE: CriticalSectionMutex<State> = CriticalSectionMutex::new(State {
    layers: Layers { screen: None, is_display_lit: false, guest: NO_GUEST, battery: None, alarm: None, is_dark: false },
    said: None,
    seen: Seen::NOTHING,
    comfort: Comfort::MOST,
    colors: None,
    has_wire: false,
    trial: None,
});
/// Nobody but the firmware sets the lights.
pub const NO_GUEST: Guest = Guest { color: None, display: None, is_alone: false, blinks: false };
/// What was wrong when a guest that is alone last set them.
static TROUBLE: CriticalSectionMutex<Option<Trouble>> = CriticalSectionMutex::new(None);
static CHANGED: Signal<CriticalSectionRawMutex, ()> = Signal::new();
static WENT_OUT: Signal<CriticalSectionRawMutex, ()> = Signal::new();

#[derive(Clone)]
enum Trouble {
    NoAnswer,
    Wrong(Wrong),
}

fn change(act: impl FnOnce(&mut State)) {
    STATE.lock(|state| {
        act(state);
        // Now, because it can be gone again before the task looks.
        look(state, Instant::now());
    });
    CHANGED.signal(());
}

pub fn wish(wish: Wish) {
    change(|state| {
        state.layers.screen = wish.color;
        state.layers.is_display_lit = wish.is_display_lit;
    });
}

/// How an app that is on the screen sets both, or a test of them.
pub fn lend(guest: Guest) {
    TROUBLE.lock(|trouble| *trouble = None);
    change(|state| state.layers.guest = guest);
}

/// Why the lights are not as the guest that is alone wants them, as far as the part said so by now.
#[expect(dead_code, reason = "no test is opened yet")]
pub fn check() -> Result<(), Refused> {
    match TROUBLE.lock(|trouble| trouble.clone()) {
        None => Ok(()),
        Some(Trouble::NoAnswer) => Err(Refused::Failed),
        Some(Trouble::Wrong(wrong)) => Err(Refused::Wrong(wrong)),
    }
}

/// Says this over the screen. One that lasts goes on until there is another, or none.
pub fn say(pattern: Option<Pattern>) {
    let now = Instant::now();
    change(|state| state.said = pattern.map(|pattern| (pattern, now)));
}

pub fn battery(does: Option<Use>) {
    change(|state| state.layers.battery = does);
}

/// Whether the lights of an alarm that rings are on, and none when it does not ring.
pub fn alarm(is_lit: Option<bool>) {
    change(|state| state.layers.alarm = is_lit);
}

/// Both blink until then, in milliseconds since the start.
pub async fn blink(until: u64) {
    const HALF: Duration = Duration::from_millis(250);
    for is_lit in [true, false].into_iter().cycle() {
        alarm(Some(is_lit));
        if Instant::now() + HALF >= Instant::from_millis(until) {
            return Timer::at(Instant::from_millis(until)).await;
        }
        Timer::after(HALF).await;
    }
}

/// The device is about to turn off, and nothing lights any more.
pub fn turn_off() {
    change(|state| state.layers.is_dark = true);
}

/// Waits until that is done, for who restarts the device after it. The LEDs of any color would go on with what they show
/// through an update and the recovery, which know nothing of them. It takes 0.2 s, and has no end when the part of the
/// lights does not answer, so it wants a limit.
pub async fn went_out() {
    WENT_OUT.wait().await;
}

/// How the person likes it.
pub fn set_comfort(comfort: Comfort) {
    change(|state| state.comfort = comfort);
}

pub fn comfort() -> Comfort {
    STATE.lock(|state| state.comfort)
}

/// The person has LEDs of any color behind the display, and this is what they show. None is for the light that every
/// Flipper has.
pub fn set_colors(colors: Option<Look>) {
    change(|state| {
        state.colors = colors;
        state.has_wire |= colors.is_some();
    });
}

/// They show these for now, and what the settings say again with none. Without the LEDs it does nothing.
#[expect(dead_code, reason = "no area that is open shows colors to choose from")]
pub fn try_colors(lights: Option<[Rgb; LIGHTS]>) {
    change(|state| state.trial = lights);
}

/// Whether the pin of the motor is the wire of those LEDs.
pub fn has_colors() -> bool {
    STATE.lock(|state| state.has_wire)
}

#[embassy_executor::task(name = "light")]
pub async fn run(bus: &'static Bus, motor: &'static Turns<Motor>) {
    let mut told = Told::default();
    loop {
        let Err(error) = shine(bus, motor, &mut told).await;
        TROUBLE.lock(|trouble| *trouble = Some(Trouble::NoAnswer));
        // The device works in the dark too, so it goes on.
        log::say!(Level::Warning, "light", "it does not answer: {error:?}");
        Timer::after_secs(1).await;
    }
}

/// What is said now. A pattern that is over is forgotten.
fn has_more_to_say(now: Instant) -> bool {
    STATE.lock(|state| {
        state.said = state.said.filter(|(pattern, since)| pattern.lasts() || age(now, *since) < pattern.length());
        state.said.is_some()
    })
}

/// What all of them show, and when to look again for a color that has to stay until then.
fn look(state: &mut State, now: Instant) -> (Shown, Option<Instant>) {
    let said = state.said.filter(|(pattern, since)| pattern.is_lit(age(now, *since)));
    let wanted = said.map(|(pattern, _)| pattern.color).or(state.layers.screen);
    let (screen, again) = state.seen.next(wanted, now.as_millis());
    (Layers { screen, ..state.layers }.shown(), again.map(Instant::from_millis))
}

fn age(now: Instant, since: Instant) -> u32 {
    now.saturating_duration_since(since).as_millis() as u32
}

/// The part begins or ends to blink by itself.
async fn set_blinking(bus: &Bus, color: Option<Rgb>) -> Result<(), Error> {
    let writes = match color {
        Some(color) => {
            let (lets_in, program, runs) = light::blink(color.into());
            bus.write(ADDRESS, &lets_in).await?;
            Timer::after_millis(light::READY_AFTER).await;
            bus.write(ADDRESS, &program).await?;
            runs
        }
        None => light::STEADY,
    };
    for write in writes {
        bus.write(ADDRESS, &write).await?;
    }
    Ok(())
}

/// What the part has, when that is not what it was told.
async fn differs(bus: &Bus, shown: &Shown, white: u8) -> Result<Option<Wrong>, Error> {
    let Rgb { red, green, blue } = shown.color;
    let is = |what, measured: u8, expected: u8| {
        let wrong = || Wrong { what: Text::of(what), measured: measured.into(), expected: expected.into() };
        (measured != expected).then(wrong)
    };
    let has: [u8; 3] = bus.read(ADDRESS, light::COLOR).await?;
    let [display] = bus.read(ADDRESS, light::DISPLAY).await?;
    let [map] = bus.read(ADDRESS, light::MAP).await?;
    let wanted = if shown.blinks { light::blinking(shown.color.into()) } else { 0 };
    // By their names in its data sheet.
    Ok(is("LP5562 R_PWM", has[2], red)
        .or(is("LP5562 G_PWM", has[1], green))
        .or(is("LP5562 B_PWM", has[0], blue))
        .or(is("LP5562 W_PWM", display, white))
        .or(is("LP5562 LED_MAP", map, wanted)))
}

async fn shine(bus: &Bus, motor: &Turns<Motor>, told: &mut Told) -> Result<Infallible, Error> {
    let _ = bus.write(ADDRESS, &light::RESET).await;
    for write in light::START {
        bus.write(ADDRESS, &write).await?;
    }
    Timer::after_millis(light::READY_AFTER).await;

    const STEP: Duration = Duration::from_millis(10);
    const MINUTE: Duration = Duration::from_secs(60);
    let (mut colors, mut level, mut white) = (light::color(None, 0), 0, 0);
    let mut blinks = None;
    // What was last looked at, for who is alone with them.
    let mut looked = None;
    let (mut hue, mut moved) = (0, Instant::now());
    loop {
        let now = Instant::now();
        let is_saying = has_more_to_say(now);
        let (shown, stays, comfort, look, goes_out) = STATE.lock(|state| {
            let (shown, stays) = look(state, now);
            let look = state.colors.map(|look| state.trial.map_or(look, Look::Still));
            let comfort = if shown.is_forced { Comfort::MOST } else { state.comfort };
            (shown, stays, comfort, look, state.layers.is_dark)
        });
        let newer = light::mixed(shown.color.into(), comfort.status);
        if colors != newer {
            for write in newer {
                bus.write(ADDRESS, &write).await?;
            }
            colors = newer;
        }

        let newer = shown.blinks.then_some(shown.color);
        if blinks != newer {
            set_blinking(bus, newer).await?;
            blinks = newer;
        }

        let has_night = comfort.night.is_some() && shown.display != 0;
        let minute = has_night.then(calendar::now).map(|now| u16::from(now.hour) * 60 + u16::from(now.minute));
        let end = (u16::from(comfort.display(minute)) * u16::from(shown.display) / 255) as u8;
        level = light::towards(level, end);
        let newer = if look.is_some() { 0 } else { level };
        if white != newer {
            bus.write(ADDRESS, &light::display(newer)).await?;
            white = newer;
        }

        let now = Instant::now();
        // It stands still in the dark.
        let next = match look {
            Some(Look::Moves(rainbow)) if level != 0 => {
                let stays = Duration::from_millis(rainbow.stays());
                if now >= moved + stays {
                    (hue, moved) = (rainbow.after(hue), now);
                }
                Some(moved + stays)
            }
            _ => None,
        };
        let wanted = look.map(|look| look.shown(hue, level));
        if let Some(lights) = told.lacks(wanted)
            && strip::send(motor, lights).await
        {
            told.tell(lights);
        }
        let is_told = told.lacks(wanted).is_none();
        if is_told && look.is_none() {
            STATE.lock(|state| state.has_wire = state.colors.is_some());
        }

        let alone = STATE.lock(|state| state.layers.guest.is_alone).then_some((shown, white));
        if level == end && looked != alone {
            looked = alone;
            if alone.is_some() {
                let wrong = differs(bus, &shown, white).await?;
                TROUBLE.lock(|trouble| *trouble = wrong.map(Trouble::Wrong));
            }
        }

        let is_done = level == end && is_told && !is_saying;
        if goes_out && level == 0 && is_told {
            WENT_OUT.signal(());
        }
        // The night may begin or end meanwhile.
        let look_again = [(!is_done).then_some(now + STEP), has_night.then_some(now + MINUTE), next, stays];
        match look_again.into_iter().flatten().min() {
            Some(moment) => _ = select(CHANGED.wait(), Timer::at(moment)).await,
            None => CHANGED.wait().await,
        }
    }
}
