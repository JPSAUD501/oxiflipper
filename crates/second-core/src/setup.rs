// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{
    Address, Characteristic, Name, Pairing, Profile, RootKeys, Security, Service, Size, Uuid, battery, information,
    serial,
};
use oxiflipper_hid::bluetooth as keyboard;

use crate::{Layout, Packet};

/// Who the device is to others. It is one at a time, and to change it the second core starts over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// For the phone apps.
    Phone { profile: Profile, about: About, room: u16 },
    /// The same serial port, for an app. What comes is [`News::Written`](crate::News::Written). Who sends more than there
    /// is room for loses that and no session, because Momentum's own programs do not look at the room.
    Serial { profile: Profile, about: About, room: u16 },
    /// For a computer.
    Keyboard { profile: Profile, about: About },
    /// What an app says that it is, with the services of a [`Layout`]. When the second core has no room for them the role
    /// ends, and Bluetooth goes on: see [`News::Impossible`](crate::News::Impossible).
    Own { profile: Profile },
    /// Nobody finds it and nobody connects to it. For a beacon alone, and for the tests of the radio.
    Alone,
}

/// What the device says about its firmware.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct About {
    /// See [`information::software_revision`].
    pub software: Name<{ information::LONGEST_REVISION }>,
    /// The version of `crates/protocol`.
    pub protocol: Name<7>,
}

/// A command that the second core did not carry out, and ST's number for why.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Refusal {
    pub command: u16,
    pub status: u8,
}

/// A service that some role has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Table {
    Information,
    Battery,
    Serial,
    Keyboard,
    /// One of the [`Layout`].
    Own(u8),
}

/// A characteristic, in whichever service.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Part {
    Information(information::Part),
    Battery(battery::Part),
    Serial(serial::Part),
    Keyboard(keyboard::Part),
    /// By its channel.
    Own(u8),
}

/// The numbers that the second core gave to a characteristic and to its service.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Handles {
    pub service: u16,
    pub characteristic: u16,
}

/// What is said before anybody can find the device, in this order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Step {
    Address,
    PassingAddress,
    IdentityKey,
    EncryptionKey,
    Power,
    Services,
    Device,
    Name,
    Appearance,
    Speeds,
    Keys,
    Pairing,
    Known,
    Service(usize),
    Characteristic(usize, usize),
    /// Which report of a keyboard it is.
    Reference(usize, usize),
    Value(usize, usize),
}

/// The start of a role, and what the second core answered.
pub(crate) struct Setup {
    pub role: Role,
    pub layout: Layout,
    keys: RootKeys,
    chip: u32,
    /// The service that every device has, with its name and its appearance.
    device: [u16; 3],
    services: [u16; MOST_TABLES],
    characteristics: [u16; MOST_PARTS],
}

/// 0 dBm.
pub(crate) const USUAL_POWER: u8 = 0x19;
/// The most bytes of a value in one command.
pub(crate) const PIECE: usize = 243;

const OWN: [Table; Layout::MOST_SERVICES] = [Table::Own(0), Table::Own(1), Table::Own(2), Table::Own(3)];

const MOST_TABLES: usize = OWN.len();
const MOST_PARTS: usize = {
    let of_a_computer = battery::SERVICE.parts.len() + information::SERVICE.parts.len() + keyboard::SERVICE.parts.len();
    if of_a_computer > Layout::MOST_PARTS { of_a_computer } else { Layout::MOST_PARTS }
};

impl Role {
    pub(crate) const fn profile(&self) -> Option<&Profile> {
        match self {
            Self::Phone { profile, .. }
            | Self::Serial { profile, .. }
            | Self::Keyboard { profile, .. }
            | Self::Own { profile } => Some(profile),
            Self::Alone => None,
        }
    }

    const fn about(&self) -> Option<&About> {
        match self {
            Self::Phone { about, .. } | Self::Serial { about, .. } | Self::Keyboard { about, .. } => Some(about),
            Self::Own { .. } | Self::Alone => None,
        }
    }

    /// How many bytes the other device may send before somebody reads them. None when it has no serial port.
    pub(crate) const fn room(&self) -> Option<u16> {
        match self {
            Self::Phone { room, .. } | Self::Serial { room, .. } => Some(*room),
            Self::Keyboard { .. } | Self::Own { .. } | Self::Alone => None,
        }
    }

