// SPDX-License-Identifier: GPL-3.0-only

//! Every signal that the infrared receiver hears, and the bursts on a pin that show whether our own are right.

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Icon, Key, List, Name, Picture, Row, Scroll, Signal, Text, Touch, View,
    step,
};
use oxiflipper_infrared::{Found as Decoded, Message, Protocol, Raw};
use oxiflipper_protocol::oxi::{InfraredTestResult, JobFound};
use oxiflipper_signal::{Level, Pulse};
use oxiflipper_ui::{Around, Both, Change, Ending, Nature, Shown, Sight, Stays, words::common};

use crate::{
    Give, Options, Place, Screen, What,
    job::reach::BURSTS,
    page::{MOVED, Page, STAY, Then, at_work, message},
    work::{Found, Heard},
};

pub(crate) const SIGNALS: Both = Both("IR signals", "Sinais IV");
pub(crate) const ON_PIN: Both = Both("IR on a pin", "IV num pino");
const MORE: Both = Both("Listen more", "Ouvir mais");

/// How many signals are kept.
const KEPT: usize = 32;

/// The timings of the last signals, one after the other and round at the end. The screen only has the number of each.
#[derive(Stays)]
pub struct Held {
    timings: [u16; Self::ROOM],
    /// How many there ever were. The next one goes to the place of the oldest.
    written: u32,
    signals: [Kept; KEPT],
    /// The number of the last signal. The first one is 1.
    last: u32,
}

#[derive(Clone, Copy, Stays)]
struct Kept {
    number: u32,
    start: u32,
    count: u16,
}

impl Kept {
    const NONE: Self = Self { number: 0, start: 0, count: 0 };
}

impl Default for Held {
    fn default() -> Self {
        Self { timings: [0; Self::ROOM], written: 0, signals: [Kept::NONE; KEPT], last: 0 }
    }
}

impl Held {
    /// 4 KB of them.
    const ROOM: usize = 2048;

    fn push(&mut self, length: u32) {
        self.timings[self.written as usize % Self::ROOM] = u16::try_from(length).unwrap_or(u16::MAX);
        self.written = self.written.wrapping_add(1);
    }

    /// The last `count` of them are a signal, which gets a number.
    fn keep(&mut self, count: usize) -> u32 {
        self.last = self.last.wrapping_add(1).max(1);
        let kept = Kept { number: self.last, start: self.written.wrapping_sub(count as u32), count: count as u16 };
        self.signals[self.last as usize % KEPT] = kept;
        self.last
    }

    /// In microseconds, beginning with light. There are none when they had to go for newer ones.
    pub fn timings(&self, number: u32) -> Option<impl Iterator<Item = u16> + '_> {
        let kept = self.signals[number as usize % KEPT];
        let is_here = kept.number == number && self.written.wrapping_sub(kept.start) as usize <= Self::ROOM;
        let at = move |at: u32| self.timings[kept.start.wrapping_add(at) as usize % Self::ROOM];
        is_here.then(|| (0..kept.count.into()).map(at))
    }
}

/// The signal that is heard now.
#[derive(Default)]
pub(crate) struct Hearing {
    count: usize,
    /// A protocol read what was heard since the last silence, so what is left of it is no signal of its own.
    is_known: bool,
}

impl Hearing {
    /// Fewer timings than this are light from somewhere else, and no remote (Assumed).
    const FEWEST: usize = 4;

    pub fn hear(&mut self, pulse: Pulse, held: &mut Held) {
        // A signal begins with light.
        if self.count == 0 && pulse.level() == Level::Low {
            return;
        }
        if self.count < Raw::MOST {
            held.push(pulse.length());
        }
        self.count += 1;
    }

    pub fn decoded(&mut self, decoded: Decoded, held: &mut Held) -> Found {
        let count = core::mem::take(&mut self.count).min(Raw::MOST);
        self.is_known = true;
        if decoded.is_repeat {
            return Found::Again;
        }
        Found::Signal(held.keep(count), Heard::Known(decoded.message))
    }

