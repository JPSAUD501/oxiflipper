// SPDX-License-Identifier: GPL-3.0-only

//! What all parts of the hardware have in common as it crosses: which part it is, why it does not do something, and what
//! came of it.

use core::marker::PhantomData;

use oxiflipper_kit::{
    App, Ban, Bluetooth, By, ContactKeys, Ending, Hardware, I2c, Infrared, Leader, Missing, News, Nfc, NoHardware,
    OneWire, Part, Pins, Power, Refusal, Rfid, Right, Rights, Serial, Session, Spi, SubGhz, Terminal, Usb,
    bluetooth::Name,
};

use crate::{
    Request,
    computer::{Computer, Far},
    inside::{Shared, ask},
    wire::{Bad, Crosses, Reader, Writer, crosses_as},
};

crosses_as!(Part {
    0 => Infrared,
    1 => SubGhz,
    2 => Nfc,
    3 => Rfid,
    4 => ContactKey,
    5 => Usb,
    6 => Bluetooth,
    7 => Pins,
    8 => I2c,
    9 => Spi,
    10 => Serial,
    11 => OneWire,
    12 => Power,
    13 => Terminal,
    14 => Session,
});

crosses_as!(Refusal {
    0 => InUse(by),
    1 => Missing(missing),
    2 => NotAllowed(ban),
    3 => NotPossible,
    4 => Damaged,
    5 => Overloaded,
});

crosses_as!(By { 0 => App(part), 1 => Module, 2 => Other });

crosses_as!(Missing { 0 => Radio, 1 => Card, 2 => Computer, 3 => Chip, 4 => File });

crosses_as!(Ban { 0 => Right(right), 1 => Key, 2 => Person, 3 => Region, 4 => Locked });

crosses_as!(Right {
    0 => Keyboard,
    1 => AllFiles,
    2 => Write,
    3 => Pins,
    4 => Radio,
    5 => Card,
    6 => Internet,
    7 => Accessory,
    8 => Terminal,
    9 => Remote,
});

crosses_as!(Ending { 0 => Whole, 1 => Stopped, 2 => Refused(refusal) });

// Each has the number of its place in the kit. The ones that are not here belong to parts that do not cross yet.
crosses_as!(News<'a> {
    0 => Ended(part, ending),
    1 => Lost(part, refusal),
    2 => Progress(part, percent),
    14 => Connected(part, is_there),
    15 => Lamps(lamps),
    16 => Bytes(part, channel, bytes),
    17 => Broken(part, channel),
    19 => Port { channel, settings, is_open, is_asking },
    20 => Disk { read, written },
    21 => Request(request, bytes),
    28 => Command(line),
    29 => Interrupted,
    30 => Key(pressed),
    31 => Typed(letter),
    32 => Asleep(part, is_asleep),
    33 => Room(part, channel),
    34 => CardOn,
    35 => CardAsked(command),
    36 => Led(led),
    37 => Waiting,
}, _ => refused);

/// The one news that takes no right. It is here again, so an app without any only reads this one.
pub(crate) enum Letter {
    Typed(char),
}

crosses_as!(Letter { 31 => Typed(letter) });

impl<const N: usize> Crosses<'_> for Name<N> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.as_str());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let text: &str = from.take()?;
        let name = Self::new(text);
        // One that is longer would lose its end.
        if name.as_str().len() == text.len() { Ok(name) } else { Err(Bad) }
    }
}

/// Reads what an app asked for. When it is about any part of the hardware this does it, and writes the answer. It gives back
/// what is about something else.
pub fn serve<'a>(
    request: &'a [u8],
    hardware: &mut dyn Hardware,
    to: &mut Writer<'_>,
) -> Result<Option<Request<'a>>, Bad> {
    let mut from = Reader::new(request);
    let request = from.take()?;
    if let Request::Computer = request {
        let request: Computer<'_> = from.take()?;
        from.finish()?;
        return request.serve(hardware, to).map(|()| None);
    }
    from.finish()?;
    let Request::Stop(part) = request else { return Ok(Some(request)) };
    hardware.stop(part);
    put_done(to, Ok(()));
    Ok(None)
}

/// The answer to what is only done or refused, and the start of any other.
pub(crate) fn put_done(to: &mut Writer<'_>, done: Result<(), Refusal>) {
    crate::put_reply(to, Ok(()));
    to.put(done.err());
}

/// The hardware as an app has it that is not a part of the firmware. What the app has no right to is refused here already,
/// and then the code that asks for it is no part of its program.
pub(crate) struct Parts<'a, 'f, A> {
    far: Far<'a, 'f>,
    none: NoHardware,
    app: PhantomData<A>,
}

impl<'a, 'f, A> Parts<'a, 'f, A> {
    pub fn new(firmware: &'a Shared<'f>) -> Self {
        Self { far: Far(firmware), none: NoHardware, app: PhantomData }
    }
}

impl<A: App> Parts<'_, '_, A> {
    const HAS_ANY: bool = A::RIGHTS.bits() & !Rights::NONE.with(Right::AllFiles).with(Right::Write).bits() != 0;

    /// Whether anything comes of what it may use. Without that it only hears a [`Letter`].
    pub const HEARS: bool = Self::HAS_ANY || A::IS_LED;

    const fn has(part: Part) -> bool {
        A::RIGHTS.and(part.rights()).bits() != 0
    }
}

impl<A: App> Hardware for Parts<'_, '_, A> {
    fn stop(&mut self, part: Part) {
        if Self::HAS_ANY
            && let Ok(mut firmware) = self.far.0.try_borrow_mut()
        {
            let _ = ask(&mut **firmware, Request::Stop(part));
        }
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.none.keep_sending(part)
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        &mut self.none
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        &mut self.none
    }

    fn nfc(&mut self) -> &mut dyn Nfc {
        &mut self.none
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        &mut self.none
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        &mut self.none
    }

    fn usb(&mut self) -> &mut dyn Usb {
        if Self::has(Part::Usb) { &mut self.far } else { &mut self.none }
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
        if Self::has(Part::Terminal) { &mut self.far } else { &mut self.none }
    }

    fn session(&mut self) -> &mut dyn Session {
        if Self::has(Part::Session) { &mut self.far } else { &mut self.none }
    }

    fn leader(&mut self) -> &mut dyn Leader {
        if A::IS_LED { &mut self.far } else { &mut self.none }
    }
}
