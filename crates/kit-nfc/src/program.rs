// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    News, Nfc, Part, Refusal,
    nfc::{
        Card as _, Checksum, Frame, Front, Reply, a,
        blocks::{Answering, Application, Ats, Message, Work},
    },
};

/// The answer of a card that needs more time, and where it has the number that a reader calls it by.
const WAIT: u8 = 0xF2;
const HAS_NUMBER: u8 = 0x08;
/// What a reader says at first and at last.
const INTRODUCE: u8 = 0xE0;
const END: u8 = 0xC2;
const RATES: u8 = 0xD0;
/// A command, and that it did not hear the last block or wants the next one.
const ASKS: [u8; 6] = [0x02, 0x03, 0xA2, 0xA3, 0xB2, 0xB3];
/// The same when the command goes on in the next block.
const GOES_ON: [u8; 2] = [0x12, 0x13];

/// Keeps what it is asked until the app has the answer.
#[derive(Default)]
struct Desk {
    command: Message,
    is_asked: bool,
    answer: Option<Message>,
}

impl Application for Desk {
    fn chosen(&mut self) {
        (self.is_asked, self.answer) = (false, None);
    }

    fn command(&mut self, command: &[u8], _: &mut Message) -> Work {
        self.command.clear();
        self.command.extend(command);
        (self.is_asked, self.answer) = (true, None);
        Work::Later(1)
    }

    fn resume(&mut self, answer: &mut Message) -> Work {
        let Some(ready) = self.answer.take() else { return Work::Later(1) };
        answer.extend(&ready);
        Work::Done
    }
}

/// A card of ISO 14443-4, such as a badge or a passport, of which the app is the program: it gets whole commands and gives
/// whole answers, and has as long for each as its reader has patience.
///
/// Whatever a reader says, the answer that is ready is to wait a moment longer, which the radio gives in time. Meanwhile the
/// app works out the real one, and that is ready for when the reader comes back.
pub struct Program {
    identity: a::Identity,
    chip: a::Chip<Answering<Desk>>,
}

fn with_checksum(bytes: &[u8]) -> Frame {
    let mut frame = Frame::new();
    frame.extend(bytes);
    frame.push_checksum(Checksum::A);
    frame
}

/// As a new Type 4 Tag of NXP says it, with these bytes after that: frames of 256 bytes, no other bit rate, 77 ms for an
/// answer. None is that they are too many.
pub fn introduction(history: &[u8]) -> Option<Ats> {
    let mut bytes = Message::new();
    bytes.extend(&[u8::try_from(history.len() + 5).ok()?, 0x78, 0x80, 0x81, 0x02]);
    bytes.extend(history);
    Ats::new(&bytes)
}

impl Program {
    pub fn new(identity: a::Identity, ats: Ats) -> Self {
        Self { identity, chip: a::Chip::new(identity, Answering::new(ats, Desk::default())) }
    }

    /// It begins as [`Nfc::be`] does.
    pub fn begin(&mut self, nfc: &mut dyn Nfc) -> Result<(), Refusal> {
        nfc.be(Front::A(self.identity))?;
        self.chip.chosen();
        let hello = with_checksum(&[INTRODUCE, 0x50]);
        if let Reply::Send { frame, .. } = self.chip.heard(&hello) {
            nfc.prepare(&[INTRODUCE], Some(frame))?;
        }
        self.chip.field_lost();
        nfc.prepare(&[RATES], Some(&with_checksum(&[RATES])))?;
        nfc.prepare(&[END], Some(&with_checksum(&[END])))?;
        nfc.prepare(&[WAIT], Some(&with_checksum(&[WAIT, 1])))?;
        for asks in ASKS {
            nfc.prepare(&[asks], Some(&with_checksum(&[WAIT, 1])))?;
        }
        // Only what comes after it is missing, which needs no time.
        for (asks, number) in GOES_ON.into_iter().zip(0..) {
            nfc.prepare(&[asks], Some(&with_checksum(&[0xA2 | number])))?;
        }
        Ok(())
    }

    /// Takes what the app hears, all of it. `answer` is called with a whole command and fills the answer to it. One that it
    /// leaves empty is silence.
    pub fn news(
        &mut self,
        news: &News<'_>,
        nfc: &mut dyn Nfc,
        answer: &mut dyn FnMut(&[u8], &mut Message),
    ) -> Result<(), Refusal> {
        match news {
            News::Chosen => self.chip.chosen(),
            News::Field(Part::Nfc, None) => self.chip.field_lost(),
            News::Frame(frame) => self.hear(frame, nfc, answer)?,
            _ => {}
        }
        Ok(())
    }

    fn hear(
        &mut self,
        frame: &Frame,
        nfc: &mut dyn Nfc,
        answer: &mut dyn FnMut(&[u8], &mut Message),
    ) -> Result<(), Refusal> {
        let bytes = frame.bytes();
        let Some(&first) = bytes.first() else { return Ok(()) };
        // That it waits was heard, and is no news to the program.
        if first & !HAS_NUMBER == WAIT {
            return Ok(());
        }
        let Reply::Send { frame: reply, .. } = self.chip.heard(frame) else { return Ok(()) };
        if first == INTRODUCE {
            return match bytes.get(1).map(|reader| reader & 0x0F) {
                Some(number) if number != 0 => called(number, nfc),
                _ => Ok(()),
            };
        }
        if first & 0xF0 == RATES || first & !HAS_NUMBER == END || GOES_ON.contains(&(first & !HAS_NUMBER)) {
            return Ok(());
        }
        let mut reply = reply.clone();
        let desk = self.chip.tag_mut().application_mut();
        if core::mem::take(&mut desk.is_asked) {
            let mut ready = Message::new();
            answer(&desk.command, &mut ready);
            if ready.is_empty() {
                return Ok(());
            }
            desk.answer = Some(ready);
            // The reader says that it waits, and then it is there.
            let Reply::Send { frame, .. } = self.chip.heard(&reply) else { return Ok(()) };
            reply = frame.clone();
        }
        let waits = if first & HAS_NUMBER == 0 { WAIT } else { WAIT | HAS_NUMBER };
        nfc.prepare_once(&[waits], &reply)
    }
}

/// The reader calls the card by a number, and wants to hear it again.
fn called(number: u8, nfc: &mut dyn Nfc) -> Result<(), Refusal> {
    let waits = with_checksum(&[WAIT | HAS_NUMBER, number, 1]);
    for asks in ASKS.into_iter().chain([WAIT]) {
        nfc.prepare(&[asks | HAS_NUMBER], Some(&waits))?;
    }
    for (asks, block) in GOES_ON.into_iter().zip(0..) {
        nfc.prepare(&[asks | HAS_NUMBER], Some(&with_checksum(&[0xA2 | HAS_NUMBER | block, number])))?;
    }
    nfc.prepare(&[END | HAS_NUMBER], Some(&with_checksum(&[END | HAS_NUMBER, number])))
}