    /// What it is before anybody writes it or it changes.
    fn first_value(&self, part: Part) -> Option<&[u8]> {
        let about = self.about()?;
        Some(match part {
            Part::Information(part) => match part {
                information::Part::Manufacturer => information::MANUFACTURER.as_bytes(),
                information::Part::SerialNumber => information::SERIAL_NUMBER.as_bytes(),
                information::Part::FirmwareRevision => information::FIRMWARE_REVISION.as_bytes(),
                information::Part::SoftwareRevision => about.software.as_str().as_bytes(),
                information::Part::ProtocolVersion => about.protocol.as_str().as_bytes(),
            },
            Part::Keyboard(keyboard::Part::Protocol) => &[keyboard::PROTOCOL],
            Part::Keyboard(keyboard::Part::ReportMap) => &keyboard::REPORT_MAP,
            Part::Keyboard(keyboard::Part::Information) => &keyboard::INFORMATION,
            // What changes is told as soon as it is known, and the rest is empty until it is used.
            Part::Keyboard(_) | Part::Battery(_) | Part::Serial(_) | Part::Own(_) => return None,
        })
    }
}

impl Table {
    /// Its number, how many places it takes, and how many characteristics it has.
    fn service(self, layout: &Layout) -> (Uuid, u8, usize) {
        const fn of<P>(service: &Service<P>) -> (Uuid, u8, usize) {
            (service.uuid, service.places(), service.parts.len())
        }
        match self {
            Self::Information => of(&information::SERVICE),
            Self::Battery => of(&battery::SERVICE),
            Self::Serial => of(&serial::SERVICE),
            Self::Keyboard => of(&keyboard::SERVICE),
            Self::Own(service) => {
                let (uuid, channels) = layout.service(service);
                let parts = channels.clone().filter_map(|channel| layout.part(channel));
                (uuid, 1 + parts.map(Characteristic::places).sum::<u8>(), channels.len())
            }
        }
    }

    fn part(self, layout: &Layout, part: usize) -> Option<(Part, Characteristic)> {
        fn of<P: Copy>(service: &Service<P>, part: usize, name: fn(P) -> Part) -> Option<(Part, Characteristic)> {
            service.parts.get(part).map(|(part, characteristic)| (name(*part), *characteristic))
        }
        match self {
            Self::Information => of(&information::SERVICE, part, Part::Information),
            Self::Battery => of(&battery::SERVICE, part, Part::Battery),
            Self::Serial => of(&serial::SERVICE, part, Part::Serial),
            Self::Keyboard => of(&keyboard::SERVICE, part, Part::Keyboard),
            Self::Own(service) => {
                let channel = layout.service(service).1.nth(part)?;
                Some((Part::Own(channel), *layout.part(channel)?))
            }
        }
    }
}

impl Step {
    /// Without a service, or for a device alone, some of them say nothing. See [`Setup::command`].
    fn after(self, setup: &Setup) -> Option<Self> {
        Some(match self {
            Self::Address => Self::PassingAddress,
            Self::PassingAddress => Self::IdentityKey,
            Self::IdentityKey => Self::EncryptionKey,
            Self::EncryptionKey => Self::Power,
            Self::Power => Self::Services,
            Self::Services => Self::Device,
            Self::Device => Self::Name,
            Self::Name => Self::Appearance,
            Self::Appearance => Self::Speeds,
            Self::Speeds => Self::Keys,
            Self::Keys => Self::Pairing,
            Self::Pairing => Self::Known,
            Self::Known => return setup.table(0).map(|_| Self::Service(0)),
            Self::Service(table) => Self::Characteristic(table, 0),
            Self::Characteristic(table, part) => Self::Reference(table, part),
            Self::Reference(table, part) => Self::Value(table, part),
            Self::Value(table, part) => match (setup.part(table, part + 1), setup.table(table + 1)) {
                (Some(_), _) => Self::Characteristic(table, part + 1),
                (None, Some(_)) => Self::Service(table + 1),
                (None, None) => return None,
            },
        })
    }

    /// Whether the device is of no use without it. A phone looks for the others too, but can do without them.
    pub const fn is_vital(self) -> bool {
        matches!(
            self,
            Self::Services
                | Self::Device
                | Self::Keys
                | Self::Pairing
                | Self::Service(_)
                | Self::Characteristic(..)
                | Self::Reference(..)
        )
    }

