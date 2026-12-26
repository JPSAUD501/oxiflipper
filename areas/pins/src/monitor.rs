// SPDX-License-Identifier: GPL-3.0-only

//! What comes in on a serial pin, as text. It sends nothing, unless the person turns on the echo.

use oxiflipper_design::{
    Action, Content, Detail, Icon, Line, List, Message, Name, Page, Picture, Progress, Reading, Row, Scroll, Signal,
    Text, Touch, View, leap,
};
use oxiflipper_ports::Uart;
use oxiflipper_ui::{Both, Change, Choice as _, Nature, Says, Shown, Sight, Told, words::common};

use crate::{
    baud::{self, Typing},
    log::{LENT, Log},
    options::{Options, turned},
    tool::{Near, Tool, Went, Wires, change, guarded, is_back, is_move, is_upright, message, size, turn},
    words,
    work::{Broken, Does, Found, Many, SerialLine, Talk},
};

const YOUR_BOARD: Both = Both("Your board", "Sua placa");
/// As they are printed on the board, so its input is where the Flipper sends.
const ON_FIRST: Wires<'static> = &[(11, "GND"), (13, "RX"), (14, "TX")];
const ON_SECOND: Wires<'static> = &[(15, "RX"), (16, "TX"), (18, "GND")];
const WIRE_13: Both = Both("Wire pin 13 to the input of the other side", "Ligue o pino 13 à entrada do outro lado");
const WIRE_15: Both = Both("Wire pin 15 to the input of the other side", "Ligue o pino 15 à entrada do outro lado");
const SENDING: Both = Both("Sending", "Enviando");
const SENT: Both = Both("Sent", "Enviou");
const OPTIONS: Both = Both("Options", "Opções");
const LISTEN: Both = Both("Listen", "Ouvir");
const BITS: Both = Both("Data bits", "Bits");
const STOP_BITS: Both = Both("Stop bits", "Parada");
const CODES: Both = Both("Codes", "Códigos");
const ECHO: Both = Both("Echo", "Eco");
const CLEAR: Both = Both("Clear", "Limpar");

const BAD_BYTE: Both = Both("[bad byte]", "[byte ruim]");
const NOISE: Both = Both("[noise]", "[ruído]");
const LOST_BYTES: Both = Both("[lost bytes]", "[bytes perdidos]");
const WRONG_PARITY: Both = Both("[wrong parity]", "[paridade errada]");
const QUIET: Both = Both("[pause]", "[pausa]");

pub(crate) struct Monitor {
    log: Log,
    scroll: Scroll,
    line: SerialLine,
    page: At,
    is_on: bool,
    echoes: bool,
    /// The last thing that came was an error, and the person heard so.
    is_broken: bool,
    /// A program talks here, or did.
    talk: Option<Talking>,
}

/// What a program says and hears. The bytes are at the end of the [`Log`]: first those that go out, up to
/// [`Talk::MOST`], and then those that came.
struct Talking {
    says: usize,
    heard: usize,
    waits: Option<u32>,
    quiet: Option<u32>,
    has_said: bool,
    /// How often something was wrong on the line.
    broken: u32,
}

const _: () = assert!(LENT == 2 * Talk::MOST);

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard or the name in")]
enum At {
    Text,
    Options { selected: usize },
    Speed(Typing),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shows {
    Speed,
    Other,
    Bits,
    Parity,
    Stop,
    Pins,
    Codes,
    Echo,
    Clear,
}

const ROWS: [Shows; 9] = [
    Shows::Speed,
    Shows::Other,
    Shows::Bits,
    Shows::Parity,
    Shows::Stop,
    Shows::Pins,
    Shows::Codes,
    Shows::Echo,
    Shows::Clear,
];

impl Monitor {
    /// Whether it has something that does not come again. What a program asked for it has already.
    pub fn has_heard(&self) -> bool {
        self.talk.is_none() && !self.log.is_empty()
    }

    /// As a program asked for it.
    pub fn talking(talk: &Talk) -> Self {
        let mut log = Log::lending();
        let says = talk.says.bytes();
        log.lent_mut().iter_mut().zip(says).for_each(|(place, byte)| *place = *byte);
        let (waits, quiet) = (talk.waits, talk.quiet);
        let talk_of = Talking { says: says.len(), heard: 0, waits, quiet, has_said: false, broken: 0 };
        Self { log, line: talk.line, talk: Some(talk_of), ..Self::new(&Options::default()) }
    }

