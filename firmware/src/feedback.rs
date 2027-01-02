// SPDX-License-Identifier: GPL-3.0-only

//! What the person feels and hears. The light is in `light.rs`, because it lasts for as long as what it says.

use core::{
    slice,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use embassy_futures::select::{Either3, select3};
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
    turns::{Turn, Turns},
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
    /// The push of a key.
    Key(u8),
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
/// Nothing goes on but the push of another key, so a key can be felt.
static IS_QUIET: AtomicBool = AtomicBool::new(false);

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
        // Something that was said in this moment says more.
        if IS_QUIET.load(Relaxed) && !NEXT.signaled() {
            NEXT.signal(Part::Key(touch.milliseconds));
        }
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

#[embassy_executor::task(name = "feedback", embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(motor: &'static Turns<Motor>, speaker: &'static Turns<Speaker>) {
    let mut part = NOTHING;
    loop {
        part = perform(&part, motor, speaker).await;
    }
}

/// Until there is something newer, which it gives.
async fn perform(part: &Part, motor: &Turns<Motor>, speaker: &Turns<Speaker>) -> Part {
    let time = if let Part::Key(time) = part { u16::from(*time) } else { 0 };
    let (vibration, tones, is_forced): (&[u16], &[Tone], _) = match part {
        Part::Ours { vibration, tones, is_forced } => (vibration, tones, *is_forced),
        Part::Push(time) => (slice::from_ref(time), &[], false),
        Part::Tone(tone) => (&[], slice::from_ref(tone), false),
        Part::Key(_) => (slice::from_ref(&time), &[], false),
    };
    let comfort = if is_forced { Comfort::MOST } else { light::comfort() };
    let can_vibrate = can_vibrate() || is_forced && !light::has_colors();
    let mut shakes = Shakes::new(motor, if can_vibrate { vibration } else { &[] });
    // Nothing while an app or a radio has the speaker.
    let mut turn = if tones.is_empty() || comfort.volume == 0 { None } else { speaker.try_take() };
    loop {
        let is_still = {
            let mut parts = turn.as_deref_mut().map(|parts| (parts.timer.reborrow(), parts.pin.lend()));
            let playing = parts.as_mut().map(|(timer, pin)| Tones::new(timer.reborrow(), pin.pin()));
            let mut sings = playing.map(|playing| Sings { playing, tones: tones.iter(), age: 0, next: Instant::now() });
            loop {
                let sung = sings.as_mut().map_or(Instant::MAX, |sings| sings.go_on(comfort));
                if sings.is_some() && sung == Instant::MAX {
                    break false;
                }
                let next = shakes.go_on().min(sung);
                IS_QUIET.store(time != 0 || next == Instant::MAX, Relaxed);
                // Stillness goes first, so that what is said in the same moment waits for its end and is not lost.
                match select3(stillness(), NEXT.wait(), Timer::at(next)).await {
                    Either3::First(()) => break true,
                    Either3::Second(newer) => return newer,
                    Either3::Third(()) => {}
                }
            }
        };
        // Also when only the last tone is over, so that whoever wants the speaker next finds it free.
        turn = None;
        if is_still {
            break;
        }
    }
    IS_QUIET.store(false, Relaxed);
    drop(shakes);
    wait_for_the_end().await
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

/// Not when the person does not want it, or has the wire of other lights in the place of the motor.
pub fn can_vibrate() -> bool {
    light::comfort().vibrates && !light::has_colors()
}

/// Vibrates and rests, by turns. Nothing while something else has the motor: when it is done, the moment is gone.
struct Shakes<'s> {
    turn: Option<Turn<'s, Motor>>,
    rhythm: slice::Iter<'s, u16>,
    next: Instant,
}

impl<'s> Shakes<'s> {
    fn new(motor: &'s Turns<Motor>, rhythm: &'s [u16]) -> Self {
        let turn = if rhythm.is_empty() { None } else { motor.try_take() };
        Self { turn, rhythm: rhythm.iter(), next: Instant::now() }
    }

    /// Does what it is time for, and says when to come back, which is never when it is over.
    fn go_on(&mut self) -> Instant {
        while let Some(turn) = &mut self.turn {
            if Instant::now() < self.next {
                return self.next;
            }
            match self.rhythm.next() {
                Some(time) => {
                    turn.0.toggle();
                    self.next += Duration::from_millis((*time).into());
                }
                None => self.turn = None,
            }
        }
        Instant::MAX
    }
}

/// The same for who does nothing else meanwhile.
#[allow(dead_code, reason = "only an app has rhythms of its own")]
pub async fn vibrate(motor: &Turns<Motor>, rhythm: &[u16]) {
    let mut shakes = Shakes::new(motor, rhythm);
    loop {
        let next = shakes.go_on();
        if next == Instant::MAX {
            return;
        }
        Timer::at(next).await;
    }
}

struct Sings<'s> {
    playing: Tones<'s>,
    tones: slice::Iter<'s, Tone>,
    /// Of the first of them, in milliseconds.
    age: u32,
    next: Instant,
}

impl Sings<'_> {
    /// As [`Shakes::go_on`].
    fn go_on(&mut self, comfort: Comfort) -> Instant {
        while Instant::now() >= self.next {
            let Some(tone) = self.tones.as_slice().first() else { return Instant::MAX };
            let (time, age) = (u32::from(tone.time), self.age);
            if age < time {
                let heard = tone.at(age);
                self.playing.play(Pitch::hertz(heard.hertz.into()), |most| comfort.push_part(heard.loud, most));
                self.age = if tone.is_even() { time } else { (age + Tone::STEP).min(time) };
                self.next += Duration::from_millis((self.age - age).into());
            } else {
                self.tones.next();
                self.age = 0;
            }
        }
        self.next
    }
}
