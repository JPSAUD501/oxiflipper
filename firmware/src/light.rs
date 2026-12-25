// SPDX-License-Identifier: GPL-3.0-only

//! The light of three colors and the one behind the display.

use core::convert::Infallible;

use embassy_futures::select::{Either, select};
use embassy_stm32::i2c::Error;
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::Color;
use oxiflipper_parts::light::{self, ADDRESS};
use oxiflipper_services::{
    battery::Use,
    glow::{Comfort, Layers},
    log::Level,
};

use crate::{bus::Bus, calendar, log};

/// How the screen wants both to be.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Wish {
    pub color: Option<Color>,
    pub is_display_lit: bool,
}

struct State {
    layers: Layers,
    comfort: Comfort,
}

static STATE: CriticalSectionMutex<State> = CriticalSectionMutex::new(State {
    layers: Layers { screen: None, is_display_lit: false, battery: None, alarm: None, is_dark: false },
    comfort: Comfort::MOST,
});
static CHANGED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

fn change(act: impl FnOnce(&mut State)) {
    STATE.lock(act);
    CHANGED.signal(());
}

pub fn wish(wish: Wish) {
    change(|state| {
        state.layers.screen = wish.color;
        state.layers.is_display_lit = wish.is_display_lit;
    });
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

/// How the person likes it.
pub fn set_comfort(comfort: Comfort) {
    change(|state| state.comfort = comfort);
}

pub fn comfort() -> Comfort {
    STATE.lock(|state| state.comfort)
}

#[embassy_executor::task]
pub async fn run(bus: &'static Bus) {
    loop {
        let Err(error) = shine(bus).await;
        // The device works in the dark too, so it goes on.
        log::say!(Level::Warning, "light", "it does not answer: {error:?}");
        Timer::after_secs(1).await;
    }
}

async fn shine(bus: &Bus) -> Result<Infallible, Error> {
    let _ = bus.write(ADDRESS, &light::RESET).await;
    for write in light::START {
        bus.write(ADDRESS, &write).await?;
    }
    Timer::after_millis(light::READY_AFTER).await;

    let (mut colors, mut level) = (light::color(None, 0), 0);
    loop {
        let (shown, comfort) = STATE.lock(|state| {
            let shown = state.layers.shown();
            (shown, if shown.is_forced { Comfort::MOST } else { state.comfort })
        });
        let newer = light::color(shown.color, comfort.status);
        if colors != newer {
            for write in newer {
                bus.write(ADDRESS, &write).await?;
            }
            colors = newer;
        }
        let has_night = comfort.night.is_some() && shown.is_display_lit;
        let minute = has_night.then(calendar::now).map(|now| u16::from(now.hour) * 60 + u16::from(now.minute));
        let end = if shown.is_display_lit { comfort.display(minute) } else { 0 };
        if level != end {
            level = light::towards(level, end);
            bus.write(ADDRESS, &light::display(level)).await?;
            if let Either::First(()) = select(CHANGED.wait(), Timer::after_millis(10)).await {
                continue;
            }
        } else if has_night {
            // The night may begin or end meanwhile.
            select(CHANGED.wait(), Timer::after_secs(60)).await;
        } else {
            CHANGED.wait().await;
        }
    }
}
