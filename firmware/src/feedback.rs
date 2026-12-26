// SPDX-License-Identifier: GPL-3.0-only

//! What the person feels and hears. The light is in `light.rs`, because it lasts for as long as what it says.

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::Timer;
use oxiflipper_design::{Pattern, Rhythm};
use oxiflipper_services::glow::Comfort;

use crate::{
    light,
    shared::{Motor, Speaker},
    speaker::Tones,
    turns::Turns,
};

#[derive(Clone, Copy)]
struct Part {
    vibration: Rhythm,
    tones: &'static [(u16, u16)],
    /// Whatever the person chose.
    is_forced: bool,
}

const NOTHING: Part = Part { vibration: &[], tones: &[], is_forced: false };

static NEXT: Signal<CriticalSectionRawMutex, Part> = Signal::new();

/// What begins ends what was still going on, except an alarm, which has the last word.
pub fn play(pattern: Pattern) {
    if !crate::calendar::bell().is_ringing() {
        NEXT.signal(Part { vibration: pattern.vibration, tones: pattern.tones, is_forced: false });
    }
}

/// Once the melody of an alarm, as upstream has it.
pub fn ring() {
    const HIGH: u16 = 2093;
    const LOW: u16 = 262;
    NEXT.signal(Part {
        vibration: &[250, 250, 250],
        tones: &[(HIGH, 250), (LOW, 250), (HIGH, 250), (LOW, 250)],
        is_forced: true,
    });
}

/// Ends whatever goes on.
pub fn hush() {
    NEXT.signal(NOTHING);
}

/// One short push, to feel that the device turns off.
pub fn say_goodbye() {
    NEXT.signal(Part { vibration: &[50], ..NOTHING });
}

#[embassy_executor::task]
pub async fn run(motor: &'static Turns<Motor>, speaker: &'static Turns<Speaker>) {
    let mut part = NEXT.wait().await;
    loop {
        let comfort = if part.is_forced { Comfort::MOST } else { light::comfort() };
        let can_vibrate = comfort.vibrates && !light::has_colors();
        let rhythm = if can_vibrate { part.vibration } else { &[] };
        let both = join(vibrate(motor, rhythm), sound(speaker, part.tones, comfort));
        part = match select(NEXT.wait(), both).await {
            Either::First(newer) => newer,
            Either::Second(_) => NEXT.wait().await,
        };
    }
}

async fn vibrate(motor: &Turns<Motor>, rhythm: Rhythm) {
    if rhythm.is_empty() {
        return;
    }
    let mut turn = motor.take().await;
    for part in rhythm {
        turn.0.toggle();
        Timer::after_millis((*part).into()).await;
    }
}

/// Nothing while a radio has the speaker: when it is done, the moment for the sound is gone.
async fn sound(speaker: &Turns<Speaker>, tones: &[(u16, u16)], comfort: Comfort) {
    if tones.is_empty() || comfort.volume == 0 {
        return;
    }
    let Some(mut turn) = speaker.try_take() else { return };
    let parts = &mut *turn;
    let mut pin = parts.pin.lend();
    let mut playing = Tones::new(parts.timer.reborrow(), pin.pin());
    for (hertz, time) in tones {
        playing.play(*hertz, |most| comfort.push(most));
        Timer::after_millis((*time).into()).await;
    }
}
