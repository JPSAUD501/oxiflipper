// SPDX-License-Identifier: GPL-3.0-only

//! The core of a Cortex-M: stops it, lets it go on, and reads and changes its registers. All of it goes through words in
//! the memory of the chip (ARM DDI 0403, part C).

use crate::memory::Want;

/// Which core it is.
pub const ID: u32 = 0xE000_ED00;
/// Who may use the parts that calculate with fractions.
const COPROCESSORS: u32 = 0xE000_ED88;
/// Stops the core and lets it go on.
pub const HALTING: u32 = 0xE000_EDF0;
/// Which register goes to or comes from [`REGISTER_VALUE`].
const REGISTER_CHOICE: u32 = 0xE000_EDF4;
const REGISTER_VALUE: u32 = 0xE000_EDF8;

/// Nothing is taken without it in the upper half.
const KEY: u32 = 0xA05F_0000;
const DEBUG: u32 = 1 << 0;
const HALT: u32 = 1 << 1;
const STEP: u32 = 1 << 2;
const NO_INTERRUPTS: u32 = 1 << 3;
const IS_READY: u32 = 1 << 16;
const IS_HALTED: u32 = 1 << 17;
const TO_WRITE: u32 = 1 << 16;

/// How often it is asked again for what takes the core a few of its own pulses, much less than a word on the wire.
const TRIES: u8 = 20;

/// A register, as the core numbers them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Register(pub u8);

/// The registers that there are, each with the name that ARM gives it.
pub const REGISTERS: [(Register, &str); 53] = [
    (Register(0x00), "R0"),
    (Register(0x01), "R1"),
    (Register(0x02), "R2"),
    (Register(0x03), "R3"),
    (Register(0x04), "R4"),
    (Register(0x05), "R5"),
    (Register(0x06), "R6"),
    (Register(0x07), "R7"),
    (Register(0x08), "R8"),
    (Register(0x09), "R9"),
    (Register(0x0A), "R10"),
    (Register(0x0B), "R11"),
    (Register(0x0C), "R12"),
    (Register(0x0D), "SP"),
    (Register(0x0E), "LR"),
    (Register(0x0F), "PC"),
    (Register(0x10), "xPSR"),
    (Register(0x11), "MSP"),
    (Register(0x12), "PSP"),
    // CONTROL, FAULTMASK, BASEPRI and PRIMASK, from the top.
    (Register(0x14), "CONTROL"),
    (Register(0x21), "FPSCR"),
    (Register(0x40), "S0"),
    (Register(0x41), "S1"),
    (Register(0x42), "S2"),
    (Register(0x43), "S3"),
    (Register(0x44), "S4"),
    (Register(0x45), "S5"),
    (Register(0x46), "S6"),
    (Register(0x47), "S7"),
    (Register(0x48), "S8"),
    (Register(0x49), "S9"),
    (Register(0x4A), "S10"),
    (Register(0x4B), "S11"),
    (Register(0x4C), "S12"),
    (Register(0x4D), "S13"),
    (Register(0x4E), "S14"),
    (Register(0x4F), "S15"),
    (Register(0x50), "S16"),
    (Register(0x51), "S17"),
    (Register(0x52), "S18"),
    (Register(0x53), "S19"),
    (Register(0x54), "S20"),
    (Register(0x55), "S21"),
    (Register(0x56), "S22"),
    (Register(0x57), "S23"),
    (Register(0x58), "S24"),
    (Register(0x59), "S25"),
    (Register(0x5A), "S26"),
    (Register(0x5B), "S27"),
    (Register(0x5C), "S28"),
    (Register(0x5D), "S29"),
    (Register(0x5E), "S30"),
    (Register(0x5F), "S31"),
];

impl Register {
    /// Only a core that calculates with fractions has it.
    pub const fn is_float(self) -> bool {
        self.0 >= 0x20
    }

    pub fn name(self) -> Option<&'static str> {
        REGISTERS.iter().find(|(register, _)| *register == self).map(|(_, name)| *name)
    }
}

