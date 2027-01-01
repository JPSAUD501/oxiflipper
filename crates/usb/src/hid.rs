// SPDX-License-Identifier: GPL-3.0-only

//! What the roles of the class HID have in common.

use crate::{
    device::{GET_DESCRIPTOR, Request},
    page::Page,
};

pub(crate) const CLASS: u8 = 3;
const DESCRIPTOR: u8 = 0x21;
const REPORT_MAP: u8 = 0x22;
/// How often to say again what did not change. As there, the answer is yes, and it is never said again.
pub(crate) const SET_IDLE: u8 = 0x0A;

/// The descriptor of the class: version 1.00, no country, and one report map.
pub(crate) fn describe(page: &mut Page<'_>, report_map: &[u8]) {
    let [low, high] = (report_map.len() as u16).to_le_bytes();
    page.put(&[9, DESCRIPTOR, 0x00, 0x01, 0, 1, REPORT_MAP, low, high]);
}

/// The two descriptors that a computer asks this interface for.
pub(crate) fn asked(request: Request, interface: u16, report_map: &[u8], page: &mut Page<'_>) -> Option<()> {
    if (request.kind, request.request, request.index) != (0x81, GET_DESCRIPTOR, interface) {
        return None;
    }
    match request.pair() {
        (DESCRIPTOR, _) => describe(page, report_map),
        (REPORT_MAP, _) => page.put(report_map),
        _ => return None,
    }
    Some(())
}