    /// Whether it is about a service, so that only what an app gave can be wrong with it.
    pub const fn is_of_a_service(self) -> bool {
        matches!(self, Self::Service(_) | Self::Characteristic(..) | Self::Reference(..))
    }
}

/// Changes a value that fits in one command.
pub(crate) fn update(packet: &mut Packet, handles: Handles, value: &[u8]) {
    packet.start(0xFD06).word(handles.service).word(handles.characteristic).byte(0).counted(value);
}

pub(crate) fn power(packet: &mut Packet, step: u8) {
    packet.start(0xFC0F).byte(1).byte(step);
}

fn configure(packet: &mut Packet, place: u8, value: &[u8]) {
    packet.start(0xFC0C).byte(place).counted(value);
}

impl Setup {
    pub const FIRST: Step = Step::Address;

    pub const fn new(role: Role, layout: Layout, keys: RootKeys, chip: u32) -> Self {
        Self { role, layout, keys, chip, device: [0; 3], services: [0; MOST_TABLES], characteristics: [0; MOST_PARTS] }
    }

    /// A phone remembers them by their place, so the order is upstream's.
    fn tables(&self) -> &'static [Table] {
        match self.role {
            Role::Phone { .. } | Role::Serial { .. } => &[Table::Information, Table::Battery, Table::Serial],
            Role::Keyboard { .. } => &[Table::Battery, Table::Information, Table::Keyboard],
            Role::Own { .. } => OWN.get(..self.layout.count()).unwrap_or_default(),
            Role::Alone => &[],
        }
    }

    fn table(&self, table: usize) -> Option<Table> {
        self.tables().get(table).copied()
    }

    fn part(&self, table: usize, part: usize) -> Option<(Part, Characteristic)> {
        self.table(table)?.part(&self.layout, part)
    }

    /// The place among all the characteristics.
    fn place(&self, table: usize, part: usize) -> usize {
        self.tables().iter().take(table).map(|table| table.service(&self.layout).2).sum::<usize>() + part
    }

    /// The next one that has something to say.
    pub fn after(&self, step: Step) -> Option<Step> {
        let mut nobody_reads_it = Packet::EMPTY;
        let mut step = step.after(self)?;
        while self.command(step, &mut nobody_reads_it).is_none() {
            step = step.after(self)?;
        }
        Some(step)
    }

    /// Writes what this step says. None when that is nothing.
    #[inline(never)]
    pub fn command(&self, step: Step, packet: &mut Packet) -> Option<()> {
        let profile = self.role.profile();
        let name = profile.map_or("", |profile| profile.name.as_str()).as_bytes();
        let [device, name_place, appearance_place] = self.device;
        match step {
            Step::Address => {
                let address = profile.map_or(Address::of_chip(self.chip), |profile| profile.address);
                configure(packet, 0x00, &address.reversed());
            }
            Step::PassingAddress => {
                let [a, b, c, d] = self.chip.to_le_bytes();
                configure(packet, 0x2E, &[a, b, c, d, 0x6E, 0xED]);
            }
            Step::IdentityKey => configure(packet, 0x18, &self.keys.identity),
            Step::EncryptionKey => configure(packet, 0x08, &self.keys.encryption),
            Step::Power => power(packet, USUAL_POWER),
            Step::Services => _ = packet.start(0xFD01),
            Step::Device => {
                const OTHERS_CONNECT_TO_IT: u8 = 1;
                packet.start(0xFC8A).bytes(&[OTHERS_CONNECT_TO_IT, 0, name.len() as u8]);
            }
            Step::Name => {
                profile?;
                update(packet, Handles { service: device, characteristic: name_place }, name);
            }
            Step::Appearance => {
                let appearance = profile?.appearance.to_le_bytes();
                update(packet, Handles { service: device, characteristic: appearance_place }, &appearance);
            }
            // Twice as fast, when the other side can too.
            Step::Speeds => _ = packet.start(0x2031).bytes(&[0, 2, 2]),
            Step::Keys => {
                let has_answer = profile?.pairing != Pairing::ShowCode;
                packet.start(0xFC85).byte(has_answer.into());
            }
            Step::Pairing => {
                let Profile { pairing, keeps_devices, .. } = profile?;
                let is_proven = *pairing != Pairing::Open;
                let has_answer = *pairing != Pairing::ShowCode;
                const NEW_WAY_IF_BOTH_CAN: u8 = 1;
                const KEY_BYTES: u8 = 16;
                packet
                    .start(0xFC86)
                    .bytes(&[(*keeps_devices).into(), is_proven.into(), NEW_WAY_IF_BOTH_CAN, has_answer.into()])
                    // Never a code that is always the same.
                    .bytes(&[KEY_BYTES, KEY_BYTES, is_proven.into(), 0, 0, 0, 0, 0]);
            }
            Step::Known => {
                profile?;
                packet.start(0xFC92);
            }
            Step::Service(table) => {
                const PRIMARY: u8 = 1;
                let (uuid, places, _) = self.table(table)?.service(&self.layout);
                packet.start(0xFD02).uuid(uuid).bytes(&[PRIMARY, places]);
            }
            Step::Characteristic(table, part) => {
                let (_, characteristic) = self.part(table, part)?;
                let is_written = characteristic.properties.can_be_written();
                let (read, write) = match characteristic.security {
                    Security::Encrypted => (0x04, 0x20),
                    Security::Authenticated => (0x01, 0x08),
                };
                let service = self.services.get(table).copied().unwrap_or(0);
                packet.start(0xFD04).word(service).uuid(characteristic.uuid).word(characteristic.size.longest()).bytes(
                    &[
                        characteristic.properties.bits(),
                        if is_written { read | write } else { read },
                        // Tells when it is written.
                        is_written.into(),
                        LEAST_KEY_BYTES,
                        matches!(characteristic.size, Size::UpTo(_)).into(),
                    ],
                );
            }
            Step::Reference(table, part) => {
                const READ_AND_WRITE: u8 = 3;
                let (_, characteristic) = self.part(table, part)?;
                let value = characteristic.report?.bytes();
                let Handles { service, characteristic } = self.handles_at(table, part);
                packet
                    .start(0xFD05)
                    .word(service)
                    .word(characteristic)
                    .uuid(Uuid::REPORT_REFERENCE)
                    .byte(value.len() as u8)
                    .counted(&value)
                    .bytes(&[0, READ_AND_WRITE, 0, LEAST_KEY_BYTES, 0]);
            }
            Step::Value(table, part) => {
                let (name, _) = self.part(table, part)?;
                update(packet, self.handles_at(table, part), self.role.first_value(name)?);
            }
        }
        Some(())
    }

    /// Takes the numbers from the answer to a step.
    pub fn answered(&mut self, step: Step, rest: &[u8]) {
        let mut numbers = rest.as_chunks().0.iter().map(|number| u16::from_le_bytes(*number));
        let slots = match step {
            Step::Device => &mut self.device[..],
            Step::Service(table) => self.services.get_mut(table..=table).unwrap_or_default(),
            Step::Characteristic(table, part) => {
                let place = self.place(table, part);
                self.characteristics.get_mut(place..=place).unwrap_or_default()
            }
            _ => return,
        };
        slots.iter_mut().zip(&mut numbers).for_each(|(slot, number)| *slot = number);
    }

    fn handles_at(&self, table: usize, part: usize) -> Handles {
        let characteristic = self.characteristics.get(self.place(table, part)).copied().unwrap_or(0);
        Handles { service: self.services.get(table).copied().unwrap_or(0), characteristic }
    }

    /// The first of all of them that is the one.
    fn find(&self, is_it: &dyn Fn(Part, Handles) -> bool) -> Option<(Part, Handles)> {
        for (table, name) in self.tables().iter().enumerate() {
            for part in 0.. {
                let Some((name, _)) = name.part(&self.layout, part) else { break };
                let handles = self.handles_at(table, part);
                if is_it(name, handles) {
                    return Some((name, handles));
                }
            }
        }
        None
    }

    /// None when this role does not have it.
    pub fn handles(&self, part: Part) -> Option<Handles> {
        self.find(&|name, _| name == part).map(|(_, handles)| handles)
    }

    /// Whose value is in this place of the table.
    pub fn part_at(&self, place: u16) -> Option<Part> {
        self.find(&|_, handles| handles.characteristic + 1 == place).map(|(name, _)| name)
    }
}

/// What a link needs before anything is read. Ours always has 16.
const LEAST_KEY_BYTES: u8 = 10;