/// Why the core did not do it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Trouble {
    /// It has to be stopped first.
    Running,
    /// It was told to stop and goes on.
    DidNotHalt,
    /// It does not calculate with fractions, or the program has not turned that on.
    NoFloat,
    /// It did not give or take the register.
    Stuck,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Task {
    Halt,
    /// One instruction, without interrupts.
    Step,
    /// Lets it run, and the debugger lets go of it.
    Resume,
    Read(Register),
    Write(Register, u32),
}

/// A [`Task`] while it goes on. What it gives is the register that was read, and else 0.
#[derive(Clone, Debug)]
pub struct Core {
    task: Task,
    stage: Stage,
}

#[derive(Clone, Copy, Debug)]
enum Stage {
    Begin,
    Halting { left: u8 },
    Ask,
    IsHalted,
    HasFloat,
    ValueWritten,
    Chosen { left: u8 },
    Wait { left: u8 },
    Value,
    End(Result<u32, Trouble>),
}

const fn write(address: u32, value: u32) -> Want<Result<u32, Trouble>> {
    Want::Write { address, value }
}

impl Core {
    pub const fn new(task: Task) -> Self {
        Self { task, stage: Stage::Begin }
    }

    pub fn next(&mut self, word: u32) -> Want<Result<u32, Trouble>> {
        let end = |result| (Want::Done(result), Stage::End(result));
        let (want, stage) = match self.stage {
            Stage::Begin if self.task == Task::Halt => {
                (write(HALTING, KEY | HALT | DEBUG), Stage::Halting { left: TRIES })
            }
            Stage::Begin => (Want::Read(HALTING), Stage::IsHalted),
            Stage::Halting { left } => (Want::Read(HALTING), Stage::Wait { left }),
            // The answer of the core to being told to halt, or that a register went through.
            Stage::Wait { left } => {
                let (is_there, trouble) = match self.task {
                    Task::Halt => (word & IS_HALTED != 0, Trouble::DidNotHalt),
                    _ => (word & IS_READY != 0, Trouble::Stuck),
                };
                match (is_there, self.task) {
                    (true, Task::Read(_)) => (Want::Read(REGISTER_VALUE), Stage::Value),
                    (true, _) => end(Ok(0)),
                    (false, _) if left == 0 => end(Err(trouble)),
                    (false, _) => (Want::Read(HALTING), Stage::Wait { left: left - 1 }),
                }
            }
            Stage::IsHalted if word & IS_HALTED == 0 => end(Err(Trouble::Running)),
            Stage::IsHalted => match self.task {
                Task::Step => (write(HALTING, KEY | STEP | NO_INTERRUPTS | DEBUG), Stage::End(Ok(0))),
                Task::Halt | Task::Resume => (write(HALTING, KEY), Stage::End(Ok(0))),
                Task::Read(register) | Task::Write(register, _) if register.is_float() => {
                    (Want::Read(COPROCESSORS), Stage::HasFloat)
                }
                Task::Read(_) | Task::Write(..) => {
                    self.stage = Stage::Ask;
                    return self.next(0);
                }
            },
            Stage::HasFloat if word >> 20 & 0x0F == 0 => end(Err(Trouble::NoFloat)),
            Stage::HasFloat | Stage::Ask => match self.task {
                Task::Write(_, value) => (write(REGISTER_VALUE, value), Stage::ValueWritten),
                Task::Read(register) => (write(REGISTER_CHOICE, register.0.into()), Stage::Chosen { left: TRIES }),
                Task::Halt | Task::Step | Task::Resume => end(Ok(0)),
            },
            Stage::ValueWritten => match self.task {
                Task::Write(register, _) => {
                    (write(REGISTER_CHOICE, TO_WRITE | u32::from(register.0)), Stage::Chosen { left: TRIES })
                }
                _ => end(Ok(0)),
            },
            Stage::Chosen { left } => (Want::Read(HALTING), Stage::Wait { left }),
            Stage::Value => end(Ok(word)),
            Stage::End(result) => end(result),
        };
        self.stage = stage;
        want
    }
}
