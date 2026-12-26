// SPDX-License-Identifier: GPL-3.0-only

use core::future::Future;

use oxiflipper_calls::{I2cAsk, ROW, Told, Ways, Wired, Writer};
use oxiflipper_kit::{Ban, Nature, ON_BUS, Part, Pin, Refusal, Right, Rights, SerialPort};

/// The pins on top, the buses on them and the 5 V, as whoever has their drivers gives them to an app. The app names what
/// it wants as a value, and only what it may do, and what the pins can do, gets here. Whether something else has the pin is
/// for the driver to know.
///
/// When this is dropped, all that the app did with them is over.
pub trait Wires {
    /// Does it, or says why not. What the answer has besides, as [`Wired`] says for each, goes into `to`, which has room
    /// for the longest.
    fn act(&mut self, wired: Wired<'_>, to: &mut Writer<'_>) -> impl Future<Output = Result<(), Refusal>>;

    /// Ends all that the app does with this part, also what it listens to.
    fn stop(&mut self, part: Part) -> impl Future<Output = ()>;
}

/// For where no driver answers.
pub struct NoWires;

impl Wires for NoWires {
    async fn act(&mut self, _: Wired<'_>, _: &mut Writer<'_>) -> Result<(), Refusal> {
        Err(Refusal::NotPossible)
    }

    async fn stop(&mut self, _: Part) {}
}

/// Decides what of it an app may do. The app is on the other side of the wall, so nothing that it says about its rights or
/// its keys counts, only what the firmware saw itself.
pub(crate) struct Guard {
    rights: Rights,
    is_locked: bool,
    /// The key that the app hears of right now `sends` on the picture.
    has_key: bool,
    /// What a key began, by [`bit`]. The app may change it without another one.
    begun: u8,
    /// The serial ports on which the app may talk, by their channel.
    talks: u8,
}

/// What an app needs for something.
enum Takes {
    Nothing,
    /// It begins something of this nature.
    Begins(Part, Nature),
    /// It goes on with what a key began.
    Begun(Part),
}

/// Those that a key begins. The others only listen.
const fn bit(part: Part) -> u8 {
    match part {
        Part::Pins => 1 << 0,
        Part::Spi => 1 << 1,
        Part::Serial => 1 << 2,
        Part::Power => 1 << 3,
        _ => 0,
    }
}

fn takes(wired: &Wired<'_>) -> Takes {
    match wired {
        Wired::Watch { .. }
        | Wired::Listen { .. }
        | Wired::Ask { .. }
        | Wired::Level(_)
        | Wired::Millivolts(_)
        | Wired::Sample { .. } => Takes::Begins(Part::Pins, Nature::Listens),
        Wired::Drive { .. } => Takes::Begins(Part::Pins, Nature::Serves),
        Wired::Set(..)
        | Wired::Oppose(..)
        | Wired::Pulses { .. }
        | Wired::Bits { .. }
        | Wired::Wave { .. }
        | Wired::Sound(_)
        | Wired::Shift { .. } => Takes::Begun(Part::Pins),
        Wired::OpenI2c { .. } | Wired::I2c { .. } | Wired::Overhear => Takes::Begins(Part::I2c, Nature::Listens),
        Wired::OpenSpi(_) | Wired::Follow(_) => Takes::Begins(Part::Spi, Nature::Serves),
        Wired::Spi { .. } | Wired::Transfer { .. } | Wired::Reply(_) => Takes::Begun(Part::Spi),
        Wired::OpenSerial(_, Ways::Hears, _) => Takes::Begins(Part::Serial, Nature::Listens),
        Wired::OpenSerial(_, Ways::Talks | Ways::Both, _) => Takes::Begins(Part::Serial, Nature::Serves),
        Wired::Write(..) => Takes::Begun(Part::Serial),
        Wired::OpenOneWire(_) | Wired::OneWire { .. } | Wired::Next(_) => Takes::Begins(Part::OneWire, Nature::Listens),
        Wired::PowerOn | Wired::RestartPower { .. } => Takes::Begins(Part::Power, Nature::Powers),
        // To let go is always right.
        Wired::Release(_) | Wired::Close(_) | Wired::IsPowerOn => Takes::Nothing,
    }
}

