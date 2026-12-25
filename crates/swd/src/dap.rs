// SPDX-License-Identifier: GPL-3.0-only

//! CMSIS-DAP, with which a computer borrows the wire: it sends packets of up to 64 bytes, each with a command, and each
//! gets one back. OpenOCD, pyOCD, probe-rs and the tools of ARM speak it.
//!
//! A [`Dap`] is given a packet, says what the pins have to do, and ends with [`Ask::Answer`]. The two versions of the
//! protocol have the same commands, and differ in how the packets travel ([`Version`]).
//!
//! It answers as DAP Link does, and is better in these:
//!
//! - [`Command 0x10`](Ask::Pins) waits for as many microseconds as it is told. There it waited a thousand times longer.
//! - `0x0A` resets the chip. There it said so and did nothing.
//! - `0x12` with a length of 0 sends 256 bits, as the protocol has it, and a clock of 0 is refused.
//! - A chip that did not answer once does not keep the data line for itself until the next connection.
//! - A comparison right after a read of an access port is a comparison, and not one more read.
//! - A packet that ends too early changes nothing in the chip, where zeros were written.

pub mod usb;
pub mod wiring;

use crate::jtag::{self, Chain, Tap};
use crate::pulses::{Next, Pulses};
use crate::registers::debug;
use crate::swd::{self, Habits, Request};

/// How long a packet is at most, in both directions.
pub const PACKET: usize = 64;

/// How fast the clock is until the computer says otherwise, in pulses per second. The Flipper's own firmware does not
/// reach it: DAP Link puts nothing between two changes of the pin from 2.4 million on.
pub const CLOCK: u32 = 4_200_000;

/// How long the chip is held for [`Ask::Pins`] at `0x0A`, in microseconds.
const HELD: u32 = 10_000;
/// The longest that [`Ask::Pins`] takes, as the protocol has it.
const LONGEST_WAIT: u32 = 3_000_000;

/// Bits of [`Ask::Pins`].
pub mod pin {
    /// SWCLK, or TCK.
    pub const CLOCK: u8 = 1 << 0;
    /// SWDIO, or TMS.
    pub const DATA: u8 = 1 << 1;
    pub const TDI: u8 = 1 << 2;
    pub const TDO: u8 = 1 << 3;
    /// The chip runs when it is high.
    pub const RESET: u8 = 1 << 7;

    /// The reset of JTAG alone has no pin here, and always reads as low.
    pub const ALL: u8 = CLOCK | DATA | TDI | TDO | RESET;
}

mod command {
    pub const INFO: u8 = 0x00;
    pub const LIGHT: u8 = 0x01;
    pub const CONNECT: u8 = 0x02;
    pub const DISCONNECT: u8 = 0x03;
    pub const CONFIGURE: u8 = 0x04;
    pub const TRANSFER: u8 = 0x05;
    pub const BLOCK: u8 = 0x06;
    pub const STOP: u8 = 0x07;
    pub const WRITE_ABORT: u8 = 0x08;
    pub const DELAY: u8 = 0x09;
    pub const RESET: u8 = 0x0A;
    pub const PINS: u8 = 0x10;
    pub const CLOCK: u8 = 0x11;
    pub const SEQUENCE: u8 = 0x12;
    pub const SWD_CONFIGURE: u8 = 0x13;
    pub const JTAG_SEQUENCE: u8 = 0x14;
    pub const JTAG_CONFIGURE: u8 = 0x15;
    pub const JTAG_ID: u8 = 0x16;
    pub const SWD_SEQUENCE: u8 = 0x1D;
    /// DAP Link begins the Flipper anew with it: `openocd -c "cmsis-dap cmd 81"`.
    pub const RESTART: u8 = 0x81;
    pub const FIRST_OWN: u8 = 0x80;
    pub const LAST_OWN: u8 = 0x9F;
    pub const UNKNOWN: u8 = 0xFF;
}

const GOOD: u8 = 0x00;
const BAD: u8 = 0xFF;

