// SPDX-License-Identifier: GPL-3.0-only

//! The infrared light and the radio on the side of the app.

use oxiflipper_kit::{
    App, Band, Buttons, By, Change, Frequency, Infrared, Lasts, MADE, News, Part, Pin, Radio, Refusal, Region, Sent,
    SubGhz, Tuning, With,
    infrared::{Raw, Signal},
    signal::{Carrier, Pulse},
    subghz::{Code, Key, Name, Preset, Step, Strength},
};

use super::{Firmware, Shared};
use crate::{
    Called, Event, Heard, OnAir, REQUEST, Request, Row,
    hardware::{Item, pieces, read_answer},
    wire::{Bad, Crosses, Reader, Rest, Writer},
};

pub(super) struct Air<'a, 'f>(pub &'a Shared<'f>);

/// No answer is like this.
fn odd(_: Bad) -> Refusal {
    Refusal::Damaged
}

fn row<T: Item>(values: &[T]) -> Result<Row<'_, T>, Refusal> {
    Row::new(values).ok_or(Refusal::NotPossible)
}

impl Air<'_, '_> {
    /// Asks, and lets `hear` have the rest of the answer. Nothing comes of it while a call of
    /// [`Files`](oxiflipper_kit::Files) runs: the desk has what that one is about.
    fn ask<T>(
        &mut self,
        write: impl FnOnce(&mut Writer<'_>),
        hear: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>,
    ) -> Result<T, Refusal> {
        let mut firmware = self.0.try_borrow_mut().map_err(|_| Refusal::InUse(By::Other))?;
        let mut to = Writer::new(&mut firmware.desk()[..REQUEST]);
        write(&mut to);
        // Only a name is longer than there is room for.
        let length = to.finish().ok_or(Refusal::NotPossible)?;
        let length = firmware.ask(length);
        let mut from = Reader::new(firmware.desk().get(..length).ok_or(Refusal::Damaged)?);
        read_answer(&mut from).map_err(odd)??;
        hear(&mut from).map_err(odd)
    }

    fn hear<T>(&mut self, ask: &OnAir<'_>, hear: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>) -> Result<T, Refusal> {
        let write = |to: &mut Writer<'_>| {
            to.put(Request::OnAir(Rest(&[])));
            to.put(*ask);
        };
        self.ask(write, hear)
    }

    fn act(&mut self, ask: &OnAir<'_>) -> Result<(), Refusal> {
        self.hear(ask, |_| Ok(()))
    }

    fn find<T: for<'r> Crosses<'r>>(&mut self, ask: &OnAir<'_>) -> Result<T, Refusal> {
        self.hear(ask, |answer| answer.take())
    }

    pub fn stop(&mut self, part: Part) {
        let _ = self.ask(|to| to.put(Request::Stop(part)), |_| Ok(()));
    }

    pub fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.ask(|to| to.put(Request::KeepSending(part)), |_| Ok(()))
    }
}

impl Infrared for Air<'_, '_> {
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

impl SubGhz for Air<'_, '_> {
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
        self.hear(&OnAir::Preset { at: u16::try_from(at).ok()? }, read).ok()?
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

/// What the message on the desk says that was heard.
fn heard<'d>(firmware: &'d mut dyn Firmware, length: usize) -> Result<Heard<'d>, Bad> {
    let called: Called<'_> = Reader::new(firmware.desk().get(..length).ok_or(Bad)?).take()?;
    if let Event::Heard(Rest(bytes)) = called.event { Reader::new(bytes).take() } else { Err(Bad) }
}

/// Where something that is told is kept, because the app may ask for more on the desk while it hears of it.
struct Room {
    code: Option<Code>,
    pulses: [Pulse; Pulse::MOST],
    packet: [u8; Sent::LONGEST_PACKET],
}

impl Room {
    /// None is that there is no room for it here.
    fn keep(&mut self, heard: Heard<'_>) -> Option<News<'_>> {
        Some(match heard {
            Heard::Ended(part, ending) => News::Ended(part, ending),
            Heard::Lost(part, refusal) => News::Lost(part, refusal),
            Heard::Progress(part, percent) => News::Progress(part, percent),
            Heard::Infrared(message) => News::Infrared(Signal::Known(message)),
            Heard::Raw(..) => return None,
            Heard::Pulses(part, row) => News::Pulses(part, row.copy_to(&mut self.pulses)),
            Heard::Silence(part) => News::Silence(part),
            Heard::Code(code, strength) => News::Code(self.code.insert(code), strength),
            Heard::Packet(bytes, strength, quality) => {
                let packet = self.packet.get_mut(..bytes.len())?;
                packet.copy_from_slice(bytes);
                News::Packet(packet, strength, quality)
            }
            Heard::Broken(part, channel) => News::Broken(part, channel),
        })
    }
}

#[inline(never)]
pub(super) fn news<A: App>(app: &mut A, length: usize, with: &mut With<'_>, firmware: &Shared<'_>) -> Change {
    let mut room = Room { code: None, pulses: [Pulse::low(0); _], packet: [0; _] };
    let news = match heard(&mut **firmware.borrow_mut(), length) {
        Ok(heard) => room.keep(heard),
        Err(Bad) => return Change::Stay,
    };
    match news {
        Some(news) => app.news(news, with),
        None => raw(app, length, with, firmware),
    }
}

/// Apart from the rest, because the lengths take four kilobytes of the stack.
#[inline(never)]
fn raw<A: App>(app: &mut A, length: usize, with: &mut With<'_>, firmware: &Shared<'_>) -> Change {
    let mut lengths = [0; Raw::MOST];
    let mut lent = firmware.borrow_mut();
    let Ok(Heard::Raw(carrier, given)) = heard(&mut **lent, length) else { return Change::Stay };
    let Some(raw) = Raw::new(carrier, given.copy_to(&mut lengths)) else { return Change::Stay };
    drop(lent);
    app.news(News::Infrared(Signal::Raw(raw)), with)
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