    /// What was heard is over. It may be a signal that no protocol knows.
    pub fn silence(&mut self, held: &mut Held) -> Option<Found> {
        let Self { count, is_known } = core::mem::take(self);
        if is_known || count < Self::FEWEST {
            return None;
        }
        if count > Raw::MOST {
            return Some(Found::Signal(0, Heard::TooLong));
        }
        let number = held.keep(count);
        let mark = held.timings(number).map_or(0, mark);
        Some(Found::Signal(number, Heard::Unknown { count: count as u16, mark }))
    }
}

/// The same button gives the same number, although no two of its timings are quite equal. It only counts whether each is
/// shorter than the one before of the same kind, about as long, or longer.
fn mark(timings: impl Iterator<Item = u16>) -> u16 {
    // FNV-1a, folded.
    let (mut mark, mut before) = (0x811C_9DC5_u32, [0_u32; 2]);
    for (at, timing) in timings.enumerate() {
        let (now, then) = (u32::from(timing), before[at % 2]);
        let way = if now * 5 < then * 4 { 0 } else { 1 + u32::from(now * 4 > then * 5) };
        mark = (mark ^ way).wrapping_mul(0x0100_0193);
        before[at % 2] = now;
    }
    (mark >> 16 ^ mark & 0xFFFF) as u16
}

#[derive(Clone, Copy, Stays)]
struct One {
    number: u32,
    heard: Heard,
    repeats: u32,
}

impl One {
    fn name(&self, sight: &Sight<'_, Options>) -> Text<40> {
        match self.heard {
            Heard::Known(message) => {
                let (name, address, command) = (message.protocol().name(), message.address(), message.command());
                Text::from_format(format_args!("{name} {address:02X} {command:02X}"))
            }
            Heard::Unknown { count, mark } => {
                let timings = sight.say(Both("timings", "tempos"));
                Text::from_format(format_args!("{count} {timings} {mark:04X}"))
            }
            Heard::TooLong | Heard::Lost => Text::default(),
        }
    }

    fn is_signal(&self) -> bool {
        matches!(self.heard, Heard::Known(_) | Heard::Unknown { .. })
    }
}

/// The details of one, which are read from what is held.
#[derive(Stays)]
struct Open {
    scroll: Scroll,
    timings: Text<1536>,
    is_kept: bool,
}

#[derive(Stays)]
pub(crate) struct Signals {
    rows: [Option<One>; KEPT],
    count: usize,
    selected: usize,
    is_listening: bool,
    open: Option<Open>,
}

impl Signals {
    pub fn new() -> Self {
        Self { rows: [None; KEPT], count: 0, selected: 0, is_listening: true, open: None }
    }

    /// The last one is to listen again, once it does not.
    fn row_count(&self) -> usize {
        self.count + usize::from(!self.is_listening && self.count > 0)
    }

    fn push(&mut self, number: u32, heard: Heard) {
        let is_at_end = self.selected + 1 >= self.count;
        if self.count == KEPT {
            self.rows.rotate_left(1);
            self.count -= 1;
            self.selected = self.selected.saturating_sub(1);
        }
        self.rows[self.count] = Some(One { number, heard, repeats: 0 });
        self.count += 1;
        // Who looks at the newest sees the next one too, and who looks at another one stays there.
        if is_at_end {
            self.selected = self.count - 1;
        }
    }

    fn here(&self) -> Option<One> {
        self.rows.get(self.selected).copied().flatten()
    }

    fn show_one(&self, row: &One, open: &Open, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let name = row.name(sight);
        let number = |number: u32| Text::<12>::from_format(format_args!("{number:02X}"));
        let repeats = Text::<12>::from_format(format_args!("{}", row.repeats));
        let timings = if open.is_kept { open.timings.as_str() } else { sight.say(Both("Not kept", "Perdidos")) };
        let last = [
            Fact::new(sight.say(Both("Repeats", "Repetições")), repeats.as_str()),
            Fact::new(sight.say(TIMINGS), timings),
        ];
        let protocol = sight.say(Both("Protocol", "Protocolo"));
        let mut show = |facts: &[Fact<'_>]| {
            let details = Content::Details(Details { facts, scroll: &open.scroll });
            to.view("infrared.signal", &View::new(Name(name.as_str()), details));
        };
        if let Heard::Known(message) = row.heard {
            let (address, command) = (number(message.address()), number(message.command()));
            show(&[
                Fact::new(protocol, message.protocol().name()),
                Fact::new(sight.say(Both("Address", "Endereço")), address.as_str()),
                Fact::new(sight.say(Both("Command", "Comando")), command.as_str()),
                last[0],
                last[1],
            ]);
        } else {
            show(&[Fact::new(protocol, sight.say(Both("Unknown", "Nenhum"))), last[0], last[1]]);
        }
    }
}