/// What [`Answer::code`](swd::Answer::code) gives for a word that went through.
const OK: u8 = 1;
const WAIT: u8 = 2;
/// Comes on top when what was read is not what the computer waits for.
const MISMATCH: u8 = 0x10;

/// Bits of the byte that asks for a word, above the four of [`Request`].
const MATCH_VALUE: u8 = 1 << 4;
const MATCH_MASK: u8 = 1 << 5;

/// How the packets travel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Version {
    /// As reports of a HID device, which are always 64 bytes. What an answer does not fill are zeros.
    V1,
    /// As bulk transfers, as long as they are.
    V2,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Port {
    Swd = 1,
    Jtag = 2,
}

/// What the computer says about itself, for a person to see.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Light {
    /// A debugger is connected.
    Connected,
    /// The program in the chip runs.
    Running,
}

/// What a computer is told when it asks who this is. An empty text says nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Names<'a> {
    pub maker: &'a str,
    /// Programs look for `CMSIS-DAP` in it. DAP Link has `Generic CMSIS-DAP Adapter`.
    pub product: &'a str,
    /// The same as [`usb::SERIAL_TEXT`].
    pub serial: &'a str,
}

/// Which version of the commands these are.
const PROTOCOL: &str = "2.0.0";

/// What a [`Dap`] wants from the app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask<'a> {
    /// What was heard goes to the next [`Dap::next`].
    Pulses(Pulses),
    /// Microseconds without a pulse.
    Wait(u32),
    /// Takes the pins of this port, all of them high. TDI is only driven for [`Port::Jtag`], and TDO never.
    Connect(Port),
    /// Lets go of all pins.
    Disconnect,
    /// So many pulses per second from now on, or as many as can be.
    Clock(u32),
    /// Puts the `chosen` pins to these levels, and waits until they have them, but no longer than so many microseconds.
    /// The levels of all pins go to the next [`Dap::next`], in the bits of [`pin`].
    Pins {
        levels: u8,
        chosen: u8,
        wait: u32,
    },
    Light(Light, bool),
    /// The Flipper itself is to begin anew, once the answer that comes next went out.
    Restart,
    /// It is over. This goes back.
    Answer(&'a [u8]),
}

/// Answers a computer.
#[derive(Clone, Debug)]
pub struct Dap<'a> {
    names: Names<'a>,
    port: Option<Port>,
    /// With the pulses between two words, which JTAG has too.
    habits: Habits,
    /// How often a word is sent to a chip that is busy, and how often it is read until it is the right one.
    tries: u16,
    match_tries: u16,
    match_mask: u32,
    chain: Chain,
    /// The port that this command is for, when it is one of JTAG.
    tap: Option<Tap>,
    version: Version,
    request: Packet,
    /// How much of the request was looked at.
    at: usize,
    answer: Packet,
    is_stopped: bool,
    doing: Doing,
}

#[derive(Clone, Debug)]
struct Packet {
    bytes: [u8; PACKET],
    length: usize,
}

#[derive(Clone, Debug)]
enum Doing {
    Answered,
    /// Nothing but this, and then the answer that is there.
    One(Simple),
    Restart,
    Pins {
        levels: u8,
        chosen: u8,
        wait: u32,
    },
    /// The levels come.
    Levels,
    /// Lets go of a chip that is held, and how far that is.
    Reset(u8),
    /// The bits of a sequence that are left.
    Bits(u16),
    /// The pieces of a sequence of SWD or JTAG that are left.
    Pieces(u8),
    Heard {
        count: u8,
        pieces: u8,
    },
    Abort(Wire),
    Id(Wire),
    Transfer(Transfer),
    Block(Block),
}

#[derive(Clone, Copy, Debug)]
enum Simple {
    Wait(u32),
    Connect(Port),
    Disconnect,
    Clock(u32),
    Light(Light, bool),
}

/// One word on the wire that is chosen.
#[derive(Clone, Debug)]
enum Wire {
    Swd(swd::Transfer),
    Jtag(jtag::Transfer),
}

