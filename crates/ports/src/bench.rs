// SPDX-License-Identifier: GPL-3.0-only

//! The parts of the device as whoever tests it uses them: one by one, and with nothing in between.
//!
//! None of these waits. What takes a while goes on by itself, and a `poll_` wakes whoever asked how it went. Each `rest`
//! gives back what was there before the test, and a job calls it however it ends. A part that somebody else has refuses, and
//! says who that is.

use core::fmt;
use core::task::{Context, Poll};
use oxiflipper_stays::Stays;

use oxiflipper_design::Text;

use crate::Permit;

/// What the device knows of itself. To ask changes nothing.
pub trait Inside {
    fn memory(&self) -> Memory;

    /// The free pieces of the memory for apps, by their place, and none after the last.
    fn piece(&self, at: usize) -> Option<Piece>;

    /// The tasks in the order in which they started, and none after the last. The one that is idle is not here.
    fn task(&self, at: usize) -> Option<Task>;

    /// Whether the time comes from its crystal. When that stops, the chip goes on with a clock of its own, which is some
    /// percent off, and there is no Bluetooth. Without the crystal of the core and of the radios nothing goes on at all.
    fn crystal_runs(&self) -> bool;

    /// For how much of the last second nothing ran, in tenths of a percent.
    fn idle(&self) -> u16;

    /// The first line of the log after the one with this number that is still kept.
    fn log(&self, after: u32) -> Option<LogLine>;

    /// Somebody follows the log down to this level. Lines that matter so little get into it until some seconds after the
    /// last time that this was said, also when the person set it to keep fewer.
    fn follow_log(&self, level: Level);

