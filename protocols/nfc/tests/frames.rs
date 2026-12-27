// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::open;
use oxiflipper_nfc::apdu::{Command, Status, answer};
use oxiflipper_nfc::frame::{LONGEST_FRAME, LONGEST_STREAM};
use oxiflipper_nfc::{Checksum, Frame};
use proptest::prelude::*;

#[test]
fn checksums_are_those_of_momentum() {
    for case in open("nfc/crc").cases() {
        let (kind, _) = case.name().split_once(' ').expect("a kind and bytes");
        let checksum = match kind {
            "iso14443a" => Checksum::A,
            "iso14443b" | "iso13239" => Checksum::B,
            "felica" => Checksum::F,
            "picopass" => Checksum::Picopass,
            _ => panic!("what is {kind}?"),
        };
        let bytes: Vec<u8> = hex(case.name().rsplit(' ').next().unwrap_or_default());
        assert_eq!(checksum.of(&bytes)[..], case.hex("crc"), "{}", case.name());
    }
}

fn hex(text: &str) -> Vec<u8> {
    (0..text.len()).step_by(2).map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex")).collect()
}

/// The bits of WUPA, and the start of an answer, as ISO14443-3 draws them.
#[test]
fn bits_go_out_with_the_lowest_first() {
    let mut stream = [0; LONGEST_STREAM];
    assert_eq!(Frame::short(0x52, 7).to_stream(&mut stream), 7);
    assert_eq!(stream[0], 0b101_0010);

    let mut frame = Frame::new();
    frame.extend(&[0x93, 0x20]);
    assert_eq!(frame.to_stream(&mut stream), 18);
    // 1100 1001, and a 1 because there are four ones. Then 0000 0100, and a 0.
    let bits: String = (0..18).map(|at| if stream[at / 8] >> (at % 8) & 1 == 1 { '1' } else { '0' }).collect();
    assert_eq!(bits, "110010011000001000");
}

proptest! {
    #[test]
    fn a_frame_goes_through_the_air_with_its_parity(
        bytes in prop::collection::vec(any::<(u8, bool)>(), 0..LONGEST_FRAME),
        (rest, count) in (any::<u8>(), 0..8_u8),
    ) {
        let mut frame = Frame::new();
        bytes.iter().for_each(|(byte, parity)| frame.push_with_parity(*byte, *parity));
        frame.push_bits(rest, count);
        prop_assert!(!frame.is_cut());
        for (at, (byte, parity)) in bytes.iter().enumerate() {
            prop_assert_eq!((frame.bytes()[at], frame.parity(at)), (*byte, Some(*parity)));
        }
        let mut stream = [0; LONGEST_STREAM];
        let bits = frame.to_stream(&mut stream);
        prop_assert_eq!(bits, bytes.len() * 9 + usize::from(count));
        prop_assert_eq!(Frame::from_stream(&stream, bits), frame);
    }

    /// A byte that takes the place of another leaves the others and their parity as they are.
    #[test]
    fn a_byte_takes_the_place_of_another(
        bytes in prop::collection::vec(any::<(u8, bool)>(), 1..40),
        (at, byte, parity) in (any::<prop::sample::Index>(), any::<u8>(), any::<bool>()),
    ) {
        let fill = |bytes: &[(u8, bool)]| {
            let mut frame = Frame::new();
            bytes.iter().for_each(|(byte, parity)| frame.push_with_parity(*byte, *parity));
            frame
        };
        let mut frame = fill(&bytes);
        let at = at.index(bytes.len());
        prop_assert!(frame.set_with_parity(at, byte, parity));
        prop_assert!(!frame.set_with_parity(bytes.len(), byte, parity));
        let mut wanted = bytes.clone();
        wanted[at] = (byte, parity);
        for (at, (byte, parity)) in wanted.into_iter().enumerate() {
            prop_assert_eq!((frame.bytes()[at], frame.parity(at)), (byte, Some(parity)));
        }
    }

    /// Whatever a reader sends must not stop the device, and what is understood is what was said.
    #[test]
    fn any_bytes_are_a_command_or_not(bytes in prop::collection::vec(any::<u8>(), 0..264)) {
        if let Some(command) = Command::read(&bytes) {
            let mut again = Default::default();
            command.write(&mut again);
            prop_assert_eq!(Command::read(&again), Some(command));
        }
    }
}

/// The first is the one that finds the NDEF application of a Type 4 Tag, and the rest are the four cases of ISO7816-4 in
/// their short and long forms.
#[test]
fn commands_are_written_as_the_standard_says() {
    let command = |parameters, data, expects| Command { class: 0, instruction: 0xB0, parameters, data, expects };
    let long = [0x5A; 256];
    let cases = [
        (Command::select(&[0xD2, 0x76, 0, 0, 0x85, 1, 1]), hex("00A4040007D276000085010100")),
        (command([0, 0], &[], None), hex("00B00000")),
        (command([0, 0], &[], Some(15)), hex("00B000000F")),
        (command([0, 0], &[], Some(256)), hex("00B0000000")),
        (command([1, 2], &[7, 8], None), hex("00B00102020708")),
        (command([1, 2], &[7, 8], Some(3)), hex("00B0010202070803")),
        (command([0, 0], &[], Some(300)), hex("00B0000000012C")),
        (command([0, 0], &[], Some(65536)), hex("00B00000000000")),
        (command([0, 0], &[7], Some(257)), hex("00B00000000001070101")),
        (command([0, 0], &long[..255], None), [hex("00B00000FF"), vec![0x5A; 255]].concat()),
        (command([0, 0], &long, None), [hex("00B00000000100"), vec![0x5A; 256]].concat()),
    ];
    for (command, bytes) in cases {
        let mut written = Default::default();
        command.write(&mut written);
        assert_eq!(written[..], bytes);
        assert_eq!(Command::read(&bytes), Some(command));
    }
    for wrong in ["00B000", "00B00000030102", "00B0000002010203040506", "00B0000000000201"] {
        assert_eq!(Command::read(&hex(wrong)), None, "{wrong}");
    }
    assert_eq!(answer(&hex("01029000")), Some((&[1, 2][..], Status::DONE)));
    assert_eq!(answer(&[0x90]), None);
}