/// A word that is sent again as long as the chip is busy.
#[derive(Clone, Debug)]
struct Word {
    request: Request,
    value: u32,
    /// How often it can still be sent.
    left: u16,
    wire: Wire,
}

/// Command 5: words of all kinds, one after the other.
#[derive(Clone, Debug)]
struct Transfer {
    /// How many there are still to do, with the one that is being done.
    left: u8,
    done: u8,
    code: u8,
    /// The last one was a read whose word is still in the chip.
    is_posted: bool,
    /// The last one was a write, of which nobody has said yet that it went well.
    is_written: bool,
    /// Of a comparison.
    value: u32,
    tries: u16,
    word: Option<(Step, Word)>,
}

/// What the word is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// Gives the word of the one before it, and asks for the next.
    Chained,
    /// Gives the word of the one before it, before this one is done.
    Flush(u8),
    /// Asks for a word that comes with the next one.
    Post,
    Read,
    Write,
    /// The same, and what comes first is the word of something else.
    MatchPost(Request),
    Match(Request),
    /// After the last one.
    LastRead,
    LastWrite,
}

/// Command 6: the same register again and again.
#[derive(Clone, Debug)]
struct Block {
    request: Request,
    left: u16,
    done: u16,
    code: u8,
    is_posted: bool,
    /// The word that comes is one of those that were asked for.
    counts: bool,
    is_last: bool,
    word: Option<Word>,
}

impl Packet {
    const EMPTY: Self = Self { bytes: [0; PACKET], length: 0 };

    /// Whether there was room.
    fn add(&mut self, piece: &[u8]) -> bool {
        let end = self.length + piece.len();
        let Some(place) = self.bytes.get_mut(self.length..end) else {
            return false;
        };
        place.copy_from_slice(piece);
        self.length = end;
        true
    }

    fn room(&self) -> usize {
        PACKET - self.length
    }
}

impl<'a> Dap<'a> {
    pub const fn new(names: Names<'a>) -> Self {
        Self {
            names,
            port: None,
            habits: Habits { turnaround: 1, always_data: false, idle: 0 },
            tries: 100,
            match_tries: 100,
            match_mask: 0,
            chain: Chain::EMPTY,
            tap: None,
            version: Version::V2,
            request: Packet::EMPTY,
            at: 0,
            answer: Packet::EMPTY,
            is_stopped: false,
            doing: Doing::Answered,
        }
    }

    /// What the computer uses, when it is connected.
    pub fn port(&self) -> Option<Port> {
        self.port
    }

    /// Whether this packet has to be looked at now and not in its turn. It has no answer, and is for [`Dap::stop`].
    pub fn is_stop(packet: &[u8]) -> bool {
        packet.first() == Some(&command::STOP)
    }

    /// The computer does not wait any longer for the words that are being done. The answer has those that were.
    pub fn stop(&mut self) {
        self.is_stopped = true;
    }

    /// Begins with a packet. The one before it has to have its answer, or is forgotten.
    pub fn take(&mut self, version: Version, packet: &[u8]) {
        let packet = &packet[..packet.len().min(PACKET)];
        self.version = version;
        self.request = Packet::EMPTY;
        self.request.add(packet);
        self.at = 0;
        self.answer = Packet::EMPTY;
        self.is_stopped = false;
        self.tap = None;
        let name = self.byte();
        self.doing = match name {
            Some(name) => {
                self.answer.add(&[name]);
                // What ends too early is refused.
                self.begin(name).unwrap_or_else(|| self.say(BAD))
            }
            None => self.say(command::UNKNOWN),
        };
    }

    fn byte(&mut self) -> Option<u8> {
        let byte = *self.request.bytes[..self.request.length].get(self.at)?;
        self.at += 1;
        Some(byte)
    }

