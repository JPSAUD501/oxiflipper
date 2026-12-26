// SPDX-License-Identifier: GPL-3.0-only

use core::cell::Cell;

use embassy_usb::{
    control::Request,
    driver::{Driver, EndpointIn, EndpointOut, EndpointType},
};
use oxiflipper_hid::{Name, UsbIdentity};

use crate::{
    Device, Gone, Line, Room,
    device::{Role, add_in, add_out, config, plain},
    hid,
};

const CLASS: u8 = 0x0B;
const DESCRIPTOR: u8 = 0x21;
const PACKET: usize = 64;
const INTERVAL: u8 = 5;

/// In kHz. The card is a program, so its clock and its speed are only told.
const CLOCK: [u8; 4] = 16_000_u32.to_le_bytes();
const GET_CLOCKS: u8 = 0x02;

/// The class's own descriptor, without the two bytes that every descriptor begins with.
#[rustfmt::skip]
const ABILITIES: [u8; 52] = [
    0x10, 0x01, // version 1.10
    0, // the number of the last slot
    1, // 5 V
    1, 0, 0, 0, // T=0
    CLOCK[0], CLOCK[1], CLOCK[2], CLOCK[3], // the usual clock
    CLOCK[0], CLOCK[1], CLOCK[2], CLOCK[3], // the fastest one
    0, // which has no others
    0x00, 0xB0, 0x04, 0x00, // 307,200 bits a second
    0x00, 0xB0, 0x04, 0x00, // the fastest speed
    0, // which has no others
    0xF6, 0x07, 0, 0, // 2,038 bytes in a block, which T=0 has not
    0, 0, 0, 0, // no card with a clock of its own
    0, 0, 0, 0, // no moving parts
    0x0E, 0, 0x02, 0, // whole short commands, and it chooses parameters, power and voltage by itself
    0, 0x0C, 0, 0, // 3,072 bytes in a message
    0xFF, 0xFF, // as the command says
    0, 0, // no display
    0, // no keys for a PIN
    1, // cards at work at once
];

/// The head of every message, in either direction: its kind, how much follows it, the slot, a number that the answer says
/// again, and three bytes of its own.
const HEAD: usize = 10;
/// The longest short command: 4 bytes that say what to do, a length, 255 bytes, and how much it wants back.
const COMMAND: usize = 4 + 1 + 255 + 1;
/// The longest answer to one, with the two bytes that say how it went.
const ANSWER: usize = 256 + 2;

/// What the computer asks for, by the first byte of its message.
const SET_PARAMETERS: u8 = 0x61;
const TURN_ON: u8 = 0x62;
const TURN_OFF: u8 = 0x63;
const GET_STATE: u8 = 0x65;
const ASK: u8 = 0x6F;

/// What the reader answers with.
const DATA: u8 = 0x80;
const STATE: u8 = 0x81;
const PARAMETERS: u8 = 0x82;

/// In the state, next to what the slot has.
const REFUSED: u8 = 1 << 6;
/// Why it was refused. Most are the place in the message of what is wrong with it.
const UNKNOWN: u8 = 0;
const BAD_LENGTH: u8 = 1;
const NO_SUCH_SLOT: u8 = 5;
const BAD_PROTOCOL: u8 = 7;
const NO_ANSWER: u8 = 0xFE;

/// Who the reader says it is when nobody chose. The numbers are made up, as there. A computer with a list of the readers
/// that it takes needs the numbers of one of those.
pub const READER: UsbIdentity =
    UsbIdentity { vendor: 0x1234, product: 0xABCD, manufacturer: Name::EMPTY, name: Name::EMPTY };

/// A reader of smart cards with one slot, for a card that is a program. The computer has to ask whether a card is there.
pub struct CardReader<'d, D: Driver<'d>> {
    from_computer: D::EndpointOut,
    to_computer: D::EndpointIn,
    line: &'d Line,
    state: &'d CardReaderState,
}

