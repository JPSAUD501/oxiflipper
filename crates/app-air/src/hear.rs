// SPDX-License-Identifier: GPL-3.0-only

use core::future::{Future, poll_fn};
use core::pin::pin;
use core::task::Poll;

use oxiflipper_infrared::{self as infrared, Message, Raw};
use oxiflipper_kit::{Missing, Part, Refusal, Sent, Tuning};
use oxiflipper_ports::codes::{Code, Codes, Preset, Quality, SILENCE, Selection, Strength};
use oxiflipper_ports::{Antenna, Ear, Exchange, Heard, LONGEST_PACKET, Meter, Radio, packets};
use oxiflipper_signal::{Debounce, Decoder as _, Level, Pulse};

use crate::{
    Air, AppAir,
    parts::Trouble,
    run::tuning,
    state::{Answer, Fresh, Order, ROW, State, Use},
};

/// How often the radio is asked whether it is still there, in milliseconds. The one outside can be pulled out.
const LOOK: u64 = 500;
/// After so many milliseconds the chip knows how loud it is where it just went.
const SETTLES: u64 = 2;
/// Fewer lengths than this are light from somewhere else, and no remote (Assumed).
const FEWEST: usize = 4;
/// How many pulses are looked at in one go, because all protocols look at each of them.
const AT_ONCE: usize = 32;

/// What becomes of the pulses that come.
#[expect(clippy::large_enum_variant, reason = "there is one of it")]
pub(crate) enum Hearing<'c> {
    /// They go to the app as they are, with a silence as long as this.
    Raw(u32),
    Codes(Debounce, &'c mut dyn Codes),
    Light(LightHearing),
}

/// What some pulses were.
enum Found {
    Code(Code),
    Message(Message),
    /// So many lengths of light that no protocol knows.
    Lengths(usize),
    /// Something that was longer than there is room for.
    Broken,
}

/// The signal that is heard now, as a remote may have sent it.
#[derive(Default)]
pub(crate) struct LightHearing {
    decoder: infrared::Decoder,
    /// A protocol read what was heard since the last silence.
    is_known: bool,
    /// How many lengths there were since then, also when there is no room for them.
    heard: usize,
    /// Some of it came too fast, so nothing counts until the next silence.
    is_lost: bool,
}

/// The ear is off after this, wherever it was.
struct Listening<'e>(&'e mut dyn Ear);

impl Drop for Listening<'_> {
    fn drop(&mut self) {
        self.0.rest();
    }
}

enum Step {
    Heard(Heard),
    /// Some pulses of before are still to be looked at.
    GoOn,
    /// The app asks how loud it is right here.
    Measure,
    Look,
    /// Something else is to be done.
    Leave,
}

impl<'c> Hearing<'c> {
    pub fn codes(codes: &'c mut dyn Codes) -> Self {
        codes.listen(Selection::ALL);
        Self::Codes(Debounce::default(), codes)
    }

    pub fn light() -> Self {
        Self::Light(LightHearing::default())
    }

    const fn silence_after(&self) -> u32 {
        match self {
            Self::Raw(silence) => *silence,
            Self::Codes(..) => SILENCE,
            Self::Light(_) => infrared::SILENCE,
        }
    }

    fn hear(&mut self, pulse: Pulse, state: &mut State<'_>) -> Option<Found> {
        match self {
            Self::Raw(_) => None,
            Self::Codes(debounce, codes) => debounce.feed(pulse).and_then(|pulse| codes.hear(pulse)).map(Found::Code),
            Self::Light(hearing) => hearing.hear(pulse, state),
        }
    }

    fn silence(&mut self, state: &mut State<'_>) -> Option<Found> {
        match self {
            Self::Raw(_) => None,
            Self::Codes(debounce, codes) => {
                let last = debounce.silence().and_then(|pulse| codes.hear(pulse));
                let after = codes.silence();
                last.or(after).map(Found::Code)
            }
            Self::Light(hearing) => hearing.silence(state),
        }
    }

    fn lose(&mut self) {
        match self {
            Self::Raw(_) => {}
            Self::Codes(debounce, codes) => {
                *debounce = Debounce::default();
                codes.reset();
            }
            Self::Light(hearing) => {
                hearing.decoder.reset();
                (hearing.is_known, hearing.heard, hearing.is_lost) = (false, 0, true);
            }
        }
    }
}

impl LightHearing {
    fn hear(&mut self, pulse: Pulse, state: &mut State<'_>) -> Option<Found> {
        let is_silence = pulse.level() == Level::Low && pulse.length() > infrared::SILENCE;
        let ended = if is_silence { self.silence(state) } else { None };
        if self.is_lost {
            return ended;
        }
        let found = self.decoder.feed(pulse);
        self.is_known |= found.is_some();
        // A signal begins with light.
        if !is_silence && (self.heard > 0 || pulse.level() == Level::High) {
            state.catch(self.heard, pulse.length());
            self.heard += 1;
        }
        ended.or(found.map(|found| Found::Message(found.message)))
    }

    fn silence(&mut self, state: &mut State<'_>) -> Option<Found> {
        if core::mem::take(&mut self.is_lost) {
            return None;
        }
        let found = self.decoder.silence();
        let is_known = core::mem::take(&mut self.is_known) || found.is_some();
        let heard = core::mem::take(&mut self.heard);
        if is_known || heard < FEWEST {
            if state.lengths_are == Use::Catches {
                state.lengths_are = Use::Nobody;
            }
            return found.map(|found| Found::Message(found.message));
        }
        let is_whole = heard <= Raw::MOST && state.lengths_are == Use::Catches;
        Some(if is_whole { Found::Lengths(heard) } else { Found::Broken })
    }
}

