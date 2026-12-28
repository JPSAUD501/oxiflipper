// SPDX-License-Identifier: GPL-3.0-only

//! The adapter from a serial port to USB: what goes through is on the same screen as what can be changed.

use oxiflipper_design::{Action, Content, Detail, Line, List, Name, Row, Signal, Text, Touch, View, leap};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, Change, Choice as _, Nature, Says, Shown, Sight, Stays, Told, words::common};

use crate::{
    baud::{self, Typing},
    options::{COMPUTER, Lines, Options, Port, SPEEDS, Speed, Usb, same, turned},
    tool::{Near, Tool, Went, change, guarded, is_back, is_move, size, turn},
    words,
    work::{Bridge, Computer, Does, Found, Many, Outgoing, Passed},
};

const ON_FIRST: Both = Both("On 13, 14", "Em 13, 14");
const ON_SECOND: Both = Both("On 15, 16", "Em 15, 16");
const TO_13: Both = Both("To pin 13", "Ao pino 13");
const TO_15: Both = Both("To pin 15", "Ao pino 15");
const FROM_14: Both = Both("From pin 14", "Do pino 14");
const FROM_16: Both = Both("From pin 16", "Do pino 16");
const LOST: Both = Both("Lost", "Perdidos");
const FORMAT: Both = Both("Format", "Formato");
const RTS_DTR: Both = same("RTS, DTR");
const INVERTED: Both = Both("Inverted", "Invertido");
const RS485: Both = Both("RS-485 pin", "Pino RS-485");
const SENDS_AT: Both = Both("Sends at", "Envia em");
const USB: Both = Both("USB port", "Porta USB");
const LIGHT: Both = Both("Keep light", "Luz acesa");
const PLUG_IN: Both = Both("Plug in the cable", "Ligue o cabo");
const OPEN_PORT: Both = Both("Open the port on the computer", "Abra a porta no PC");
const LINES_OFF: Both = Both(
    "Pins 15, 16 are serial now, so RTS and DTR are off",
    "Os pinos 15, 16 são da serial, então RTS e DTR estão desligados",
);
/// Ours is the first port when it is the only one. The computer picks its number.
const ONLY_ONE: Both =
    Both("Only one. The command line waits until you leave", "Só uma. A linha de comando espera você sair");
const TWO: Both = Both("Two. The computer sees COM or ttyACM 1", "Duas. No PC é COM ou ttyACM 1");

#[derive(Stays)]
pub(crate) struct Serial {
    selected: usize,
    how: Bridge,
    /// The settings that a program asked for, which are not those of the person.
    asked: Option<Options>,
    is_on: bool,
    keeps_light: bool,
    typing: Option<Typing>,
    passed: Passed,
    computer: Computer,
    /// From a program, until it went out.
    sends: Option<Outgoing>,
    /// How many of these there were.
    count: u32,
}

/// The rows, in their order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shows {
    On,
    To,
    From,
    Lost,
    Speed,
    Other,
    Format,
    Pins,
    Lines,
    Inverted,
    Rs485,
    SendsAt,
    Usb,
    Light,
}

const ROWS: [Shows; 14] = [
    Shows::On,
    Shows::To,
    Shows::From,
    Shows::Lost,
    Shows::Speed,
    Shows::Other,
    Shows::Format,
    Shows::Pins,
    Shows::Lines,
    Shows::Inverted,
    Shows::Rs485,
    Shows::SendsAt,
    Shows::Usb,
    Shows::Light,
];

impl Serial {
    /// Stopped, with the row that starts it.
    pub fn new(options: &Options) -> Self {
        Self {
            selected: 0,
            how: options.bridge(),
            asked: None,
            is_on: false,
            keeps_light: options.serial_light,
            typing: None,
            passed: Passed::default(),
            computer: Computer::default(),
            sends: None,
            count: 0,
        }
    }

    /// As a program asked for it.
    pub fn with(options: Options) -> Self {
        let started = Self::started(&options);
        Self { asked: Some(options), ..started }
    }

