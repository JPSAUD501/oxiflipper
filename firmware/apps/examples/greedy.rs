// SPDX-License-Identifier: GPL-3.0-only

//! An app that asks for the pins as no app should: it writes the requests itself, and not with the kit, which would never
//! make most of these. Which of them it does is said by the name of a file, and OK does it. It is for
//! `firmware/examples/wires_test.rs`.

#![no_std]
#![no_main]
#![allow(unsafe_code)]

use core::{arch::asm, fmt::Write};

use oxiflipper_calls::{DESK, I2cAsk, Reader, Request, Rest, Row, Steps, Ways, Wired, Writer, read_answer};
use oxiflipper_design::{Content, Icon, Line, Message, Picture, Text, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, Answer, App, BitShape, Both, Change, Drive, Group, I2cAddress, Language, Lasts, News, Origin, Part, Pin,
    Refusal, Right, Rights, Scene, SerialPort, SerialSettings, Shift, SpiMode, SpiSettings, With,
    signal::{Level, Pulse},
};

app!(Greedy, stack: 8192);

struct Greedy {
    line: Line,
    said: Text<900>,
}

impl App for Greedy {
    const ABOUT: About = About {
        id: "greedy",
        name: Both { english: "Greedy", portuguese: "Guloso" },
        purpose: Both { english: "Asks for too much", portuguese: "Pede demais" },
        group: Group::Tools,
        folder: "greedy",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Pins);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self { line: Line::default(), said: Text::default() }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message =
            Message { picture: Picture::Icon(Icon::Warning), heading: "", body: self.said.as_str(), progress: None };
        show(&View::new(*Self::ABOUT.name.of(language), Content::Message(message)));
    }

    fn answered(&mut self, answer: Answer<'_>, _: &mut With<'_>) -> Change {
        if let Answer::File(line) = answer {
            self.line = line.clone();
        }
        Change::Returned
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut With<'_>) -> Change {
        self.said = Text::default();
        self.act();
        Change::Moved
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn news(&mut self, _: News<'_>, _: &mut With<'_>) -> Change {
        Change::Stay
    }
}

/// The desk is right after the stack.
fn desk() -> &'static mut [u8; DESK] {
    let at = (&raw const STACK).addr() + size_of_val(&STACK);
    // SAFETY: it is this app's own, there is one thread, and nobody keeps it over a call.
    unsafe { &mut *(at as *mut [u8; DESK]) }
}

/// Asks with what is on the desk, and says how long the answer is.
fn call(length: usize) -> usize {
    let mut answer = 1;
    // SAFETY: the firmware changes the desk and this register.
    unsafe { asm!("svc 0", inout("r0") answer, in("r1") length) };
    answer
}

/// Whatever these bytes are, behind the number of [`Request::Wired`].
fn raw(bytes: &[u8]) {
    let mut to = Writer::new(desk());
    to.put(Request::Wired(Rest::FOLLOWS));
    to.raw(bytes);
    let length = to.length();
    call(length);
}

fn ask(wired: Wired<'_>) -> Result<(), Refusal> {
    let mut to = Writer::new(desk());
    to.put(Request::Wired(Rest::FOLLOWS));
    to.put(wired);
    let length = to.length();
    let length = call(length);
    read_answer(&mut Reader::new(&desk()[..length])).unwrap_or(Err(Refusal::Damaged))
}

fn stop(part: Part) {
    let mut to = Writer::new(desk());
    to.put(Request::Stop(part));
    let length = to.length();
    call(length);
}

const LEVEL: Level = Level::High;

impl Greedy {
    fn say(&mut self, answer: Result<(), Refusal>) {
        _ = match answer {
            Ok(()) => write!(self.said, "ok "),
            Err(why) => write!(self.said, "{why:?} "),
        };
    }

