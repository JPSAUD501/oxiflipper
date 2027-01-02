// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefMut, marker::PhantomData};

use oxiflipper_kit::{
    App, Bluetooth, By, ContactKeys, Hardware, I2c, Infrared, Leader, Nfc, NoHardware, OneWire, Part, Pins, Power,
    Refusal, Rfid, Right, Rights, Serial, Session, Spi, SubGhz, Terminal, Usb,
};

use super::{Firmware, Shared};
use crate::{
    REQUEST, Request,
    hardware::{ROW, pieces, read_answer},
    wire::{Bad, Crosses, Reader, Writer},
};

/// The hardware, which is the firmware's. What the app does not name in [`App::RIGHTS`] would be refused, so it is not a
/// part of its program either.
pub(super) struct Outer<'a, 'f, A> {
    far: Far<'a, 'f>,
    none: NoHardware,
    app: PhantomData<A>,
}

/// Whether the app names a right that lets it use this, and does not say that it has no use for it.
pub(crate) const fn has<A: App>(part: Part) -> bool {
    let (mut unused, mut at) = (false, 0);
    while at < A::UNUSED.len() {
        unused |= A::UNUSED[at] as u8 == part as u8;
        at += 1;
    }
    A::RIGHTS.and(part.rights()).bits() != 0 && !unused
}

/// Whether there is anything of the hardware that it uses.
pub(crate) const fn has_any<A: App>() -> bool {
    let (mut any, mut at) = (A::RIGHTS.has(Right::Internet), 0);
    while at < Part::ALL.len() {
        any |= has::<A>(Part::ALL[at]);
        at += 1;
    }
    any
}

impl<'a, 'f, A> Outer<'a, 'f, A> {
    pub const fn new(firmware: &'a Shared<'f>) -> Self {
        Self { far: Far(firmware), none: NoHardware, app: PhantomData }
    }
}

impl<A: App> Hardware for Outer<'_, '_, A> {
    fn stop(&mut self, part: Part) {
        if const { A::RIGHTS.bits() != Rights::NONE.bits() } {
            // It has nothing to say, and there is nobody to tell that it went wrong.
            let _ = self.far.say(|to| to.put(Request::Stop(part)));
        }
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        if const { A::RIGHTS.has(Right::Radio) || A::RIGHTS.has(Right::Card) } {
            return self.far.say(|to| to.put(Request::KeepSending(part)))?.read().map(|_| ());
        }
        self.none.keep_sending(part)
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        if const { has::<A>(Part::Infrared) } { &mut self.far } else { &mut self.none }
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        if const { has::<A>(Part::SubGhz) } { &mut self.far } else { &mut self.none }
    }

    fn nfc(&mut self) -> &mut dyn Nfc {
        if const { has::<A>(Part::Nfc) } { &mut self.far } else { &mut self.none }
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        if const { has::<A>(Part::Rfid) } { &mut self.far } else { &mut self.none }
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        if const { has::<A>(Part::ContactKey) } { &mut self.far } else { &mut self.none }
    }

    fn usb(&mut self) -> &mut dyn Usb {
        if const { has::<A>(Part::Usb) } { &mut self.far } else { &mut self.none }
    }

    fn bluetooth(&mut self) -> &mut dyn Bluetooth {
        if const { has::<A>(Part::Bluetooth) } { &mut self.far } else { &mut self.none }
    }

    fn pins(&mut self) -> &mut dyn Pins {
        if const { has::<A>(Part::Pins) } { &mut self.far } else { &mut self.none }
    }

    fn i2c(&mut self) -> &mut dyn I2c {
        if const { has::<A>(Part::I2c) } { &mut self.far } else { &mut self.none }
    }

    fn spi(&mut self) -> &mut dyn Spi {
        if const { has::<A>(Part::Spi) } { &mut self.far } else { &mut self.none }
    }

    fn serial(&mut self) -> &mut dyn Serial {
        if const { has::<A>(Part::Serial) } { &mut self.far } else { &mut self.none }
    }

    fn one_wire(&mut self) -> &mut dyn OneWire {
        if const { has::<A>(Part::OneWire) } { &mut self.far } else { &mut self.none }
    }

    fn power(&mut self) -> &mut dyn Power {
        if const { has::<A>(Part::Power) } { &mut self.far } else { &mut self.none }
    }

    fn terminal(&mut self) -> &mut dyn Terminal {
        if const { has::<A>(Part::Terminal) } { &mut self.far } else { &mut self.none }
    }

    fn session(&mut self) -> &mut dyn Session {
        if const { has::<A>(Part::Session) } { &mut self.far } else { &mut self.none }
    }

    fn leader(&mut self) -> &mut dyn Leader {
        if const { A::IS_LED } { &mut self.far } else { &mut self.none }
    }
}

/// Each part of the hardware that crosses. A call of it becomes a request to the firmware.
pub(super) struct Far<'a, 'f>(&'a Shared<'f>);

/// No answer is like this.
pub(super) fn odd(_: Bad) -> Refusal {
    Refusal::Broken
}

/// What the firmware wrote on the desk.
pub(super) struct Answered<'a, 'f> {
    firmware: RefMut<'a, &'f mut dyn Firmware>,
    length: usize,
}

impl Answered<'_, '_> {
    pub fn read(&mut self) -> Result<Reader<'_>, Refusal> {
        let mut from = Reader::new(self.firmware.desk().get(..self.length).ok_or(Refusal::Broken)?);
        read_answer(&mut from).map_err(odd)??;
        Ok(from)
    }
}

impl<'a, 'f> Far<'a, 'f> {
    /// Nothing comes of it while a call of [`Files`](oxiflipper_kit::Files) runs: the desk has what that one is about.
    pub fn say(&mut self, write: impl FnOnce(&mut Writer<'_>)) -> Result<Answered<'a, 'f>, Refusal> {
        let mut firmware = self.0.try_borrow_mut().map_err(|_| Refusal::InUse(By::Other))?;
        let mut to = Writer::new(&mut firmware.desk()[..REQUEST]);
        write(&mut to);
        // It is longer than any request.
        let length = to.finish().ok_or(Refusal::NotPossible)?;
        let length = firmware.ask(length);
        Ok(Answered { firmware, length })
    }

    /// Asks with what goes right after the request that says which part it is for, and lets `hear` have the answer.
    pub fn ask<'m, T>(
        &mut self,
        group: Request<'_>,
        message: impl Crosses<'m>,
        hear: impl FnOnce(&mut Reader<'_>) -> Result<T, Bad>,
    ) -> Result<T, Refusal> {
        let mut answer = self.say(|to| {
            to.put(group);
            to.put(message);
        })?;
        hear(&mut answer.read()?).map_err(odd)
    }

    /// Gives all of these bytes, one piece after the other, until one does not fit, and says how many there was room for.
    /// What went before a refusal went.
    pub fn give<'b, 'm, M: Crosses<'m>>(
        &mut self,
        group: Request<'_>,
        bytes: &'b [u8],
        message: impl Fn(&'b [u8]) -> M,
    ) -> Result<usize, Refusal> {
        let mut done = 0;
        for (piece, _) in pieces(bytes, ROW) {
            match self.ask(group, message(piece), |answer| answer.take::<u16>()) {
                Ok(count) => {
                    done += piece.len().min(count.into());
                    if usize::from(count) < piece.len() {
                        break;
                    }
                }
                Err(refusal) if done == 0 => return Err(refusal),
                Err(_) => break,
            }
        }
        Ok(done)
    }
}
