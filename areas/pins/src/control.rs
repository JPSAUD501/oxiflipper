// SPDX-License-Identifier: GPL-3.0-only

//! One pin under the keys: high, low, a wave, and what comes in on it. Nothing is driven until a key asks for it, and
//! Back lets every pin go.

use oxiflipper_design::{
    Action, Axis, Content, Detail, Dial, Dialing, Graph, Icon, Key, List, Name, Pad, Picture, Row, Side, Signal, Text,
    Touch, View, step,
};
use oxiflipper_protocol::oxi::PinsWatchResultStay;
use oxiflipper_ui::{Both, Change, Decimal, Ending, Language, Nature, Says, Shown, Sight, Stays, Told, words::common};

use crate::{
    header::{CONTROLLED, label, letters, words_of},
    options::{Last, Options, around as turned_around},
    tool::{Near, Tool, Went, change, guarded, is_back, is_move, message, turn},
    words,
    work::{Does, Drive, Found, Input, Pin, PinSet, Pull, Reading, Use, Wave},
};

const ALL_PINS: Both = Both("All pins", "Todos os pinos");
const ALL: Both = Both("All", "Todos");
const STAY_HIGH: Both = Both("Stay high", "Fixar alto");
const STAY_LOW: Both = Both("Stay low", "Fixar baixo");
const LET_GO: Both = Both("Let go", "Soltar");
const HOLD_HIGH: Both = Both("Hold: High", "Segure: Alto");
/// Some of the pins are driven, and some are not.
const MIXED: Both = Both("Mixed", "Misto");
const MORE: Both = Both("More", "Mais");
const SHORTED: Both = Both("This pin is shorted", "Pino em curto");
const WAS_LET_GO: Both = Both("It was let go. Look at the wires", "Ele foi solto. Confira os fios");
const GOT_IT: Both = Both("Got it", "Entendi");
const READ_LEVEL: Both = Both("Read level", "Ler nível");
const SQUARE_WAVE: Both = Both("Square wave", "Gerar onda");
const LEVEL: Both = Both("Level", "Nível");
const PULL: Both = Both("Pull", "Resistor");
const CHANGES: Both = Both("Changes", "Mudanças");
const CLEAR: Both = Both("Clear", "Zerar");
const PAUSE: Both = Both("Pause", "Pausar");
const GO_ON: Both = Both("Go on", "Continuar");
const FREQUENCY: Both = Both("Frequency", "Frequência");
const PULSE: Both = Both("Pulse", "Pulso");
const RANGE: Both = Both("From 1 to 200000", "De 1 a 200000");
const AT_MOST: Both = Both("At most 200000", "No máximo 200000");
const AT_LEAST: Both = Both("At least 1", "No mínimo 1");

/// How many measures the graph has room for in landscape.
const MEASURES: usize = 24;
/// From the end of the scale on this is all that can be said.
const OVER_THE_END: Both = Both("2.5+", "2,5+");
/// How many times between two changes a program gets.
const STAYS: usize = 64;
pub(crate) const HERTZ: core::ops::RangeInclusive<u32> = 1..=200_000;

#[derive(Stays)]
pub(crate) struct Control {
    at: At,
    page: Page,
    drives: Drive,
    /// OK is down and nothing else is driven, so the pin goes back when it comes up.
    is_held: bool,
    /// What the last look saw, while the keys drive nothing.
    uses: [Use; Pin::PLACES],
    is_blind: bool,
    /// The wave as it is, or as it will be.
    hertz: u32,
    pulse: u8,
    /// A pin that is held by something else. The work is about to end because of it.
    shorted: Option<Pin>,
    last: Option<Reading>,
    /// Whether a program wants to know when the level changes.
    times: bool,
    /// How long the pin stayed at each level before the last changes, the oldest first.
    stays: [PinsWatchResultStay; STAYS],
    stays_count: usize,
    /// The person came from the list of all pins.
    pub from_header: bool,
}

/// The pins that the keys act on.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum At {
    One(Pin),
    All,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard or the name in")]
