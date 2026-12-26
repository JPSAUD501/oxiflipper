// SPDX-License-Identifier: GPL-3.0-only

//! What DAP Link says to the computer that it is: both versions of CMSIS-DAP and a serial line, as one USB device of
//! four interfaces. Windows needs no driver for any of them.

/// The packets of the first version, as reports of a HID device.
pub const V1_IN: u8 = 0x81;
pub const V1_OUT: u8 = 0x02;
/// Those of the second version, which are faster.
pub const V2_OUT: u8 = 0x03;
pub const V2_IN: u8 = 0x84;
/// The serial line. Nothing is ever sent through the first of them.
pub const LINE_EVENTS: u8 = 0x85;
pub const LINE_IN: u8 = 0x86;
pub const LINE_OUT: u8 = 0x07;

/// What a serial line is told, on [`LINE_INTERFACE`]: [`LineCoding`] to and from the device, and in the lowest bit of a
/// value whether there is a program that listens. Without one, what comes in on the pins is thrown away.
pub const SET_LINE_CODING: u8 = 0x20;
pub const GET_LINE_CODING: u8 = 0x21;
pub const SET_CONTROL_LINES: u8 = 0x22;

pub const V1_INTERFACE: u8 = 0;
pub const V2_INTERFACE: u8 = 1;
pub const LINE_INTERFACE: u8 = 2;
const LINE_DATA_INTERFACE: u8 = 3;

/// The texts that the descriptors speak of, by their numbers.
pub const MAKER_TEXT: u8 = 1;
pub const PRODUCT_TEXT: u8 = 2;
/// `DAP_` and the name of the Flipper.
pub const SERIAL_TEXT: u8 = 3;
pub const V1_TEXT: u8 = 4;
pub const V2_TEXT: u8 = 5;
pub const LINE_TEXT: u8 = 6;

/// Programs look for the word CMSIS-DAP in the names of a product and of its interfaces, so it has to be in these.
pub const PRODUCT: &str = "Combined VCP and CMSIS-DAP Adapter";
pub const V1_NAME: &str = "CMSIS-DAP v1 Adapter";
pub const V2_NAME: &str = "CMSIS-DAP v2 Adapter";
pub const LINE_NAME: &str = "Virtual COM-Port";

/// USB 2.1, which is how a computer knows to ask for [`CAPABILITIES`]. The numbers of maker and product are those that
/// the Flipper always has.
pub const DEVICE: [u8; 18] = [
    18,
    1,
    0x10,
    0x02,
    0xEF,
    0x02,
    0x01,
    8,
    0x83,
    0x04,
    0x40,
    0x57,
    0x00,
    0x01,
    MAKER_TEXT,
    PRODUCT_TEXT,
    SERIAL_TEXT,
    1,
];

/// 64 bytes in, 64 bytes out, and nothing about what they mean.
pub const REPORT: [u8; 28] = [
    0x05, 0x01, 0x09, 0x00, 0xA1, 0x01, 0x15, 0x00, 0x26, 0xFF, 0x00, 0x75, 0x08, 0x95, 0x40, 0x09, 0x00, 0x81, 0x82,
    0x75, 0x08, 0x95, 0x40, 0x09, 0x00, 0x91, 0x82, 0xC0,
];

const INTERRUPT: u8 = 3;
const BULK: u8 = 2;

#[rustfmt::skip]
pub const CONFIGURATION: [u8; 130] = [
    9, 2, 130, 0, 4, 1, 0, 0x80, 250,

    9, 4, V1_INTERFACE, 0, 2, 0x03, 0, 0, V1_TEXT,
    9, 0x21, 0x11, 0x01, 0, 1, 0x22, REPORT.len() as u8, 0,
    7, 5, V1_IN, INTERRUPT, 64, 0, 1,
    7, 5, V1_OUT, INTERRUPT, 64, 0, 1,

    // Programs want the way to the device first.
    9, 4, V2_INTERFACE, 0, 2, 0xFF, 0, 0, V2_TEXT,
    7, 5, V2_OUT, BULK, 64, 0, 0,
    7, 5, V2_IN, BULK, 64, 0, 0,

    8, 11, LINE_INTERFACE, 2, 0x02, 0x02, 0, LINE_TEXT,
    9, 4, LINE_INTERFACE, 0, 1, 0x02, 0x02, 0, 0,
    5, 0x24, 0x00, 0x10, 0x01,
    5, 0x24, 0x01, 0, LINE_DATA_INTERFACE,
    4, 0x24, 0x02, 0x02,
    5, 0x24, 0x06, LINE_INTERFACE, LINE_DATA_INTERFACE,
    7, 5, LINE_EVENTS, INTERRUPT, 8, 0, 1,
    9, 4, LINE_DATA_INTERFACE, 0, 2, 0x0A, 0, 0, 0,
    7, 5, LINE_IN, BULK, 64, 0, 0,
    7, 5, LINE_OUT, BULK, 64, 0, 0,
];

