// SPDX-License-Identifier: GPL-3.0-only

//! The two coils, with nothing said on them. To turn a field on is to send, so only a key that says so does it, and it is
//! off again after five minutes, because the coil gets warm (Assumed).

use oxiflipper_design::{
    Action, Content, Fact, Icon, Key, Message, Name, Picture, Progress, Signal, Text, Touch, Value, View,
};
use oxiflipper_ports::bench::Field;
use oxiflipper_protocol::oxi::{FieldSet, FieldSetResult, JobFound};
use oxiflipper_ui::{Around, Both, Change, Ending, Nature, Shown, Sight, Stays, Wrong};

use crate::{
    Give, Options, Place, Screen, What,
    page::{MOVED, Page, STAY, Then, at_work, decimal},
};

pub(crate) const RFID: Both = Both("RFID field", "Campo RFID");
pub(crate) const NFC: Both = Both("NFC field", "Campo NFC");

const TURN_ON: Both = Both("Turn on", "Ligar");
const TURN_OFF: Both = Both("Turn off", "Desligar");

/// In milliseconds.
const LONGEST: u32 = 300_000;

/// Whether a field is on, and until when.
#[derive(Clone, Copy, Stays)]
struct On {
    ends_at: u32,
    /// From the last change on, in milliseconds.
    lasts: u32,
    left: u32,
}

impl On {
    fn since(now: u32, lasts: u32) -> Self {
        Self { ends_at: now.wrapping_add(lasts), lasts, left: lasts }
    }

    /// The work begins again with something else, and has no more time than what was left.
    fn again(&mut self, now: u32) {
        self.lasts = self.ends_at.wrapping_sub(now).min(LONGEST);
        self.left = self.lasts;
    }
}

fn nature(on: Option<On>) -> Nature {
    if on.is_some() { at_work(Signal::Sending) } else { Nature::STILL }
}

fn ended(ending: Ending) -> Change {
    match ending {
        Ending::Done => Change::Heard(Signal::Done),
        Ending::Failed(_) => Change::Stay,
        _ => Change::Keys,
    }
}

