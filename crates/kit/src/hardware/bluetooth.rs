// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    Refusal, Right,
    bluetooth::{Beacon, Characteristic, Name, Pairing, Security, Uuid},
    hid::{AppAddress, Report},
};

/// What the device is to a phone or a computer by Bluetooth. It is one thing at a time, and the firmware's own link comes
/// back when the app is done. A [`beacon`](Self::beacon) goes out beside it.
///
/// From the `Ok` of [`be`](Self::be) on it can be found, and [`News::Connected`](crate::News::Connected) says when another
/// device took it, and when it is gone. Until then [`press`](Self::press) is refused with
/// [`Missing::Computer`](crate::Missing::Computer). Whether the person turned the link of their phone on is nothing to an
/// app: the key that begins it is their word.
///
/// The device keeps the pairings of each app by themselves. So an app is never taken for the remote or for another app,
/// and cannot lose what they know. The code of a new pairing is on a screen of the firmware.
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

    /// Forgets every phone and computer that paired with this app, and with no other. What the app is right now ends
    /// first, as with [`Hardware::stop`](crate::Hardware::stop). It takes no key.
    fn forget(&mut self) -> Result<(), Refusal>;

    /// Sends this signal again and again, on [`Part::Beacon`](crate::Part::Beacon). It
    /// [`Sends`](crate::Nature::Sends), until it is stopped. There is one: the next takes its place.
    ///
    /// A sensor has news every few seconds, so the same address may say something else without another key while its signal
    /// goes out. Another address is another device to who hears it, and takes a key. A
    /// [`Pace`](crate::bluetooth::Pace) that the radio cannot do is [`Refusal::NotPossible`].
    fn beacon(&mut self, beacon: &Beacon) -> Result<(), Refusal>;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BluetoothRole<'a> {
    /// See [`UsbRole::Controls`](crate::UsbRole::Controls).
    Controls(AppIdentity),
    /// The serial port that Momentum has. Each time that the other device writes, all of it is one
    /// [`News::Bytes`](crate::News::Bytes), so a packet comes as it was sent. Only who paired with a code gets to it, so it
    /// is not possible with [`Pairing::Open`].
    Serial(AppIdentity),
    /// Something that only the app knows.
    Profile(&'a BluetoothProfile<'a>),
}

/// Who the device says it is. The default is right for a new app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AppIdentity {
    /// An empty one becomes that of the app and that of the device, as in `Air Mouse Anelo`.
    pub name: Name<19>,
    pub address: AppAddress,
    /// By default both show a code. Who has no display to show one takes [`Pairing::ShowCode`]. On a device
    /// [`Pairing::Open`] is the same as the default: nobody gets in without the person.
    pub pairing: Pairing,
    /// Whether who paired once is known from then on. If not, they pair again each time.
    pub remembers: bool,
}

/// Who the device is, and what is in it. How it is found is up to the firmware, from the name, the service and the
/// appearance, and so is how often the two talk: it asks for the shortest time first, and takes what the other wants.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BluetoothProfile<'a> {
    pub who: AppIdentity,
    /// The number of the service that others look for before they connect.
    pub service: Uuid,
    /// What it looks like, for the picture that a phone shows.
    pub appearance: u16,
    pub services: &'a [BluetoothService<'a>],
}

/// What the other device writes to a characteristic comes as [`News::Bytes`](crate::News::Bytes), with its channel, one for
/// each time that it writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BluetoothService<'a> {
    pub uuid: Uuid,
    pub parts: &'a [Characteristic],
}

impl Default for AppIdentity {
    fn default() -> Self {
        Self { name: Name::EMPTY, address: AppAddress::Own, pairing: Pairing::CompareCodes, remembers: true }
    }
}

impl BluetoothProfile<'_> {
    /// The most services in one, and the most characteristics in all of them together.
    pub const SERVICES: usize = 4;
    pub const PARTS: usize = 16;
    /// The most bytes in one value, which is Bluetooth's own limit.
    pub const LONGEST: u16 = 512;
}

impl BluetoothRole<'_> {
    pub const fn who(&self) -> AppIdentity {
        match self {
            Self::Controls(who) | Self::Serial(who) => *who,
            Self::Profile(profile) => profile.who,
        }
    }

    /// What the app has to be allowed. A device for people (HID) could type, whatever else it says that it is.
    pub fn right(&self) -> Right {
        const HID: Uuid = Uuid::Short(0x1812);
        match self {
            Self::Controls(_) => Right::Keyboard,
            Self::Profile(profile) if profile.services.iter().any(|service| service.uuid.shortest() == HID) => {
                Right::Keyboard
            }
            Self::Serial(_) | Self::Profile(_) => Right::Accessory,
        }
    }

    /// Whether there is room for it, and somebody can get to all of it. If not it is [`Refusal::NotPossible`].
    pub fn is_possible(&self) -> bool {
        let is_open = self.who().pairing == Pairing::Open;
        match self {
            Self::Controls(_) => true,
            Self::Serial(_) => !is_open,
            Self::Profile(profile) => {
                let parts = || profile.services.iter().flat_map(|service| service.parts);
                let is_right = |part: &Characteristic| {
                    part.size.longest() <= BluetoothProfile::LONGEST
                        && !(is_open && part.security == Security::Authenticated)
                };
                (1..=BluetoothProfile::SERVICES).contains(&profile.services.len())
                    && parts().count() <= BluetoothProfile::PARTS
                    && parts().all(is_right)
            }
        }
    }
}