#[derive(Stays)]
enum Page {
    Pad,
    Shorted(Pin),
    More { selected: usize },
    Level { selected: usize, pull: Pull, reading: Option<Reading>, cleared: u32 },
    Voltage(Voltage),
    Wave { selected: usize },
    Frequency(Dial),
}

#[derive(Stays)]
struct Voltage {
    pull: Pull,
    now: Option<u16>,
    /// From 0 to 100, the oldest first.
    samples: [u8; MEASURES],
    count: usize,
    is_paused: bool,
}

/// What a row of a page does, for pages whose rows depend on the pin.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Act {
    High,
    Low,
    Level,
    Wave,
    LetGo,
}

/// What a row of the page about the level shows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shows {
    Level,
    Voltage,
    Pull,
    Changes,
}

impl At {
    fn of(last: Last) -> Self {
        let at = <Last as oxiflipper_ui::Choice>::ALL.iter().position(|one| *one == last);
        at.and_then(|at| Pin::ALL.get(at)).map_or(Self::All, |pin| Self::One(*pin))
    }

    /// The one before or after it, and all of them between the last pin and the first. One that the device uses itself is
    /// beside no other.
    fn turned(self, by: isize) -> Option<(Self, Last)> {
        let all = <Last as oxiflipper_ui::Choice>::ALL;
        let now = match self {
            Self::One(pin) if pin.is_reserved() => return None,
            Self::One(pin) => pin as usize,
            Self::All => Pin::ALL.len(),
        };
        let last = all.get(turned_around(now, by, all.len())).copied().unwrap_or(Last::A7);
        Some((Self::of(last), last))
    }

    fn bits(self) -> PinSet {
        match self {
            Self::One(pin) => pin.bit(),
            Self::All => Pin::ALL.into_iter().fold(0, |all, pin| all | pin.bit()),
        }
    }

    const fn pin(self) -> Option<Pin> {
        match self {
            Self::One(pin) => Some(pin),
            Self::All => None,
        }
    }
}

impl Voltage {
    const fn new(pull: Pull) -> Self {
        Self { pull, now: None, samples: [0; MEASURES], count: 0, is_paused: false }
    }

    fn see(&mut self, volts: u16) {
        self.now = Some(volts);
        if self.count == MEASURES {
            self.samples.rotate_left(1);
            self.count -= 1;
        }
        if let Some(sample) = self.samples.get_mut(self.count) {
            *sample = (u32::from(volts.min(Pin::MOST_VOLTS)) * 100 / u32::from(Pin::MOST_VOLTS)) as u8;
            self.count += 1;
        }
    }
}

/// `1.65`.
fn volts(hundredths: u16, language: Language) -> Text<8> {
    Text::from_format(format_args!("{}", Decimal::new(hundredths.into(), 2, language)))
}

/// What is on a pin. At the end of the scale it may be more.
fn measured(hundredths: u16, language: Language) -> Text<8> {
    if hundredths < Pin::MOST_VOLTS { volts(hundredths, language) } else { Text::of(OVER_THE_END.of(language)) }
}

/// `1 kHz`, and `1.5 kHz`.
fn hertz(hertz: u32, language: Language) -> Text<16> {
    match hertz {
        0..1000 => Text::from_format(format_args!("{hertz}\u{a0}Hz")),
        _ => Text::from_format(format_args!("{}\u{a0}kHz", Decimal::new(hertz, 3, language).short())),
    }
}

impl Control {
    pub fn last(options: &Options) -> Self {
        Self::on(At::of(options.pin), Page::Pad)
    }

    pub fn of(pin: Pin) -> Self {
        Self { from_header: true, ..Self::on(At::One(pin), Page::Pad) }
    }

    fn on(at: At, page: Page) -> Self {
        Self {
            at,
            page,
            drives: Drive::default(),
            is_held: false,
            uses: [Use::Unknown; Pin::PLACES],
            is_blind: false,
            hertz: 1000,
            pulse: 50,
            shorted: None,
            last: None,
            times: false,
            stays: [PinsWatchResultStay::default(); STAYS],
            stays_count: 0,
            from_header: false,
        }
    }

