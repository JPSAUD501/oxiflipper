// SPDX-License-Identifier: GPL-3.0-only

//! What the person feels and hears. The light is in `light.rs`, because it lasts for as long as what it says.

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_stm32::gpio::Output;
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_design::{Pattern, Rhythm};

use crate::speaker::Speaker;

pub type Patterns = Signal<NoopRawMutex, Pattern>;

/// What begins ends what was still going on.
pub async fn run(mut motor: Output<'static>, mut speaker: Speaker, patterns: &Patterns) {
    let mut pattern = patterns.wait().await;
    loop {
        let both = join(vibrate(&mut motor, pattern.vibration), play(&mut speaker, pattern.tones));
        let newer = select(patterns.wait(), both).await;
        motor.set_low();
        speaker.stop();
        pattern = match newer {
            Either::First(newer) => newer,
            Either::Second(_) => patterns.wait().await,
        };
    }
}

async fn vibrate(motor: &mut Output<'static>, rhythm: Rhythm) {
    for part in rhythm {
        motor.toggle();
        Timer::after_millis((*part).into()).await;
    }
    motor.set_low();
}

async fn play(speaker: &mut Speaker, tones: &[(u16, u16)]) {
    for (hertz, time) in tones {
        speaker.play(*hertz);
        Timer::after_millis((*time).into()).await;
    }
    speaker.stop();
}