const TIMINGS: Both = Both("Timings", "Tempos");

impl Page for Signals {
    fn nature(&self) -> Nature {
        if self.is_listening { at_work(Signal::Working) } else { Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let (Some(open), Some(row)) = (&self.open, self.here()) {
            return self.show_one(&row, open, to, sight);
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(row) = self.rows.get(at).copied().flatten() else {
                return show(Row::of(Action::press(sight.say(MORE))));
            };
            let name = row.name(sight);
            let repeats = match row.repeats {
                0 => Text::default(),
                repeats => Text::<12>::from_format(format_args!("+{repeats}")),
            };
            show(match row.heard {
                Heard::TooLong => Row::fact(sight.say(Both("Too long", "Longo demais")), ""),
                Heard::Lost => Row::fact(sight.say(Both("One was lost", "Um se perdeu")), ""),
                _ => Row::new(Name(name.as_str()), Action::press(sight.say(common::DETAILS)))
                    .detail(Detail::News(repeats.as_str().into())),
            });
        };
        let picture = if self.is_listening { Picture::Receiving(Icon::Remote) } else { Picture::Icon(Icon::Remote) };
        let heading = sight.say(Both("Point and press", "Aponte e aperte"));
        let empty = Some(message(picture, heading, sight.say(Both("It shows here", "Aparece aqui"))));
        let list = List { count: self.row_count(), selected: self.selected, row: &row, empty };
        let back = self.is_listening.then_some(sight.say(common::STOP));
        let action = (!self.is_listening && self.count == 0).then_some(Action::press(sight.say(MORE)));
        to.view("infrared", &View { back, action, ..View::new(sight.say(SIGNALS), Content::List(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        match &self.open {
            Some(_) if touch == Touch::Press(Key::Back) => {
                self.open = None;
                return Then::Here(Change::Returned);
            }
            Some(open) => {
                open.scroll.touch(touch);
                return STAY;
            }
            None => {}
        }
        if !is_ok {
            self.selected = step(self.selected, self.row_count(), touch);
            return MOVED;
        }
        if self.here().is_some() {
            // The receiver rests while the person reads.
            self.is_listening = false;
            self.open = Some(Open { scroll: Scroll::default(), timings: Text::default(), is_kept: true });
            return Then::Here(Change::Opened);
        }
        self.is_listening = true;
        self.selected = self.count.saturating_sub(1);
        Then::Here(Change::Keys)
    }

    fn takes_back(&self) -> bool {
        self.open.is_some()
    }

    fn stop(&mut self) -> Change {
        self.is_listening = false;
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        match (&self.open, self.here()) {
            (Some(_), Some(row)) => Some(What::Timings(row.number)),
            _ => self.is_listening.then_some(What::Signals),
        }
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        match found {
            Found::Signal(number, heard) => {
                self.push(number, heard);
                let is_good = matches!(heard, Heard::Known(_) | Heard::Unknown { .. });
                Change::Heard(if is_good { Signal::Done } else { Signal::Failed })
            }
            Found::Again => {
                let last = self.count.checked_sub(1).and_then(|at| self.rows[at].as_mut());
                if let Some(last) = last.filter(|last| last.is_signal()) {
                    last.repeats = last.repeats.saturating_add(1);
                }
                Change::Stay
            }
            Found::Timings(piece) => {
                if let Some(open) = &mut self.open {
                    // Of a very long one the end is left out, and that shows.
                    let has_room = open.timings.as_str().len() + piece.as_str().len() < 1536 - 2;
                    let words = if has_room { piece.as_str() } else { ".." };
                    if !open.timings.as_str().ends_with("..") {
                        words.chars().for_each(|letter| _ = open.timings.push(letter));
                    }
                }
                Change::Stay
            }
            Found::NotKept => {
                if let Some(open) = &mut self.open {
                    open.is_kept = false;
                }
                Change::Stay
            }
            _ => Change::Stay,
        }
    }

    fn over(&mut self, ending: Ending) -> Change {
        if matches!(ending, Ending::Failed(_)) { Change::Stay } else { Change::Progress }
    }
}

/// 50 bursts on pin 2, to be measured with an instrument.
#[derive(Stays)]
pub(crate) struct Pin {
    is_sending: bool,
    /// In microseconds.
    took: u32,
}

impl Pin {
    pub fn new() -> Self {
        Self { is_sending: false, took: 0 }
    }

    pub fn asked() -> Self {
        Self { is_sending: true, ..Self::new() }
    }
}

impl Page for Pin {
    fn nature(&self) -> Nature {
        if self.is_sending { at_work(Signal::Sending) } else { Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let heading = sight.say(Both("50 bursts of 0.6 ms", "50 pulsos de 0,6 ms"));
        let body =
            sight.say(Both("All of it takes 59.4 ms, give or take 0.03", "Tudo dura 59,4 ms, com erro de até 0,03"));
        let picture = if self.is_sending { Picture::Emitting(Icon::Pins) } else { Picture::Icon(Icon::Pins) };
        let action = (!self.is_sending).then_some(Action::press(sight.say(common::SEND)).sends());
        let content = Content::Invite(message(picture, heading, body));
        to.view("infrared.pin", &View { action, ..View::new(Name("2 · A7"), content) });
    }

    fn touch(&mut self, _: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if !is_ok {
            return STAY;
        }
        self.is_sending = true;
        Then::Here(Change::Keys)
    }

    fn stop(&mut self) -> Change {
        self.is_sending = false;
        Change::Keys
    }

    fn what(&self) -> Option<What> {
        self.is_sending.then_some(What::Bursts)
    }

    fn found(&mut self, found: Found, _: &mut Around<'_, '_, Options>) -> Change {
        if let Found::Took(took) = found {
            self.took = took;
        }
        Change::Stay
    }

    fn over(&mut self, ending: Ending) -> Change {
        match ending {
            Ending::Done => Change::Heard(Signal::Done),
            Ending::Failed(_) => Change::Stay,
            _ => Change::Keys,
        }
    }

    fn told(&self) -> JobFound<'_> {
        JobFound::InfraredTest(InfraredTestResult { expected_us: BURSTS, measured_us: self.took })
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    let signals = |is_listening, count| {
        let mut signals = Signals { is_listening, ..Signals::new() };
        let known = |command| Message::new(Protocol::Nec, 4, command).map(Heard::Known);
        let heard = [
            known(8),
            known(2),
            Some(Heard::Unknown { count: 67, mark: 0x3F01 }),
            Some(Heard::TooLong),
            Some(Heard::Lost),
        ];
        for (number, heard) in (1..).zip(heard.into_iter().flatten().take(count)) {
            signals.push(number, heard);
        }
        if let Some(Some(row)) = signals.rows.get_mut(1) {
            row.repeats = 3;
        }
        signals
    };
    give("", Place::Infrared, Screen::Infrared(signals(true, 0)));
    give("some", Place::Infrared, Screen::Infrared(signals(true, 3)));
    give("with-what-was-lost", Place::Infrared, Screen::Infrared(signals(false, 5)));
    give("stopped", Place::Infrared, Screen::Infrared(signals(false, 0)));
    let open = |timings: Text<1536>, is_kept, selected| {
        let open = Some(Open { scroll: Scroll::default(), timings, is_kept });
        Screen::Infrared(Signals { open, selected, ..signals(false, 3) })
    };
    let timings = "9024 4512 564 564 564 564 564 1692 564 564 564 564 564 564 564 564 564 564";
    give("", Place::Infrared, open(Text::of(timings), true, 1));
    give("unknown", Place::Infrared, open(Text::default(), false, 2));
    give("", Place::Pin, Screen::Pin(Pin::new()));
    give("sending", Place::Pin, Screen::Pin(Pin::asked()));
}