impl State<'_> {
    /// What comes before the next pulse. `on` is where the radio listens to pulses.
    fn interrupts(&mut self, on: Option<&Tuning>) -> Option<Step> {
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

impl AppAir<'_> {
    /// How loud it is somewhere, for one moment.
    pub(crate) async fn measure(&self, radio: &mut dyn Air, on: &Tuning, chosen: Antenna) -> Result<Strength, Trouble> {
        // The chip only says it of a signal, and it is the same place.
        let preset = if on.preset.is_for_packets() { Preset::Am650 } else { on.preset };
        radio.tune(&tuning(&Tuning { preset, ..*on }, chosen))?;
        let (ear, meter) = Radio::listen(radio);
        ear.listen(SILENCE);
        let _listening = Listening(ear);
        self.clock.sleep(SETTLES).await;
        meter.strength().map(Strength).ok_or(Trouble(Refusal::Missing(Missing::Radio)))
    }

    /// Hears until the app or the person has something else to do. The error is that the radio is gone.
    pub(crate) async fn hear(
        &self,
        part: Part,
        ear: &mut dyn Ear,
        mut meter: Option<&mut dyn Meter>,
        on: Option<&Tuning>,
        mut hearing: Hearing<'_>,
    ) -> Result<(), Refusal> {
        ear.listen(hearing.silence_after());
        let listening = Listening(ear);
        // Those of the row that were looked at, and all of them.
        let (mut at, mut count) = (0, 0);
        let mut next_look = self.clock.now() + LOOK;
        loop {
            let step = poll_fn(|cx| {
                self.runner.register(cx.waker());
                self.with(|state| {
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
                    let most = if matches!(hearing, Hearing::Raw(_)) { ROW } else { AT_ONCE };
                    listening.0.poll_hear(cx, &mut state.row[..most]).map(Step::Heard)
                })
            })
            .await;
            let found = match step {
                Step::Leave => return Ok(()),
                Step::Measure => {
                    let strength = meter.as_mut().and_then(|meter| meter.strength());
                    let answer = strength.map(|tenths| Answer::Strength(Strength(tenths)));
                    self.answer(answer.ok_or(Refusal::NotPossible));
                    None
                }
                Step::Look => {
                    next_look = self.clock.now() + LOOK;
                    if meter.as_mut().is_some_and(|meter| meter.strength().is_none()) {
                        return Err(Refusal::Missing(Missing::Radio));
                    }
                    None
                }
                Step::Heard(Heard::Pulses(pulses)) if matches!(hearing, Hearing::Raw(_)) => {
                    self.tell(Fresh::Pulses(part, pulses));
                    None
                }
                Step::Heard(Heard::Pulses(pulses)) => {
                    (at, count) = (0, pulses);
                    None
                }
                Step::Heard(Heard::Silence) if matches!(hearing, Hearing::Raw(_)) => {
                    self.tell(Fresh::Silence(part));
                    None
                }
                Step::Heard(Heard::Silence) => self.with(|state| hearing.silence(state)),
                Step::Heard(Heard::Lost) => {
                    hearing.lose();
                    self.tell(Fresh::Broken(part));
                    None
                }
                Step::GoOn => self.with(|state| {
                    while at < count {
                        let pulse = *state.row.get(at)?;
                        at += 1;
                        let found = hearing.hear(pulse, state);
                        if found.is_some() {
                            return found;
                        }
                    }
                    None
                }),
            };
            let Some(found) = found else { continue };
            self.tell(match found {
                Found::Code(code) => {
                    let strength = meter.as_mut().and_then(|meter| meter.strength());
                    Fresh::Code(code, Strength(strength.unwrap_or(i16::MIN)))
                }
                Found::Message(message) => Fresh::Message(message),
                Found::Lengths(count) => Fresh::Lengths(count),
                Found::Broken => Fresh::Broken(part),
            });
        }
    }

    /// The same for packets.
    pub(crate) async fn hear_packets(&self, mut exchange: Exchange<'_>) -> Result<(), Refusal> {
        let mut bytes = [0; LONGEST_PACKET];
        loop {
            let heard = {
                let mut next = pin!(exchange.hear(&mut bytes));
                poll_fn(|cx| {
                    self.runner.register(cx.waker());
                    match self.with(|state| (state.interrupts(None).is_some(), state.fresh.is_some())) {
                        (true, _) => Poll::Ready(None),
                        (_, true) => Poll::Pending,
                        _ => next.as_mut().poll(cx).map(Some),
                    }
                })
                .await
            };
            let Some(heard) = heard else { return Ok(()) };
            let packet = heard.map_err(|packets::Gone| Refusal::Missing(Missing::Radio))?;
            let count = packet.length;
            let mut short = [0; Sent::LONGEST_PACKET];
            let whole = short.get_mut(..count).zip(bytes.get(..count));
            let is_whole = whole.map(|(to, from)| to.copy_from_slice(from)).is_some();
            self.tell(if is_whole {
                let (strength, quality) = (Strength(packet.strength), Quality(packet.quality));
                Fresh::Packet { bytes: short, count, strength, quality }
            } else {
                // The app has no room for one byte more.
                Fresh::Broken(Part::SubGhz)
            });
        }
    }
}
