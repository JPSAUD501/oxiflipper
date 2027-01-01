// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_calls::NfcRequest;
use oxiflipper_kit::{
    Ban, Came, Part, Refusal,
    nfc::{Frame, Step},
};
use oxiflipper_sandbox::Drivers;

use crate::{
    Desk,
    desk::{Does, Listens, Mail, Say},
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

impl Drivers for Port<'_> {
    async fn stop(&mut self, part: Part) {
        if part == Part::Nfc {
            self.0.stop();
        }
    }

    async fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        if part == Part::Nfc { self.0.keep_sending() } else { Err(Refusal::NotPossible) }
    }

    async fn nfc(&mut self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        let desk = self.0;
        let prepared = match request {
            NfcRequest::Look => return desk.listen(Listens::Cards),
            NfcRequest::WatchField => return desk.listen(Listens::Field),
            NfcRequest::BeReader => return desk.begin(Does::Reads),
            NfcRequest::HoldField => return desk.begin(Does::Holds),
            NfcRequest::Be(front) => return desk.begin(Does::IsCard(front)),
            NfcRequest::Prepare { start, answer, is_once } => {
                let mut frame = Frame::new();
                let answer = answer.map(|answer| {
                    answer.put_in(&mut frame);
                    &frame
                });
                desk.shared.with_card(|card| match answer {
                    Some(answer) if is_once => card.prepare_once(start, answer),
                    answer => card.prepare(start, answer),
                })
            }
            NfcRequest::Pages(pages) => desk.shared.with_card(|card| card.prepare_pages(pages)),
            NfcRequest::Blocks(blocks) => desk.shared.with_card(|card| card.prepare_blocks(blocks)),
            // These have a call of their own.
            NfcRequest::Send { .. } | NfcRequest::Reset(_) => return Err(Refusal::NotPossible),
        };
        prepared.ok_or(Refusal::NotAllowed(Ban::Key))?.map_err(|_| Refusal::NotPossible)
    }

    async fn nfc_step(&mut self, step: Step<'_>, into: &mut Frame) -> Result<Came, Refusal> {
        let mail = match step {
            Step::Send(send) => Mail::Say(Say {
                technology: send.technology,
                frame: send.frame.clone(),
                gap: send.gap,
                listen: send.listen,
            }),
            Step::Reset(time) => Mail::TurnOff(time),
            Step::Wait(_) | Step::Over => return Ok(Came::Silence),
        };
        let (came, frame) = self.0.step(mail).await?;
        into.clone_from(&frame);
        Ok(came)
    }
}
