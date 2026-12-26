// SPDX-License-Identifier: GPL-3.0-only

//! What a card says, what it sends and what a blank gets, against Momentum's answers for the same data.

use oxiflipper_golden::{Case, pack_pulses, unquote};
use oxiflipper_rfid::{
    CYCLE, Card, Decoder, Demodulation, Facts, Format, HidProx, Keri, Numbers, Protocol, RadioKey, RadioKeyLength,
    Wiegand,
};
use oxiflipper_signal::{Decoder as _, Level, Pulse, bits};

use crate::{card, name, seen};

/// Below zero when it is low.
fn cycles(pulse: Pulse) -> i32 {
    let length = (pulse.length() / CYCLE) as i32;
    if pulse.level() == Level::High { length } else { -length }
}

/// The bits of a card of HID as upstream shows them. After a first digit of less than four bits it goes on as if that one
/// had four, so it leaves out some bits and ends with others that are not of the card. Only our numbers are right.
fn upstream_digits(data: &[u8], wiegand: Wiegand) -> String {
    let length = usize::from(wiegand.length());
    assert_eq!(bits::read(data, 44 - length, wiegand.length().into()), wiegand.bits());
    let digit = |at: usize| {
        let count = if at == 0 && length % 4 != 0 { length % 4 } else { 4 };
        format!("{:X}", bits::read(data, 44 - length + 4 * at, count as u32))
    };
    (0..length.div_ceil(4)).map(digit).collect()
}

fn text(case: &Case, key: &str) -> Option<String> {
    case.find(key).map(|text| String::from_utf8(unquote(text)).expect("it is ASCII"))
}

fn printed(card: &Card, is_metric: bool) -> String {
    let mut text = String::new();
    card.print(is_metric, None, &mut text).expect("a String takes everything");
    text
}

#[test]
fn a_card_says_what_upstream_says_of_it() {
    for case in oxiflipper_golden::open("lfrfid/cards").cases() {
        let card = card(case.name());
        let mut recorded = text(case, "details").expect("every card has details");
        if let Facts::HidProx(HidProx::Known(wiegand)) = card.facts() {
            let digits = usize::from(wiegand.length()).div_ceil(4);
            let right = format!("{:0digits$X}", wiegand.bits());
            recorded = recorded.replace(&upstream_digits(card.data(), wiegand), &right);
        }
        assert_eq!(printed(&card, true), recorded, "{}", case.name());
        if let Some(recorded) = text(case, "details_imperial") {
            assert_eq!(printed(&card, false), recorded, "{}", case.name());
        }
    }
}

#[test]
fn a_card_sends_what_upstream_sends() {
    for case in oxiflipper_golden::open("lfrfid/cards").cases() {
        let card = card(case.name());
        if is_sent_wrong(&card) {
            continue;
        }
        let sent = || card.encoder().map(cycles);
        if let Some(recorded) = case.find("first_round") {
            let count = case.pulses("first_round").len();
            assert_eq!(pack_pulses(&sent().take(count).collect::<Vec<_>>()), recorded, "{}", case.name());
        }
        if let Some(recorded) = case.find("round") {
            // Upstream starts some codes in the middle of the first bit.
            let expected = case.pulses("round");
            let from_same_level =
                sent().skip(expected.len()).skip_while(|pulse| pulse.signum() != expected[0].signum());
            let round = from_same_level.take(expected.len()).collect::<Vec<_>>();
            assert_eq!(pack_pulses(&round), recorded, "{}", case.name());
        }
    }
}

/// Whether upstream sends a card that says something else. It mixes up the site of the longer cards of Securakey.
fn is_sent_wrong(card: &Card) -> bool {
    matches!(card.facts(), Facts::RadioKey(RadioKey::Door { length: RadioKeyLength::Bits32, .. }))
}

/// Whether upstream cannot read the card, although it sends it right: it loses a bit of a long row of ones.
fn is_missed(case: &Case) -> bool {
    case.name().starts_with("IoProxXSF") && case.find("heard") == Some("nothing")
}

#[test]
fn a_card_comes_back_as_upstream_hears_it() {
    for case in oxiflipper_golden::open("lfrfid/cards").cases() {
        let sent = card(case.name());
        let mut decoder = Decoder::new(sent.protocol().demodulation());
        let heard = seen(&sent).take(10_000).find_map(|pulse| decoder.feed(pulse));
        let same = heard.filter(|heard| heard.protocol() == sent.protocol());
        assert_eq!(sent.as_heard(), same, "{}", case.name());

        let recorded = case.find("heard").unwrap_or(case.name());
        let heard = heard.map_or("nothing".to_owned(), |heard| name(&heard));
        match () {
            () if is_sent_wrong(&sent) => {
                // There is place for 14 bits of the site.
                let mut data = sent.data().to_vec();
                data[0] &= 0x3F;
                assert_eq!(heard, name(&Card::new(sent.protocol(), &data).expect("it is as long")));
            }
            () if is_missed(case) => assert_eq!(heard, case.name()),
            () => assert_eq!(heard, recorded, "{}", case.name()),
        }
    }
}