    /// A program has bytes for the pin. One waits at a time, so they go out in their order.
    pub fn say(&mut self, bytes: &[u8]) -> Result<(), ProblemCode> {
        let (bytes_out, taken) = Many::new(bytes);
        if taken == 0 || taken != bytes.len() {
            return Err(ProblemCode::Invalid);
        }
        if self.sends.is_some() {
            return Err(ProblemCode::Busy);
        }
        self.count = self.count.wrapping_add(1);
        self.sends = Some(Outgoing { number: self.count, bytes: bytes_out });
        Ok(())
    }

    pub const fn passed(&self) -> Passed {
        self.passed
    }

    pub const fn computer(&self) -> Computer {
        self.computer
    }

    /// The key that opened it said that it begins.
    pub fn started(options: &Options) -> Self {
        // Not on the switch, so that a second press of the key that opened it does not stop it.
        Self { selected: 1, is_on: true, ..Self::new(options) }
    }

    /// What goes through is under the switch, and how it goes comes after it. Nothing is lost until it is.
    fn rows(&self) -> impl Iterator<Item = Shows> + Clone + use<> {
        let has_lost = self.passed.lost > 0;
        ROWS.into_iter().filter(move |row| has_lost || *row != Shows::Lost)
    }

    fn row(&self) -> Shows {
        self.rows().nth(self.selected).unwrap_or(Shows::On)
    }

    /// The speed that is in force, with what is missing until there is one.
    fn speed(&self, options: &Options, is_selected: bool, sight: &Sight<'_, Options>) -> Line {
        if !options.serial_follows {
            return Line::from_format(format_args!("{}", options.serial_speed.get()));
        }
        match self.computer {
            Computer::Unplugged if self.is_on && is_selected => Line::of(sight.say(PLUG_IN)),
            Computer::Closed if self.is_on && is_selected => Line::of(sight.say(OPEN_PORT)),
            Computer::Open(speed) if self.is_on => Line::from_format(format_args!("{} {speed}", sight.say(COMPUTER))),
            _ => Line::of(sight.say(COMPUTER)),
        }
    }

