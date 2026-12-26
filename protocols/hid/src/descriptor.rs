// SPDX-License-Identifier: GPL-3.0-only

pub(crate) const LAST_MEDIA: u16 = 0x03FF;

/// Eight modifiers of one bit in report 1, and an empty byte.
const MODIFIERS: [u8; 30] = [
    0x05, 0x01, 0x09, 0x06, 0xA1, 0x01, 0x85, 0x01, 0x05, 0x07, 0x19, 0xE0, 0x29, 0xE7, 0x15, 0x00, 0x25, 0x01, 0x75,
    0x01, 0x95, 0x08, 0x81, 0x02, 0x95, 0x01, 0x75, 0x08, 0x81, 0x03,
];

/// Eight lamps of one bit, that come from the computer.
const LAMPS: [u8; 12] = [0x05, 0x08, 0x95, 0x08, 0x75, 0x01, 0x19, 0x01, 0x29, 0x08, 0x91, 0x02];

/// Six keys of one byte.
///
/// Momentum says that its last key is number 101, and sends F13 to F24, which are 104 to 115 and which a computer may
/// then ignore. Here the last one is 255, as in the descriptors of TinyUSB. All the rest is as Momentum has it.
const KEYS: [u8; 18] =
    [0x95, 0x06, 0x75, 0x08, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x05, 0x07, 0x19, 0x00, 0x29, 0xFF, 0x81, 0x00, 0xC0];

/// Three buttons of one bit in report 2, and five empty bits.
const BUTTONS: [u8; 34] = [
    0x05, 0x01, 0x09, 0x02, 0xA1, 0x01, 0x09, 0x01, 0xA1, 0x00, 0x85, 0x02, 0x05, 0x09, 0x19, 0x01, 0x29, 0x03, 0x15,
    0x00, 0x25, 0x01, 0x95, 0x03, 0x75, 0x01, 0x81, 0x02, 0x75, 0x01, 0x95, 0x05, 0x81, 0x03,
];

/// How far the mouse went to the right, down and with the wheel, from -127 to 127.
const DISTANCE: [u8; 20] = [
    0x05, 0x01, 0x09, 0x30, 0x09, 0x31, 0x09, 0x38, 0x15, 0x81, 0x25, 0x7F, 0x75, 0x08, 0x95, 0x03, 0x81, 0x06, 0xC0,
    0xC0,
];

/// Media keys of two bytes in report 3, up to [`LAST_MEDIA`].
const MEDIA: [u8; 18] =
    [0x05, 0x0C, 0x09, 0x01, 0xA1, 0x01, 0x85, 0x03, 0x15, 0x00, 0x26, 0xFF, 0x03, 0x19, 0x00, 0x2A, 0xFF, 0x03];

/// What each byte of the reports means, for the computer.
const fn report_map(media_slots: u8) -> [u8; 139] {
    let media_slots = [0x95, media_slots, 0x75, 0x10, 0x81, 0x00, 0xC0];
    let parts: [&[u8]; 7] = [&MODIFIERS, &LAMPS, &KEYS, &BUTTONS, &DISTANCE, &MEDIA, &media_slots];
    let mut map = [0; 139];
    let mut to = 0;
    let mut part = 0;
    while part < parts.len() {
        let mut from = 0;
        while from < parts[part].len() {
            map[to] = parts[part][from];
            to += 1;
            from += 1;
        }
        part += 1;
    }
    assert!(to == map.len());
    map
}

