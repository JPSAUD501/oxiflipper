// SPDX-License-Identifier: GPL-3.0-only

//! What the person feels and hears. The light is in `light.rs`, because it lasts for as long as what it says.

use core::{convert::Infallible, slice};

use embassy_futures::{
    join::join,
    select::{Either, select},
};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::Timer;
use oxiflipper_design::{Pattern, Rhythm};
use oxiflipper_kit::Pitch;
use oxiflipper_services::glow::Comfort;

use crate::{
    light,
    shared::{Motor, Speaker},
    speaker::Tones,
    turns::Turns,
};

#[derive(Clone, Copy)]
enum Part {
    Ours {
        vibration: Rhythm,
        tones: &'static [(u16, u16)],
        /// Whatever the person chose.
        is_forced: bool,
    },
    /// One push that a job chose, in milliseconds.
    Push(u16),
    /// The same for a tone, in hertz.
    Tone((u16, u16)),
}

const NOTHING: Part = Part::Ours { vibration: &[], tones: &[], is_forced: false };

static NEXT: Signal<CriticalSectionRawMutex, Part> = Signal::new();

/// How a key is felt, which is not at all on a new device.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Touch {
    /// 0 is not at all.
    pub milliseconds: u8,
    pub when_pressed: bool,
    pub when_let_go: bool,
}

static TOUCH: CriticalSectionMutex<Touch> =
    CriticalSectionMutex::new(Touch { milliseconds: 0, when_pressed: false, when_let_go: false });
static KEY: Signal<CriticalSectionRawMutex, u8> = Signal::new();

/// What begins ends what was still going on, except an alarm, which has the last word.
pub fn play(pattern: Pattern) {
    say(Part::Ours { vibration: pattern.vibration, tones: pattern.tones, is_forced: false });
}

/// One push of so many milliseconds, as a job chose it.
pub fn push(milliseconds: u16) {
    say(Part::Push(milliseconds));
}

/// The same for a tone.
pub fn sing(hertz: u16, milliseconds: u16) {
    say(Part::Tone((hertz, milliseconds)));
}

fn say(part: Part) {
    if !crate::calendar::bell().is_ringing() {
        NEXT.signal(part);
    }
}

pub fn set_touch(touch: Touch) {
    TOUCH.lock(|now| *now = touch);
}

/// A key went down, or came up. It is not felt while a pattern goes on, which says more.
#[expect(dead_code, reason = "the interface says it once the settings have it")]
pub fn key(is_down: bool) {
    let touch = TOUCH.lock(|touch| *touch);
    if touch.milliseconds != 0 && if is_down { touch.when_pressed } else { touch.when_let_go } {
        KEY.signal(touch.milliseconds);
    }
}

/// Once the melody of an alarm, as upstream has it.
pub fn ring() {
    const HIGH: u16 = 2093;
    const LOW: u16 = 262;
    NEXT.signal(Part::Ours {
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
    NEXT.signal(Part::Ours { vibration: &[50], tones: &[], is_forced: false });
}

#[embassy_executor::task]
pub async fn run(motor: &'static Turns<Motor>, speaker: &'static Turns<Speaker>) {
    let mut part = NOTHING;
    loop {
        let (vibration, tones, is_forced): (&[u16], &[(u16, u16)], _) = match &part {
            Part::Ours { vibration, tones, is_forced } => (vibration, tones, *is_forced),
            Part::Push(time) => (slice::from_ref(time), &[], false),
            Part::Tone(tone) => (&[], slice::from_ref(tone), false),
        };
        let comfort = if is_forced { Comfort::MOST } else { light::comfort() };
        let can_vibrate = can_vibrate() || is_forced && !light::has_colors();
        let rhythm = if can_vibrate { vibration } else { &[] };
        let both = join(vibrate(motor, rhythm), sound(speaker, tones, comfort));
        let all = async {
            both.await;
            feel_keys(motor).await
        };
        let newer = match select(NEXT.wait(), all).await {
            Either::First(newer) => newer,
            Either::Second(never) => match never {},
        };
        part = newer;
    }
}

async fn feel_keys(motor: &Turns<Motor>) -> Infallible {
    KEY.reset();
    loop {
        let time = KEY.wait().await;
        if can_vibrate() {
            vibrate(motor, &[time.into()]).await;
        }
    }
}

/// Not when the person does not want it, or has the wire of other lights in the place of the motor.
pub fn can_vibrate() -> bool {
    light::comfort().vibrates && !light::has_colors()
}

/// Vibrates and rests, by turns. Nothing while something else has the motor: when it is done, the moment is gone.
pub async fn vibrate(motor: &Turns<Motor>, rhythm: &[u16]) {
    if rhythm.is_empty() {
        return;
    }
    let Some(mut turn) = motor.try_take() else { return };
    for part in rhythm {
        turn.0.toggle();
        Timer::after_millis((*part).into()).await;
    }
}

/// Nothing while an app or a radio has the speaker, as above.
async fn sound(speaker: &Turns<Speaker>, tones: &[(u16, u16)], comfort: Comfort) {
    if tones.is_empty() || comfort.volume == 0 {
        return;
    }
    let Some(mut turn) = speaker.try_take() else { return };
    let parts = &mut *turn;
    let mut pin = parts.pin.lend();
    let mut playing = Tones::new(parts.timer.reborrow(), pin.pin());
    for (hertz, time) in tones {
        playing.play(Pitch::hertz((*hertz).into()), |most| comfort.push(most));
        Timer::after_millis((*time).into()).await;
    }
}
