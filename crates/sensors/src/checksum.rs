// SPDX-License-Identifier: GPL-3.0-only

/// Of Sensirion, Aosong and TE: the polynomial x^8 + x^5 + x^4 + 1, highest bit first. An HTU21 starts from 0, and all
/// others from 0xFF.
pub fn crc8(bytes: &[u8], start: u8) -> u8 {
    bytes.iter().fold(start, |crc, byte| {
        (0..8).fold(crc ^ byte, |crc, _| if crc & 0x80 != 0 { (crc << 1) ^ 0x31 } else { crc << 1 })
    })
}

/// Of the 1-Wire bus: the same polynomial, lowest bit first. Over bytes that end with their own checksum it is 0.
pub fn one_wire(bytes: &[u8]) -> u8 {
    bytes
        .iter()
        .fold(0, |crc, byte| (0..8).fold(crc ^ byte, |crc, _| if crc & 1 != 0 { (crc >> 1) ^ 0x8C } else { crc >> 1 }))
}

/// Of Modbus, which the AM2320 took over. It is sent with the low byte first.
pub fn modbus(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0xFFFF, |crc, &byte| {
        (0..8).fold(crc ^ u16::from(byte), |crc, _| if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 })
    })
}
