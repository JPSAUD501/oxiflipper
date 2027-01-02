// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, Name, Pairing, Profile, RootKeys, Uuid, battery, information, serial};
use oxiflipper_hid::bluetooth as keyboard;

use crate::{
    Layout, Packet,
    layout::{Row, Tag, Text},
};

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

/// The numbers that the second core gave to a characteristic and to its service.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) struct Handles {
    pub service: u16,
    pub characteristic: u16,
}

/// What is said before anybody can find the device: all of [`SAID`], and then what there is to say of each [`Row`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Step {
    /// Which of [`SAID`], or [`THERE`], [`REFERENCE`] or [`VALUE`].
    what: u8,
    row: u8,
}

/// The service or the characteristic itself.
const THERE: u8 = SAID.len() as u8;
/// Which report of a keyboard it is.
const REFERENCE: u8 = THERE + 1;
const VALUE: u8 = THERE + 2;

/// The start of a role, and what the second core answered.
pub(crate) struct Setup {
    pub role: Role,
    pub layout: Layout,
    facts: [u8; FACTS],
    /// What the second core calls each row.
    handles: [u16; MOST_ROWS],
}

/// 0 dBm.
pub(crate) const USUAL_POWER: u8 = 0x19;
/// The most bytes of a value in one command.
pub(crate) const PIECE: usize = 243;
/// What a link needs before anything is read. Ours always has 16.
const LEAST_KEY_BYTES: u8 = 10;
const MOST_ROWS: usize = Layout::MOST_SERVICES + Layout::MOST_PARTS;

// What `SAID` has in place of a fact. No other byte there is as high.
const ADDRESS: u8 = 0xF0;
/// Of the chip, and fixed.
const PASSING_ADDRESS: u8 = 0xF1;
const IDENTITY: u8 = 0xF2;
const ENCRYPTION: u8 = 0xF3;
const APPEARANCE: u8 = 0xF4;
const KEEPS_DEVICES: u8 = 0xF5;
const IS_PROVEN: u8 = 0xF6;
/// The person can say whether both sides show the same code.
const HAS_ANSWER: u8 = 0xF7;
/// The service that every device has, with its name and its appearance.
const DEVICE: u8 = 0xF8;
const NAME_PLACE: u8 = 0xF9;
const APPEARANCE_PLACE: u8 = 0xFA;
const NAME_LENGTH: u8 = 0xFB;
const NAME: u8 = 0xFC;
/// Where each of them ends, and the next one begins. The name is as long as it is.
const ENDS: [u8; 13] = [6, 12, 28, 44, 46, 47, 48, 49, 51, 53, 55, 56, 56 + 19];
const FACTS: usize = ENDS[ENDS.len() - 1] as usize;

/// The device is of no use without it. A phone looks for the others too, but can do without them.
const VITAL: u8 = 1;
/// A device alone does not say it.
const OF_A_PROFILE: u8 = 2;

/// In this order, and each with when it matters before the number of its command.
const SAID: [&[u8]; 13] = [
    &[0, 0x0C, 0xFC, 0x00, 6, ADDRESS],
    &[0, 0x0C, 0xFC, 0x2E, 6, PASSING_ADDRESS],
    &[0, 0x0C, 0xFC, 0x18, 16, IDENTITY],
    &[0, 0x0C, 0xFC, 0x08, 16, ENCRYPTION],
    &[0, 0x0F, 0xFC, 1, USUAL_POWER],
    // There are services.
    &[VITAL, 0x01, 0xFD],
    // Others connect to it.
    &[VITAL, 0x8A, 0xFC, 1, 0, NAME_LENGTH],
    &[OF_A_PROFILE, 0x06, 0xFD, DEVICE, NAME_PLACE, 0, NAME_LENGTH, NAME],
    &[OF_A_PROFILE, 0x06, 0xFD, DEVICE, APPEARANCE_PLACE, 0, 2, APPEARANCE],
    // Twice as fast, when the other side can too.
    &[0, 0x31, 0x20, 0, 2, 2],
    &[VITAL | OF_A_PROFILE, 0x85, 0xFC, HAS_ANSWER],
    // The new way of pairing if both can, keys of 16 bytes, and never a code that is always the same.
    &[VITAL | OF_A_PROFILE, 0x86, 0xFC, KEEPS_DEVICES, IS_PROVEN, 1, HAS_ANSWER, 16, 16, IS_PROVEN, 0, 0, 0, 0, 0],
    // It keeps to those that it knows.
    &[OF_A_PROFILE, 0x92, 0xFC],
];
/// The one that the second core answers with the numbers from [`DEVICE`] on.
const TELLS_THE_DEVICE: u8 = 6;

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
}

impl Tag {
    pub const fn information(part: information::Part) -> Self {
        Self(part as u8)
    }