    /// As a program asked for it. The pins that it named are all under the keys.
    pub fn driving(drives: Drive) -> Self {
        let named = |pin: &Pin| (drives.high | drives.low) & pin.bit() != 0;
        let mut pins = Pin::ALL.into_iter().chain(Pin::RESERVED).filter(named);
        let at = match (drives.wave, pins.next(), pins.next()) {
            (Some(wave), ..) => At::One(wave.pin),
            (None, Some(pin), None) => At::One(pin),
            _ => At::All,
        };
        let page = if drives.wave.is_some() { Page::Wave { selected: 0 } } else { Page::Pad };
        let control = Self { drives, ..Self::on(at, page) };
        match drives.wave {
            Some(Wave { hertz, pulse, .. }) => Self { hertz, pulse, ..control },
            None => control,
        }
    }

    /// The same, for one that is only read.
    pub fn watching(Input { pin, pull, times }: Input) -> Self {
        let page = Page::Level { selected: 0, pull, reading: None, cleared: 0 };
        Self { times, ..Self::on(At::One(pin), page) }
    }

    /// The pin that did not get to its level.
    pub const fn shorted(&self) -> Option<Pin> {
        match self.page {
            Page::Shorted(pin) => Some(pin),
            _ => self.shorted,
        }
    }

    /// What the pin that is only read said last.
    pub const fn reading(&self) -> Option<Reading> {
        self.last
    }

    /// How long it stayed at each level.
    pub fn stays(&self) -> &[PinsWatchResultStay] {
        self.stays.get(..self.stays_count).unwrap_or(&self.stays)
    }

    fn stayed(&mut self, us: u32) {
        if self.stays_count == STAYS {
            self.stays.rotate_left(1);
            self.stays_count -= 1;
        }
        if let Some(place) = self.stays.get_mut(self.stays_count) {
            *place = PinsWatchResultStay { us };
            self.stays_count += 1;
        }
    }

    /// The hole of the pin, for the list where it came from.
    pub fn number(&self) -> Option<u8> {
        self.at.pin().map(Pin::number)
    }

    fn is_high(&self) -> bool {
        self.drives.high & self.at.bits() == self.at.bits()
    }

    fn is_low(&self) -> bool {
        self.drives.low & self.at.bits() == self.at.bits()
    }

    fn has_wave(&self) -> bool {
        self.drives.wave.is_some_and(|wave| Some(wave.pin) == self.at.pin())
    }

    /// Whether these pins do anything.
    fn is_in_use(&self) -> bool {
        (self.drives.high | self.drives.low) & self.at.bits() != 0 || self.has_wave() || self.all_have_a_wave()
    }

    fn all_have_a_wave(&self) -> bool {
        self.at == At::All && self.drives.wave.is_some()
    }

    fn let_go(&mut self) {
        let others = !self.at.bits();
        self.drives.high &= others;
        self.drives.low &= others;
        if self.has_wave() || self.at == At::All {
            self.drives.wave = None;
        }
    }

    fn set(&mut self, is_high: bool) {
        self.let_go();
        let bits = self.at.bits();
        if is_high { self.drives.high |= bits } else { self.drives.low |= bits }
    }

    /// What the pins do now: what the keys made them do, or else what the last look saw.
    fn now(&self) -> Both {
        let seen = |pin: Pin| self.uses.get(usize::from(pin.number()) - 1).copied().unwrap_or_default();
        words_of(match self.at {
            _ if self.is_high() => Use::High,
            _ if self.is_low() => Use::Low,
            At::One(_) if self.has_wave() => Use::Wave,
            At::One(pin) => seen(pin),
            At::All if self.is_in_use() => return MIXED,
            At::All => Pin::ALL.into_iter().map(seen).find(|now| *now != Use::Free).unwrap_or(Use::Free),
        })
    }

