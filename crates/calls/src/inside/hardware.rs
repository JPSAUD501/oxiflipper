// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;

use oxiflipper_kit::{
    App, Bluetooth, ContactKeys, Hardware, I2c, Infrared, Nfc, NoHardware, OneWire, Part, Pins, Power, Refusal, Rfid,
    Right, Serial, Spi, SubGhz, Terminal, Usb,
};

use super::{Shared, air::Air};

/// The hardware, which is the firmware's. What the app does not name in [`App::RIGHTS`] would be refused, so it is not a
/// part of its program either.
pub(super) struct Outer<'a, 'f, A> {
    air: Air<'a, 'f>,
    none: NoHardware,
    app: PhantomData<A>,
}

impl<'a, 'f, A> Outer<'a, 'f, A> {
    pub const fn new(firmware: &'a Shared<'f>) -> Self {
        Self { air: Air(firmware), none: NoHardware, app: PhantomData }
    }
}

impl<A: App> Hardware for Outer<'_, '_, A> {
    fn stop(&mut self, part: Part) {
        if A::RIGHTS.has(Right::Radio) {
            self.air.stop(part);
        }
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        if A::RIGHTS.has(Right::Radio) { self.air.keep_sending(part) } else { self.none.keep_sending(part) }
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        if A::RIGHTS.has(Right::Radio) { &mut self.air } else { &mut self.none }
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        if A::RIGHTS.has(Right::Radio) { &mut self.air } else { &mut self.none }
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