    pub const fn battery(part: battery::Part) -> Self {
        Self(0x10 | part as u8)
    }

    pub const fn serial(part: serial::Part) -> Self {
        Self(0x20 | part as u8)
    }

    pub const fn keyboard(part: keyboard::Part) -> Self {
        Self(0x30 | part as u8)
    }
}

const SOFTWARE: Tag = Tag::information(information::Part::SoftwareRevision);
const PROTOCOL: Tag = Tag::information(information::Part::ProtocolVersion);

/// What changes is told as soon as it is known, and the rest is empty until it is used.
const fn first_value(tag: Tag) -> &'static [u8] {
    const MANUFACTURER: Tag = Tag::information(information::Part::Manufacturer);
    const SERIAL_NUMBER: Tag = Tag::information(information::Part::SerialNumber);
    const FIRMWARE: Tag = Tag::information(information::Part::FirmwareRevision);
    const REPORTS: Tag = Tag::keyboard(keyboard::Part::Protocol);
    const REPORT_MAP: Tag = Tag::keyboard(keyboard::Part::ReportMap);
    const KEYBOARD: Tag = Tag::keyboard(keyboard::Part::Information);
    match tag {
        MANUFACTURER => information::MANUFACTURER.as_bytes(),
        SERIAL_NUMBER => information::SERIAL_NUMBER.as_bytes(),
        FIRMWARE => information::FIRMWARE_REVISION.as_bytes(),
        REPORTS => &[keyboard::PROTOCOL],
        REPORT_MAP => &keyboard::REPORT_MAP,
        KEYBOARD => &keyboard::INFORMATION,
        _ => &[],
    }
}

/// A phone remembers them by their place, so the order is upstream's.
macro_rules! services {
    ($($service:ident),*) => {{
        const TEXT: Text<512> = {
            let mut text = Text::EMPTY;
            $(
                text.service($service::SERVICE.uuid, $service::SERVICE.places());
                let mut at = 0;
                while at < $service::SERVICE.parts.len() {
                    let (part, characteristic) = &$service::SERVICE.parts[at];
                    let tag = Tag::$service(*part);
                    text.part(tag, characteristic, first_value(tag));
                    at += 1;
                }
            )*
            text
        };
        static CUT: [u8; TEXT.length()] = TEXT.cut();
        &CUT
    }};
}

impl Step {
    pub const FIRST: Self = Self { what: 0, row: 0 };

    pub fn is_vital(self) -> bool {
        SAID.get(usize::from(self.what)).map_or(self.what != VALUE, |said| said[0] & VITAL != 0)
    }

    /// Whether it is about a service, so that only what an app gave can be wrong with it.
    pub const fn is_of_a_service(self) -> bool {
        matches!(self.what, THERE | REFERENCE)
    }
}

/// Changes a value that fits in one command.
pub(crate) fn update(packet: &mut Packet, handles: Handles, value: &[u8]) {
    packet.start(0xFD06).word(handles.service).word(handles.characteristic).byte(0).counted(value);
}

impl Setup {
    pub fn new(role: Role, layout: Option<&Layout>, keys: RootKeys, chip: u32) -> Self {
        let mut facts = [0; FACTS];
        let [a, b, c, d] = chip.to_le_bytes();
        let (mut address, mut name) = (Address::of_chip(chip), "");
        let mut pairs = [0; 5];
        if let Some(profile) = role.profile() {
            (address, name) = (profile.address, profile.name.as_str());
            let [low, high] = profile.appearance.to_le_bytes();
            let (is_proven, has_answer) = (profile.pairing != Pairing::Open, profile.pairing != Pairing::ShowCode);
            pairs = [low, high, profile.keeps_devices.into(), is_proven.into(), has_answer.into()];
        }
        let mut rest = &mut facts[..];
        for fact in [
            &address.reversed()[..],
            &[a, b, c, d, 0x6E, 0xED],
            &keys.identity,
            &keys.encryption,
            &pairs,
            &[0, 0, 0, 0, 0, 0, name.len() as u8],
            name.as_bytes(),
        ] {
            let Some((to, after)) = rest.split_at_mut_checked(fact.len()) else { break };
            to.copy_from_slice(fact);
            rest = after;
        }
        let mut setup = Self { role, layout: Layout::EMPTY, facts, handles: [0; MOST_ROWS] };
        if let Some(layout) = layout {
            setup.layout = *layout;
        }
        setup
    }

    fn fact(&self, fact: u8) -> Option<&[u8]> {
        let at = usize::from(fact.checked_sub(ADDRESS)?);
        let start = at.checked_sub(1).map_or(0, |before| usize::from(ENDS[before]));
        let end = if fact == NAME { start + usize::from(self.facts[start - 1]) } else { (*ENDS.get(at)?).into() };
        self.facts.get(start..end)
    }