/// What Windows asks for the text in [`WINDOWS`] with: this request, to the whole device, with 7 as its index.
pub const WINDOWS_REQUEST: u8 = 0x20;
pub const WINDOWS_INDEX: u16 = 7;

/// Descriptor 15, which says that there is a [`WINDOWS`].
#[rustfmt::skip]
pub const CAPABILITIES: [u8; 33] = [
    5, 15, 33, 0, 1,
    28, 16, 5, 0,
    0xDF, 0x60, 0xDD, 0xD8, 0x89, 0x45, 0xC7, 0x4C, 0x9C, 0xD2, 0x65, 0x9D, 0x9E, 0x64, 0x8A, 0x9F,
    0x00, 0x00, 0x03, 0x06, WINDOWS.len() as u8, 0, WINDOWS_REQUEST, 0,
];

/// How Windows, from 8.1 on, knows by itself what drives the second version, and under which number programs find it.
/// Microsoft calls it the OS 2.0 descriptors.
pub const WINDOWS: [u8; 170] = {
    let mut bytes = [0; 170];
    let at = put(&mut bytes, 0, &[10, 0, 0, 0, 0x00, 0x00, 0x03, 0x06, 170, 0]);
    let at = put(&mut bytes, at, &[8, 0, 2, 0, V2_INTERFACE, 0, 160, 0]);
    let at = put(&mut bytes, at, &[20, 0, 3, 0]);
    put(&mut bytes, at, b"WINUSB");
    let at = put(&mut bytes, at + 16, &[132, 0, 4, 0, 7, 0, 42, 0]);
    put_wide(&mut bytes, at, b"DeviceInterfaceGUIDs");
    let at = put(&mut bytes, at + 42, &[80, 0]);
    put_wide(&mut bytes, at, b"{CDB3B5AD-293B-4663-AA36-1AAE46463776}");
    bytes
};

const fn put(bytes: &mut [u8], at: usize, piece: &[u8]) -> usize {
    let mut place = 0;
    while place < piece.len() {
        bytes[at + place] = piece[place];
        place += 1;
    }
    at + piece.len()
}

/// Each letter in two bytes.
const fn put_wide(bytes: &mut [u8], at: usize, text: &[u8]) {
    let mut place = 0;
    while place < text.len() {
        bytes[at + place * 2] = text[place];
        place += 1;
    }
}

/// How a program on the computer wants the serial line, in the seven bytes of [`SET_LINE_CODING`]. DAP Link looks at the
/// speed alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LineCoding {
    /// Bits in a second. It is 0 until a program says something else, and then [`LineCoding::SPEED`] is meant.
    pub speed: u32,
    pub stop: StopBits,
    pub parity: Parity,
    /// 5 to 8, or 16.
    pub bits: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum StopBits {
    One,
    OneAndAHalf,
    Two,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Parity {
    None,
    Odd,
    Even,
    Mark,
    Space,
}

impl LineCoding {
    pub const SPEED: u32 = 115_200;

    /// Nothing when these are not the seven bytes, or say what there is not.
    pub fn new(bytes: &[u8]) -> Option<Self> {
        let &[a, b, c, d, stop, parity, bits] = bytes else {
            return None;
        };
        let stop = match stop {
            0 => StopBits::One,
            1 => StopBits::OneAndAHalf,
            2 => StopBits::Two,
            _ => return None,
        };
        let parity = match parity {
            0 => Parity::None,
            1 => Parity::Odd,
            2 => Parity::Even,
            3 => Parity::Mark,
            4 => Parity::Space,
            _ => return None,
        };
        matches!(bits, 5..=8 | 16).then_some(Self { speed: u32::from_le_bytes([a, b, c, d]), stop, parity, bits })
    }

    pub const fn bytes(self) -> [u8; 7] {
        let [a, b, c, d] = self.speed.to_le_bytes();
        [a, b, c, d, self.stop as u8, self.parity as u8, self.bits]
    }
}
