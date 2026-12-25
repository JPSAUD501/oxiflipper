// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Refusal, Right,
    bluetooth::{Characteristic, Name, Pairing, Uuid},
    hid::{BluetoothIdentity, Report},
};

/// What the device is to a phone or a computer by Bluetooth. It is one thing at a time, and the firmware's own link comes
/// back when the app is done.
///
/// [`News::Connected`](crate::News::Connected) says when another device took it, and when it is gone. Until then
/// [`press`](Self::press) is refused with [`Missing::Computer`](crate::Missing::Computer).
pub trait Bluetooth {
    /// [`BluetoothRole::Controls`] [`Sends`](crate::Nature::Sends), and everything else
    /// [`Serves`](crate::Nature::Serves).
    fn be(&mut self, role: BluetoothRole<'_>) -> Result<(), Refusal>;

    /// See [`Usb::press`](crate::Usb::press).
    fn press(&mut self, report: Report) -> Result<(), Refusal>;

    /// Gives this to the other device, and says how much of it there was room for. The channel is 0 for
    /// [`BluetoothRole::Serial`]. In a profile it is the place of the characteristic, counted from 0 through all of its
    /// services: from now on that is its value, and who asked to be told is told. That works before anybody is there.
    fn send(&mut self, channel: u8, bytes: &[u8]) -> Result<usize, Refusal>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BluetoothRole<'a> {
    /// See [`UsbRole::Controls`](crate::UsbRole::Controls).
    Controls(Option<BluetoothIdentity>),
    /// The serial port that Momentum has, under this name. Each time that the other device writes, all of it is one
    /// [`News::Bytes`](crate::News::Bytes), so a packet comes as it was sent.
    Serial(Name<19>),
    /// Something that only the app knows.
    Profile(&'a BluetoothProfile<'a>),
}

/// Who the device is, and what is in it. How it is found is up to the firmware, from the name, the service and the
/// appearance.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BluetoothProfile<'a> {
    pub name: Name<19>,
    /// The number of the service that others look for before they connect.
    pub service: Uuid,
    /// What it looks like, for the picture that a phone shows.
    pub appearance: u16,
    pub pairing: Pairing,
    pub services: &'a [BluetoothService<'a>],
}

/// What the other device writes to a characteristic comes as [`News::Bytes`](crate::News::Bytes), with its channel, one for
/// each time that it writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BluetoothService<'a> {
    pub uuid: Uuid,
    pub parts: &'a [Characteristic],
}

impl BluetoothRole<'_> {
    /// What the app has to be allowed. A device for people (HID) could type, whatever else it says that it is.
    pub fn right(&self) -> Right {
        const HID: Uuid = Uuid::Short(0x1812);
        match self {
            Self::Controls(_) => Right::Keyboard,
            Self::Profile(profile) if profile.services.iter().any(|service| service.uuid == HID) => Right::Keyboard,
            Self::Serial(_) | Self::Profile(_) => Right::Accessory,
        }
    }
}
