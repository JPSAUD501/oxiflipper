// SPDX-License-Identifier: GPL-3.0-only

//! The hardware as an app from a package has it: each call becomes a request to the firmware.

use core::marker::PhantomData;

use oxiflipper_kit::{
    App, Bluetooth, By, Came, ContactKeys, Family, Hardware, I2c, Infrared, LONGEST_COMMAND, Layer, Nfc, NoHardware,
    OneWire, Part, Pins, Power, Refusal, Rfid, Right, Role, Serial, Spi, SubGhz, Technology, Terminal, Trouble, Usb,
    nfc::{Frame, Step},
};

use crate::{
    Families, NfcRequest, Request, Wave,
    inside::{Shared, ask},
    wire::{Bad, Reader},
};

/// A part that the app has no right for costs it nothing. One without requests of its own is not there.
pub struct Far<'a, 'f, A> {
    firmware: &'a Shared<'f>,
    none: NoHardware,
    app: PhantomData<A>,
}

/// No answer is like this.
fn odd(_: Bad) -> Refusal {
    Refusal::Broken
}

impl<'a, 'f, A> Far<'a, 'f, A> {
    pub fn new(firmware: &'a Shared<'f>) -> Self {
        Self { firmware, none: NoHardware, app: PhantomData }
    }

    /// Asks for something, and gives what comes after the refusal that is not there to `take`.
    fn ask<T>(
        &self,
        request: NfcRequest<'_>,
        take: impl FnOnce(&mut Reader<'_>) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        // The desk has what a call of the files is about while the app hears of it.
        let mut firmware = self.firmware.try_borrow_mut().map_err(|_| Refusal::InUse(By::Other))?;
        let mut answer = ask(&mut **firmware, Request::Nfc(request)).map_err(|trouble| match trouble {
            // It is longer than any request.
            Trouble::BadName => Refusal::NotPossible,
            _ => Refusal::Broken,
        })?;
        if let Some(refusal) = answer.take::<Option<Refusal>>().map_err(odd)? {
            return Err(refusal);
        }
        take(&mut answer)
    }

    fn act(&self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        self.ask(request, |_| Ok(()))
    }
}

impl<A: App> Hardware for Far<'_, '_, A> {
    fn stop(&mut self, part: Part) {
        if part == Part::Nfc && const { A::RIGHTS.has(Right::Card) } {
            let _ = self.act(NfcRequest::Stop);
        }
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        if part == Part::Nfc && const { A::RIGHTS.has(Right::Card) } {
            return self.act(NfcRequest::KeepSending);
        }
        self.none.keep_sending(part)
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        &mut self.none
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        &mut self.none
    }

    fn nfc(&mut self) -> &mut dyn Nfc {
        if const { A::RIGHTS.has(Right::Card) } { self } else { &mut self.none }
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        &mut self.none
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        &mut self.none
    }

    fn usb(&mut self) -> &mut dyn Usb {
        &mut self.none
    }

    fn bluetooth(&mut self) -> &mut dyn Bluetooth {
        &mut self.none
    }

    fn pins(&mut self) -> &mut dyn Pins {
        &mut self.none
    }

    fn i2c(&mut self) -> &mut dyn I2c {
        &mut self.none
    }

    fn spi(&mut self) -> &mut dyn Spi {
        &mut self.none
    }

    fn serial(&mut self) -> &mut dyn Serial {
        &mut self.none
    }

    fn one_wire(&mut self) -> &mut dyn OneWire {
        &mut self.none
    }

    fn power(&mut self) -> &mut dyn Power {
        &mut self.none
    }

    fn terminal(&mut self) -> &mut dyn Terminal {
        &mut self.none
    }
}

impl<A: App> Nfc for Far<'_, '_, A> {
    fn read(&mut self, families: &[Family]) -> Result<(), Refusal> {
        self.act(NfcRequest::Read(Families::of(families)))
    }

    fn save(&mut self, file: &str) -> Result<(), Refusal> {
        self.act(NfcRequest::Save(file))
    }

    fn talk(&mut self, with: Technology) -> Result<(), Refusal> {
        self.act(NfcRequest::Talk(with))
    }

    fn exchange(&mut self, layer: Layer, say: &[u8], into: &mut [u8]) -> Result<usize, Refusal> {
        let most = into.len().min(LONGEST_COMMAND) as u16;
        self.ask(NfcRequest::Exchange { layer, say, most }, |answer| {
            let bytes: &[u8] = answer.take().map_err(odd)?;
            into.get_mut(..bytes.len()).ok_or(Refusal::Broken)?.copy_from_slice(bytes);
            Ok(bytes.len())
        })
    }

    fn be(&mut self, card: Role<'_>) -> Result<(), Refusal> {
        self.act(NfcRequest::Be(card))
    }

    fn answer(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        self.act(NfcRequest::Answer(bytes))
    }

    fn write(&mut self, file: &str) -> Result<(), Refusal> {
        self.act(NfcRequest::Write(file))
    }

    fn watch_field(&mut self) -> Result<(), Refusal> {
        self.act(NfcRequest::WatchField)
    }

    fn hold_field(&mut self) -> Result<(), Refusal> {
        self.act(NfcRequest::HoldField)
    }

    fn be_reader(&mut self) -> Result<(), Refusal> {
        self.act(NfcRequest::BeReader)
    }

    fn step(&mut self, step: Step<'_>, into: &mut Frame) -> Result<Came, Refusal> {
        let request = match step {
            Step::Send(send) => {
                let (technology, gap, listen) = (send.technology, send.gap, send.listen);
                let frame = Wave::new(send.frame).ok_or(Refusal::NotPossible)?;
                NfcRequest::Send { technology, frame, gap, within: listen.within, receive: listen.receive }
            }
            Step::Reset(time) => NfcRequest::Reset(time),
            Step::Over => return Ok(Came::Silence),
        };
        self.ask(request, |answer| {
            let came = answer.take().map_err(odd)?;
            if let Came::Frame | Came::Collision { .. } = came {
                answer.take::<Wave<'_>>().map_err(odd)?.put_in(into);
            }
            Ok(came)
        })
    }

    fn prepare(&mut self, start: &[u8], answer: Option<&Frame>) -> Result<(), Refusal> {
        let answer = answer.map(|answer| Wave::new(answer).ok_or(Refusal::NotPossible)).transpose()?;
        self.act(NfcRequest::Prepare { start, answer })
    }
}
