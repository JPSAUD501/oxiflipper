// SPDX-License-Identifier: GPL-3.0-only

//! The bus and the wires, one transfer at a time. Nothing here knows what a person wants.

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

/// What joins the processor to the chip. Dropping it lets go of every pin.
pub trait Board {
    /// The chip listens to the bus from here on, or does not any more.
    fn select(&mut self, is_selected: bool);

    /// Whether the line of the bus that comes from the chip is low. While the chip is selected and nothing moves, that
    /// says that the crystal runs, and it is the only way to know. A module can be missing, so this line needs a pull-up.
    fn is_ready(&mut self) -> bool;

    /// Sends the bytes and puts what comes back in their place, in mode 0 and no faster than
    /// [`FASTEST_BUS`](crate::FASTEST_BUS). It is over when the clock stands still.
    fn pass(&mut self, bytes: &mut [u8]);

    fn pause(&mut self, microseconds: u32);

    fn front(&self) -> Front;

    /// Our own pin of the [`Front`]. Where there is none, nothing happens.
    fn steer(&mut self, is_high: bool);
}

/// What is between the chip and its antenna. The chip has a pin of its own for it, GDO2, and one more comes from us.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Front {
    /// Of the chip inside: our pin is a switch, for which of the three filters is joined.
    Inside,
    /// Of a module on the header. The pin of the chip says whether it listens or sends, and some modules have an
    /// amplifier that has to be told too, which is our pin.
    Header { has_amplifier: bool },
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Facing {
    Nothing,
    Listening(Path),
    Sending(Path),
}

pub(crate) struct Chip<B: Board> {
    board: B,
    is_awake: bool,
}

/// For a register that has bits which are always low. With all of them high, nobody holds the line: the chip left after it
/// said that it was ready.
fn there(answer: u8) -> Result<u8, Trouble> {
    if answer == 0xFF { Err(Trouble::Absent) } else { Ok(answer) }
}

impl<B: Board> Chip<B> {
    pub const fn new(board: B) -> Self {
        Self { board, is_awake: false }
    }

    pub const fn is_awake(&self) -> bool {
        self.is_awake
    }

    /// None is only to see that the chip is there, which wakes it.
    fn transfer(&mut self, bytes: Option<&mut [u8]>) -> Result<(), Trouble> {
        let board = &mut self.board;
        board.select(true);
        let mut left = READY_STEPS;
        let done = loop {
            if board.is_ready() {
                if let Some(bytes) = bytes {
                    board.pass(bytes);
                }
                break Ok(());
            }
            board.pause(READY_STEP);
            left -= 1;
            if left == 0 {
                break Err(Trouble::Absent);
            }
        };
        board.select(false);
        done
    }

    /// As after the power came. Selecting the chip wakes it, and it stays awake after.
    pub fn reset(&mut self) -> Result<(), Trouble> {
        self.transfer(None)?;
        self.is_awake = true;
        self.order(Strobe::Reset)?;
        self.transfer(None)?;
        self.face(Facing::Nothing)
    }

    pub fn order(&mut self, strobe: Strobe) -> Result<(), Trouble> {
        self.transfer(Some(&mut [strobe as u8]))
    }

    pub fn write(&mut self, register: Register, value: u8) -> Result<(), Trouble> {
        self.pair(register as u8, value).map(drop)
    }

    pub fn read(&mut self, register: Register) -> Result<u8, Trouble> {
        self.pair(register as u8 | READ, 0)
    }

    pub fn status(&mut self, status: Status) -> Result<u8, Trouble> {
        self.pair(status as u8 | READ | BURST, 0)
    }

