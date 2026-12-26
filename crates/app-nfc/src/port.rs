// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::NfcRequest;
use oxiflipper_design::Line;
use oxiflipper_kit::{
    Ban, By, Came, Family, LONGEST_COMMAND, Layer, Missing, Nature, Part, Refusal, Role, Technology,
    nfc::{self, Frame, Prepared, Step, blocks::Message, frame::LONGEST_FRAME},
};
use oxiflipper_nfc::Bytes;
use oxiflipper_sandbox::Nfc;

use crate::{
    Desk,
    desk::{Does, Listens, Mail, Say, done},
    read::can_read,
    shared::Side,
};

/// The side of the app. When this goes, all that it did with the radio is over.
pub struct Port<'d>(&'d Desk);

impl Desk {
    /// For one app at a time.
    pub const fn port(&self) -> Port<'_> {
        Port(self)
    }
}

impl Drop for Port<'_> {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// No file has a longer name.
fn name(file: &str) -> Result<Line, Refusal> {
    Line::whole(file).ok_or(Refusal::Missing(Missing::File))
}

/// Whether the device can be this card with nothing but a number. The chip cannot be one of type B.
const fn can_be(family: Family) -> bool {
    !matches!(family, Family::TypeB | Family::St25tb | Family::PicoPass)
}

impl Port<'_> {
    async fn be(&self, card: Role<'_>) -> Result<(), Refusal> {
        let desk = self.0;
        // Who may not begin anything hears that, whatever it wanted to be.
        desk.check(Nature::Sends)?;
        match card {
            Role::File(file) => desk.begin_slowly(Does::IsFile(name(file)?), Mail::Begin).await,
            Role::Ntag { id, memory } => {
                let mut bytes = Bytes::new();
                bytes.extend(memory);
                if bytes.is_cut() || id.as_slice().len() != 7 {
                    return Err(Refusal::NotPossible);
                }
                desk.begin_slowly(Does::IsNtag, Mail::BeginNtag(id, bytes)).await
            }
            Role::Id(card) if can_be(card.family) => {
                desk.begin_slowly(Does::IsNumber(card), Mail::Begin).await
            }
            Role::Program { card, history } => {
                let mut bytes = Bytes::new();
                bytes.extend(history);
                if bytes.is_cut() {
                    return Err(Refusal::NotPossible);
                }
                desk.begin_slowly(Does::IsProgram { card, history: bytes }, Mail::Begin).await
            }
            Role::Id(_) => Err(Refusal::NotPossible),
            Role::Frames(front) => desk.begin(Does::IsFrames(front), Side::Frames(Prepared::new(front))),
        }
    }
}

impl Nfc for Port<'_> {
    async fn act(&mut self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        let desk = self.0;
        match request {
            NfcRequest::Read(families) if !can_read(families) => Err(Refusal::NotPossible),
            NfcRequest::Read(families) => desk.listen(Listens::Cards(families)),
            NfcRequest::WatchField => desk.listen(Listens::Field),
            NfcRequest::Save(file) => {
                desk.check(Nature::Listens)?;
                if desk.is_begun() {
                    return Err(Refusal::InUse(By::App(Part::Nfc)));
                }
                done(desk.ask(Mail::Save(name(file)?)).await)
            }
            NfcRequest::Talk(with) => {
                desk.check(Nature::Sends)?;
                let technology = match with {
                    Technology::A => nfc::Technology::A,
                    Technology::B => nfc::Technology::B,
                    Technology::F => nfc::Technology::F,
                    Technology::V => nfc::Technology::V,
                    // Nothing here knows how to choose one yet.
                    Technology::PicoPass => return Err(Refusal::NotPossible),
                };
                desk.begin(Does::Talks(technology), Side::Nothing)
            }
            NfcRequest::Be(card) => self.be(card).await,
            NfcRequest::Answer(bytes) => {
                desk.does(|does| matches!(does, Does::IsProgram { .. }))?;
                if bytes.len() > LONGEST_COMMAND {
                    return Err(Refusal::NotPossible);
                }
                desk.shared.answer(bytes);
                Ok(())
            }
            NfcRequest::Write(file) => {
                desk.check(Nature::Sends)?;
                desk.begin_slowly(Does::Writes(name(file)?), Mail::Begin).await
            }
            NfcRequest::HoldField => desk.begin(Does::Holds, Side::Nothing),
            NfcRequest::BeReader => desk.begin(Does::Reads, Side::Nothing),
            NfcRequest::Prepare { start, answer } => {
                desk.does(|does| matches!(does, Does::IsFrames(_)))?;
                let mut frame = Frame::new();
                if let Some(answer) = &answer {
                    answer.put_in(&mut frame);
                }
                let prepared = desk.shared.prepare(start, answer.is_some().then_some(&frame));
                prepared.unwrap_or(Err(Refusal::NotAllowed(Ban::Key)))
            }
            NfcRequest::Stop => {
                desk.stop();
                Ok(())
            }
            NfcRequest::KeepSending => desk.keep_sending(),
            // These have calls of their own.
            NfcRequest::Exchange { .. } | NfcRequest::Send { .. } | NfcRequest::Reset(_) => Err(Refusal::NotPossible),
        }
    }

    async fn exchange(&mut self, layer: Layer, say: &[u8], into: &mut [u8]) -> Result<usize, Refusal> {
        let mut is_possible = false;
        self.0.does(|does| {
            let Does::Talks(technology) = does else { return false };
            is_possible = layer != Layer::Command || matches!(technology, nfc::Technology::A | nfc::Technology::B);
            true
        })?;
        let mut message = Message::new();
        message.extend(say);
        // With the checksum.
        let has_room = layer == Layer::Command || say.len() + 2 <= LONGEST_FRAME;
        if !is_possible || !has_room || message.is_cut() {
            return Err(Refusal::NotPossible);
        }
        match self.0.ask(Mail::Exchange { layer, say: message }).await {
            Mail::Answer(answer) => {
                into.get_mut(..answer.len()).ok_or(Refusal::NotPossible)?.copy_from_slice(&answer);
                Ok(answer.len())
            }
            mail => Err(done(mail).err().unwrap_or(Refusal::Broken)),
        }
    }

    async fn step(&mut self, step: Step<'_>, into: &mut Frame) -> Result<Came, Refusal> {
        self.0.does(|does| matches!(does, Does::Reads))?;
        if !Came::is_done(&step) {
            return Err(Refusal::NotPossible);
        }
        let mail = match step {
            Step::Send(send) => Mail::Say(Say {
                technology: send.technology,
                frame: send.frame.clone(),
                gap: send.gap,
                listen: send.listen,
            }),
            Step::Reset(time) => Mail::TurnOff(time),
            Step::Over => return Ok(Came::Silence),
        };
        match self.0.ask(mail).await {
            Mail::Came(came, frame) => {
                into.clone_from(&frame);
                Ok(came)
            }
            mail => Err(done(mail).err().unwrap_or(Refusal::Broken)),
        }
    }
}
