// SPDX-License-Identifier: GPL-3.0-only

use core::marker::PhantomData;

use oxiflipper_kit::{
    App, Bluetooth, BluetoothRole, By, ContactKeys, Hardware, I2c, Infrared, Nfc, NoHardware, OneWire, Part, Pins,
    Power, Refusal, Rfid, Serial, Spi, SubGhz, Terminal, Usb, bluetooth::Beacon, hid::Report,
};

use super::{LONGEST_BYTES, LONGEST_ROLE, OnBluetooth, RoleBytes};
use crate::{
    REQUEST, Request,
    inside::Shared,
    wire::{Bad, Reader, Writer},
};

/// The hardware of this app, which the firmware has. What crosses for a part is only in the program of an app that names a
/// right for it, and a part that does not cross yet is not possible.
pub(crate) struct Parts<'a, 'f, A> {
    firmware: &'a Shared<'f>,
    others: NoHardware,
    app: PhantomData<fn() -> A>,
}

impl<'a, 'f, A: App> Parts<'a, 'f, A> {
    const HAS_BLUETOOTH: bool = A::RIGHTS.and(Part::Bluetooth.rights()).bits() != 0;

    pub(crate) const fn new(firmware: &'a Shared<'f>) -> Self {
        Self { firmware, others: NoHardware, app: PhantomData }
    }

    fn act(&self, ask: OnBluetooth<'_>) -> Result<(), Refusal> {
        send(self.firmware, Request::Bluetooth(ask), |_| Ok(()))
    }
}

/// `read` takes what comes after the refusal.
fn send<T>(
    firmware: &Shared<'_>,
    request: Request<'_>,
    read: fn(&mut Reader<'_>) -> Result<T, Bad>,
) -> Result<T, Refusal> {
    // The app is in the middle of a file, and the desk has what that is about.
    let mut firmware = firmware.try_borrow_mut().map_err(|_| Refusal::InUse(By::Other))?;
    let mut to = Writer::new(&mut firmware.desk()[..REQUEST]);
    to.put(request);
    let length = to.finish().ok_or(Refusal::NotPossible)?;
    let length = firmware.ask(length);
    let mut from = Reader::new(firmware.desk().get(..length).ok_or(Refusal::Damaged)?);
    match from.take::<Option<Refusal>>() {
        Ok(None) => read(&mut from).map_err(|Bad| Refusal::Damaged),
        Ok(Some(refusal)) => Err(refusal),
        Err(Bad) => Err(Refusal::Damaged),
    }
}

impl<A: App> Hardware for Parts<'_, '_, A> {
    fn stop(&mut self, part: Part) {
        if Self::HAS_BLUETOOTH {
            let _ = send(self.firmware, Request::Stop(part), |_| Ok(()));
        }
    }

    fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.others.keep_sending(part)
    }

    fn infrared(&mut self) -> &mut dyn Infrared {
        &mut self.others
    }

    fn subghz(&mut self) -> &mut dyn SubGhz {
        &mut self.others
    }

    fn nfc(&mut self) -> &mut dyn Nfc {
        &mut self.others
    }

    fn rfid(&mut self) -> &mut dyn Rfid {
        &mut self.others
    }

    fn contact_keys(&mut self) -> &mut dyn ContactKeys {
        &mut self.others
    }

    fn usb(&mut self) -> &mut dyn Usb {
        &mut self.others
    }

    fn bluetooth(&mut self) -> &mut dyn Bluetooth {
        if Self::HAS_BLUETOOTH { self } else { &mut self.others }
    }

    fn pins(&mut self) -> &mut dyn Pins {
        &mut self.others
    }

    fn i2c(&mut self) -> &mut dyn I2c {
        &mut self.others
    }

    fn spi(&mut self) -> &mut dyn Spi {
        &mut self.others
    }

    fn serial(&mut self) -> &mut dyn Serial {
        &mut self.others
    }

    fn one_wire(&mut self) -> &mut dyn OneWire {
        &mut self.others
    }

    fn power(&mut self) -> &mut dyn Power {
        &mut self.others
    }

    fn terminal(&mut self) -> &mut dyn Terminal {
        &mut self.others
    }
}

impl<A: App> Bluetooth for Parts<'_, '_, A> {
    fn be(&mut self, role: BluetoothRole<'_>) -> Result<(), Refusal> {
        let mut room = [0; LONGEST_ROLE];
        self.act(OnBluetooth::Be(RoleBytes::new(&role, &mut room).ok_or(Refusal::NotPossible)?))
    }

    fn press(&mut self, report: Report) -> Result<(), Refusal> {
        self.act(OnBluetooth::Press(report))
    }

    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal> {
        let bytes = &bytes[..bytes.len().min(LONGEST_BYTES)];
        let request = Request::Bluetooth(OnBluetooth::Send { channel, bytes });
        let count: u16 = send(self.firmware, request, |from| from.take())?;
        Ok(bytes.len().min(count.into()))
    }

    fn forget(&mut self) -> Result<(), Refusal> {
        self.act(OnBluetooth::Forget)
    }

    fn beacon(&mut self, beacon: &Beacon) -> Result<(), Refusal> {
        self.act(OnBluetooth::Beacon(*beacon))
    }
}