/// Whether the pins can do it, whoever has them.
fn is_possible(wired: &Wired<'_>) -> bool {
    match wired {
        Wired::Ask { low, .. } => *low <= 100_000,
        Wired::Millivolts(pin) => pin.can_measure(),
        Wired::Sample { pins, rate } => !pins.is_empty() && *rate > 0 && pins.values().all(Pin::can_measure),
        Wired::Oppose(pin, other) => pin != other,
        Wired::Wave { pin, frequency, duty } => {
            let (fastest, is_even) = if *pin == Pin::Tx { (64_000_000, *duty == 500_000) } else { (32_000_000, true) };
            pin.has_wave() && is_even && (1..=fastest).contains(frequency) && *duty <= 1_000_000
        }
        Wired::Sound(pin) => matches!(pin, Pin::A7 | Pin::A4),
        Wired::Shift { speed, steps, .. } => *speed > 0 && steps.values().all(|step| (1..=32).contains(&step.beats)),
        Wired::OpenI2c { speed } => (10_000..=1_000_000).contains(speed),
        Wired::I2c { address, steps } => {
            let (mut written, mut read) = (0, 0);
            for step in steps.as_slice() {
                match step {
                    I2cAsk::Write(bytes) => written += bytes.len(),
                    I2cAsk::Read(count) => read += usize::from(*count),
                }
            }
            address.is_possible() && !steps.as_slice().is_empty() && written.max(read) <= ON_BUS
        }
        Wired::OpenSpi(settings) | Wired::Follow(settings) => settings.speed > 0 && (4..=16).contains(&settings.bits),
        Wired::Spi { write, read, .. } => write.len().max((*read).into()) <= ROW,
        Wired::Transfer { bytes, .. } => bytes.len() <= ROW,
        Wired::OpenSerial(port, _, settings) => settings.is_possible(*port),
        Wired::OneWire { write, read } => write.len().max((*read).into()) <= ON_BUS,
        Wired::Watch { .. }
        | Wired::Listen { .. }
        | Wired::Level(_)
        | Wired::Drive { .. }
        | Wired::Set(..)
        | Wired::Pulses { .. }
        | Wired::Bits { .. }
        | Wired::Release(_)
        | Wired::Overhear
        | Wired::Reply(_)
        | Wired::Write(..)
        | Wired::Close(_)
        | Wired::OpenOneWire(_)
        | Wired::Next(_)
        | Wired::PowerOn
        | Wired::RestartPower { .. }
        | Wired::IsPowerOn => true,
    }
}

const fn port(port: SerialPort) -> u8 {
    1 << port.channel()
}

impl Guard {
    pub const fn new(rights: Rights) -> Self {
        Self { rights, is_locked: false, has_key: false, begun: 0, talks: 0 }
    }

    /// The next thing that the app hears is a key, and it `sends` on the picture that the person sees.
    pub const fn key_sends(&mut self) {
        self.has_key = true;
    }

    /// The app heard it, and what it does from now on is not for this key.
    pub const fn is_over(&mut self) {
        self.has_key = false;
    }

    pub const fn lock(&mut self, is_locked: bool) {
        self.is_locked = is_locked;
        if is_locked {
            // The 5 V stay on, and all else that a key began is over.
            self.begun &= bit(Part::Power);
            self.talks = 0;
        }
    }

    pub const fn end(&mut self, part: Part) {
        self.begun &= !bit(part);
        if matches!(part, Part::Serial) {
            self.talks = 0;
        }
    }

    pub const fn told(&mut self, told: &Told<'_>) {
        if let Told::Ended(part, _) | Told::Lost(part, _) = told {
            self.end(*part);
        }
    }

    pub fn check(&self, wired: &Wired<'_>) -> Result<(), Refusal> {
        let has_begun = |part| self.begun & bit(part) != 0;
        let needs_key = match takes(wired) {
            Takes::Nothing => return Ok(()),
            Takes::Begins(part, nature) => nature.needs_key() && !has_begun(part) && !self.has_key,
            Takes::Begun(part) => !has_begun(part),
        };
        if !self.rights.has(Right::Pins) {
            Err(Refusal::NotAllowed(Ban::Right(Right::Pins)))
        } else if self.is_locked {
            Err(Refusal::NotAllowed(Ban::Locked))
        } else if needs_key {
            Err(Refusal::NotAllowed(Ban::Key))
        } else if !is_possible(wired) {
            Err(Refusal::NotPossible)
        } else {
            Ok(())
        }
    }

    /// The driver did it.
    pub fn done(&mut self, wired: &Wired<'_>) {
        if let Takes::Begins(part, nature) = takes(wired)
            && nature.needs_key()
        {
            self.begun |= bit(part);
        }
        match *wired {
            Wired::OpenSerial(at, Ways::Talks | Ways::Both, _) => self.talks |= port(at),
            Wired::OpenSerial(at, Ways::Hears, _) | Wired::Close(at) => {
                self.talks &= !port(at);
                if self.talks == 0 {
                    self.end(Part::Serial);
                }
            }
            _ => {}
        }
    }
}