/// A smart card as ISO 7816 has it. Its answers go in a room of 258 bytes, the longest one with its status, and each
/// function gives how long the answer is.
#[expect(async_fn_in_trait, reason = "the device has one executor, so no future has to cross to another thread")]
pub trait SmartCard {
    /// The computer turns it on, or starts it over.
    async fn turn_on(&mut self, room: &mut [u8]) -> usize;

    /// A short command, of at least four bytes. The answer ends with the two bytes that say how it went.
    async fn answer(&mut self, command: &[u8], room: &mut [u8]) -> usize;
}

/// Where the card goes, also while the reader is at work.
#[derive(Clone, Copy)]
pub struct Slot<'d>(&'d CardReaderState);

#[derive(Default)]
pub struct CardReaderState {
    card: Cell<Card>,
}

/// As the computer hears of it.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Card {
    On = 0,
    Off = 1,
    #[default]
    None = 2,
}

/// One message of the computer, of which all that is too much is only counted.
struct Question {
    bytes: [u8; HEAD + COMMAND],
    length: usize,
}

impl<'d, D: Driver<'d>> CardReader<'d, D> {
    /// The slot is empty at first.
    pub fn start(
        driver: D,
        room: &'d mut Room<'d, CardReaderState>,
        identity: &'d UsbIdentity,
    ) -> (Device<'d, D>, Self) {
        let (line, state) = (&room.line, &room.state);
        let mut config = config(identity.vendor, identity.product);
        plain(&mut config);
        config.manufacturer = Some(identity.manufacturer.as_str()).filter(|text| !text.is_empty());
        config.product = Some(identity.name.as_str()).filter(|text| !text.is_empty());
        let mut builder = room.pages.builder(driver, config);

        let mut function = builder.function(CLASS, 0, 0);
        let mut interface = function.interface();
        let mut it = interface.alt_setting(CLASS, 0, 0, None);
        it.descriptor(DESCRIPTOR, &ABILITIES);
        let to_computer = add_in(&mut it, 2, EndpointType::Bulk, PACKET as u16, INTERVAL);
        let from_computer = add_out(&mut it, 1, EndpointType::Bulk, PACKET as u16, INTERVAL);
        drop(function);
        (Device::new(builder, line, &mut room.requests, Some(state)), Self { from_computer, to_computer, line, state })
    }

    pub const fn line(&self) -> &'d Line {
        self.line
    }

    pub const fn slot(&self) -> Slot<'d> {
        Slot(self.state)
    }

    /// Answers the computer once it is there, until it is gone. The card is asked only while it is in the slot.
    pub async fn serve(&mut self, card: &mut impl SmartCard) {
        self.line.here().await;
        while let Ok(question) = self.read().await {
            let mut answer = [0; HEAD + ANSWER];
            let length = self.state.answer(&question, card, &mut answer).await;
            let sent = self.to_computer.write_transfer(&answer[..length], true);
            if self.line.while_here(sent).await.is_err() {
                return;
            }
        }
    }

    async fn read(&mut self) -> Result<Question, Gone> {
        let mut question = Question { bytes: [0; _], length: 0 };
        let mut packet = [0; PACKET];
        loop {
            let length = self.line.while_here(self.from_computer.read_transfer(&mut packet)).await?;
            question.push(&packet[..length]);
            if question.length < HEAD {
                // Not even a head, so there is no telling what to answer.
                question.length = 0;
            } else if length < PACKET || question.length >= question.told_length() {
                return Ok(question);
            }
        }
    }
}

impl Slot<'_> {
    /// The reader turns a card on by itself.
    pub fn insert(&self) {
        self.0.card.set(Card::On);
    }

    /// An answer that the card was making does not arrive any more.
    pub fn remove(&self) {
        self.0.card.set(Card::None);
    }
}

