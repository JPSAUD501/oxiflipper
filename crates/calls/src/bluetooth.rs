// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_kit::{
    AppIdentity, Bluetooth, BluetoothProfile, BluetoothRole, BluetoothService, Refusal,
    bluetooth::{
        Address, AddressKind, Beacon, Characteristic, Name, Pace, Pairing, Power, Properties, ReportReference,
        Security, Size, Uuid,
    },
    hid::{AppAddress, Report},
};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

const SERVICES: usize = BluetoothProfile::SERVICES;
const PARTS: usize = BluetoothProfile::PARTS;

/// The most bytes that a role takes: who the device is, how it is found, and all that is in it.
pub const LONGEST_ROLE: usize = 1 + LONGEST_WHO + LONGEST_UUID + 2 + 1 + SERVICES * (LONGEST_UUID + 1) + PARTS * PART;
const LONGEST_WHO: usize = 2 + 19 + 7 + 1 + 1;
const LONGEST_UUID: usize = 1 + 16;
const PART: usize = LONGEST_UUID + 1 + 1 + 3 + 3;

/// What an app asks of Bluetooth: each is a call of [`Bluetooth`]. The answer has nothing more where nothing is said here.
///
/// It goes right after a [`Request::Bluetooth`](crate::Request::Bluetooth).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnBluetooth<'a> {
    Be(RoleBytes<'a>),
    Press(Report),
    /// The answer has how many there was room for, as a `u16`.
    Send {
        channel: u8,
        bytes: &'a [u8],
    },
    Forget,
    Beacon(Beacon),
}

crosses_as!(OnBluetooth<'a> {
    0 => Be(role),
    1 => Press(report),
    2 => Send { channel, bytes },
    3 => Forget,
    4 => Beacon(beacon),
});

/// Does it, and writes what the answer has besides, as whoever has the driver answers an app.
pub fn answer_bluetooth(
    bluetooth: &mut dyn Bluetooth,
    ask: OnBluetooth<'_>,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    match ask {
        OnBluetooth::Be(role) => be(bluetooth, role),
        OnBluetooth::Press(report) => bluetooth.press(report),
        OnBluetooth::Send { channel, bytes } => {
            // The whole request is shorter than that.
            to.put(bluetooth.send(channel, bytes)? as u16);
            Ok(())
        }
        OnBluetooth::Forget => bluetooth.forget(),
        OnBluetooth::Beacon(beacon) => bluetooth.beacon(&beacon),
    }
}

/// Apart from the rest, because a profile takes a kilobyte of the stack.
#[inline(never)]
fn be(bluetooth: &mut dyn Bluetooth, role: RoleBytes<'_>) -> Result<(), Refusal> {
    role.read(|role| bluetooth.be(role)).unwrap_or(Err(Refusal::NotPossible))
}

/// A [`BluetoothRole`] as it crosses. It points to its services and they to their parts, so whoever reads it has them for
/// as long as they look.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RoleBytes<'a>(&'a [u8]);

impl<'a> RoleBytes<'a> {
    /// None when it has more in it than [`BluetoothRole::is_possible`] lets it have.
    pub fn new(role: &BluetoothRole<'_>, room: &'a mut [u8; LONGEST_ROLE]) -> Option<Self> {
        let mut to = Writer::new(room);
        to.put::<u8>(match role {
            BluetoothRole::Controls(_) => 0,
            BluetoothRole::Serial(_) => 1,
            BluetoothRole::Profile(_) => 2,
        });
        to.put(role.who());
        if let BluetoothRole::Profile(profile) = role {
            to.put(profile.service);
            to.put(profile.appearance);
            to.put(u8::try_from(profile.services.len()).ok()?);
            for service in profile.services {
                to.put(service.uuid);
                to.many(service.parts, PARTS);
            }
        }
        let length = to.finish()?;
        Some(Self(&room[..length]))
    }

