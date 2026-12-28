// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Came, Family, LONGEST_COMMAND, Layer, Nfc, Refusal, Role, Technology,
    nfc::{Frame, Step},
};

use super::hardware::Far;
use crate::{
    Request,
    hardware::Rest,
    nfc::{Families, NfcRequest, Wave},
    wire::Bad,
};

const GROUP: Request<'static> = Request::Nfc(Rest::FOLLOWS);

impl Far<'_, '_> {
    fn card(&mut self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        self.ask(GROUP, request, |_| Ok(()))
    }
}

impl Nfc for Far<'_, '_> {
    fn read(&mut self, families: &[Family]) -> Result<(), Refusal> {
        self.card(NfcRequest::Read(Families::of(families)))
    }

    fn save(&mut self, file: &str) -> Result<(), Refusal> {
        self.card(NfcRequest::Save(file))
    }

    fn talk(&mut self, with: Technology) -> Result<(), Refusal> {
        self.card(NfcRequest::Talk(with))
    }

    fn exchange(&mut self, layer: Layer, say: &[u8], into: &mut [u8]) -> Result<usize, Refusal> {
        let most = into.len().min(LONGEST_COMMAND) as u16;
        self.ask(GROUP, NfcRequest::Exchange { layer, say, most }, |answer| {
            let bytes: &[u8] = answer.take()?;
            into.get_mut(..bytes.len()).ok_or(Bad)?.copy_from_slice(bytes);
            Ok(bytes.len())
        })
    }

    fn be(&mut self, card: Role<'_>) -> Result<(), Refusal> {
        self.card(NfcRequest::Be(card))
    }

    fn answer(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        self.card(NfcRequest::Answer(bytes))
    }

    fn write(&mut self, file: &str) -> Result<(), Refusal> {
        self.card(NfcRequest::Write(file))
    }

    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.card(NfcRequest::WatchField)
    }

    fn hold_field(&mut self) -> Result<(), Refusal> {
        self.card(NfcRequest::HoldField)
    }

    fn be_reader(&mut self) -> Result<(), Refusal> {
        self.card(NfcRequest::BeReader)
    }

    fn step(&mut self, step: Step<'_>, into: &mut Frame) -> Result<Came, Refusal> {
        let request = match step {
            Step::Send(send) => {
                let (technology, gap, listen) = (send.technology, send.gap, send.listen);
                let frame = Wave::new(send.frame).ok_or(Refusal::NotPossible)?;
                NfcRequest::Send { technology, frame, gap, within: listen.within, receive: listen.receive }
            }
            Step::Reset(time) => NfcRequest::Reset(time),
            Step::Wait(_) => return Err(Refusal::NotPossible),
            Step::Over => return Ok(Came::Silence),
        };
        self.ask(GROUP, request, |answer| {
            let came = answer.take()?;
            if let Came::Frame | Came::Collision { .. } = came {
                answer.take::<Wave<'_>>()?.put_in(into);
            }
            Ok(came)
        })
    }

    fn prepare(&mut self, start: &[u8], answer: Option<&Frame>) -> Result<(), Refusal> {
        let answer = answer.map(|answer| Wave::new(answer).ok_or(Refusal::NotPossible)).transpose()?;
        self.card(NfcRequest::Prepare { start, answer })
    }
}