    /// An address and what goes there. What comes back for the second is what was asked for, if anything was.
    fn pair(&mut self, address: u8, value: u8) -> Result<u8, Trouble> {
        let mut bytes = [address, value];
        self.transfer(Some(&mut bytes))?;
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

    /// A look in the middle of a change can say anything (errata, "SPI Read Synchronization Issue"), and is
    /// [`State::Passing`].
    pub fn state(&mut self) -> Result<State, Trouble> {
        let (first, second) = (self.status(Status::State)?, there(self.status(Status::State)?)?);
        Ok(if first == second { State::read(second) } else { State::Passing })
    }

    /// Only for a state that lasts. One that passes can be over before the first look.
    pub fn reach(&mut self, state: State) -> Result<(), Trouble> {
        self.wait_for(state, STEPS, STEP)
    }

    /// For what the chip does by itself in so many steps of so many microseconds.
    ///
    /// A packet can come and be over before the first look, when another job had the processor, and then its bytes say that
    /// the chip did listen.
    fn wait_for(&mut self, state: State, steps: u32, step: u32) -> Result<(), Trouble> {
        for _ in 0..steps {
            if self.state()? == state || state == State::Receiving && self.steady(Status::Received)? != 0 {
                return Ok(());
            }
            self.board.pause(step);
        }
        Err(Trouble::Stuck)
    }

    /// Whether the last calibration found a way to hold the frequency (errata).
    pub fn holds(&mut self) -> Result<bool, Trouble> {
        const NOT_FOUND: u8 = 0x3F;
        let found = there(self.read(Register::Fscal1)?)?;
        Ok(found & NOT_FOUND != NOT_FOUND)
    }

    /// Whether the data pin of the processor follows the one of the chip.
    pub fn leads_to(&mut self, mut is: impl FnMut(bool) -> bool) -> Result<(), Trouble> {
        'levels: for is_high in [false, true, false] {
            self.write(Register::Iocfg0, if is_high { pin::HIGH } else { pin::LOW })?;
            for _ in 0..STEPS {
                if is(is_high) {
                    continue 'levels;
                }
                self.board.pause(STEP);
            }
            return Err(Trouble::DataPin);
        }
        Ok(())
    }

    pub fn has_amplifier(&self) -> bool {
        self.board.front() == Front::Header { has_amplifier: true }
    }

    pub fn write_power(&mut self, power: &[u8; 8]) -> Result<(), Trouble> {
        let mut bytes = [POWER_TABLE | BURST, 0, 0, 0, 0, 0, 0, 0, 0];
        bytes[1..].copy_from_slice(power);
        self.transfer(Some(&mut bytes))
    }

    /// The first byte has room for the address.
    pub fn write_memory(&mut self, bytes: &mut [u8]) -> Result<(), Trouble> {
        bytes[0] = MEMORY | BURST;
        self.transfer(Some(bytes))
    }

    /// The first byte has room for the address.
    pub fn read_memory(&mut self, bytes: &mut [u8]) -> Result<(), Trouble> {
        bytes[0] = MEMORY | READ | BURST;
        self.transfer(Some(bytes))
    }

    /// Our own pin goes where it has to be, and then the one of the chip.
    pub fn face(&mut self, facing: Facing) -> Result<(), Trouble> {
        let theirs = self.steer(facing);
        self.write(Register::Iocfg2, theirs)
    }

    /// Puts our own pin where it has to be, and gives what the pin of the chip needs.
    fn steer(&mut self, facing: Facing) -> u8 {
        let (ours, theirs) = match (self.board.front(), facing) {
            (Front::Inside, Facing::Nothing) => (false, pin::LOW),
            (Front::Inside, Facing::Listening(path) | Facing::Sending(path)) => match path {
                Path::Isolated => (false, pin::LOW),
                Path::Low => (true, pin::LOW),
                Path::Middle => (false, pin::HIGH),
                Path::High => (true, pin::HIGH),
            },
            (Front::Header { .. }, Facing::Nothing) => (false, pin::OPEN),
            (Front::Header { .. }, Facing::Listening(_)) => (false, pin::HIGH),
            (Front::Header { .. }, Facing::Sending(_)) => (true, pin::LOW),
        };
        self.board.steer(ours);
        theirs
    }

    /// Ends any signal, in either direction. A chip that does not stop is reset, so that nobody waits for it twice.
    pub fn halt(&mut self) -> Result<(), Trouble> {
        let stopped = self.order(Strobe::Idle);
        // Ours goes back also when nobody answers. After that a module that is gone is not asked again.
        let theirs = self.steer(Facing::Nothing);
        stopped?;
        self.write(Register::Iocfg2, theirs)?;
        let done = self.wait_for(State::Idle, HALT_STEPS, READY_STEP);
        if done == Err(Trouble::Stuck) {
            self.order(Strobe::Reset)?;
            self.write(Register::Iocfg2, theirs)?;
        }
        done
    }

    /// Silent, asleep, and with every pin let go, whatever it was doing. Who uses the chip next starts with a reset, and
    /// finds out there when this failed.
    pub fn rest(&mut self) -> Result<(), Trouble> {
        self.is_awake = false;
        if self.halt() == Err(Trouble::Absent) {
            return Err(Trouble::Absent);
        }
        self.write(Register::Iocfg0, pin::OPEN)?;
        self.order(Strobe::Sleep)
    }
}
