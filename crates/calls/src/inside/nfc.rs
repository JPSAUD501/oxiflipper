// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    Came, Nfc, Refusal,
    nfc::{Blocks, Frame, Front, Step},
};

use super::hardware::Far;
use crate::{
    Request,
    hardware::Rest,
    nfc::{NfcRequest, Wave},
};

const GROUP: Request<'static> = Request::Nfc(Rest::FOLLOWS);

impl Far<'_, '_> {
    fn card(&mut self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        self.ask(GROUP, request, |_| Ok(()))
    }
}

impl Nfc for Far<'_, '_> {
    fn look(&mut self) -> Result<(), Refusal> {
        self.card(NfcRequest::Look)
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

    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.card(NfcRequest::WatchField)
    }

    fn hold_field(&mut self) -> Result<(), Refusal> {
        self.card(NfcRequest::HoldField)
    }

    fn be(&mut self, front: Front) -> Result<(), Refusal> {
        self.card(NfcRequest::Be(front))
    }

    fn prepare(&mut self, start: &[u8], answer: Option<&Frame>) -> Result<(), Refusal> {
        let answer = answer.map(|answer| Wave::new(answer).ok_or(Refusal::NotPossible)).transpose()?;
        self.card(NfcRequest::Prepare { start, answer, is_once: false })
    }

    fn prepare_once(&mut self, start: &[u8], answer: &Frame) -> Result<(), Refusal> {
        let answer = Some(Wave::new(answer).ok_or(Refusal::NotPossible)?);
        self.card(NfcRequest::Prepare { start, answer, is_once: true })
    }

    fn prepare_pages(&mut self, pages: &[u8]) -> Result<(), Refusal> {
        self.card(NfcRequest::Pages(pages))
    }

    fn prepare_blocks(&mut self, blocks: Blocks<'_>) -> Result<(), Refusal> {
        self.card(NfcRequest::Blocks(blocks))
    }
}