    fn half(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes([self.byte()?, self.byte()?]))
    }

    fn word(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes([self.byte()?, self.byte()?, self.byte()?, self.byte()?]))
    }

    /// So many bits, in as many bytes as they need.
    fn bits(&mut self, count: u8) -> Option<u64> {
        let mut bits = 0;
        for place in 0..count.div_ceil(8) {
            bits |= u64::from(self.byte()?) << (8 * place);
        }
        Some(bits)
    }

    /// Adds this to the answer, and nothing else is to be done.
    fn say(&mut self, status: u8) -> Doing {
        self.answer.add(&[status]);
        Doing::Answered
    }

    fn one(&mut self, simple: Simple) -> Doing {
        self.answer.add(&[GOOD]);
        Doing::One(simple)
    }

    fn begin(&mut self, name: u8) -> Option<Doing> {
        Some(match name {
            command::INFO => {
                let what = self.byte()?;
                self.info(what);
                Doing::Answered
            }
            command::LIGHT => {
                let (which, is_on) = (self.byte()?, self.byte()? != 0);
                match which {
                    0 => self.one(Simple::Light(Light::Connected, is_on)),
                    1 => self.one(Simple::Light(Light::Running, is_on)),
                    _ => self.say(GOOD),
                }
            }
            command::CONNECT => {
                self.port = match self.byte()? {
                    0 | 1 => Some(Port::Swd),
                    2 => Some(Port::Jtag),
                    _ => None,
                };
                self.answer.add(&[self.port.map_or(0, |port| port as u8)]);
                self.port.map_or(Doing::Answered, |port| Doing::One(Simple::Connect(port)))
            }
            command::DISCONNECT => {
                self.port = None;
                self.one(Simple::Disconnect)
            }
            command::CONFIGURE => {
                let (idle, tries, match_tries) = (self.byte()?, self.half()?, self.half()?);
                self.habits.idle = idle;
                self.tries = tries;
                self.match_tries = match_tries;
                self.say(GOOD)
            }
            command::TRANSFER => {
                self.answer.add(&[0, 0]);
                let (Some(place), Some(left)) = (self.byte(), self.byte()) else {
                    return Some(Doing::Answered);
                };
                if self.choose(place) { Doing::Transfer(Transfer::new(left)) } else { Doing::Answered }
            }
            command::BLOCK => {
                self.answer.add(&[0, 0, 0]);
                let (Some(place), Some(count), Some(bits)) = (self.byte(), self.half(), self.byte()) else {
                    return Some(Doing::Answered);
                };
                if count == 0 || !self.choose(place) {
                    return Some(Doing::Answered);
                }
                let request = Request::from_bits(bits);
                // No more than there is room for in the answer, or than there are in the request.
                let room = if request.is_read() { self.answer.room() } else { self.request.length - self.at };
                Doing::Block(Block::new(request, count.min(room as u16 / 4)))
            }
            command::STOP => self.say(GOOD),
            command::WRITE_ABORT => {
                let (place, value) = (self.byte()?, self.word()?);
                if !self.choose(place) {
                    return Some(self.say(BAD));
                }
                self.answer.add(&[GOOD]);
                Doing::Abort(match self.tap {
                    Some(_) => Wire::Jtag(jtag::Transfer::abort(value, self.habits.idle)),
                    None => Wire::Swd(swd::Transfer::new(Request::write_debug(debug::ABORT), value, self.habits)),
                })
            }
            command::DELAY => {
                let wait = self.half()?.into();
                self.one(Simple::Wait(wait))
            }
            command::RESET => {
                self.answer.add(&[GOOD, 1]);
                Doing::Reset(0)
            }
            command::PINS => Doing::Pins { levels: self.byte()?, chosen: self.byte()?, wait: self.word()? },
            command::CLOCK => match self.word()? {
                0 => self.say(BAD),
                clock => self.one(Simple::Clock(clock)),
            },
            command::SEQUENCE => {
                let count = match self.byte()? {
                    0 => 256,
                    count => u16::from(count),
                };
                if self.request.length - self.at < usize::from(count.div_ceil(8)) {
                    return None;
                }
                self.answer.add(&[GOOD]);
                Doing::Bits(count)
            }
            command::SWD_CONFIGURE => {
                let how = self.byte()?;
                self.habits.turnaround = (how & 3) + 1;
                self.habits.always_data = how & 4 != 0;
                self.say(GOOD)
            }
            command::SWD_SEQUENCE | command::JTAG_SEQUENCE => {
                let port = if name == command::SWD_SEQUENCE { Port::Swd } else { Port::Jtag };
                if self.port != Some(port) {
                    return Some(self.say(BAD));
                }
                let pieces = self.byte()?;
                self.answer.add(&[GOOD]);
                Doing::Pieces(pieces)
            }
            command::JTAG_CONFIGURE => {
                let count = usize::from(self.byte()?);
                let lengths = self.request.bytes[..self.request.length].get(self.at..self.at + count)?;
                self.chain = Chain::new(lengths)?;
                self.say(GOOD)
            }
            command::JTAG_ID => {
                let place = self.byte()?;
                if self.port != Some(Port::Jtag) || !self.choose(place) {
                    return Some(self.say(BAD));
                }
                Doing::Id(Wire::Jtag(jtag::Transfer::id()))
            }
            command::RESTART => Doing::Restart,
            // These are for whoever makes the device. It is all that DAP Link says to them.
            command::FIRST_OWN..=command::LAST_OWN => Doing::Answered,
            _ => {
                self.answer = Packet::EMPTY;
                self.say(command::UNKNOWN)
            }
        })
    }

    fn info(&mut self, what: u8) {
        // SWD and JTAG, one packet at a time, and how long it is.
        let number: &[u8] = match what {
            0xF0 => &[1, 0x03],
            0xFE => &[1, 1],
            0xFF => &[2, PACKET as u8, 0],
            _ => &[],
        };
        let text = match what {
            0x01 => self.names.maker,
            0x02 => self.names.product,
            0x03 => self.names.serial,
            0x04 => PROTOCOL,
            _ => "",
        };
        // The end of the text counts, and has to fit too.
        let length = text.len().min(PACKET - 3);
        if !number.is_empty() {
            self.answer.add(number);
        } else if length == 0 {
            self.answer.add(&[0]);
        } else {
            self.answer.add(&[length as u8 + 1]);
            self.answer.add(&text.as_bytes()[..length]);
            self.answer.add(&[0]);
        }
    }

    /// Whether there is something to talk to at this place of the chain, which SWD does not look at.
    fn choose(&mut self, place: u8) -> bool {
        match self.port {
            Some(Port::Swd) => true,
            Some(Port::Jtag) => {
                self.tap = self.chain.port(place);
                self.tap.is_some()
            }
            None => false,
        }
    }

    /// What was heard for the last [`Ask::Pulses`], the levels for the last [`Ask::Pins`], and 0 after anything else.
    pub fn next(&mut self, heard: u64) -> Ask<'_> {
        let mut heard = heard;
        loop {
            match core::mem::replace(&mut self.doing, Doing::Answered) {
                Doing::Answered => {
                    let length = if self.version == Version::V1 { PACKET } else { self.answer.length };
                    return Ask::Answer(&self.answer.bytes[..length]);
                }
                Doing::One(simple) => {
                    return match simple {
                        Simple::Wait(wait) => Ask::Wait(wait),
                        Simple::Connect(port) => Ask::Connect(port),
                        Simple::Disconnect => Ask::Disconnect,
                        Simple::Clock(clock) => Ask::Clock(clock),
                        Simple::Light(light, is_on) => Ask::Light(light, is_on),
                    };
                }
                Doing::Restart => return Ask::Restart,
                doing => {
                    if let Some(ask) = self.step(doing, core::mem::take(&mut heard)) {
                        return ask;
                    }
                }
            }
        }
    }

    /// The commands that take more than one step.
    fn step(&mut self, doing: Doing, heard: u64) -> Option<Ask<'static>> {
        match doing {
            Doing::Answered | Doing::One(_) | Doing::Restart => None,
            Doing::Pins { levels, chosen, wait } => {
                self.doing = Doing::Levels;
                Some(Ask::Pins { levels, chosen: chosen & pin::ALL, wait: wait.min(LONGEST_WAIT) })
            }
            Doing::Levels => {
                self.answer.add(&[heard as u8 & pin::ALL]);
                None
            }
            Doing::Reset(step) => {
                self.doing = if step < 2 { Doing::Reset(step + 1) } else { Doing::Answered };
                Some(match step {
                    0 => Ask::Pins { levels: 0, chosen: pin::RESET, wait: 0 },
                    1 => Ask::Wait(HELD),
                    _ => Ask::Pins { levels: pin::RESET, chosen: pin::RESET, wait: 0 },
                })
            }
            Doing::Bits(0) => None,
            Doing::Bits(left) => {
                let count = left.min(64) as u8;
                let bits = self.bits(count)?;
                self.doing = Doing::Bits(left - u16::from(count));
                Some(Ask::Pulses(Pulses::Drive { bits, count }))
            }
            Doing::Pieces(0) => None,
            Doing::Pieces(left) => self.piece(left),
            Doing::Heard { count, pieces } => {
                self.answer.add(&heard.to_le_bytes()[..count.div_ceil(8).into()]);
                self.doing = Doing::Pieces(pieces);
                None
            }
            Doing::Abort(mut wire) => match wire.next(&mut self.tap, heard) {
                Next::Pulses(pulses) => {
                    self.doing = Doing::Abort(wire);
                    Some(Ask::Pulses(pulses))
                }
                Next::Done(_) => None,
            },
            Doing::Id(mut wire) => match wire.next(&mut self.tap, heard) {
                Next::Pulses(pulses) => {
                    self.doing = Doing::Id(wire);
                    Some(Ask::Pulses(pulses))
                }
                Next::Done((_, id)) => {
                    self.answer.add(&[GOOD]);
                    self.answer.add(&id.to_le_bytes());
                    None
                }
            },
            Doing::Transfer(mut transfer) => {
                let pulses = transfer.next(self, heard);
                if let Some(pulses) = pulses {
                    self.doing = Doing::Transfer(transfer);
                    return Some(Ask::Pulses(pulses));
                }
                self.answer.bytes[1] = transfer.done;
                self.answer.bytes[2] = transfer.code;
                None
            }
            Doing::Block(mut block) => {
                let pulses = block.next(self, heard);
                if let Some(pulses) = pulses {
                    self.doing = Doing::Block(block);
                    return Some(Ask::Pulses(pulses));
                }
                let [low, high] = block.done.to_le_bytes();
                self.answer.bytes[1..4].copy_from_slice(&[low, high, block.code]);
                None
            }
        }
    }

    /// The next piece of a sequence. One that does not fit, or that is not there whole, makes the whole one bad.
    fn piece(&mut self, left: u8) -> Option<Ask<'static>> {
        let pulses = (|| {
            let info = self.byte()?;
            let count = if info & 0x3F == 0 { 64 } else { info & 0x3F };
            let is_heard = info & 0x80 != 0;
            if is_heard && self.answer.room() < count.div_ceil(8).into() {
                return None;
            }
            let pulses = match self.port {
                Some(Port::Jtag) => Pulses::Shift { tms: info & 0x40 != 0, tdi: self.bits(count)?, count },
                _ if is_heard => Pulses::Listen { count },
                _ => Pulses::Drive { bits: self.bits(count)?, count },
            };
            self.doing = if is_heard { Doing::Heard { count, pieces: left - 1 } } else { Doing::Pieces(left - 1) };
            Some(pulses)
        })();
        if pulses.is_none() {
            self.answer.bytes[1] = BAD;
        }
        pulses.map(Ask::Pulses)
    }

    /// Whether what a read gives is the word of the read before it.
    fn is_posted(&self, request: Request) -> bool {
        request.is_read() && (self.port == Some(Port::Jtag) || request.is_access())
    }

    fn send(&self, request: Request, value: u32) -> Word {
        Word { request, value, left: self.tries.max(1), wire: self.wire(request, value) }
    }

    fn wire(&self, request: Request, value: u32) -> Wire {
        match self.tap {
            Some(_) => Wire::Jtag(jtag::Transfer::new(request, value, self.habits.idle)),
            None => Wire::Swd(swd::Transfer::new(request, value, self.habits)),
        }
    }

    /// What came of the word, as the code of the protocol, and what was read.
    fn run(&mut self, word: &mut Word, heard: u64) -> Next<(u8, u32)> {
        let mut heard = heard;
        loop {
            match word.wire.next(&mut self.tap, heard) {
                Next::Pulses(pulses) => return Next::Pulses(pulses),
                Next::Done((WAIT, _)) if word.left > 1 && !self.is_stopped => {
                    word.left -= 1;
                    word.wire = self.wire(word.request, word.value);
                    heard = 0;
                }
                Next::Done(done) => return Next::Done(done),
            }
        }
    }
}