/// The bits that an EM4305 with these words sends.
fn sent(words: &str) -> Vec<u32> {
    let words = words.split(' ').skip(1).map(|word| u32::from_str_radix(&word[2..], 16).expect("it is hex"));
    words.flat_map(|word| (0..32).map(move |bit| word >> bit & 1)).collect()
}

/// Upstream skips the first bit of a Gallagher card on an EM4305, so that no reader takes it, not even upstream.
#[test]
fn a_blank_gets_what_upstream_writes() {
    for case in oxiflipper_golden::open("lfrfid/cards").cases() {
        let card = card(case.name());
        let t5577 = card
            .t5577()
            .map(|image| image.blocks().iter().map(|block| format!("{block:08X}")).collect::<Vec<_>>().join(" "));
        let em4305 = card.em4305().map(|image| {
            let mut words: Vec<String> = image.words().map(|(at, word)| format!("{at}={word:08X}")).collect();
            words.sort();
            words.join(" ")
        });
        // Upstream names the data as it is written where it is not what was typed.
        let recorded = case.find("corrected").map_or(card, crate::card);
        assert_eq!(card.as_written(), recorded.as_heard(), "{}", case.name());
        if card.as_written().is_none() {
            // Upstream writes these too, and then reads until the person gives up: there is no card that it could hear.
            assert_eq!((t5577, em4305), (None, None), "{}", case.name());
            continue;
        }
        if is_sent_wrong(&card) {
            continue;
        }
        assert_eq!(t5577.as_deref(), case.find("t5577"), "{}", case.name());
        if card.protocol() == Protocol::Gallagher {
            assert_eq!(
                sent(case.get("em4305"))[..95],
                sent(&em4305.expect("the chip sends it"))[1..],
                "{}",
                case.name()
            );
        } else {
            assert_eq!(em4305.as_deref(), case.find("em4305"), "{}", case.name());
        }
    }
}

#[test]
fn a_card_can_be_made_of_what_it_says() {
    for case in oxiflipper_golden::open("lfrfid/cards").cases() {
        let Some(card) = card(case.name()).as_heard() else { continue };
        let again = Card::of(&card.facts()).map(|card| card.facts());
        assert_eq!(again, Some(card.facts()), "{}", case.name());
    }
}

#[test]
fn numbers_that_a_card_has_no_place_for_make_no_card() {
    let door = |length, facility| Facts::RadioKey(RadioKey::Door { length, facility, number: 1, check: [0; 2] });
    assert!(Card::of(&door(RadioKeyLength::Bits26, 256)).is_none());
    assert!(Card::of(&door(RadioKeyLength::Bits32, 0x4000)).is_none());
    assert!(Card::of(&Facts::Keri(Keri { id: 1 << 31 })).is_none());
    assert!(Wiegand::new(26, 1 << 26).is_none());
    assert!(Format::H10301.write(Numbers { facility: Some(256), number: 1 }).is_none());
    assert!(Format::H10301.write(Numbers { facility: None, number: 1 }).is_none());
    assert!(Card::new(Protocol::Em4100, &[0; 4]).is_none());
}

#[test]
fn the_protocols_are_those_of_upstream_in_its_order() {
    let golden = oxiflipper_golden::open("lfrfid/protocols");
    let recorded: Vec<&str> = golden.cases().iter().map(Case::name).collect();
    assert_eq!(Protocol::ALL.map(Protocol::name).to_vec(), recorded);
    for (protocol, case) in Protocol::ALL.into_iter().zip(golden.cases()) {
        // Upstream has a word for a maker that nobody knows.
        let maker = Some(case.get("manufacturer")).filter(|name| !["N/A", "Generic"].contains(name));
        assert_eq!(protocol.manufacturer(), maker, "{}", case.name());
        assert_eq!(protocol.size().to_string(), case.get("bytes"), "{}", case.name());
        assert_eq!(protocol.rereads().to_string(), case.get("rereads"), "{}", case.name());
        assert_eq!(protocol.is_heard_as(Demodulation::Ask).to_string(), case.get("ask"), "{}", case.name());
        assert_eq!(protocol.is_heard_as(Demodulation::Psk).to_string(), case.get("psk"), "{}", case.name());
    }
}