    fn title(&self, sight: &Sight<'_, Options>) -> Text<16> {
        self.at.pin().map_or(Text::of(sight.say(ALL_PINS)), |pin| label(pin.number(), sight))
    }

    /// The rows of the page behind Down.
    fn more(&self) -> impl Iterator<Item = Act> + Clone + use<> {
        let pin = self.at.pin();
        [Act::High, Act::Low, Act::Level, Act::Wave, Act::LetGo].into_iter().filter(move |does| match does {
            Act::Level => pin.is_some(),
            Act::Wave => pin.is_some_and(Pin::makes_waves),
            _ => true,
        })
    }

    /// The rows of the page about the level.
    fn level(&self) -> impl Iterator<Item = Shows> + Clone + use<> {
        let measures = self.at.pin().is_some_and(Pin::measures);
        let all = [Shows::Level, Shows::Voltage, Shows::Pull, Shows::Changes];
        all.into_iter().filter(move |shows| measures || *shows != Shows::Voltage)
    }

    fn show_pad(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>, title: &str) {
        let is_driving = self.drives.is_driving();
        let near = |by| {
            let (at, _) = self.at.turned(by)?;
            Some(Side::shows(at.pin().map_or(sight.say(ALL), |pin| letters(pin.number()))))
        };
        let up = if self.is_in_use() { LET_GO } else { STAY_HIGH };
        let more = sight.say(MORE);
        let down = if is_driving { Side::once(more) } else { Side::shows(more) };
        // What is driven stays so, and nothing else does.
        let center = match (is_driving && !self.is_held, self.is_high()) {
            (false, _) => HOLD_HIGH,
            (true, false) => STAY_HIGH,
            (true, true) => STAY_LOW,
        };
        let pad = Pad {
            vertical: Axis::Pair(Some(Side::once(sight.say(up))), Some(down)),
            horizontal: Axis::Pair(near(-1), near(1)),
            center: Action::at_once(sight.say(center)).sends(),
            pressed: self.is_held.then_some(Key::Ok),
        };
        // What is inside of the device has no hole.
        let one = self.number().map(|number| [number]);
        let pins: &[u8] = match &one {
            Some(one @ [1..=18]) => one,
            Some(_) => &[],
            None => CONTROLLED,
        };
        let now = Some(sight.say(self.now()));
        to.view("pin", &View { now, pins, ..View::new(Name(title), Content::Pad(pad)) });
    }