    pub fn read<T>(self, hear: impl FnOnce(BluetoothRole<'_>) -> T) -> Result<T, Bad> {
        let (mut hear, mut heard) = (Some(hear), None);
        self.look(&mut |role| heard = hear.take().map(|hear| hear(role)))?;
        heard.ok_or(Bad)
    }

    /// Once for all who read one, because a profile is a lot of code.
    fn look(self, hear: &mut dyn FnMut(BluetoothRole<'_>)) -> Result<(), Bad> {
        let mut from = Reader::new(self.0);
        let (number, who) = (from.take::<u8>()?, from.take()?);
        let role = match number {
            0 => BluetoothRole::Controls(who),
            1 => BluetoothRole::Serial(who),
            2 => return read_profile(from, who, hear),
            _ => return Err(Bad),
        };
        from.finish()?;
        hear(role);
        Ok(())
    }
}

fn read_profile(mut from: Reader<'_>, who: AppIdentity, hear: &mut dyn FnMut(BluetoothRole<'_>)) -> Result<(), Bad> {
    const NONE: Characteristic = Characteristic {
        uuid: Uuid::Short(0),
        properties: Properties::READ,
        security: Security::Encrypted,
        size: Size::Always(0),
        report: None,
    };
    let (service, appearance) = (from.take()?, from.take()?);
    let (mut parts, mut uuids, mut counts) = ([NONE; PARTS], [Uuid::Short(0); SERVICES], [0; SERVICES]);
    let count = usize::from(from.take::<u8>()?);
    let (uuids, counts) = (uuids.get_mut(..count).ok_or(Bad)?, counts.get_mut(..count).ok_or(Bad)?);
    let mut free = &mut parts[..];
    for (uuid, count) in uuids.iter_mut().zip(&mut *counts) {
        *uuid = from.take()?;
        *count = from.many(&mut *free)?.len();
        free = &mut core::mem::take(&mut free)[*count..];
    }
    from.finish()?;

    let mut services = [BluetoothService { uuid: Uuid::Short(0), parts: &[] }; SERVICES];
    let mut left = &parts[..];
    for ((service, uuid), count) in services.iter_mut().zip(&*uuids).zip(&*counts) {
        let (own, others) = left.split_at(*count);
        (*service, left) = (BluetoothService { uuid: *uuid, parts: own }, others);
    }
    let services = &services[..count];
    hear(BluetoothRole::Profile(&BluetoothProfile { who, service, appearance, services }));
    Ok(())
}

impl<'a> Crosses<'a> for RoleBytes<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let role = Self(from.take()?);
        role.read(|_| ()).map(|()| role)
    }
}

crosses_whole!(AppIdentity { name, address, pairing, remembers });

crosses_as!(AppAddress { 0 => Own, 1 => Numbered(number), 2 => Chosen(address) });

crosses_as!(Pairing { 0 => Open, 1 => ShowCode, 2 => CompareCodes });

crosses_whole!(Characteristic { uuid, properties, security, size, report });

crosses_as!(Security { 0 => Encrypted, 1 => Authenticated });

crosses_as!(Size { 0 => Always(length), 1 => UpTo(length) });

crosses_as!(ReportReference { 0 => Input(number), 1 => Output(number) });

crosses_as!(AddressKind { 0 => Public, 1 => RandomStatic });

crosses_whole!(Pace { least, most });

impl<const N: usize> Crosses<'_> for Name<N> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.as_str());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let text: &str = from.take()?;
        if text.len() <= N { Ok(Self::new(text)) } else { Err(Bad) }
    }
}

impl Crosses<'_> for Address {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.take().map(Self)
    }
}

impl Crosses<'_> for Uuid {
    fn write(&self, to: &mut Writer<'_>) {
        match self {
            Self::Short(number) => {
                to.put(0_u8);
                to.put(*number);
            }
            Self::Long(number) => {
                to.put(1_u8);
                to.put(number.to_le_bytes());
            }
        }
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        match from.take::<u8>()? {
            0 => from.take().map(Self::Short),
            1 => from.take().map(u128::from_le_bytes).map(Self::Long),
            _ => Err(Bad),
        }
    }
}

impl Crosses<'_> for Properties {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.bits());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::from_bits(from.take()?).ok_or(Bad)
    }
}

impl Crosses<'_> for Beacon {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.address);
        to.put(self.kind);
        to.put(self.pace);
        to.put(self.power.step());
        to.put(self.data());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let (address, kind, pace) = (from.take()?, from.take()?, from.take()?);
        let power = Power::of_step(from.take()?).ok_or(Bad)?;
        Self::new(address, kind, pace, power, from.take()?).ok_or(Bad)
    }
}