    /// How many bytes went out for a program.
    pub fn said(&self) -> usize {
        self.talk.as_ref().filter(|talk| talk.has_said).map_or(0, |talk| talk.says)
    }

    /// What came for a program, as it came, and how often something was wrong.
    pub fn answer(&self) -> (&[u8], u32) {
        let Some(talk) = &self.talk else { return (&[], 0) };
        (self.log.lent().get(Talk::MOST..Talk::MOST + talk.heard).unwrap_or_default(), talk.broken)
    }

    /// It listens at once, and echoes nothing.
    pub fn new(options: &Options) -> Self {
        Self {
            log: Log::new(),
            scroll: Scroll::end(),
            line: options.line(),
            page: At::Text,
            is_on: true,
            echoes: false,
            is_broken: false,
            talk: None,
        }
    }

    fn show_text(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = sight.say(words::MONITOR);
        let action = Action::press(sight.say(if self.is_on { OPTIONS } else { LISTEN }));
        // While a program talks its line is not the one of the options.
        let action = (self.talk.is_none() || !self.is_on).then(|| guarded(action, self.echoes));
        let back = self.is_on.then(|| sight.say(common::STOP));
        if self.log.is_empty() {
            let says = self.talk.as_ref().map_or(0, |talk| talk.says);
            if says == 0 {
                let wires = if self.line.uart == Uart::First { ON_FIRST } else { ON_SECOND };
                let body = Line::from_format(format_args!("{}, {} baud", sight.say(YOUR_BOARD), self.line.speed));
                let (picture, body) = (Picture::Pins(wires), body.as_str());
                // There is only room for it when the display is upright.
                let progress = (self.is_on && is_upright(sight)).then_some(Progress::Unknown);
                let content = Content::Message(Message { picture, heading: "", body, progress });
                return to.view("monitor", &View { action, back, ..View::new(Name(title), content) });
            }
            let wire = if self.line.uart == Uart::First { WIRE_13 } else { WIRE_15 };
            let body = Line::from_format(format_args!("{}. {} baud", sight.say(wire), self.line.speed));
            let does = sight.say(if self.is_on { SENDING } else { SENT });
            let sent = Text::<24>::from_format(format_args!("{does} {}", size(says as u32, sight.language()).as_str()));
            let picture = if self.is_on { Picture::Receiving(Icon::Pins) } else { Picture::Icon(Icon::Pins) };
            let content = message(picture, sent.as_str(), body.as_str());
            return to.view("monitor", &View { action, back, ..View::new(Name(title), content) });
        }
        let page = Page { before: self.log.dropped, ..Page::of(Reading::Words(self.log.text()), &self.scroll) };
        to.view("monitor", &View { action, back, ..View::new(Name(title), Content::Page(page)) });
    }

    fn show_options(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let (options, echoes) = (sight.options, self.echoes);
        let change = change(sight, echoes);
        let choice =
            |name: Both, words: Both| Row::new(sight.say(name), change).detail(Detail::Choice(sight.say(words).into()));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(shows) = ROWS.get(at) else { return };
            match shows {
                Shows::Speed => {
                    let speed = Text::<12>::from_format(format_args!("{}", options.monitor_speed.get()));
                    show(Row::new(sight.say(words::SPEED), change).detail(Detail::Choice(speed.as_str().into())));
                }
                Shows::Other => {
                    let open = guarded(Action::press(sight.say(common::OPEN)), echoes);
                    let is_typed = baud::is_typed(options.monitor_speed);
                    show(Row::new(sight.say(words::OTHER_SPEED), open).detail(Detail::Chosen(is_typed)));
                }
                Shows::Bits => show(choice(BITS, options.monitor_bits.words())),
                Shows::Parity => show(choice(words::PARITY, options.monitor_parity.words())),
                Shows::Stop => show(choice(STOP_BITS, options.monitor_stop.words())),
                Shows::Pins => show(choice(words::PINS, options.monitor_pins.words())),
                Shows::Codes => {
                    show(Row::new(sight.say(CODES), change).detail(Detail::Switch(options.monitor_codes)));
                }
                Shows::Echo => {
                    let turn = if echoes { words::TURN_OFF } else { words::TURN_ON };
                    let turn = Action::press(sight.say(turn)).sends();
                    show(Row::new(Name(sight.say(ECHO)), turn).detail(Detail::Switch(echoes)));
                }
                Shows::Clear => show(Row::of(guarded(Action::press(sight.say(CLEAR)), echoes))),
            }
        };
        let list = List { count: ROWS.len(), selected, row: &row, empty: None };
        to.view("monitor.options", &View::new(Name(sight.say(OPTIONS)), Content::Menu(list)));
    }

