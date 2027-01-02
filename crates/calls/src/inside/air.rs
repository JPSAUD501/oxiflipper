// SPDX-License-Identifier: GPL-3.0-only

//! The infrared light and the radio on the side of the app.

use oxiflipper_kit::{
    App, Band, Buttons, Change, Frequency, Infrared, Lasts, MADE, News, Part, Pin, Radio, Refusal, Region, Sent,
    SubGhz, Tuning, With,
    infrared::{Raw, Signal},
    signal::{Carrier, Pulse},
    subghz::{Key, Name, Preset, Step, Strength},
};

use super::{Shared, hardware::Far};
use crate::{
    Called, Event, Request, Told,
    air::{AirNews, OnAir},
    hardware::{Item, Rest, Row, pieces, row},
    wire::{Crosses, Reader, Writer},
};

impl Far<'_, '_> {
    fn act(&mut self, ask: &OnAir<'_>) -> Result<(), Refusal> {
        self.ask(Request::OnAir(Rest::FOLLOWS), *ask, |_| Ok(()))
    }

    fn find<T: for<'r> Crosses<'r>>(&mut self, ask: &OnAir<'_>) -> Result<T, Refusal> {
        self.ask(Request::OnAir(Rest::FOLLOWS), *ask, |answer| answer.take())
    }
}

impl Infrared for Far<'_, '_> {
    fn send(&mut self, signal: Signal<'_>, lasts: Lasts) -> Result<(), Refusal> {
        let raw = match signal {
            Signal::Known(message) => return self.act(&OnAir::SendInfrared { message, lasts }),
            Signal::Raw(raw) => raw,
        };
        let carrier = raw.carrier();
        pieces(raw.lengths(), u32::MOST).try_for_each(|(lengths, goes_on)| {
            self.act(&OnAir::SendRaw { carrier, lengths: row(lengths)?, lasts, goes_on })
        })
    }

    fn listen(&mut self) -> Result<(), Refusal> {
        self.act(&OnAir::ListenInfrared)
    }

    fn listen_raw(&mut self, silence: u32) -> Result<(), Refusal> {
        self.act(&OnAir::ListenInfraredRaw { silence })
    }

    fn send_made(&mut self, carrier: Carrier, lasts: Lasts) -> Result<(), Refusal> {
        self.act(&OnAir::MakeInfrared { carrier, lasts })
    }
}

impl SubGhz for Far<'_, '_> {
    fn send(&mut self, signal: Sent<'_>, on: &Tuning, lasts: Lasts) -> Result<(), Refusal> {
        let on = *on;
        match signal {
            Sent::Code(code) => self.act(&OnAir::SendCode { code: *code, on, lasts }),
            Sent::Packet(bytes) => self.act(&OnAir::SendPacket { bytes, on, lasts }),
            Sent::Pulses(pulses) if pulses.len() > Sent::LONGEST_PULSES => Err(Refusal::NotPossible),
            Sent::Pulses(pulses) => pieces(pulses, Pulse::MOST).try_for_each(|(pulses, goes_on)| {
                self.act(&OnAir::SendPulses { pulses: row(pulses)?, on, lasts, goes_on })
            }),
        }
    }

    fn send_file(&mut self, file: &str, radio: Radio, lasts: Lasts) -> Result<(), Refusal> {
        self.act(&OnAir::SendFile { file, radio, lasts })
    }

    fn listen(&mut self, on: &Tuning) -> Result<(), Refusal> {
        self.act(&OnAir::Listen { on: *on })
    }

    fn listen_raw(&mut self, on: &Tuning, silence: u32) -> Result<(), Refusal> {
        self.act(&OnAir::ListenRaw { on: *on, silence })
    }

    fn listen_for_packets(&mut self, on: &Tuning) -> Result<(), Refusal> {
        self.act(&OnAir::ListenForPackets { on: *on })
    }

    fn strength(&mut self, on: &Tuning) -> Result<Strength, Refusal> {
        self.find(&OnAir::Strength { on: *on })
    }

    fn may_send(&mut self, frequency: u32) -> Result<Band, Refusal> {
        self.find(&OnAir::MaySend { frequency })
    }

    fn frequency(&mut self, at: usize) -> Option<Frequency> {
        self.find::<Option<_>>(&OnAir::Frequency { at: u16::try_from(at).ok()? }).ok()?
    }

    fn preset(&mut self, at: usize) -> Option<(Name, Preset)> {
        let read = |answer: &mut Reader<'_>| {
            let name = answer.take::<Option<Name>>()?;
            name.map(|name| Ok((name, answer.take()?))).transpose()
        };
        let ask = OnAir::Preset { at: u16::try_from(at).ok()? };
        self.ask(Request::OnAir(Rest::FOLLOWS), ask, read).ok()?
    }

    fn has(&mut self, radio: Radio) -> bool {
        self.find(&OnAir::Has(radio)).unwrap_or(false)
    }

    fn region(&mut self) -> Option<Region> {
        self.find::<Option<_>>(&OnAir::Region).ok()?
    }

    fn send_made(&mut self, on: &Tuning, lasts: Lasts) -> Result<(), Refusal> {
        self.act(&OnAir::MakeRadio { on: *on, lasts })
    }

    fn buttons(&mut self, file: &str) -> Result<Buttons, Refusal> {
        self.find(&OnAir::Buttons { file })
    }

    fn press_file(&mut self, file: &str, key: Key, step: Step, radio: Radio, lasts: Lasts) -> Result<(), Refusal> {
        self.act(&OnAir::PressFile { file, key, step, radio, lasts })
    }

    fn mirror(&mut self, pin: Option<Pin>) -> Result<(), Refusal> {
        self.act(&OnAir::Mirror(pin))
    }
}

/// Gives a signal of infrared light that no protocol knows to the app. None is that the news is something else. It is apart
/// from the rest, because the lengths take four kilobytes of the stack.
#[inline(never)]
pub(super) fn raw<A: App>(
    app: &mut A,
    did: &mut Option<Change>,
    length: usize,
    with: &mut With<'_>,
    firmware: &Shared<'_>,
) -> bool {
    let mut lengths = [0; Raw::MOST];
    let mut lent = firmware.borrow_mut();
    let Some(raw) = raw_of(lent.desk().get(..length), &mut lengths) else { return false };
    drop(lent);
    *did = Some(app.news(News::Infrared(Signal::Raw(raw)), with));
    true
}

fn raw_of<'l>(desk: Option<&[u8]>, lengths: &'l mut [u32; Raw::MOST]) -> Option<Raw<'l>> {
    let called: Called<'_> = Reader::new(desk?).take().ok()?;
    let Event::News(told) = called.event else { return None };
    let Told::Air(news) = told.open().ok()? else { return None };
    let AirNews::Raw(carrier, given) = news.open().ok()? else { return None };
    Raw::new(carrier, given.copy_to(lengths))
}

#[inline(never)]
pub(super) fn pulses<A: App>(app: &mut A, part: Part, most: u8, with: &mut With<'_>, firmware: &Shared<'_>) -> usize {
    let mut pulses = [Pulse::low(0); MADE];
    let pulses = &mut pulses[..usize::from(most).min(MADE)];
    let count = app.pulses(part, pulses, with).min(pulses.len());
    let mut firmware = firmware.borrow_mut();
    let mut to = Writer::new(firmware.desk());
    if let Some(row) = Row::new(&pulses[..count]) {
        to.put(row);
    }
    to.length()
}
