// SPDX-License-Identifier: GPL-3.0-only

//! The bus and the wires, one transfer at a time. Nothing here knows what a person wants.

use core::convert::Infallible;

use embedded_hal::delay::DelayNs as Pause;
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal::spi::{Error as _, SpiBus};
use embedded_hal_async::delay::DelayNs as Wait;

use crate::registers::{Register, State, Status, Strobe, pin};
use crate::{Path, Trouble};

const READ: u8 = 0x80;
const BURST: u8 = 0x40;
const POWER_TABLE: u8 = 0x3E;
const MEMORY: u8 = 0x3F;

/// How long the chip has to say that it is ready, when it is awake or about to be. The data sheet gives the crystal
/// 150 us, and a preset can add 620.
const READY_STEP: u32 = 10;
const READY_STEPS: u32 = 200;
/// A calibration takes up to 735 us, and going from rest to a signal up to 800.
const STEP: u32 = 50;
const STEPS: u32 = 40;
/// From a signal to rest takes a microsecond or two. A preset that lowers the power step by step can need 7/8 of a
/// symbol more, which is 1.5 ms at the slowest rate. Each step also has 32 bits on the bus, 5 us or more.
const HALT_STEPS: u32 = 110;

/// The kinds of pins and bus that a board has. It is one type and not four parameters, so that whoever passes a radio
/// around names one thing.
pub trait Board {
    type Bus: SpiBus;
    type Output: OutputPin<Error = Infallible>;
    type Input: InputPin<Error = Infallible>;
    type Delay: Pause + Wait;
}

/// What joins the processor to the chip.
pub struct Wiring<B: Board> {
    /// In mode 0, and no faster than [`FASTEST_BUS`](crate::FASTEST_BUS).
    pub bus: B::Bus,
    pub select: B::Output,
    /// The line of the bus that comes from the chip. While the chip is selected and nothing moves, it is low when the
    /// crystal runs, and that is the only way to know. A module can be missing, so this line needs a pull-up there.
    pub ready: B::Input,
    pub delay: B::Delay,
}

/// What is between the chip and its antenna. The chip has a pin of its own for it, GDO2, and one more comes from us.
pub enum Front<O> {
    /// Of the chip inside: which of the three filters is joined.
    Inside { switch: O },
    /// Of a module on the header. The pin of the chip says whether it listens or sends, and some modules have an
    /// amplifier that has to be told too.
    Header { amplifier: Option<O> },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Doing {
    Nothing,
    Listening(Path),
    Sending(Path),
}

/// Awake for as long as somebody uses it. Wherever that ends, it goes back to rest.
pub(crate) struct Chip<B: Board> {
    wiring: Wiring<B>,
    front: Front<B::Output>,
    is_awake: bool,
}

impl<B: Board> Drop for Chip<B> {
    fn drop(&mut self) {
        self.let_go();
    }
}

fn drive(pin: &mut impl OutputPin<Error = Infallible>, high: bool) {
    let Ok(()) = pin.set_state(high.into());
}

/// For a register that has bits which are always low. With all of them high, nobody holds the line: the chip left after it
/// said that it was ready.
fn there(answer: u8) -> Result<u8, Trouble> {
    if answer == 0xFF { Err(Trouble::Absent) } else { Ok(answer) }
}

impl<B: Board> Chip<B> {
    pub fn new(wiring: Wiring<B>, front: Front<B::Output>) -> Self {
        Self { wiring, front, is_awake: false }
    }

    fn pause(&mut self, microseconds: u32) {
        Pause::delay_us(&mut self.wiring.delay, microseconds);
    }

    pub async fn wait(&mut self, microseconds: u32) {
        Wait::delay_us(&mut self.wiring.delay, microseconds).await;
    }

    /// The chip is selected, and has said that it is ready, while `job` runs.
    fn selected<T>(&mut self, job: impl FnOnce(&mut B::Bus) -> Result<T, Trouble>) -> Result<T, Trouble> {
        drive(&mut self.wiring.select, false);
        let mut done = Err(Trouble::Absent);
        for _ in 0..READY_STEPS {
            let Ok(ready) = self.wiring.ready.is_low();
            if ready {
                done = job(&mut self.wiring.bus);
                break;
            }
            self.pause(READY_STEP);
        }
        drive(&mut self.wiring.select, true);
        done
    }

    /// As after the power came. Selecting the chip wakes it, and it stays awake after.
    pub fn reset(&mut self) -> Result<(), Trouble> {
        self.selected(|_| Ok(()))?;
        self.is_awake = true;
        self.order(Strobe::Reset)?;
        self.selected(|_| Ok(()))?;
        self.face(Doing::Nothing)
    }

    pub fn transfer(&mut self, bytes: &mut [u8]) -> Result<(), Trouble> {
        self.selected(|bus| {
            bus.transfer_in_place(bytes).and_then(|()| bus.flush()).map_err(|error| Trouble::Bus(error.kind()))
        })
    }

    pub fn order(&mut self, strobe: Strobe) -> Result<(), Trouble> {
        self.transfer(&mut [strobe as u8])
    }

    pub fn write(&mut self, register: Register, value: u8) -> Result<(), Trouble> {
        self.transfer(&mut [register as u8, value])
    }

    pub fn read(&mut self, register: Register) -> Result<u8, Trouble> {
        self.ask(register as u8 | READ)
    }

    pub fn status(&mut self, status: Status) -> Result<u8, Trouble> {
        self.ask(status as u8 | READ | BURST)
    }

    fn ask(&mut self, address: u8) -> Result<u8, Trouble> {
        let mut bytes = [address, 0];
        self.transfer(&mut bytes)?;
        Ok(bytes[1])
    }