    fn touch_options(&mut self, selected: usize, touch: Touch, is_ok: bool, options: &mut Options) -> Went {
        let shows = ROWS.get(selected);
        let is_again = matches!(touch, Touch::Repeat(_));
        if let (Some(shows), Some(by)) = (shows, turn(touch, is_ok)) {
            match shows {
                Shows::Speed => options.monitor_speed = baud::turned(options.monitor_speed, by),
                Shows::Bits => options.monitor_bits = turned(options.monitor_bits, by),
                Shows::Parity => options.monitor_parity = turned(options.monitor_parity, by),
                Shows::Stop => options.monitor_stop = turned(options.monitor_stop, by),
                Shows::Pins => options.monitor_pins = turned(options.monitor_pins, by),
                Shows::Codes | Shows::Echo if is_again => return Change::Stay.into(),
                Shows::Codes => options.monitor_codes = !options.monitor_codes,
                // It may have stopped listening behind the options.
                Shows::Echo => (self.is_on, self.echoes) = (self.is_on || !self.echoes, !self.echoes),
                Shows::Other if is_ok => {
                    self.page = At::Speed(Typing::new(options.monitor_speed));
                    return Change::Opened.into();
                }
                Shows::Clear if is_ok => {
                    self.log.clear();
                    self.scroll = Scroll::end();
                }
                Shows::Other | Shows::Clear => return self.choose(selected, touch),
            }
            self.line = options.line();
            return Change::Moved.into();
        }
        self.choose(selected, touch)
    }

    fn choose(&mut self, selected: usize, touch: Touch) -> Went {
        if !is_move(touch) {
            return Change::Stay.into();
        }
        self.page = At::Options { selected: leap(selected, ROWS.len(), touch) };
        if self.echoes { Change::Stay } else { Change::Moved }.into()
    }
}