impl Question {
    fn push(&mut self, packet: &[u8]) {
        let room = self.bytes.get_mut(self.length..).unwrap_or_default();
        for (place, byte) in room.iter_mut().zip(packet) {
            *place = *byte;
        }
        self.length = self.length.saturating_add(packet.len());
    }

    fn told_length(&self) -> usize {
        let [_, a, b, c, d, ..] = self.bytes;
        HEAD.saturating_add(u32::from_le_bytes([a, b, c, d]) as usize)
    }

    /// What follows the head, if it is as long as the head says and has room.
    fn data(&self) -> Option<&[u8]> {
        (self.length == self.told_length()).then(|| self.bytes.get(HEAD..self.length)).flatten()
    }
}

impl CardReaderState {
    /// Gives the length of the whole message.
    async fn answer(&self, question: &Question, card: &mut impl SmartCard, answer: &mut [u8; HEAD + ANSWER]) -> usize {
        let [kind, _, _, _, _, slot, number, ..] = question.bytes;
        let result = self.obey(question, card, &mut answer[HEAD..]).await;
        let answers_with = match kind {
            TURN_ON | ASK => DATA,
            SET_PARAMETERS => PARAMETERS,
            _ => STATE,
        };
        let has = if slot == 0 { self.card.get() } else { Card::None };
        let (length, refused, why) = result.map_or_else(|why| (0, REFUSED, why), |length| (length, 0, 0));
        let [a, b, c, d] = (length as u32).to_le_bytes();
        // The last is the protocol, the state of the clock, or whether more follows, and is always 0.
        let head = [answers_with, a, b, c, d, slot, number, has as u8 | refused, why, 0];
        answer[..HEAD].copy_from_slice(&head);
        HEAD + length
    }

    async fn obey(&self, question: &Question, card: &mut impl SmartCard, room: &mut [u8]) -> Result<usize, u8> {
        let [kind, _, _, _, _, slot, _, protocol, ..] = question.bytes;
        if slot != 0 {
            return Err(NO_SUCH_SLOT);
        }
        let data = question.data().ok_or(BAD_LENGTH)?;
        let length = match (kind, self.card.get()) {
            (GET_STATE, _) | (TURN_OFF, Card::None) => return Ok(0),
            (TURN_OFF, _) => {
                self.card.set(Card::Off);
                return Ok(0);
            }
            (TURN_ON | SET_PARAMETERS, Card::None) | (ASK, Card::None | Card::Off) => return Err(NO_ANSWER),
            (TURN_ON, _) => {
                self.card.set(Card::On);
                card.turn_on(room).await
            }
            (ASK, Card::On) if data.len() < 4 => return Err(BAD_LENGTH),
            (ASK, Card::On) => card.answer(data, room).await,
            // Only T=0 is offered. Nothing depends on the parameters, so the computer hears its own.
            (SET_PARAMETERS, _) if protocol != 0 => return Err(BAD_PROTOCOL),
            (SET_PARAMETERS, _) if data.len() != 5 => return Err(BAD_LENGTH),
            (SET_PARAMETERS, _) => {
                room.first_chunk_mut::<5>().ok_or(BAD_LENGTH)?.copy_from_slice(data);
                5
            }
            _ => return Err(UNKNOWN),
        };
        // It can be taken out while it answers.
        if self.card.get() == Card::None { Err(NO_ANSWER) } else { Ok(length.min(ANSWER)) }
    }
}

impl Role for CardReaderState {
    fn reset(&self) {
        if self.card.get() == Card::Off {
            self.card.set(Card::On);
        }
    }

    /// It could be told to stop a command. No command takes long enough for that, so it refuses, as there.
    fn told(&self, _: &Line, _: Request, _: &[u8]) -> Option<()> {
        None
    }

    fn asked<'a>(&self, request: Request, room: &'a mut [u8]) -> Option<&'a [u8]> {
        if !hid::is_of_class(request) || request.request != GET_CLOCKS {
            return None;
        }
        let room = room.first_chunk_mut()?;
        *room = CLOCK;
        Some(room)
    }
}
