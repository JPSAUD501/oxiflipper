// SPDX-License-Identifier: GPL-3.0-only

//! Cards that Momentum gets wrong, against what the sources of Proxmark3 say of them.

use oxiflipper_rfid::{Card, Facts, Paradox, RadioKey, RadioKeyLength};

/// The words that a blank sends, without the first, which only says how.
fn code(card: &Card) -> Vec<u32> {
    card.t5577().expect("a reader hears it").blocks()[1..].to_vec()
}

fn words(bits: &str) -> Vec<u32> {
    let bits: Vec<char> = bits.chars().filter(|bit| *bit != ' ').collect();
    bits.chunks(32).map(|word| u32::from_str_radix(&String::from_iter(word), 2).expect("they are bits")).collect()
}

/// The codes in the comments of `client/src/cmdlfsecurakey.c`. The card is the one that upstream sends as another one.
#[test]
fn a_radio_key_of_32_bits_has_its_own_facility() {
    let sent = "0111111111 0 01100000 0 00000000 0 10000100 0 11001010 0 01011011 0 01010110 0 00010110 0 11100000 0 \
                00000000 0 0000";
    let facts = RadioKey::Door { length: RadioKeyLength::Bits32, facility: 613, number: 11691, check: [0x16, 0xE0] };
    let card = Card::of(&Facts::RadioKey(facts)).expect("it fits");
    assert_eq!(card, crate::card("Radio_Key 02652DAB16E0"));
    assert_eq!(code(&card), words(sent));

    let sent = "0111111111 0 01011010 0 00000000 0 00000010 0 00110110 0 00111110 0 01100010 0 00001111 0 01100000 0 \
                00000000 0 0000";
    let facts = RadioKey::Door { length: RadioKeyLength::Bits26, facility: 27, number: 7985, check: [0x0F, 0x60] };
    assert_eq!(code(&Card::of(&Facts::RadioKey(facts)).expect("it fits")), words(sent));
}

/// The example of `lf securakey` there: number 1697426 is `7fc000000065cc92`.
#[test]
fn a_plain_radio_key_has_only_a_number() {
    let card = Card::of(&Facts::RadioKey(RadioKey::Plain { number: 1_697_426 })).expect("it fits");
    assert_eq!(code(&card), [0x7FC0_0000, 0x0065_CC92]);
}

/// The example of `lf paradox` there.
#[test]
fn a_paradox_card_adds_up() {
    let card = Card::of(&Facts::Paradox(Paradox { facility: 96, number: 40426 })).expect("it fits");
    assert_eq!(card.checks().checksum.map(|check| check.right), Some(0xB2));
    assert_eq!(code(&card), [0x0F55_5556, 0x9559_6A6A, 0x9999_A59A]);
}