impl Tool for Monitor {
    fn nature(&self) -> Nature {
        let says = match self.page {
            _ if self.echoes => Says::Signal(Signal::Sending),
            _ if self.is_on && self.talk.as_ref().is_some_and(|talk| talk.says > 0) => Says::Signal(Signal::Sending),
            At::Text if self.is_on => Says::Signal(Signal::Working),
            // It goes on listening behind them, and Back only goes one step up.
            _ => Says::Nothing,
        };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match &self.page {
            At::Text => self.show_text(to, sight),
            At::Options { selected } => self.show_options(*selected, to, sight),
            At::Speed(typing) => typing.show("monitor.speed", self.echoes, to, sight),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Near<'_, '_>) -> Went {
        let is_back = is_back(touch);
        match &mut self.page {
            At::Text if is_back => return Went::Back,
            At::Text if is_ok && self.is_on && self.talk.is_some() => return Change::Stay.into(),
            At::Text if is_ok && self.is_on => self.page = At::Options { selected: 0 },
            At::Text if is_ok => {
                if self.talk.take().is_some() {
                    self.log.take_back();
                    self.line = around.options.line();
                }
                self.is_on = true;
                return Change::Moved.into();
            }
            At::Text => {
                self.scroll.touch(touch);
                return Change::Stay.into();
            }
            At::Options { .. } if is_back => {
                self.page = At::Text;
                return Change::Returned.into();
            }
            At::Options { selected } => {
                let selected = *selected;
                return self.touch_options(selected, touch, is_ok, around.options);
            }
            At::Speed(typing) => {
                if !is_ok && !is_back {
                    typing.touch(touch);
                    return if self.echoes { Change::Stay } else { Change::Moved }.into();
                }
                if let Some(speed) = typing.speed().filter(|_| is_ok) {
                    around.options.monitor_speed = speed;
                    self.line = around.options.line();
                }
                self.page = At::Options { selected: 1 };
                return if self.echoes { Change::Opened } else { Change::Returned }.into();
            }
        }
        Change::Opened.into()
    }

    fn stop(&mut self) -> Went {
        if !matches!(self.page, At::Text) && self.echoes {
            self.echoes = false;
        } else {
            (self.is_on, self.echoes) = (false, false);
        }
        Change::Returned.into()
    }

    fn again(&mut self) {
        self.is_on = true;
    }

    fn does(&self) -> Option<Does> {
        let Some(talk) = self.talk.as_ref().filter(|_| self.is_on) else {
            return self.is_on.then_some(Does::Hear { line: self.line, echoes: self.echoes });
        };
        let (says, _) = Many::new(self.log.lent().get(..talk.says).unwrap_or_default());
        Some(Does::Talk(Talk { line: self.line, says, waits: talk.waits, quiet: talk.quiet }))
    }

    fn heard(&mut self, _: &Does, told: Told<Found>, around: &mut Near<'_, '_>) -> Went {
        match told {
            Told::Found(Found::Said(said)) => {
                self.log.hear(said.bytes());
                if let Some(talk) = &mut self.talk {
                    let into = self.log.lent_mut().get_mut(Talk::MOST + talk.heard..).unwrap_or_default();
                    talk.heard += into.iter_mut().zip(said.bytes()).map(|(place, byte)| *place = *byte).count();
                }
                self.is_broken = false;
                Change::Heard(Signal::ByteIn).into()
            }
            Told::Found(Found::SaidAll) => {
                if let Some(talk) = &mut self.talk {
                    talk.has_said = true;
                }
                Change::Stay.into()
            }
            Told::Found(Found::Broken(broken)) => {
                if let Some(talk) = &mut self.talk {
                    talk.broken += 1;
                }
                let is_quiet = broken == Broken::Quiet;
                if is_quiet && !around.options.monitor_codes {
                    return Change::Stay.into();
                }
                let note = match broken {
                    Broken::Frame => BAD_BYTE,
                    Broken::Noise => NOISE,
                    Broken::Missed => LOST_BYTES,
                    Broken::Parity => WRONG_PARITY,
                    Broken::Quiet => QUIET,
                };
                self.log.note(note.of(around.settings().language));
                if is_quiet || self.is_broken {
                    return Change::Stay.into();
                }
                self.is_broken = true;
                Change::Heard(Signal::ByteBroken).into()
            }
            Told::Over(_) => {
                (self.is_on, self.echoes) = (false, false);
                Change::Returned.into()
            }
            _ => Change::Stay.into(),
        }
    }
}

impl Monitor {
    /// The pictures have the settings of a new device.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let new = || Self::new(&Options::default());
        let with = |text: &str| {
            let mut monitor = new();
            monitor.log.hear(text.as_bytes());
            monitor
        };
        give("", new());
        give("stopped", Self { is_on: false, ..new() });
        let line = SerialLine { uart: Uart::Second, ..new().line };
        give("second", Self { line, ..new() });
        let mut monitor =
            with("\x1b[0;32mI (31) boot: ESP-IDF v5.1\x1b[0m\r\n\x1b[0;32mI (31) boot: chip revision: v1.0\x1b[0m\r\n");
        monitor.log.note(BAD_BYTE.0);
        monitor.log.hear(b"I (42) wifi: ready\r\n> ");
        give("text", monitor);
        give("", Self { page: At::Options { selected: 0 }, ..new() });
        give("echo", Self { page: At::Options { selected: 7 }, ..new() });
        let line = Options::default().line();
        let talk = |says: &[u8]| Talk { line, says: Many::new(says).0, waits: Some(1000), quiet: None };
        give("sending", Self::talking(&talk(b"AT+GMR\r\n")));
        give("sent", Self { is_on: false, ..Self::talking(&talk(b"AT+GMR\r\n")) });
        let mut monitor = Self::talking(&talk(b"AT+GMR\r\n"));
        monitor.log.hear(b"AT version:2.4.0.0\r\nOK\r\n");
        give("answer", monitor);
        let typing = Typing::new(Options::default().monitor_speed);
        give("", Self { page: At::Speed(typing), ..new() });
    }
}