    /// Writes a line to the log.
    fn note(&self, text: fmt::Arguments<'_>);

    /// A clock that goes round, for how long something short really took.
    fn microseconds(&self) -> u32;

    /// Who has the pins of the log now, when it is not the log.
    fn log_pins_user(&self) -> Option<Holder>;

    fn power(&self) -> Result<Power, Refused>;

    /// The registers of the charger and of the gauge, and none after the last. A chip that does not answer has none.
    fn register(&self, at: usize) -> Option<Register>;

    /// What was drawn in the last second.
    fn pictures(&self) -> u32;

    fn stack(&self) -> Stack;

    /// Who is connected by Bluetooth.
    fn connected(&self) -> Option<Holder>;
}

/// What a person calls something that uses a part of the device.
pub type Holder = Text<32>;

/// In bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Memory {
    pub free: u32,
    pub total: u32,
    /// The least that was ever free since the start.
    pub least: u32,
    pub largest: u32,
    /// What an app that is loaded from the card may take.
    pub apps: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Piece {
    pub address: u32,
    pub size: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Task {
    pub name: &'static str,
    /// What wakes it. Empty while it runs.
    pub waits_for: &'static str,
    pub priority: u32,
    /// The deepest that its stack ever went, and all of it, in bytes.
    pub stack_used: u32,
    pub stack: u32,
    /// In bytes, while that is counted.
    pub memory: Option<u32>,
    /// Its part of the processor in the last second, in tenths of a percent.
    pub processor: u16,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct LogLine {
    pub number: u32,
    /// In milliseconds since the start.
    pub at: u32,
    pub level: Level,
    pub tag: Text<16>,
    pub text: Text<96>,
}

/// From what always matters to what only matters now.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Stays)]
pub enum Level {
    Error,
    Warning,
    Info,
    Debug,
    Trace,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Power {
    pub percent: u8,
    pub state: Charging,
    /// Out of the battery, or into it while it charges.
    pub milliamps: u32,
    pub battery_millivolts: u32,
    /// What the charger gets.
    pub input_millivolts: u32,
    /// Where it stops to charge.
    pub limit_millivolts: u32,
    /// Whether that is under what the battery can have, so that it lasts longer.
    pub is_limited: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Charging {
    Charges,
    Full,
    Drains,
}

// The names in these two are in the program that never goes, because whoever is the port is a part of it.
impl Stays for Task {}
impl Stays for Register {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Register {
    pub chip: &'static str,
    pub name: &'static str,
    pub address: u32,
    pub value: u32,
}

/// The closed program that has the Bluetooth radio.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Stack {
    /// Whether it is the one that can test the radio.
    pub is_full: bool,
    pub version: [u8; 3],
}

/// The light, the motor, the speaker and the voltages of the display. While a test has them, what the device itself says
/// with its light or its speaker does not come in between.
pub trait Body {
    fn light(&mut self, light: Rgb);

    /// The light's own chip blinks it. Nothing else has to run for that.
    fn blink(&mut self, light: Rgb);

    /// The light of the display.
    fn display(&mut self, brightness: u8);

    fn motor(&mut self, is_on: bool);

    /// In hertz, and in percent of how loud it can be. Silence is `None`.
    fn tone(&mut self, tone: Option<(u16, u8)>);

    fn panel(&mut self, panel: Panel);

    /// Why something of it is not as it was told, as far as that is known by now. A chip on a bus says so a moment later,
    /// and what cannot be read back is for the person to see, to hear and to feel.
    fn check(&mut self) -> Result<(), Refused>;

    /// All of it is as the settings have it.
    fn rest(&mut self);
}

/// Red, green and blue.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Rgb(pub [u8; 3]);

/// How dark the dots of the display are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Panel {
    /// Up to 63.
    pub contrast: u8,
    /// Of its resistors, from 3.0, in steps of a half. Up to 7.
    pub ratio: u8,
    /// 1/7, and not 1/9.
    pub is_bias_seventh: bool,
}

/// The Sub-GHz radios and Bluetooth, as a test uses them.
pub trait Air {
    /// Says what the radio is really tuned to, in kilohertz.
    fn listen(&mut self, wave: &Wave) -> Result<u32, Refused>;

    /// The same.
    fn send(&mut self, wave: &Wave, permit: &dyn Permit) -> Result<u32, Refused>;

    /// Goes on with it, so whoever has a test calls this each time that it is woken. Ready when all that there was to send
    /// went out, and when the radio cannot go on.
    fn poll_end(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Refused>>;

    fn sample(&mut self) -> Sample;

    /// Ends the test, and is ready with how many packets there were. Bluetooth only says that then.
    fn poll_count(&mut self, cx: &mut Context<'_>) -> Poll<u32>;

    /// The radio is off, and whoever was connected can connect again.
    fn rest(&mut self);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Wave {
    Subghz { kilohertz: u32, radio: Subghz, says: Says },
    Bluetooth { channel: u8, says: Bluetooth },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Subghz {
    /// The one in the device, and which way it goes to the antenna.
    Inside(Path),
    /// One on the header.
    Outside,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Path {
    Isolated,
    Mhz315,
    Mhz433,
    Mhz868,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Says {
    /// A steady carrier.
    Carrier,
    /// So many times this key of Princeton.
    Packets { key: u32, count: u32 },
    /// It again and again.
    Code { key: u32 },
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Bluetooth {
    /// With this power, in decibels.
    Carrier {
        power: u8,
    },
    Packets {
        power: u8,
        is_fast: bool,
        pattern: Pattern,
    },
}

/// What the packets of a test of Bluetooth have in them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Pattern {
    Prbs9,
    Halves,
    Alternating,
    Prbs15,
    Ones,
    Zeros,
}

/// Why a part does not do it.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Refused {
    /// It is not allowed where the person is.
    Region,
    /// Nobody said where the person is.
    NoRegion,
    /// This part, or its program, cannot.
    Unsupported,
    /// Somebody else has it. The name is empty when nobody knows it.
    Busy(Holder),
    /// There is no memory left for it.
    NoRoom,
    /// It does not answer.
    Failed,
    /// The same, and the pins have no 5 V, which it may live on.
    NoFiveVolts,
    /// It answers, and does not get where it was told to go.
    Stuck,
    /// It answers, and says something else than a good one does.
    Wrong(Wrong),
}

/// What a part said and what it had to say, as its data sheet writes it.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Wrong {
    /// The register, or what it is about.
    pub what: Text<24>,
    pub measured: u32,
    pub expected: u32,
}

/// How a test of a radio goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Sample {
    pub dbm: i8,
    /// That came or went, as far as somebody counts them while the test goes on.
    pub packets: Option<u32>,
}

/// The coil for tags, with nothing said on it.
pub trait Coil {
    /// Turns the field on, or changes it.
    fn field(&mut self, field: Field, permit: &dyn Permit) -> Result<(), Refused>;

    /// Ready when the field does not come, or is gone although nobody turned it off.
    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<Refused>;

    fn rest(&mut self);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Field {
    /// The values of its timer.
    Rfid {
        period: u16,
        pulse: u16,
    },
    Nfc,
}

/// What a computer finds on the cable.
pub trait Cable {
    fn look(&self) -> Look;

    /// What there is from now on. Two that are equal do nothing, except that another `starts` connects it again.
    ///
    /// A program that is on the cable, or another job, keeps it unless the plug takes it over.
    fn set(&mut self, plug: Plug) -> Result<(), Refused>;

    /// Why it is not that, or not any more. A computer that does not look is no reason.
    fn check(&self) -> Result<(), Refused>;

    /// As it was before the first [`set`](Self::set). Another one may come a moment later.
    fn rest(&mut self);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Plug {
    pub role: Role,
    pub is_connected: bool,
    pub starts: u8,
    /// The person said that whoever has the cable loses it.
    pub takes_over: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Role {
    /// So many serial ports.
    OnePort,
    TwoPorts,
    /// With a mouse.
    Keyboard,
    /// The same, with another maker and another name.
    OtherId,
    LoginKey,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Look {
    /// Nothing when it is none of the tests.
    pub role: Option<Role>,
    pub has_cable: bool,
    pub is_connected: bool,
    /// A computer gave it an address.
    pub is_seen: bool,
    /// The program that uses it.
    pub user: Option<Holder>,
}

/// A reader of smart cards with a card in it, on the cable.
pub trait Reader {
    /// Puts a card in that says this when it gets power.
    fn insert(&mut self, answer_to_reset: &'static [u8], permit: &dyn Permit) -> Result<(), Refused>;

    /// Gives how long the next command is, which is at the start of the buffer. One that is longer than the buffer is cut,
    /// and this still says its whole length.
    fn poll_command(&mut self, cx: &mut Context<'_>, into: &mut [u8]) -> Poll<usize>;

    fn answer(&mut self, answer: &[u8]);

    /// Takes the card out, and gives the cable back.
    fn rest(&mut self);
}
