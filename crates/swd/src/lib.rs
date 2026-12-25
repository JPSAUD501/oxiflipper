// SPDX-License-Identifier: GPL-3.0-only

//! The wire of ARM's debugger, for the apps that find it, read a chip through it, or lend it to a computer.
//!
//! ```text
//! script        dap     what a file of commands asks for, and what a computer asks for
//!   |   \        |
//! cortex rom     |      the core of the chip, and the list of what is in it, as words of its memory
//!   |   /        |
//! probe          |      the registers of the debug port and of the access ports, and the memory behind them
//!   |            |
//! swd --------- jtag    one word at a time
//!         |
//!      Pulses           what the pins do
//! ```
//!
//! # Nothing here has a pin or waits
//!
//! Whatever takes more than one step is a state with a `next`. It says what it wants, the app does that, and calls `next`
//! again with what came of it. The first call has nothing to say yet, so its answer is 0. At the bottom that is
//! [`Pulses`], up to 64 of the clock at once:
//!
//! ```
//! use oxiflipper_swd::{Event, Job, Probe, Pulses, Work};
//!
//! /// What the calls of the platform do: a chip that is not there, so the data line stays high.
//! fn pins(pulses: Pulses) -> u64 {
//!     match pulses {
//!         Pulses::Drive { .. } => 0,
//!         Pulses::Listen { count } | Pulses::Shift { count, .. } => !0 >> (64 - count),
//!     }
//! }
//!
//! let mut probe = Probe::default();
//! let mut work = Work::new(Job::Connect);
//! let mut heard = 0;
//! let result = loop {
//!     match work.next(&mut probe, heard) {
//!         Event::Pulses(pulses) => heard = pins(pulses),
//!         Event::Word(_) => heard = 0,
//!         Event::Done(result) => break result,
//!     }
//! };
//! assert!(result.is_err());
//! ```
//!
//! # Whose work it is
//!
//! What the commands of a script mean, how the pins are found and the tables of names follow the app SWD Probe, whose
//! tables come from OpenOCD. What CMSIS-DAP answers follows free-dap, in the app DAP Link. An app that uses this crate
//! adds its [`NOTICE`] to its own. The frames, the registers and the order of things are in ARM's documents: the Debug
//! Interface (IHI 0031), CoreSight (IHI 0029), and the ARMv7-M Architecture (DDI 0403).

#![no_std]
#![forbid(unsafe_code)]

pub mod cortex;
pub mod dap;
mod finder;
pub mod jtag;
mod makers;
mod memory;
mod parts;
mod probe;
mod pulses;
mod registers;
pub mod rom;
pub mod script;
pub mod swd;

pub use finder::{Finder, Found, HEADER, KNOCK, KNOCKS, LISTENED, Try};
pub use makers::{MAKERS, Search, maker};
pub use memory::Want;
pub use parts::{PARTS, Part, Unit, part};
pub use probe::{Event, Job, Probe, Trouble, Work};
pub use pulses::{Next, Pulses};
pub use registers::{Control, DebugId, Designer, PortBase, PortClass, PortId, PortKind, TargetId, access, debug};

pub const NOTICE: &str = include_str!("../NOTICE");