    fn show_row(&self, at: usize, show: &mut dyn FnMut(Row<'_>), sight: &Sight<'_, Options>) {
        let (Some(shows), options) = (self.rows().nth(at), self.asked.as_ref().unwrap_or(sight.options)) else {
            return;
        };
        let is_second = options.serial_pins == Port::Second;
        let is_selected = at == self.selected;
        let change = change(sight, self.is_on);
        let choice =
            |name: Both, words: &'static str| Row::new(sight.say(name), change).detail(Detail::Choice(words.into()));
        let switch = |name: Both, is_on| Row::new(sight.say(name), change).detail(Detail::Switch(is_on));
        let count = |name: Both, bytes, show: &mut dyn FnMut(Row<'_>)| {
            show(Row::fact(sight.say(name), "").detail(Detail::News(size(bytes, sight.language()).as_str().into())));
        };
        match shows {
            Shows::On => {
                let turn = Action::press(sight.say(if self.is_on { words::TURN_OFF } else { words::TURN_ON })).sends();
                let name = Name(sight.say(if is_second { ON_SECOND } else { ON_FIRST }));
                show(Row::new(name, turn).detail(Detail::Switch(self.is_on)));
            }
            Shows::Speed => {
                let speed = self.speed(options, is_selected, sight);
                show(Row::new(sight.say(words::SPEED), change).detail(Detail::Choice(speed.as_str().into())));
            }
            Shows::Other => {
                let open = guarded(Action::press(sight.say(common::OPEN)), self.is_on);
                let is_in_force = !options.serial_follows && baud::is_typed(options.serial_speed);
                show(Row::new(sight.say(words::OTHER_SPEED), open).detail(Detail::Chosen(is_in_force)));
            }
            Shows::To => count(if is_second { TO_15 } else { TO_13 }, self.passed.to_pin, show),
            Shows::From => count(if is_second { FROM_16 } else { FROM_14 }, self.passed.from_pin, show),
            Shows::Lost => count(LOST, self.passed.lost, show),
            Shows::Format => show(choice(FORMAT, sight.say(options.serial_format.words()))),
            Shows::Pins => show(choice(words::PINS, sight.say(options.serial_pins.words()))),
            Shows::Lines => {
                let lines = options.serial_lines.beside(options.serial_pins);
                let is_lost = lines != options.serial_lines && is_selected;
                show(choice(RTS_DTR, sight.say(if is_lost { LINES_OFF } else { lines.words() })));
            }
            Shows::Inverted => show(switch(INVERTED, options.serial_inverts)),
            Shows::Rs485 => show(choice(RS485, sight.say(options.serial_rs485.words()))),
            Shows::SendsAt => show(choice(SENDS_AT, sight.say(options.serial_sends_at.words()))),
            Shows::Usb => {
                let words = match options.serial_usb {
                    usb if !is_selected => usb.words(),
                    Usb::One => ONLY_ONE,
                    Usb::Two => TWO,
                };
                show(choice(USB, sight.say(words)));
            }
            Shows::Light => show(switch(LIGHT, options.serial_light)),
        }
    }

    /// Whether this row has something to turn.
    fn turn(&mut self, by: isize, options: &mut Options) -> bool {
        match self.row() {
            Shows::Speed => turn_speed(options, by),
            Shows::Format => options.serial_format = turned(options.serial_format, by),
            Shows::Pins => options.serial_pins = turned(options.serial_pins, by),
            Shows::Lines => options.serial_lines = turn_lines(options, by),
            Shows::Inverted => options.serial_inverts = !options.serial_inverts,
            Shows::Rs485 => options.serial_rs485 = turned(options.serial_rs485, by),
            Shows::SendsAt => options.serial_sends_at = turned(options.serial_sends_at, by),
            Shows::Usb => options.serial_usb = turned(options.serial_usb, by),
            Shows::Light => options.serial_light = !options.serial_light,
            Shows::On | Shows::Other | Shows::To | Shows::From | Shows::Lost => return false,
        }
        self.how = options.bridge();
        self.keeps_light = options.serial_light;
        true
    }

    fn touch_with(&mut self, touch: Touch, is_ok: bool, options: &mut Options) -> Went {
        if let Some(typing) = &mut self.typing {
            if !is_ok && !is_back(touch) {
                typing.touch(touch);
                return if self.is_on { Change::Stay } else { Change::Moved }.into();
            }
            if let Some(speed) = typing.speed().filter(|_| is_ok) {
                (options.serial_follows, options.serial_speed) = (false, speed);
                self.how = options.bridge();
            }
            self.typing = None;
            // What goes on goes on with the new speed, which it does not on the way back.
            return if self.is_on { Change::Opened } else { Change::Returned }.into();
        }
        if is_back(touch) {
            return Went::Back;
        }
        match (self.row(), turn(touch, is_ok)) {
            (Shows::On, Some(_)) => {
                if matches!(touch, Touch::Repeat(_)) {
                    return Change::Stay.into();
                }
                self.is_on = !self.is_on;
                return if self.is_on { Change::Moved } else { Change::Returned }.into();
            }
            (Shows::Other, _) if is_ok => {
                self.typing = Some(Typing::new(options.serial_speed));
                return Change::Opened.into();
            }
            (Shows::Inverted | Shows::Light, Some(_)) if matches!(touch, Touch::Repeat(_)) => {
                return Change::Stay.into();
            }
            (_, Some(by)) if self.turn(by, options) => return Change::Moved.into(),
            _ => {}
        }
        if is_move(touch) {
            self.selected = leap(self.selected, self.rows().count(), touch);
        }
        if self.is_on || !is_move(touch) { Change::Stay } else { Change::Moved }.into()
    }
}

/// The computer is the first of them, before the slowest one.
fn turn_speed(options: &mut Options, by: isize) {
    let [first, .., last] = SPEEDS;
    let is_at = |speed| options.serial_speed.get() == speed;
    match by {
        _ if options.serial_follows => {
            options.serial_follows = false;
            options.serial_speed = Speed::near(if by > 0 { first } else { last });
        }
        1.. if is_at(last) => options.serial_follows = true,
        ..=0 if is_at(first) => options.serial_follows = true,
        _ => options.serial_speed = baud::turned(options.serial_speed, by),
    }
}

/// Without those that are serial themselves.
fn turn_lines(options: &Options, by: isize) -> Lines {
    let port = options.serial_pins;
    let next = turned(options.serial_lines.beside(port), by);
    if next.beside(port) == next { next } else { turned(next, by) }
}

impl Tool for Serial {
    fn nature(&self) -> Nature {
        let says = if self.is_on { Says::Signal(Signal::Sending) } else { Says::Nothing };
        Nature { says, is_awaited: self.is_on && self.keeps_light, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let Some(typing) = &self.typing {
            return typing.show("serial.speed", self.is_on, to, sight);
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| self.show_row(at, show, sight);
        let list = List { count: self.rows().count(), selected: self.selected, row: &row, empty: None };
        let back = self.is_on.then(|| sight.say(common::STOP));
        to.view("serial", &View { back, ..View::new(Name(sight.say(words::SERIAL)), Content::Menu(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Near<'_, '_>) -> Went {
        let mut asked = self.asked.take();
        let went = self.touch_with(touch, is_ok, asked.as_mut().unwrap_or(&mut *around.options));
        self.asked = asked;
        went
    }

    fn stop(&mut self) -> Went {
        self.is_on = false;
        Change::Returned.into()
    }

    fn again(&mut self) {
        self.is_on = true;
    }

    fn does(&self) -> Option<Does> {
        self.is_on.then_some(Does::Bridge { how: self.how, sends: self.sends })
    }

    fn heard(&mut self, _: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        match told {
            Told::Found(Found::Passed(more)) => {
                // A row comes over the one that is selected, which stays so.
                let row = self.row();
                self.passed.to_pin = self.passed.to_pin.saturating_add(more.to_pin);
                self.passed.from_pin = self.passed.from_pin.saturating_add(more.from_pin);
                self.passed.lost = self.passed.lost.saturating_add(more.lost);
                self.selected = self.rows().position(|other| other == row).unwrap_or(0);
                let signal = match more {
                    Passed { lost: 1.., .. } => Signal::ByteBroken,
                    Passed { from_pin: 1.., .. } => Signal::ByteIn,
                    Passed { to_pin: 1.., .. } => Signal::ByteOut,
                    _ => return Change::Stay.into(),
                };
                Change::Heard(signal).into()
            }
            Told::Found(Found::Computer(computer)) => {
                self.computer = computer;
                Change::Stay.into()
            }
            Told::Found(Found::Sent(number)) => {
                self.sends = self.sends.filter(|sends| sends.number != number);
                Change::Stay.into()
            }
            Told::Over(_) => {
                (self.is_on, self.sends) = (false, None);
                Change::Returned.into()
            }
            _ => Change::Stay.into(),
        }
    }
}

impl Serial {
    /// The pictures have the settings of a new device. The shell stops what sends in a picture, because no person asked
    /// for it, so they show the adapter as it is after a stop.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let options = Options::default();
        let on = |selected, computer| Self { selected, computer, ..Self::started(&options) };
        let passed = Passed { to_pin: 1260, from_pin: 3_400_000, lost: 0 };

        give("stopped", Self::new(&options));
        give("", Self { passed, ..on(1, Computer::Open(115_200)) });
        give("counts", Self { passed: Passed { lost: 48, ..passed }, ..on(4, Computer::Open(921_600)) });
        give("lines", on(7, Computer::Open(9600)));
        give("usb", on(11, Computer::Open(9600)));
        let typing = |text: &str| Some(Typing::new(Speed::near(Text::<8>::of(text).as_str().parse().unwrap_or(0))));
        give("", Self { typing: typing("250000"), ..Self::new(&options) });
    }
}
