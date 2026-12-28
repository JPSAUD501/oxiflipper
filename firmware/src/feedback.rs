// SPDX-License-Identifier: GPL-3.0-only

//! What the person feels and hears. The light is in `light.rs`, because it lasts for as long as what it says.

use core::{convert::Infallible, slice};

use embassy_futures::{
    join::join,
    select::{Either3, select3},
};
use embassy_sync::{
    blocking_mutex::{CriticalSectionMutex, raw::CriticalSectionRawMutex},
    signal::Signal,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_design::{Pattern, Rhythm, SHORT, Tone};
use oxiflipper_kit::Pitch;
use oxiflipper_services::glow::Comfort;

use crate::{
    held::{is_still, stillness},
    light,
    shared::{Motor, Speaker},
    speaker::Tones,
    turns::Turns,
};

#[derive(Clone, Copy)]
enum Part {
    Ours {
        vibration: Rhythm,
        tones: &'static [Tone],
        /// Whatever the person chose.
        is_forced: bool,
    },
    /// One push that a job chose, in milliseconds.
    Push(u16),
    /// The same for a tone.
    Tone(Tone),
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
    say(Part::Tone(Tone::new(hertz, milliseconds)));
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
pub fn key(is_down: bool) {
    let touch = TOUCH.lock(|touch| *touch);
    if touch.milliseconds != 0 && if is_down { touch.when_pressed } else { touch.when_let_go } {
        KEY.signal(touch.milliseconds);
    }
}

/// Once the melody of an alarm, as upstream has it.
pub fn ring() {
    const HIGH: Tone = Tone::new(2093, 250);
    const LOW: Tone = Tone::new(262, 250);
    NEXT.signal(Part::Ours { vibration: &[250, 250, 250], tones: &[HIGH, LOW, HIGH, LOW], is_forced: true });
}

/// Ends whatever goes on.
pub fn hush() {
    NEXT.signal(NOTHING);
}

/// One short push, to feel that the device turns off. What it sounds like came before, while the picture closed.
pub fn say_goodbye() {
    NEXT.signal(Part::Ours { vibration: &[SHORT], tones: &[], is_forced: false });
}

#[embassy_executor::task(name = "feedback")]
pub async fn run(motor: &'static Turns<Motor>, speaker: &'static Turns<Speaker>) {
    let mut part = NOTHING;
    loop {
        // Stillness goes first, so that what is said in the same moment waits for its end and is not lost.
        part = match select3(stillness(), NEXT.wait(), perform(&part, motor, speaker)).await {
            Either3::First(()) => wait_for_the_end().await,
            Either3::Second(newer) => newer,
            Either3::Third(never) => match never {},
        };
    }
}

async fn perform(part: &Part, motor: &Turns<Motor>, speaker: &Turns<Speaker>) -> Infallible {
    let (vibration, tones, is_forced): (&[u16], &[Tone], _) = match part {
        Part::Ours { vibration, tones, is_forced } => (vibration, tones, *is_forced),
        Part::Push(time) => (slice::from_ref(time), &[], false),
        Part::Tone(tone) => (&[], slice::from_ref(tone), false),
    };
    let comfort = if is_forced { Comfort::MOST } else { light::comfort() };
    let can_vibrate = can_vibrate() || is_forced && !light::has_colors();
    let rhythm = if can_vibrate { vibration } else { &[] };
    join(vibrate(motor, rhythm), sound(speaker, tones, comfort)).await;
    feel_keys(motor).await
}

/// Something needs the device to be still. What is said just before the end of that is said after it, and what is older is
/// about something that the person knows by then.
async fn wait_for_the_end() -> Part {
    const LATE: Duration = Duration::from_millis(400);
    const PAUSE: Duration = Duration::from_millis(10);
    let mut waiting = None;
    while is_still() {
        if let Some(part) = NEXT.try_take() {
            waiting = Some((part, Instant::now()));
        }
        Timer::after(PAUSE).await;
    }
    let is_new = |(_, since): &(Part, Instant)| since.elapsed() < LATE;
    waiting.filter(is_new).map_or(NOTHING, |(part, _)| part)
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
async fn sound(speaker: &Turns<Speaker>, tones: &[Tone], comfort: Comfort) {
    if tones.is_empty() || comfort.volume == 0 {
        return;
    }
    let Some(mut turn) = speaker.try_take() else { return };
    let parts = &mut *turn;
    let mut pin = parts.pin.lend();
    let mut playing = Tones::new(parts.timer.reborrow(), pin.pin());
    let mut began = Instant::now();
    for tone in tones {
        let time = u32::from(tone.time);
        let mut age = 0;
        while age < time {
            let heard = tone.at(age);
            playing.play(Pitch::hertz(heard.hertz.into()), |most| comfort.push_part(heard.loud, most));
            age = if tone.is_even() { time } else { (age + Tone::STEP).min(time) };
            Timer::at(began + Duration::from_millis(age.into())).await;
        }
        began += Duration::from_millis(time.into());
    }
}
