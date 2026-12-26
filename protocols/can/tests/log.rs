// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_can::{Id, Message, log::Entry};

#[test]
fn a_line_of_candump_has_a_message() {
    let message =
        |id: &str, bytes: &[u8]| Message::new(Id::from_hex(id).expect("it is one"), bytes).expect("it is short enough");
    let of = |time, id: &str, bytes: &[u8]| Entry::Message { time, message: message(id, bytes) };
    let eight = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
    let lines = [
        ("(1700000000.100000) can0 2C1#A03F38FF\n", of(1_700_000_000_100_000, "2C1", &[0xA0, 0x3F, 0x38, 0xFF])),
        ("(1700000000.250000999)  vcan0 1ABCDEF0#01.02 R\r\n", of(1_700_000_000_250_000, "1ABCDEF0", &[1, 2])),
        ("(0.000000) can0 000002C1#1122334455667788_9", of(0, "000002C1", &eight)),
        ("(1700000000.300000) can0 2C1#", of(1_700_000_000_300_000, "2C1", &[])),
        ("(1700000000.300000) can0 2C1#R4", Entry::Request),
        ("(1700000000.300000) can0 2C1##1A03F", Entry::Fd),
        (" \r\n", Entry::Empty),
        ("DROPCOUNT: dropped 3 CAN frames on 'can0' socket (total drops 3)", Entry::Other),
        ("(1700000000.300000) can0 20000080#0000000000000000", Entry::Other),
        ("(1700000000.300000) can0 2C1#A03", Entry::Other),
        ("(1700000000.300000) can0 2C1#112233445566778899", Entry::Other),
        ("(1700000000.300000) can0 2C#A0", Entry::Other),
        ("(1700000000.3) can0 2C1#A0", Entry::Other),
        ("  can0  2C1   [2]  A0 3F", Entry::Other),
        ("\u{e9}", Entry::Other),
    ];
    for (line, entry) in lines {
        assert_eq!(Entry::read(line.as_bytes()), entry, "{line}");
    }
    assert_ne!(message("2C1", &[]).id, message("000002C1", &[]).id, "one has 11 bits, and the other 29");
}
