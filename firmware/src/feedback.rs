// SPDX-License-Identifier: GPL-3.0-only

//! What the person feels and hears. The light is in `light.rs`, because it lasts for as long as what it says.

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_stm32::gpio::Output;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_design::{Pattern, Rhythm};

use crate::{shared::Speaker, speaker::Tones, turns::Turns};

static NEXT: Signal<CriticalSectionRawMutex, Pattern> = Signal::new();

/// What begins ends what was still going on.
pub fn play(pattern: Pattern) {
    NEXT.signal(pattern);
}

#[embassy_executor::task]
pub async fn run(mut motor: Output<'static>, speaker: &'static Turns<Speaker>) {
    let mut pattern = NEXT.wait().await;
    loop {
        let both = join(vibrate(&mut motor, pattern.vibration), sound(speaker, pattern.tones));
        let newer = select(NEXT.wait(), both).await;
        motor.set_low();
        pattern = match newer {
            Either::First(newer) => newer,
            Either::Second(_) => NEXT.wait().await,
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

/// Nothing while a radio has the speaker: when it is done, the moment for the sound is gone.
async fn sound(speaker: &Turns<Speaker>, tones: &[(u16, u16)]) {
    if tones.is_empty() {
        return;
    }
    let Some(mut turn) = speaker.try_take() else { return };
    let parts = &mut *turn;
    let mut pin = parts.pin.lend();
    let mut playing = Tones::new(parts.timer.reborrow(), pin.pin());
    for (hertz, time) in tones {
        playing.play(*hertz);
        Timer::after_millis((*time).into()).await;
    }
}