impl Wire {
    fn next(&mut self, tap: &mut Option<Tap>, heard: u64) -> Next<(u8, u32)> {
        let next = match (self, tap) {
            (Self::Swd(transfer), _) => transfer.next(heard),
            (Self::Jtag(transfer), Some(tap)) => transfer.next(tap, heard),
            (Self::Jtag(_), None) => return Next::Done((0, 0)),
        };
        match next {
            Next::Pulses(pulses) => Next::Pulses(pulses),
            Next::Done(answer) => {
                let word = match answer {
                    swd::Answer::Ok(word) | swd::Answer::Garbled(word) => word,
                    swd::Answer::Wait | swd::Answer::Fault | swd::Answer::None(_) => 0,
                };
                Next::Done((answer.code(), word))
            }
        }
    }
}

impl Transfer {
    const fn new(left: u8) -> Self {
        Self { left, done: 0, code: 0, is_posted: false, is_written: false, value: 0, tries: 0, word: None }
    }

    fn next(&mut self, dap: &mut Dap<'_>, heard: u64) -> Option<Pulses> {
        let mut heard = heard;
        loop {
            if let Some((step, word)) = &mut self.word {
                let step = *step;
                match dap.run(word, heard) {
                    Next::Pulses(pulses) => return Some(pulses),
                    Next::Done((code, value)) => {
                        self.word = None;
                        self.code = code;
                        if !self.came(dap, step, value) {
                            return None;
                        }
                    }
                }
                heard = 0;
            }
            if self.word.is_none() {
                self.word = self.plan(dap);
                self.word.as_ref()?;
            }
        }
    }