    fn text(&self) -> &[u8] {
        match self.role {
            Role::Phone { .. } | Role::Serial { .. } => services!(information, battery, serial),
            Role::Keyboard { .. } => services!(battery, information, keyboard),
            Role::Own { .. } => self.layout.text(),
            Role::Alone => &[],
        }
    }

    /// The first of all the rows that is the one. It gets the place of each.
    fn find(&self, is_it: &dyn Fn(u8, Tag, Handles) -> bool) -> Option<(Row<'_>, Handles)> {
        let (mut rest, mut service) = (self.text(), 0);
        for (place, &characteristic) in self.handles.iter().enumerate() {
            let (row, after) = Row::first(rest)?;
            rest = after;
            if row.tag == Tag::SERVICE {
                service = characteristic;
            }
            let handles = Handles { service, characteristic };
            if is_it(place as u8, row.tag, handles) {
                return Some((row, handles));
            }
        }
        None
    }

    /// None when this role does not have it.
    pub fn handles(&self, tag: Tag) -> Option<Handles> {
        self.find(&|_, other, _| other == tag).map(|(_, handles)| handles)
    }

    /// Whose value is in this place of the second core's table.
    pub fn part_at(&self, place: u16) -> Option<Tag> {
        let is_it = |_, tag, handles: Handles| tag != Tag::SERVICE && handles.characteristic.wrapping_add(1) == place;
        self.find(&is_it).map(|(row, _)| row.tag)
    }

    /// The next one that has something to say.
    pub fn after(&self, mut step: Step) -> Option<Step> {
        let mut nobody_reads_it = Packet::EMPTY;
        loop {
            step = if step.what == VALUE {
                Step { what: THERE, row: step.row + 1 }
            } else {
                Step { what: step.what + 1, row: step.row }
            };
            if self.command(step, &mut nobody_reads_it)? {
                return Some(step);
            }
        }
    }

    /// Writes what this step says, and whether that is anything. None after the last row.
    #[inline(never)]
    pub fn command(&self, step: Step, packet: &mut Packet) -> Option<bool> {
        if let Some(&&[when, low, high, ref text @ ..]) = SAID.get(usize::from(step.what)) {
            packet.start(u16::from_le_bytes([low, high]));
            for byte in text {
                packet.bytes(self.fact(*byte).unwrap_or(&[*byte]));
            }
            return Some(when & OF_A_PROFILE == 0 || self.role.profile().is_some());
        }
        let (row, handles) = self.find(&|place, _, _| place == step.row)?;
        let Handles { service, characteristic } = handles;
        match step.what {
            THERE if row.tag == Tag::SERVICE => {
                const PRIMARY: u8 = 1;
                let [places, _] = row.size;
                packet.start(0xFD02).bytes(row.uuid).bytes(&[PRIMARY, places]);
            }
            THERE => {
                let (read, write) = if row.is_proven() { (0x01, 0x08) } else { (0x04, 0x20) };
                let properties = row.properties();
                let is_written = properties.can_be_written();
                packet.start(0xFD04).word(service).bytes(row.uuid).bytes(&row.size).bytes(&[
                    properties.bits(),
                    if is_written { read | write } else { read },
                    // Tells when it is written.
                    is_written.into(),
                    LEAST_KEY_BYTES,
                    row.varies().into(),
                ]);
            }
            REFERENCE => {
                const READ_AND_WRITE: u8 = 3;
                let Some([number, way]) = row.report() else { return Some(false) };
                packet.start(0xFD05).word(service).word(characteristic).uuid(Uuid::REPORT_REFERENCE).bytes(&[
                    2,
                    2,
                    number,
                    way,
                    0,
                    READ_AND_WRITE,
                    0,
                    LEAST_KEY_BYTES,
                    0,
                ]);
            }
            _ => {
                let value = match (row.tag, self.role.about()) {
                    (SOFTWARE, Some(about)) => about.software.as_str().as_bytes(),
                    (PROTOCOL, Some(about)) => about.protocol.as_str().as_bytes(),
                    _ if row.first_value.is_empty() => return Some(false),
                    _ => row.first_value,
                };
                update(packet, handles, value);
            }
        }
        Some(true)
    }

    /// Takes the numbers from the answer to a step.
    pub fn answered(&mut self, step: Step, rest: &[u8]) {
        if step.what == TELLS_THE_DEVICE {
            let start = ENDS[usize::from(DEVICE - ADDRESS) - 1].into();
            let numbers = self.facts[start..].as_chunks_mut::<2>().0.iter_mut().take(3);
            numbers.zip(rest.as_chunks().0).for_each(|(to, number)| *to = *number);
        } else if step.what == THERE
            && let Some(number) = rest.first_chunk()
            && let Some(handle) = self.handles.get_mut(usize::from(step.row))
        {
            *handle = u16::from_le_bytes(*number);
        }
    }
}
