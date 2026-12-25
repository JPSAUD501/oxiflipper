// SPDX-License-Identifier: GPL-3.0-only

//! Who made the device and what it runs, in Bluetooth's own service. The phone apps do not go on until they have read all
//! five.

use crate::{Characteristic, Name, Properties, Security, Service, Size, Uuid};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// [`MANUFACTURER`]
    Manufacturer,
    /// [`SERIAL_NUMBER`]
    SerialNumber,
    /// [`FIRMWARE_REVISION`]
    FirmwareRevision,
    /// See [`software_revision`].
    SoftwareRevision,
    /// The version of `crates/protocol`, such as `0.25`. A phone app that is older or newer than it says so.
    ProtocolVersion,
}

pub const MANUFACTURER: &str = "Flipper Devices Inc.";
/// The apps read it and show it to nobody. The real one would tell a device from all others to whoever pairs with it.
pub const SERIAL_NUMBER: &str = "1.0";
/// The kind of hardware, f7. The apps read it as that, whatever the name of the field says.
pub const FIRMWARE_REVISION: &str = "7";

/// The most bytes of [`Part::SoftwareRevision`].
pub const LONGEST_REVISION: usize = 39;

pub const SERVICE: Service<Part> = {
    const fn part(uuid: Uuid, size: Size) -> Characteristic {
        Characteristic { uuid, properties: Properties::READ, security: Security::Authenticated, size, report: None }
    }
    Service::new(
        Uuid::Short(0x180A),
        &[
            (Part::Manufacturer, part(Uuid::Short(0x2A29), Size::Always(MANUFACTURER.len() as u16))),
            (Part::SerialNumber, part(Uuid::Short(0x2A25), Size::Always(SERIAL_NUMBER.len() as u16))),
            (Part::FirmwareRevision, part(Uuid::Short(0x2A26), Size::Always(FIRMWARE_REVISION.len() as u16))),
            (Part::SoftwareRevision, part(Uuid::Short(0x2A28), Size::UpTo(LONGEST_REVISION as u16))),
            (Part::ProtocolVersion, part(Uuid::Long(0x03f6666d_ae5e_47c8_8e1a_5d873eb5a933), Size::UpTo(7))),
        ],
    )
};

/// Four words, which the phone apps take apart at the spaces: the commit, the branch or the version, how many commits it
/// has, and the date as `25-12-2026`. A branch that is too long gives up its end.
pub fn software_revision(commit: &str, branch: &str, count: &str, date: &str) -> Name<LONGEST_REVISION> {
    let room = LONGEST_REVISION.saturating_sub(commit.len() + count.len() + date.len() + 3);
    let branch = branch.get(..branch.floor_char_boundary(room)).unwrap_or(branch);
    let mut revision = Name::EMPTY;
    for word in [commit, " ", branch, " ", count, " ", date] {
        revision.push(word);
    }
    revision
}
