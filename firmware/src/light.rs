// SPDX-License-Identifier: GPL-3.0-only

//! The light of three colors and the one behind the display.

use core::convert::Infallible;

use embassy_futures::select::{Either, select};
use embassy_stm32::i2c::Error;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_design::Color;
use oxiflipper_parts::light::{self, ADDRESS};

use crate::bus::Bus;

/// How both should be.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub struct Wish {
    pub color: Option<Color>,
    pub is_display_lit: bool,
}

static NEWEST: Signal<CriticalSectionRawMutex, Wish> = Signal::new();

/// Only the last one counts.
pub fn wish(wish: Wish) {
    NEWEST.signal(wish);
}

#[embassy_executor::task]
pub async fn run(bus: &'static Bus) {
    let mut wish = Wish::default();
    loop {
        let Err(error) = shine(bus, &mut wish).await;
        // The device works in the dark too, so it goes on.
        defmt::warn!("the light does not answer: {}", error);
        Timer::after_secs(1).await;
    }
}

async fn shine(bus: &Bus, wish: &mut Wish) -> Result<Infallible, Error> {
    let _ = bus.write(ADDRESS, &light::RESET).await;
    for write in light::START {
        bus.write(ADDRESS, &write).await?;
    }
    Timer::after_millis(light::READY_AFTER).await;

    let (mut color, mut level) = (None, 0);
    loop {
        if color != wish.color {
            color = wish.color;
            for write in light::color(color) {
                bus.write(ADDRESS, &write).await?;
            }
        }
        let end = if wish.is_display_lit { u8::MAX } else { 0 };
        if level == end {
            *wish = NEWEST.wait().await;
        } else {
            level = light::towards(level, end);
            bus.write(ADDRESS, &light::display(level)).await?;
            if let Either::First(newer) = select(NEWEST.wait(), Timer::after_millis(10)).await {
                *wish = newer;
            }
        }
    }
}
