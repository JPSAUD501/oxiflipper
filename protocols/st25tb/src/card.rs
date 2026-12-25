// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::{Card, Checksum, Cycles, Frame, Reply};

use crate::{Memory, Place, Use, command};

/// When a card starts to answer.
const ANSWER_AFTER: Cycles = Cycles::micros(310);

/// The card itself, with the memory of one that was read. See the [crate](crate) about where it can speak.
#[derive(Debug)]
pub struct Chip {
    memory: Memory,
    state: State,
    /// What it is called now.
    name: u8,
    /// How many names it made up. With its number, that makes the next one, so that two cards do not stay together.
    asked: u8,
    /// What the system block said when the card was chosen. The card looks at it only then.
    system: [u8; 4],
    /// The higher bits of the counter in block 6 changed, which brings back the bits that can be written once.
    renews: bool,
    answer: Frame,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Ready,
    /// It heard a reader and has a name.
    Named,
    Selected,
    /// Another one was chosen.
    Aside,
    /// Until the field goes off.
    Off,
}

impl Chip {
    pub const fn new(memory: Memory) -> Self {
        Self {
            memory,
            state: State::Ready,
            name: 0,
            asked: 0,
            system: [0xFF; 4],
            renews: false,
            answer: Frame::new(),
        }
    }

    /// With what readers wrote.
    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    fn make_up(&mut self) -> u8 {
        self.asked = self.asked.wrapping_add(1);
        let [.., a, b, c, d] = self.memory.identity.uid;
        let seed = u32::from_be_bytes([a, b, c, d]).wrapping_add(u32::from(self.asked).wrapping_mul(0x9E37_79B9));
        ((seed ^ seed >> 15).wrapping_mul(seed | 1) >> 24) as u8
    }

    fn place(address: u8) -> Place {
        if address == command::SYSTEM { Place::System } else { Place::Block(address) }
    }

    fn write(&mut self, place: Place, new: [u8; 4]) {
        let Some(old) = self.memory.get(place) else { return };
        let (old, new) = (u32::from_le_bytes(old), u32::from_le_bytes(new));
        let written = match place {
            Place::System => old & new,
            Place::Block(block) if self.memory.model.is_locked(self.system, block) => return,
            Place::Block(block) => match self.memory.model.use_of(block) {
                Use::OneTime if !self.renews => old & new,
                Use::OneTime | Use::Free => new,
                Use::Counter if new >= old => return,
                Use::Counter => {
                    self.renews |= block == 6 && old >> 21 != new >> 21;
                    new
                }
            },
        };
        self.memory.set(place, written.to_le_bytes());
    }

    fn command(&mut self, command: &[u8]) {
        match (self.state, command) {
            (State::Ready | State::Named, command) if command == command::INITIATE => {
                self.name = self.make_up();
                self.state = State::Named;
                self.answer.push(self.name);
            }
            (State::Named, command) if command == command::TAKE_TURNS => {
                self.name = self.name & 0xF0 | self.make_up() & 0x0F;
                if self.name & 0x0F == 0 {
                    self.answer.push(self.name);
                }
            }
            (State::Named, &[turn]) if turn == self.name << 4 | command::TURN && turn >> 4 != 0 => {
                self.answer.push(self.name);
            }
            (State::Named | State::Selected | State::Aside, &[command::SELECT, name]) if name == self.name => {
                self.state = State::Selected;
                self.system = self.memory.get(Place::System).unwrap_or([0xFF; 4]);
                self.renews = false;
                self.answer.push(name);
            }
            (State::Selected, [command::SELECT, _]) => self.state = State::Aside,
            (State::Selected, [command::NUMBER]) => {
                self.memory.identity.uid.iter().rev().for_each(|byte| self.answer.push(*byte));
            }
            // What was not read of the card it is made from stays silent, as a block that is not there.
            (State::Selected, &[command::READ, address]) => {
                self.memory.get(Self::place(address)).iter().for_each(|bytes| self.answer.extend(bytes));
            }
            (State::Selected, &[command::WRITE, address, a, b, c, d]) => {
                self.write(Self::place(address), [a, b, c, d]);
            }
            (State::Selected, [command::START_OVER]) => self.state = State::Named,
            (State::Selected, [command::GOODBYE]) => self.state = State::Off,
            _ => {}
        }
    }
}

impl Card for Chip {
    fn heard(&mut self, frame: &Frame) -> Reply<'_> {
        self.answer.clear();
        if let Some(command) = frame.checked(Checksum::B) {
            self.command(command);
        }
        if self.answer.bits() == 0 {
            return Reply::Silence;
        }
        self.answer.push_checksum(Checksum::B);
        Reply::Send { frame: &self.answer, after: ANSWER_AFTER, is_last: false }
    }

    fn field_lost(&mut self) {
        self.state = State::Ready;
    }
}