    fn act(&mut self) {
        let line = self.line.clone();
        let pin = Pin::A7;
        let drive = Wired::Drive { pin, how: Drive::Both, level: LEVEL };
        let pulses = [Pulse::high(100); 128];
        let row = |count: usize| Row::new(&pulses[..count]);
        let piece = |goes_on| row(128).map(|pulses| Wired::Pulses { pin, pulses, lasts: Lasts::UntilStopped, goes_on });
        match line.as_str() {
            // What goes on with something that never began.
            "begun by nobody" => {
                let steps = [Shift { beats: 1, ..Shift::default() }];
                let all = [
                    Some(drive),
                    Some(Wired::Set(pin, LEVEL)),
                    Some(Wired::Oppose(pin, Pin::A6)),
                    piece(false),
                    Some(Wired::Bits { pin, shape: BitShape::LAMPS, bytes: &[1], goes_on: false }),
                    Some(Wired::Wave { pin, frequency: 1_000, duty: 500_000 }),
                    Row::new(&steps).map(|steps| Wired::Shift { clock: pin, speed: 1_000, steps }),
                    Some(Wired::Spi { write: &[1], read: 1, goes_on: true }),
                    Some(Wired::Transfer { bytes: &[1], goes_on: true }),
                    Some(Wired::OpenSpi(SpiSettings::new(1_000_000, SpiMode::Mode0))),
                    Some(Wired::OpenSerial(SerialPort::Second, Ways::Talks, SerialSettings::new(9_600))),
                    Some(Wired::Write(SerialPort::Second, b"no")),
                    Some(Wired::PowerOn),
                    Some(Wired::RestartPower { off: 10 }),
                ];
                all.into_iter().flatten().for_each(|wired| self.say(ask(wired)));
            }
            // One part began, and it does as if the others had too.
            "another part" => {
                self.say(ask(drive));
                self.say(ask(Wired::Spi { write: &[1], read: 1, goes_on: true }));
                self.say(ask(Wired::Write(SerialPort::Second, b"no")));
                self.say(ask(Wired::Set(Pin::A6, LEVEL)));
                stop(Part::Pins);
                self.say(ask(Wired::Set(pin, LEVEL)));
            }
            // More than any pin can do.
            "too much" => {
                let steps = [Shift { beats: 32, ..Shift::default() }; 28];
                let step = [Shift { beats: 33, ..Shift::default() }];
                let settings = SpiSettings { bits: 77, ..SpiSettings::new(0, SpiMode::Mode0) };
                self.say(ask(drive));
                let all = [
                    Some(Wired::Wave { pin, frequency: u32::MAX, duty: 1 }),
                    Some(Wired::Wave { pin, frequency: 1_000, duty: u32::MAX }),
                    Some(Wired::Wave { pin: Pin::B2, frequency: 1_000, duty: 1 }),
                    Row::new(&steps).map(|steps| Wired::Shift { clock: pin, speed: 1, steps }),
                    Row::new(&steps).map(|steps| Wired::Shift { clock: pin, speed: 0, steps }),
                    Row::new(&step).map(|steps| Wired::Shift { clock: pin, speed: 1_000, steps }),
                    Some(Wired::OpenI2c { speed: 0 }),
                    Some(Wired::OpenSpi(settings)),
                    Some(Wired::OpenSerial(SerialPort::Second, Ways::Both, SerialSettings::new(0))),
                    Some(Wired::Millivolts(Pin::B2)),
                    Row::new(&[Pin::C3; 200]).map(|pins| Wired::Sample { pins, rate: 1 }),
                    Row::new(&[Pin::C3]).map(|pins| Wired::Sample { pins, rate: u32::MAX }),
                    Some(Wired::Ask { pin: Pin::A4, low: u32::MAX, silence: 0 }),
                    Some(Wired::Oppose(pin, pin)),
                    Some(Wired::OneWire { write: &[], read: u16::MAX }),
                    Some(Wired::Bits {
                        pin,
                        shape: BitShape { zero: [0; 2], one: [0; 2] },
                        bytes: &[1],
                        goes_on: false,
                    }),
                ];
                all.into_iter().flatten().for_each(|wired| self.say(ask(wired)));
                let reads = Steps::new([I2cAsk::Read(u16::MAX); 8].into_iter());
                if let Some(steps) = reads {
                    self.say(ask(Wired::I2c { address: I2cAddress::Short(0x30), steps }));
                    self.say(ask(Wired::I2c { address: I2cAddress::Short(0xFF), steps }));
                }
            }
            // Pieces that never end: the firmware stops to keep them.
            "endless pieces" => {
                self.say(ask(drive));
                let mut count = 0;
                while let Some(piece) = piece(true)
                    && count < 1_000
                {
                    if let Err(why) = ask(piece) {
                        self.say(Err(why));
                        break;
                    }
                    count += 1;
                }
                _ = write!(self.said, "after {count} ");
                let mut count = 0;
                while count < 1_000 {
                    let bytes = &[0x55; 512];
                    if let Err(why) = ask(Wired::Bits { pin, shape: BitShape::LAMPS, bytes, goes_on: true }) {
                        self.say(Err(why));
                        break;
                    }
                    count += 1;
                }
                // How many there was room for depends on what else is in the arena.
                _ = write!(self.said, "{}", if (1..1_000).contains(&count) { "and then" } else { "never" });
            }
            // One piece on its way, and then something else, or nothing.
            "half a row" => {
                self.say(ask(drive));
                if let Some(piece) = piece(true) {
                    self.say(ask(piece));
                }
                self.say(ask(Wired::Set(pin, Level::Low)));
                if let Some(piece) = piece(true) {
                    self.say(ask(piece));
                }
            }
            // The chip stays chosen for as long as the app says that more comes.
            "half a transfer" => {
                self.say(ask(Wired::OpenSpi(SpiSettings::new(1_000_000, SpiMode::Mode0))));
                self.say(ask(Wired::Transfer { bytes: &[0xF1, 0], goes_on: true }));
            }
            // Pulses as short as they get, for ever.
            "shortest pulses" => {
                self.say(ask(drive));
                let short = [Pulse::high(1), Pulse::low(1)];
                if let Some(pulses) = Row::new(&short) {
                    self.say(ask(Wired::Pulses { pin, pulses, lasts: Lasts::UntilStopped, goes_on: false }));
                }
            }
            "shortest bits" => {
                self.say(ask(drive));
                let shape = BitShape { zero: [1, 1], one: [1, 1] };
                self.say(ask(Wired::Bits { pin, shape, bytes: &[0; 512], goes_on: false }));
            }
            // Never lets go of the core by itself.
            "ask forever" => {
                self.say(ask(drive));
                loop {
                    _ = ask(Wired::Set(pin, LEVEL));
                }
            }
            "shift forever" => {
                self.say(ask(drive));
                let steps = [Shift { beats: 32, ..Shift::default() }; 28];
                while let Some(steps) = Row::new(&steps) {
                    _ = ask(Wired::Shift { clock: pin, speed: 100_000, steps });
                }
            }
            "wire forever" => {
                self.say(ask(Wired::OpenOneWire(Pin::W1)));
                loop {
                    _ = ask(Wired::Next(None));
                }
            }
            // No request at all.
            "no such request" => raw(&[200, 1, 2, 3]),
            "no such pin" => raw(&[3, 99]),
            "a row that is longer than the message" => raw(&[9, 2, 0xff, 0xff, 1]),
            "more than the request" => raw(&[31, 0, 0, 0]),
            "nothing" => raw(&[]),
            _ => _ = write!(self.said, "what?"),
        }
    }
}
