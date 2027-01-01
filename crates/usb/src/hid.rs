// SPDX-License-Identifier: GPL-3.0-only

//! What the two roles of the class HID have in common.

use embassy_usb::{
    InterfaceAltBuilder,
    control::{Recipient, Request, RequestType},
    driver::Driver,
};

pub(crate) const CLASS: u8 = 3;
const DESCRIPTOR: u8 = 0x21;
const REPORT_MAP: u8 = 0x22;
/// How often to say again what did not change. As there, the answer is yes, and it is never said again.
pub(crate) const SET_IDLE: u8 = 0x0A;

/// The descriptor of the class: version 1.00, no country, and one report map.
const fn descriptor(report_map: &[u8]) -> [u8; 9] {
    let [low, high] = (report_map.len() as u16).to_le_bytes();
    [9, DESCRIPTOR, 0x00, 0x01, 0, 1, REPORT_MAP, low, high]
}

/// Embassy writes the first two bytes of any descriptor.
pub(crate) fn describe<'d, D: Driver<'d>>(interface: &mut InterfaceAltBuilder<'_, 'd, D>, report_map: &[u8]) {
    let [_, kind, rest @ ..] = descriptor(report_map);
    interface.descriptor(kind, &rest);
}

pub(crate) fn is_of_class(request: Request) -> bool {
    (request.request_type, request.recipient, request.index) == (RequestType::Class, Recipient::Interface, 0)
}

/// The two descriptors that a computer asks the interface for.
pub(crate) fn asked<'a>(request: Request, report_map: &'a [u8], room: &'a mut [u8]) -> Option<&'a [u8]> {
    asked_of(request, 0, report_map, room)
}

/// The same for one with another number.
pub(crate) fn asked_of<'a>(
    request: Request,
    interface: u16,
    report_map: &'a [u8],
    room: &'a mut [u8],
) -> Option<&'a [u8]> {
    if (request.request_type, request.recipient, request.index)
        != (RequestType::Standard, Recipient::Interface, interface)
        || request.request != Request::GET_DESCRIPTOR
    {
        return None;
    }
    match request.descriptor_type_index() {
        (DESCRIPTOR, _) => {
            let room = room.first_chunk_mut()?;
            *room = descriptor(report_map);
            Some(room)
        }
        (REPORT_MAP, _) => Some(report_map),
        _ => None,
    }
}