fn turn(is_on: bool, sight: &Sight<'_, Options>) -> Option<Action<'static>> {
    Some(if is_on { Action::press(sight.say(TURN_OFF)) } else { Action::press(sight.say(TURN_ON)).sends() })
}

#[derive(Stays)]
pub(crate) struct Rfid {
    period: u16,
    pulse: u16,
    on: Option<On>,
    pressed: Option<Key>,
}

impl Rfid {
    /// What the timer of the coil can do.
    const PERIODS: core::ops::RangeInclusive<u16> = 63..=4095;
    /// What a held key goes by.
    const FAST: i32 = 10;

    pub fn new() -> Self {
        Self { period: 511, pulse: 255, on: None, pressed: None }
    }

    pub fn asked(asked: &FieldSet, now: u32, lasts: u32) -> Result<Self, Wrong> {
        let number = |field, number: u32| u16::try_from(number).map_err(|_| Wrong::value(field));
        let period = if asked.period == 0 { 511 } else { number("period", asked.period)? };
        let pulse = if asked.pulse == 0 { period / 2 } else { number("pulse", asked.pulse)? };
        if !Self::PERIODS.contains(&period) {
            return Err(Wrong::value("period"));
        }
        if pulse > period {
            return Err(Wrong::value("pulse"));
        }
        Ok(Self { period, pulse, on: Some(On::since(now, lasts)), pressed: None })
    }

    const fn hertz(&self) -> u32 {
        64_000_000 / (self.period as u32 + 1)
    }

    /// In tenths of a percent.
    const fn duty(&self) -> u32 {
        (self.pulse as u32 + 1) * 1000 / (self.period as u32 + 1)
    }
}

impl Page for Rfid {
    fn nature(&self) -> Nature {
        nature(self.on)
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        // Each step of the timer shows, and the lower ones are smaller.
        let (hertz, language) = (self.hertz(), sight.language());
        let number = if hertz < 100_000 { decimal(hertz, 3, language) } else { decimal(hertz / 100, 1, language) };
        let number = Text::<8>::from_format(format_args!("{number}"));
        let pulse = match (self.duty() / 10, self.duty() % 10) {
            (whole, 0) => Text::<8>::from_format(format_args!("{whole}%")),
            _ => Text::from_format(format_args!("{}%", decimal(self.duty(), 1, language))),
        };
        let seconds = self.on.map_or(0, |on| on.left.div_ceil(1000));
        let left = Text::<8>::from_format(format_args!("{}:{:02}", seconds / 60, seconds % 60));
        let pulse = Fact { sideways: true, ..Fact::new(sight.say(Both("Pulse", "Pulso")), pulse.as_str()) };
        let facts = [pulse, Fact::new(sight.say(Both("Time left", "Falta")), left.as_str())];
        let is_on = self.on.is_some();
        let value = Value {
            number: number.as_str(),
            facts: if is_on { &facts } else { &facts[..1] },
            state: sight.say(if is_on { Both("On", "Ligado") } else { Both("Off", "Desligado") }),
            is_off: false,
            // While it is on, each change goes out as it is made.
            sends: is_on,
            pressed: self.pressed,
        };
        let action = turn(is_on, sight);
        let name = Name(sight.say(Both("RFID field, kHz", "Campo RFID, kHz")));
        to.view("rfid", &View { action, ..View::new(name, Content::Value(value)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Then {
        if is_ok {
            self.on = if self.on.is_some() { None } else { Some(On::since(around.now, LONGEST)) };
            return Then::Here(Change::Keys);
        }
        let (key, by) = match touch {
            Touch::Press(key) => (key, 1),
            Touch::Repeat(key) => (key, Self::FAST),
            _ => return STAY,
        };
        let step = |number: u16, by: i32| (i32::from(number) + by).clamp(1, 4095) as u16;
        match key {
            Key::Up => self.period = step(self.period, by),
            Key::Down => self.period = step(self.period, -by),
            Key::Right => self.pulse = step(self.pulse, by),
            Key::Left => self.pulse = step(self.pulse, -by),
            _ => return STAY,
        }
        self.period = self.period.clamp(*Self::PERIODS.start(), *Self::PERIODS.end());
        self.pulse = self.pulse.min(self.period);
        self.pressed = Some(key);
        if let Some(on) = &mut self.on {
            on.again(around.now);
        }
        MOVED
    }

    fn stop(&mut self) -> Change {
        self.on = None;
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        self.on.map(|_| What::Field(Field::Rfid { period: self.period, pulse: self.pulse }))
    }

    fn longest(&self) -> Option<u32> {
        self.on.map(|on| on.lasts)
    }

    fn progress(&mut self, done: u32, total: u32) -> Change {
        if let Some(on) = &mut self.on {
            on.left = total.saturating_sub(done);
        }
        Change::Stay
    }

    fn over(&mut self, ending: Ending) -> Change {
        ended(ending)
    }

    fn told(&self) -> JobFound<'_> {
        JobFound::FieldSet(FieldSetResult { hertz: self.hertz(), duty: self.duty() })
    }
}

#[derive(Stays)]
pub(crate) struct Nfc {
    on: Option<On>,
    total: u32,
}

impl Nfc {
    pub fn new() -> Self {
        Self { on: None, total: LONGEST }
    }

    pub fn asked(now: u32, lasts: u32) -> Self {
        Self { on: Some(On::since(now, lasts)), total: lasts }
    }
}

impl Page for Nfc {
    fn nature(&self) -> Nature {
        nature(self.on)
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let said = match self.on {
            Some(On { left, .. }) => {
                let done = u64::from(self.total.saturating_sub(left)) * 100 / u64::from(self.total.max(1));
                Message {
                    picture: Picture::Emitting(Icon::Card),
                    heading: sight.say(Both("The field is on", "O campo está ligado")),
                    body: sight.say(Both("It gets warm", "Ele esquenta")),
                    progress: Some(Progress::Known(done.min(100) as u8)),
                }
            }
            None => Message {
                picture: Picture::Icon(Icon::Card),
                heading: sight.say(Both("Press OK", "Aperte OK")),
                body: sight.say(Both(
                    "The field gets warm and turns off after 5 minutes",
                    "O campo esquenta e desliga após 5 minutos",
                )),
                progress: None,
            },
        };
        let name = Name(sight.say(Both("13.56 MHz", "13,56 MHz")));
        let action = turn(self.on.is_some(), sight);
        to.view("nfc", &View { action, ..View::new(name, Content::Invite(said)) });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Then {
        if !is_ok {
            return STAY;
        }
        *self = if self.on.is_some() { Self::new() } else { Self::asked(around.now, LONGEST) };
        Then::Here(Change::Keys)
    }

    fn stop(&mut self) -> Change {
        *self = Self::new();
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        self.on.map(|_| What::Field(Field::Nfc))
    }

    fn longest(&self) -> Option<u32> {
        self.on.map(|on| on.lasts)
    }

    fn progress(&mut self, done: u32, total: u32) -> Change {
        self.total = total;
        if let Some(on) = &mut self.on {
            on.left = total.saturating_sub(done);
        }
        Change::Stay
    }

    fn over(&mut self, ending: Ending) -> Change {
        ended(ending)
    }

    fn told(&self) -> JobFound<'_> {
        JobFound::FieldSet(FieldSetResult { hertz: 13_560_000, duty: 500 })
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    let on = Some(On { left: 252_000, ..On::since(0, LONGEST) });
    give("", Place::Rfid, Screen::Rfid(Rfid::new()));
    give("on", Place::Rfid, Screen::Rfid(Rfid { on, ..Rfid::new() }));
    give("lowest", Place::Rfid, Screen::Rfid(Rfid { period: 4095, pulse: 1000, ..Rfid::new() }));
    give("", Place::Nfc, Screen::Nfc(Nfc::new()));
    give("on", Place::Nfc, Screen::Nfc(Nfc { on, ..Nfc::new() }));
}