/// The device at a cable: one interface of the class HID with one endpoint, that sends.
pub mod usb {
    /// Those of a receiver for a Logitech keyboard, which every system knows.
    pub const VENDOR: u16 = 0x046D;
    pub const PRODUCT: u16 = 0xC529;
    /// The release of the device, in its descriptor.
    pub const RELEASE: u16 = 0x0100;
    /// The version of the class HID, in the descriptor of the interface. Momentum says 1.00.
    pub const HID_VERSION: u16 = 0x0100;
    /// The subclass and the protocol of the interface say that it can be the keyboard of a BIOS.
    pub const SUBCLASS_BOOT: u8 = 1;
    pub const PROTOCOL_KEYBOARD: u8 = 1;
    /// How often the computer asks for a report.
    pub const INTERVAL_MS: u8 = 2;
    pub const PACKET_SIZE: u16 = 16;
    pub const MAX_CONTROL_PACKET_SIZE: u8 = 8;
    pub const MAX_POWER_MA: u16 = 500;
    /// The attributes of the configuration: it has a battery, and does not wake the computer.
    pub const ATTRIBUTES: u8 = 0xC0;
    pub const REPORT_MAP: [u8; 139] = super::report_map(2);
}

/// The device by Bluetooth: HID over GATT.
///
/// Upstream lets anybody read the reports, and Bluetooth's HID Service does not allow that: they are what a person types.
/// Here the link has to be encrypted, which it is as soon as the two have paired, with a code or without.
pub mod bluetooth {
    pub use oxiflipper_bluetooth::INTERVAL;
    use oxiflipper_bluetooth::{Characteristic, Properties, ReportReference, Security, Service, Size, Uuid};

    /// The characteristic HID Information: version 1.1, no country, can wake the computer, stays connectable.
    pub const INFORMATION: [u8; 4] = [0x01, 0x01, 0x00, 0x03];
    /// The value of [`Part::Protocol`] until the computer writes another: the reports are the ones of the map. Zero would
    /// be the ones that a BIOS knows, and a computer can only ask for those of a device that has them.
    pub const PROTOCOL: u8 = 1;
    /// A keyboard.
    pub const APPEARANCE: u16 = 0x03C1;
    pub const REPORT_MAP: [u8; 139] = super::report_map(1);

    pub(crate) const SERVICE_NUMBER: Uuid = Uuid::Short(0x1812);

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Part {
        /// See [`PROTOCOL`].
        Protocol,
        /// The bytes of a [`Report`](crate::Report), each kind in its own.
        Keyboard,
        Mouse,
        Media,
        /// [`REPORT_MAP`]
        ReportMap,
        /// [`INFORMATION`]
        Information,
        /// The computer says that it goes to sleep, with 0, or that it woke up, with 1.
        Sleep,
        /// What the computer writes is for [`Lamps::read`](crate::Lamps::read).
        Lamps,
    }

    /// The lamps are upstream's missing part, and come last so that the others keep their places.
    pub const SERVICE: Service<Part> = {
        use Properties as P;
        const fn part(number: u16, properties: Properties, length: u16) -> Characteristic {
            let (uuid, size) = (Uuid::Short(number), Size::Always(length));
            Characteristic { uuid, properties, security: Security::Encrypted, size, report: None }
        }
        const fn report(report: ReportReference, properties: Properties, length: u16) -> Characteristic {
            Characteristic { report: Some(report), ..part(0x2A4D, properties, length) }
        }
        const fn input(number: u8, length: u16) -> Characteristic {
            report(ReportReference::Input(number), P::READ.and(P::NOTIFY), length)
        }
        const LAMPS: Characteristic =
            report(ReportReference::Output(1), P::READ.and(P::WRITE).and(P::WRITE_WITHOUT_RESPONSE), 1);
        Service::new(
            SERVICE_NUMBER,
            &[
                (Part::Protocol, part(0x2A4E, P::READ.and(P::WRITE_WITHOUT_RESPONSE), 1)),
                (Part::Keyboard, input(1, 8)),
                (Part::Mouse, input(2, 4)),
                (Part::Media, input(3, 2)),
                (Part::ReportMap, part(0x2A4B, P::READ, REPORT_MAP.len() as u16)),
                (Part::Information, part(0x2A4A, P::READ, INFORMATION.len() as u16)),
                (Part::Sleep, part(0x2A4C, P::WRITE_WITHOUT_RESPONSE, 1)),
                (Part::Lamps, LAMPS),
            ],
        )
    };
}