    fn show_more(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>, title: &str) {
        let is_driving = self.drives.is_driving();
        let open = guarded(Action::press(sight.say(common::OPEN)), is_driving);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(does) = self.more().nth(at) else { return };
            let sends = |words| Row::of(Action::press(sight.say(words)).sends());
            show(match does {
                Act::High => sends(STAY_HIGH).detail(Detail::Chosen(self.is_high())),
                Act::Low => sends(STAY_LOW).detail(Detail::Chosen(self.is_low())),
                Act::Level => Row::new(sight.say(READ_LEVEL), open),
                Act::Wave => Row::new(sight.say(SQUARE_WAVE), open).detail(Detail::Chosen(self.has_wave())),
                Act::LetGo => Row::of(guarded(Action::press(sight.say(LET_GO)), is_driving)),
            });
        };
        let list = List { count: self.more().count(), selected, row: &row, empty: None };
        to.view("pin.more", &View::new(Name(title), Content::Menu(list)));
    }

    fn show_level(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>, title: &str) {
        let Page::Level { pull, reading, cleared, .. } = &self.page else { return };
        let is_driving = self.drives.is_driving();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(shows) = self.level().nth(at) else { return };
            match shows {
                Shows::Level => {
                    let level = reading.map(|reading| if reading.is_high { words::HIGH } else { words::LOW });
                    let level = level.map_or("", |level| sight.say(level));
                    show(Row::fact(sight.say(LEVEL), "").detail(Detail::News(level.into())));
                }
                Shows::Voltage => {
                    let now = reading.and_then(|reading| reading.volts);
                    let now = now.map(|now| measured(now, sight.language()));
                    let now = now.map(|now| Text::<12>::from_format(format_args!("{}\u{a0}V", now.as_str())));
                    let open = guarded(Action::press(sight.say(common::OPEN)), is_driving);
                    let volts = now.unwrap_or_default();
                    show(Row::new(sight.say(words::VOLTAGE), open).detail(Detail::News(volts.as_str().into())));
                }
                Shows::Pull => {
                    let words = match pull {
                        Pull::None => sight.say(words::NONE),
                        Pull::Up => "Pull-up",
                        Pull::Down => "Pull-down",
                    };
                    show(Row::new(sight.say(PULL), change(sight, is_driving)).detail(Detail::Choice(words.into())));
                }
                Shows::Changes => {
                    let changes = reading.map_or(0, |reading| reading.changes.wrapping_sub(*cleared));
                    let changes = Text::<12>::from_format(format_args!("{changes}"));
                    let clear = Action::press(sight.say(CLEAR));
                    show(Row::new(sight.say(CHANGES), clear).detail(Detail::News(changes.as_str().into())));
                }
            }
        };
        let list = List { count: self.level().count(), selected, row: &row, empty: None };
        to.view("pin.level", &View::new(Name(title), Content::Menu(list)));
    }

    fn show_wave(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>, title: &str) {
        let is_on = self.has_wave();
        let is_driving = self.drives.is_driving();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match at {
            0 => {
                let turn = Action::press(sight.say(if is_on { words::TURN_OFF } else { words::TURN_ON })).sends();
                show(Row::new(sight.say(words::WAVE), turn).detail(Detail::Switch(is_on)));
            }
            1 => {
                let hertz = hertz(self.hertz, sight.language());
                let open = guarded(Action::press(sight.say(common::OPEN)), is_driving);
                show(Row::new(sight.say(FREQUENCY), open).detail(Detail::Text(hertz.as_str().into())));
            }
            _ => {
                let pulse = Text::<8>::from_format(format_args!("{} %", self.pulse));
                show(
                    Row::new(sight.say(PULSE), change(sight, is_driving)).detail(Detail::Choice(pulse.as_str().into())),
                );
            }
        };
        to.view(
            "pin.wave",
            &View::new(Name(title), Content::Menu(List { count: 3, selected, row: &row, empty: None })),
        );
    }

    fn touch_pad(&mut self, touch: Touch, is_ok: bool, around: &mut Near<'_, '_>) -> Went {
        if self.is_held {
            if touch != Touch::Release(Key::Ok) {
                return Change::Stay.into();
            }
            (self.is_held, self.drives) = (false, Drive::default());
            return Change::Moved.into();
        }
        let is_driving = self.drives.is_driving();
        if is_ok {
            self.set(!self.is_high());
            self.is_held = !is_driving;
            return Change::Moved.into();
        }
        match touch {
            Touch::Press(Key::Up) => {
                if self.is_in_use() {
                    self.let_go();
                } else {
                    self.set(true);
                }
                Change::Moved.into()
            }
            Touch::Press(Key::Down) => {
                self.page = Page::More { selected: 0 };
                Change::Opened.into()
            }
            Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right)) => {
                let turned = self.at.turned(if key == Key::Left { -1 } else { 1 });
                let Some((at, last)) = turned else { return Change::Stay.into() };
                (self.at, around.options.pin) = (at, last);
                // What stays high goes on, and only what the keys are about is another one.
                if is_driving { Change::Stay } else { Change::Keys }.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn touch_more(&mut self, selected: usize, touch: Touch, is_ok: bool) -> Went {
        if is_ok {
            let act = self.more().nth(selected);
            match act {
                Some(Act::High) => self.set(true),
                Some(Act::Low) => self.set(false),
                Some(Act::LetGo) => self.let_go(),
                Some(Act::Level) => {
                    self.let_go();
                    self.page = Page::Level { selected: 0, pull: Pull::None, reading: None, cleared: 0 };
                    return Change::Opened.into();
                }
                Some(Act::Wave) => {
                    self.page = Page::Wave { selected: 0 };
                    return Change::Opened.into();
                }
                None => {}
            }
            return Change::Moved.into();
        }
        let count = self.more().count();
        self.page = Page::More { selected: step(selected, count, touch) };
        self.moved(touch)
    }

    /// Another row is selected, and what is driven goes on.
    fn moved(&self, touch: Touch) -> Went {
        if self.drives.is_driving() || !is_move(touch) { Change::Stay } else { Change::Moved }.into()
    }

    fn touch_level(&mut self, touch: Touch, is_ok: bool) -> Went {
        let count = self.level().count();
        let Page::Level { selected, .. } = self.page else { return Change::Stay.into() };
        let shows = self.level().nth(selected);
        let Page::Level { selected, pull, reading, cleared } = &mut self.page else { return Change::Stay.into() };
        match (shows, turn(touch, is_ok)) {
            (Some(Shows::Pull), Some(by)) => {
                let all = [Pull::None, Pull::Up, Pull::Down];
                *pull = all[turned_around(*pull as usize, by, all.len())];
                return Change::Moved.into();
            }
            (Some(Shows::Voltage), _) if is_ok => {
                self.page = Page::Voltage(Voltage::new(*pull));
                return Change::Opened.into();
            }
            (Some(Shows::Changes), _) if is_ok => {
                *cleared = reading.map_or(0, |reading| reading.changes);
                return Change::Stay.into();
            }
            _ => *selected = step(*selected, count, touch),
        }
        self.moved(touch)
    }

    fn touch_wave(&mut self, selected: usize, touch: Touch, is_ok: bool) -> Went {
        let Some(pin) = self.at.pin() else { return Change::Stay.into() };
        match (selected, turn(touch, is_ok)) {
            (0, Some(_)) if !matches!(touch, Touch::Repeat(_)) => {
                let is_on = self.has_wave();
                self.let_go();
                if !is_on {
                    self.drives.wave = Some(Wave { pin, hertz: self.hertz, pulse: self.pulse });
                }
                return Change::Moved.into();
            }
            (1, _) if is_ok => {
                self.page =
                    Page::Frequency(Dial::new(Text::<8>::from_format(format_args!("{:06}", self.hertz)).as_str()));
                return Change::Opened.into();
            }
            (2, Some(by)) => {
                self.pulse = (i32::from(self.pulse) + 5 * by as i32).clamp(5, 95) as u8;
                self.follow_wave();
                return Change::Moved.into();
            }
            (0 | 1, Some(_)) => return Change::Stay.into(),
            _ => self.page = Page::Wave { selected: step(selected, 3, touch) },
        }
        self.moved(touch)
    }

    /// What is on takes a new number at once.
    fn follow_wave(&mut self) {
        let (hertz, pulse, has_wave) = (self.hertz, self.pulse, self.has_wave());
        if let Some(wave) = self.drives.wave.as_mut().filter(|_| has_wave) {
            (wave.hertz, wave.pulse) = (hertz, pulse);
        }
    }

    /// One page up.
    fn up(&mut self) -> Went {
        self.page = match &self.page {
            Page::Pad => return Went::Back,
            Page::Shorted(_) | Page::More { .. } => Page::Pad,
            Page::Level { .. } => Page::More { selected: self.row(Act::Level) },
            Page::Voltage(voltage) => Page::Level { selected: 1, pull: voltage.pull, reading: None, cleared: 0 },
            Page::Wave { .. } => Page::More { selected: self.row(Act::Wave) },
            Page::Frequency(_) => Page::Wave { selected: 1 },
        };
        Change::Returned.into()
    }

    fn row(&self, does: Act) -> usize {
        self.more().position(|other| other == does).unwrap_or(0)
    }
}