    /// Whether it goes on.
    fn came(&mut self, dap: &mut Dap<'_>, step: Step, value: u32) -> bool {
        let is_ok = self.code == OK;
        match step {
            // What comes here is of no use, and a chip that does not answer says so again.
            Step::MatchPost(request) => {
                self.word = Some((Step::Match(request), dap.send(request, 0)));
                return true;
            }
            Step::Match(request) if is_ok && value & dap.match_mask != self.value => {
                self.tries = self.tries.saturating_sub(1);
                if self.tries > 0 && !dap.is_stopped {
                    self.word = Some((Step::Match(request), dap.send(request, 0)));
                    return true;
                }
                self.code |= MISMATCH;
                return false;
            }
            Step::LastRead => {
                dap.answer.add(&value.to_le_bytes());
                return false;
            }
            Step::LastWrite => return false,
            _ if !is_ok => return false,
            Step::Flush(bits) => {
                self.is_posted = false;
                if !dap.answer.add(&value.to_le_bytes()) {
                    return false;
                }
                self.word = self.start(dap, bits);
                return self.word.is_some() || self.code == OK;
            }
            Step::Chained | Step::Read => {
                if !dap.answer.add(&value.to_le_bytes()) {
                    return false;
                }
            }
            Step::Post => self.is_posted = true,
            Step::Write => self.is_written = true,
            Step::Match(_) => {}
        }
        self.count();
        true
    }

