// SPDX-License-Identifier: GPL-3.0-only

use core::{future::poll_fn, task::Poll};

use oxiflipper_kit::{Missing, Part, Refusal, Tuning};
use oxiflipper_ports::{Ear, Heard, Meter, codes::Strength};
use oxiflipper_signal::Pulse;

use crate::{
    desk::{Desk, ROW, Room},
    state::{Answer, Fresh, Order, State},
};

/// How often the radio is asked whether it is still there, in milliseconds. The one outside can be pulled out.
const LOOK: u64 = 500;
/// How many pulses are looked at in one go, because all protocols look at each of them.
const AT_ONCE: usize = 32;

/// What becomes of the pulses that come.
pub(crate) trait Hearing {
    /// It begins, and a silence is as long as this.
    fn silence_after(&mut self) -> u32;

    /// They go to the app as they are, and the silences too.
    fn is_raw(&self) -> bool {
        false
    }

    fn hear(&mut self, _pulse: Pulse, _state: &mut State, _room: &mut Room<'_>) -> Option<Fresh> {
        None
    }

    fn silence(&mut self, _state: &mut State) -> Option<Fresh> {
        None
    }

    /// Some of it came too fast.
    fn lose(&mut self) {}
}

/// Nobody looks at what they say.
pub(crate) struct Raws {
    pub silence: u32,
}

impl Hearing for Raws {
    fn silence_after(&mut self) -> u32 {
        self.silence
    }

    fn is_raw(&self) -> bool {
        true
    }
}

/// The ear is off after this, wherever it was.
pub(crate) struct Listening<'e>(pub &'e mut dyn Ear);

impl Drop for Listening<'_> {
    fn drop(&mut self) {
        self.0.rest();
    }
}

pub(crate) enum Step {
    Heard(Heard),
    /// Some pulses of before are still to be looked at.
    GoOn,
    /// The app asks how loud it is right here.
    Measure,
    Look,
    /// Something else is to be done.
    Leave,
}

impl State {
    /// What comes before the next pulse. `on` is where the radio listens to pulses.
    pub fn interrupts(&mut self, on: Option<&Tuning>) -> Option<Step> {
        match &self.order {
            _ if self.is_locked || self.ears.is_none() => Some(Step::Leave),
            Some(Order::Strength(there)) if on == Some(there) => {
                self.order = None;
                Some(Step::Measure)
            }
            Some(_) => Some(Step::Leave),
            None => None,
        }
    }
}

impl Desk<'_> {
    /// Hears until the app or the person has something else to do. The error is that the radio is gone.
    pub(crate) async fn hear(
        &self,
        part: Part,
        ear: &mut dyn Ear,
        mut meter: Option<&mut dyn Meter>,
        on: Option<&Tuning>,
        hearing: &mut dyn Hearing,
    ) -> Result<(), Refusal> {
        ear.listen(hearing.silence_after());
        let listening = Listening(ear);
        // Those of the row that were looked at, and all of them.
        let (mut at, mut count) = (0, 0);
        let mut next_look = self.clock.now() + LOOK;
        loop {
            let step = poll_fn(|cx| {
                self.air.runner.register(cx.waker());
                self.air.with(|state| {
                    if let Some(step) = state.interrupts(on) {
                        return Poll::Ready(step);
                    }
                    if meter.is_some() && self.clock.poll_until(cx, next_look).is_ready() {
                        return Poll::Ready(Step::Look);
                    }
                    if state.fresh.is_some() {
                        return Poll::Pending;
                    }
                    if at < count {
                        return Poll::Ready(Step::GoOn);
                    }
                    let most = if hearing.is_raw() { ROW } else { AT_ONCE };
                    listening.0.poll_hear(cx, &mut self.room.borrow_mut().row[..most]).map(Step::Heard)
                })
            })
            .await;
            let found = match step {
                Step::Leave => return Ok(()),
                Step::Measure => {
                    let strength = meter.as_mut().and_then(|meter| meter.strength());
                    let answer = strength.map(|tenths| Answer::Strength(Strength(tenths)));
                    self.air.answer(answer.ok_or(Refusal::NotPossible));
                    None
                }
                Step::Look => {
                    next_look = self.clock.now() + LOOK;
                    if meter.as_mut().is_some_and(|meter| meter.strength().is_none()) {
                        return Err(Refusal::Missing(Missing::Radio));
                    }
                    None
                }
                Step::Heard(Heard::Pulses(pulses)) if hearing.is_raw() => {
                    self.air.tell(Fresh::Pulses(part, pulses));
                    None
                }
                Step::Heard(Heard::Pulses(pulses)) => {
                    (at, count) = (0, pulses);
                    None
                }
                Step::Heard(Heard::Silence) if hearing.is_raw() => {
                    self.air.tell(Fresh::Silence(part));
                    None
                }
                Step::Heard(Heard::Silence) => self.air.with(|state| hearing.silence(state)),
                Step::Heard(Heard::Lost) => {
                    hearing.lose();
                    self.air.tell(Fresh::Broken(part));
                    None
                }
                Step::GoOn => self.air.with(|state| {
                    let room = &mut *self.room.borrow_mut();
                    while at < count {
                        let pulse = *room.row.get(at)?;
                        at += 1;
                        let found = hearing.hear(pulse, state, room);
                        if found.is_some() {
                            return found;
                        }
                    }
                    None
                }),
            };
            let Some(mut found) = found else { continue };
            if let Fresh::Code(_, strength) = &mut found {
                strength.0 = meter.as_mut().and_then(|meter| meter.strength()).unwrap_or(i16::MIN);
            }
            self.air.tell(found);
        }
    }
}