impl Tool for Control {
    fn nature(&self) -> Nature {
        let says = match self.page {
            Page::Shorted(_) => Says::Signal(Signal::Failed),
            _ if self.is_held => Says::SendingWhileHeld,
            _ if self.drives.is_driving() => Says::Signal(Signal::Sending),
            _ => Says::Nothing,
        };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title(sight);
        let title = title.as_str();
        match &self.page {
            Page::Pad => self.show_pad(to, sight, title),
            Page::Shorted(pin) => {
                let title = label(pin.number(), sight);
                let content = message(Picture::Icon(Icon::Warning), sight.say(SHORTED), sight.say(WAS_LET_GO));
                let action = Some(Action::press(sight.say(GOT_IT)));
                to.view("pin.shorted", &View { action, ..View::new(Name(title.as_str()), content) });
            }
            Page::More { selected } => self.show_more(*selected, to, sight, title),
            Page::Level { selected, .. } => self.show_level(*selected, to, sight, title),
            Page::Voltage(voltage) => {
                let number = voltage.now.map_or(Text::of("-"), |now| measured(now, sight.language()));
                let samples = voltage.samples.get(..voltage.count).unwrap_or_default();
                let graph = Graph { number: number.as_str(), unit: "V", samples, threshold: 100, marks: None };
                let action = Action::press(sight.say(if voltage.is_paused { GO_ON } else { PAUSE }));
                let action = Some(guarded(action, self.drives.is_driving()));
                to.view("pin.voltage", &View { action, ..View::new(Name(title), Content::Graph(graph)) });
            }
            Page::Wave { selected } => self.show_wave(*selected, to, sight, title),
            Page::Frequency(dial) => {
                let typed = typed(dial).unwrap_or(0);
                let is_right = HERTZ.contains(&typed);
                let action = guarded(Action::press(sight.say(common::USE)), self.drives.is_driving());
                let note = match typed {
                    _ if is_right => RANGE,
                    0 => AT_LEAST,
                    _ => AT_MOST,
                };
                let dialing = Dialing { dial, unit: "Hz", note: sight.say(note) };
                let view = View::new(Name(sight.say(FREQUENCY)), Content::Dial(dialing));
                to.view("pin.frequency", &View { action: is_right.then_some(action), ..view });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Near<'_, '_>) -> Went {
        if is_back(touch) {
            return self.up();
        }
        match &mut self.page {
            Page::Pad => self.touch_pad(touch, is_ok, around),
            Page::Shorted(_) if is_ok => self.up(),
            Page::Shorted(_) => Change::Stay.into(),
            Page::More { selected } => {
                let selected = *selected;
                self.touch_more(selected, touch, is_ok)
            }
            Page::Level { .. } => self.touch_level(touch, is_ok),
            Page::Voltage(voltage) if is_ok => {
                voltage.is_paused = !voltage.is_paused;
                Change::Moved.into()
            }
            Page::Voltage(_) => Change::Stay.into(),
            Page::Wave { selected } => {
                let selected = *selected;
                self.touch_wave(selected, touch, is_ok)
            }
            Page::Frequency(dial) if is_ok => {
                self.hertz = typed(dial).unwrap_or(self.hertz).clamp(*HERTZ.start(), *HERTZ.end());
                self.follow_wave();
                self.page = Page::Wave { selected: 1 };
                // The wave that is on goes on with it, which it does not on the way back.
                if self.drives.is_driving() { Change::Opened } else { Change::Returned }.into()
            }
            Page::Frequency(dial) => {
                if let Touch::Press(key) | Touch::Repeat(key) = touch {
                    dial.press(key);
                }
                self.moved(touch)
            }
        }
    }

    fn stop(&mut self) -> Went {
        if self.drives.is_driving() {
            (self.drives, self.is_held) = (Drive::default(), false);
            return Change::Returned.into();
        }
        if matches!(self.page, Page::Pad) && !self.is_blind {
            self.is_blind = true;
            return Change::Returned.into();
        }
        self.up()
    }

    fn does(&self) -> Option<Does> {
        let input = |pull| self.at.pin().map(|pin| Input { pin, pull, times: self.times });
        let reads = match &self.page {
            Page::Level { pull, .. } | Page::Voltage(Voltage { pull, .. }) => input(*pull),
            _ => None,
        };
        let drive = Drive { reads, ..self.drives };
        if drive.is_driving() || reads.is_some() {
            return Some(Does::Drive(drive));
        }
        (matches!(self.page, Page::Pad) && !self.is_blind).then_some(Does::Look)
    }

    fn begins(&mut self, _: &Does) {
        if let Page::Level { cleared, .. } = &mut self.page {
            *cleared = 0;
        }
        self.stays_count = 0;
    }

    fn heard(&mut self, does: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        if *does == Does::Look {
            match told {
                Told::Found(Found::Header(look)) => self.uses = look.uses,
                Told::Over(ending) => self.is_blind = ending != Ending::Done,
                _ => {}
            }
            return Change::Stay.into();
        }
        if let Told::Found(Found::Level(reading)) = &told {
            self.last = Some(*reading);
        }
        if matches!(told, Told::Over(_))
            && let Some(pin) = self.shorted.take()
        {
            (self.page, self.drives, self.is_held) = (Page::Shorted(pin), Drive::default(), false);
            return Change::Opened.into();
        }
        match (told, &mut self.page) {
            (Told::Found(Found::Shorted(pin)), _) => {
                self.shorted = Some(pin);
                Change::Stay.into()
            }
            (Told::Found(Found::Stays(stays)), _) => {
                stays.all().iter().for_each(|us| self.stayed(*us));
                Change::Stay.into()
            }
            (Told::Found(Found::Level(now)), Page::Level { reading, .. }) => {
                *reading = Some(now);
                Change::Stay.into()
            }
            (Told::Found(Found::Level(Reading { volts: Some(volts), .. })), Page::Voltage(voltage))
                if !voltage.is_paused =>
            {
                voltage.see(volts);
                Change::Stay.into()
            }
            (Told::Over(_), page) => {
                if matches!(page, Page::Level { .. } | Page::Voltage(_)) {
                    *page = Page::More { selected: 2 };
                }
                (self.drives, self.is_held) = (Drive::default(), false);
                Change::Returned.into()
            }
            _ => Change::Stay.into(),
        }
    }
}

fn typed(dial: &Dial) -> Option<u32> {
    dial.text().parse().ok()
}

impl Control {
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let on = |at, page| Self { uses: [Use::Free; Pin::PLACES], ..Self::on(at, page) };
        let (two, three, five) = (At::One(Pin::A7), At::One(Pin::A6), At::One(Pin::B3));
        let level = |selected, reading| Page::Level { selected, pull: Pull::Up, reading: Some(reading), cleared: 0 };

        give("", on(two, Page::Pad));
        give("all", on(At::All, Page::Pad));
        give("reserved", on(At::One(Pin::B8), Page::Pad));
        give("in-use", Self { uses: [Use::InUse; Pin::PLACES], ..on(five, Page::Pad) });
        give("driven", Self { drives: Drive { high: Pin::A7.bit(), ..Drive::default() }, ..on(two, Page::Pad) });
        give("", on(five, Page::Shorted(Pin::B3)));
        give("", on(two, Page::More { selected: 0 }));
        give("all", on(At::All, Page::More { selected: 2 }));
        give("", on(three, level(2, Reading { is_high: true, changes: 1204, volts: Some(Pin::MOST_VOLTS) })));
        give("digital", on(five, level(0, Reading { is_high: false, changes: 3, volts: None })));
        let mut voltage = Voltage::new(Pull::None);
        for at in 0..MEASURES as u16 {
            voltage.see(100 + at * 9 % 70 + at * 2);
        }
        give("", on(three, Page::Voltage(voltage)));
        let mut voltage = Voltage::new(Pull::None);
        voltage.see(Pin::MOST_VOLTS);
        voltage.is_paused = true;
        give("paused", on(three, Page::Voltage(voltage)));
        give("", on(two, Page::Wave { selected: 1 }));
        give("", on(two, Page::Frequency(Dial::new("001000"))));
        give("too-high", on(two, Page::Frequency(Dial::new("200001"))));
        give("too-low", on(two, Page::Frequency(Dial::new("000000"))));
    }
}