    fn count(&mut self) {
        self.left -= 1;
        self.done += 1;
    }

    /// The next word, or nothing at the end.
    fn plan(&mut self, dap: &mut Dap<'_>) -> Option<(Step, Word)> {
        while self.left > 0 && !dap.is_stopped {
            let Some(bits) = dap.byte() else {
                self.code = 0;
                return None;
            };
            self.is_written = false;
            let request = Request::from_bits(bits);
            if self.is_posted {
                let is_chained = dap.is_posted(request) && bits & MATCH_VALUE == 0;
                return Some(if is_chained {
                    (Step::Chained, dap.send(request, 0))
                } else {
                    (Step::Flush(bits), dap.send(Request::BUFFER, 0))
                });
            }
            let word = self.start(dap, bits);
            if word.is_some() || self.code != OK {
                return word;
            }
        }
        // Nothing went wrong, so what is still in the chip is taken out of it.
        let last = match (self.code == OK, self.is_posted, self.is_written) {
            (true, true, _) => Step::LastRead,
            (true, false, true) => Step::LastWrite,
            _ => return None,
        };
        self.left = 0;
        Some((last, dap.send(Request::BUFFER, 0)))
    }

    /// Nothing when there is no word to send: a mask was set, or the request ends here, which is no [`OK`].
    fn start(&mut self, dap: &mut Dap<'_>, bits: u8) -> Option<(Step, Word)> {
        let request = Request::from_bits(bits);
        let mut value = || {
            let value = dap.word();
            self.code = if value.is_some() { OK } else { 0 };
            value
        };
        if !request.is_read() {
            let value = value()?;
            if bits & MATCH_MASK != 0 {
                dap.match_mask = value;
                self.count();
                return None;
            }
            return Some((Step::Write, dap.send(request, value)));
        }
        if bits & MATCH_VALUE != 0 {
            self.value = value()?;
            self.tries = dap.match_tries;
            let step = if dap.is_posted(request) { Step::MatchPost(request) } else { Step::Match(request) };
            return Some((step, dap.send(request, 0)));
        }
        let step = if dap.is_posted(request) { Step::Post } else { Step::Read };
        Some((step, dap.send(request, 0)))
    }
}