    /// The same number twice in a row is one that did not change while it was read (errata).
    pub fn steady(&mut self, status: Status) -> Result<u8, Trouble> {
        const TRIES: usize = 8;
        let mut last = self.status(status)?;
        for _ in 0..TRIES {
            let next = self.status(status)?;
            if next == last {
                return Ok(next);
            }
            last = next;
        }
        Err(Trouble::Stuck)
    }

    /// `None` while it changes: a look in the middle of a change can say anything (errata, "SPI Read Synchronization
    /// Issue").
    pub fn state(&mut self) -> Result<Option<State>, Trouble> {
        let (first, second) = (self.status(Status::State)?, there(self.status(Status::State)?)?);
        Ok(State::read(second).filter(|_| first == second))
    }

    /// Only for a state that lasts. One that passes can be over before the first look.
    pub fn reach(&mut self, state: State) -> Result<(), Trouble> {
        self.wait_until(|chip| Ok(chip.state()? == Some(state)))
    }

    /// Waits until the chip listens. A packet can come and be over before the first look, when another job had the
    /// processor, and then its bytes say that it did listen.
    pub fn reach_listening(&mut self) -> Result<(), Trouble> {
        self.wait_until(|chip| Ok(chip.state()? == Some(State::Receiving) || chip.steady(Status::Received)? != 0))
    }

    /// For what the chip does by itself in less than a millisecond.
    pub fn wait_until(&mut self, mut done: impl FnMut(&mut Self) -> Result<bool, Trouble>) -> Result<(), Trouble> {
        for _ in 0..STEPS {
            if done(self)? {
                return Ok(());
            }
            self.pause(STEP);
        }
        Err(Trouble::Stuck)
    }

    /// Whether the last calibration found a way to hold the frequency (errata).
    pub fn holds(&mut self) -> Result<bool, Trouble> {
        const NOT_FOUND: u8 = 0x3F;
        let found = there(self.read(Register::Fscal1)?)?;
        Ok(found & NOT_FOUND != NOT_FOUND)
    }

    pub const fn has_amplifier(&self) -> bool {
        matches!(self.front, Front::Header { amplifier: Some(_) })
    }

    pub fn write_power(&mut self, power: &[u8; 8]) -> Result<(), Trouble> {
        let mut bytes = [POWER_TABLE | BURST, 0, 0, 0, 0, 0, 0, 0, 0];
        bytes[1..].copy_from_slice(power);
        self.transfer(&mut bytes)
    }

    /// The first byte has room for the address.
    pub fn write_memory(&mut self, bytes: &mut [u8]) -> Result<(), Trouble> {
        bytes[0] = MEMORY | BURST;
        self.transfer(bytes)
    }

    /// The first byte has room for the address.
    pub fn read_memory(&mut self, bytes: &mut [u8]) -> Result<(), Trouble> {
        bytes[0] = MEMORY | READ | BURST;
        self.transfer(bytes)
    }

    pub fn face(&mut self, doing: Doing) -> Result<(), Trouble> {
        let theirs = self.steer(doing);
        self.write(Register::Iocfg2, theirs)
    }

    /// Puts our own pin where it has to be, and gives what the pin of the chip needs.
    fn steer(&mut self, doing: Doing) -> u8 {
        match &mut self.front {
            Front::Inside { switch } => {
                let path = match doing {
                    Doing::Nothing => Path::Isolated,
                    Doing::Listening(path) | Doing::Sending(path) => path,
                };
                let (ours, theirs) = match path {
                    Path::Isolated => (false, pin::LOW),
                    Path::Low => (true, pin::LOW),
                    Path::Middle => (false, pin::HIGH),
                    Path::High => (true, pin::HIGH),
                };
                drive(switch, ours);
                theirs
            }
            Front::Header { amplifier } => {
                if let Some(amplifier) = amplifier {
                    drive(amplifier, matches!(doing, Doing::Sending(_)));
                }
                match doing {
                    Doing::Nothing => pin::OPEN,
                    Doing::Listening(_) => pin::HIGH,
                    Doing::Sending(_) => pin::LOW,
                }
            }
        }
    }

    /// Ends any signal, in either direction. A chip that does not stop is reset, so that nobody waits for it twice.
    pub fn halt(&mut self) -> Result<(), Trouble> {
        let stopped = self.order(Strobe::Idle);
        // Ours goes back also when nobody answers. After that a module that is gone is not asked again.
        let theirs = self.steer(Doing::Nothing);
        stopped?;
        self.write(Register::Iocfg2, theirs)?;
        for _ in 0..HALT_STEPS {
            if self.state()? == Some(State::Idle) {
                return Ok(());
            }
            self.pause(READY_STEP);
        }
        self.order(Strobe::Reset)?;
        self.write(Register::Iocfg2, theirs)?;
        Err(Trouble::Stuck)
    }

    /// Silent, asleep, and with every pin let go, whatever it was doing.
    pub fn rest(&mut self) -> Result<(), Trouble> {
        self.is_awake = false;
        match self.halt() {
            Err(Trouble::Absent) => return Err(Trouble::Absent),
            Err(Trouble::Stuck) | Ok(()) => {}
            Err(_) => {
                self.order(Strobe::Reset)?;
                self.face(Doing::Nothing)?;
            }
        }
        self.write(Register::Iocfg0, pin::OPEN)?;
        self.order(Strobe::Sleep)
    }

    /// To rest, if it is not there yet. Nobody is told when that fails: whoever uses the chip next starts with a reset,
    /// and finds out there.
    pub fn let_go(&mut self) {
        if self.is_awake {
            let _ = self.rest();
        }
    }
}