impl Block {
    const fn new(request: Request, left: u16) -> Self {
        Self { request, left, done: 0, code: 0, is_posted: false, counts: false, is_last: false, word: None }
    }

    fn next(&mut self, dap: &mut Dap<'_>, heard: u64) -> Option<Pulses> {
        let mut heard = heard;
        loop {
            if let Some(word) = &mut self.word {
                match dap.run(word, heard) {
                    Next::Pulses(pulses) => return Some(pulses),
                    Next::Done((code, value)) => {
                        self.word = None;
                        self.code = code;
                        if code != OK {
                            return None;
                        }
                        if self.counts {
                            self.done += 1;
                            if self.request.is_read() {
                                dap.answer.add(&value.to_le_bytes());
                            }
                        }
                        if self.is_last {
                            return None;
                        }
                    }
                }
                heard = 0;
            }
            self.word = Some(self.plan(dap)?);
        }
    }

    fn plan(&mut self, dap: &mut Dap<'_>) -> Option<Word> {
        let is_read = self.request.is_read();
        if self.left == 0 || dap.is_stopped {
            // The last word is still in the chip, or whether it was written.
            self.is_last = true;
            self.counts = self.is_posted;
            return (self.code == OK && (self.is_posted || !is_read)).then(|| dap.send(Request::BUFFER, 0));
        }
        self.left -= 1;
        // The first of the posted ones gives the word of something else.
        self.counts = !dap.is_posted(self.request) || self.is_posted;
        self.is_posted = dap.is_posted(self.request);
        let value = if is_read { 0 } else { dap.word()? };
        Some(dap.send(self.request, value))
    }
}
