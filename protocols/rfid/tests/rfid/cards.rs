// SPDX-License-Identifier: GPL-3.0-only

//! What a card says, what it sends and what a blank gets, against Momentum's answers for the same data.

use std::fmt::Write as _;

use oxiflipper_golden::{Case, pack_pulses, unquote};
use oxiflipper_rfid::{
    CYCLE, Card, Decoder, Demodulation, Facts, FdxB, Format, HidProx, Keri, NexwatchKind, Numbers, Protocol, RadioKey,
    RadioKeyLength, Wiegand,
};
use oxiflipper_signal::{Decoder as _, Level, Pulse, bits};

use crate::{card, hex, name};

/// Below zero when it is low.
fn cycles(pulse: Pulse) -> i32 {
    let length = (pulse.length() / CYCLE) as i32;
    if pulse.level() == Level::High { length } else { -length }
}

fn hundredths(number: i32) -> String {
    format!("{}.{:02}", number / 100, number % 100)
}

/// The sentences of upstream, long and short, made of our facts.
pub fn describe(card: &Card, is_metric: bool) -> (String, String) {
    let data = card.data();
    let both = |text: String| (text.clone(), text);
    match card.facts() {
        Facts::Em4100(clock, em) => {
            let cycles = match clock {
                oxiflipper_rfid::Clock::Rf64 => 64,
                oxiflipper_rfid::Clock::Rf32 => 32,
                oxiflipper_rfid::Clock::Rf16 => 16,
            };
            let first = format!("FC: {:03} Card: {:05} CL:{cycles}", em.facility, em.number);
            both(format!("{first}\nDEZ 8: {:08}\nDEZ 10: {:010}", em.short(), em.long()))
        }
        Facts::Electra(_, [first, second, last]) => {
            both(format!("Epilogue: {first:02X}{second:02X}{}", format!("{last:02X}").repeat(6)))
        }
        Facts::H10301(card) => both(format!("FC: {}\nCard: {}", card.facility, card.number)),
        Facts::Idteck(card) => both(format!("FC: {:08X}\nCard: {:08X}", card.mark, card.number)),
        Facts::Indala26(facts) => {
            let checks = card.checks();
            let sign = |is_right: Option<bool>| if is_right == Some(true) { '+' } else { '-' };
            let brief = format!("FC: {}\nCard: {}", facts.facility, facts.number);
            let checksum = checks.checksum.map(|check| check.found == check.right);
            (format!("{brief}\nParity: {}\nChecksum: {}", sign(checks.parity), sign(checksum)), brief)
        }
        Facts::IoProx(card) => (
            format!("FC: {}\nV: {}\nCard: {}", card.facility, card.version, card.number),
            format!("FC: {}, V: {}\nCard: {}", card.facility, card.version, card.number),
        ),
        Facts::Awid(card) => match (card.length, card.numbers()) {
            (26, Some(Numbers { facility: Some(facility), number })) => (
                format!("Format: 26\nFC: {facility}\nCard: {number}"),
                format!("Format: 26; FC: {facility}\nCard: {number}"),
            ),
            (length, _) => {
                (format!("Format: {length}\nData: {}", hex(data)), format!("Format: {length}\nData: Unknown"))
            }
        },
        Facts::FdxA(facts) => {
            let parity = if card.checks().parity == Some(true) { '+' } else { '-' };
            both(format!("ID: {}\nParity: {parity}", hex(&facts.id)))
        }
        Facts::FdxB(tag) => describe_animal(&tag, is_metric),
        Facts::HidProx(HidProx::Known(wiegand)) => {
            let digits = upstream_digits(data, wiegand);
            both(format!("{}-bit HID Proximity\nData: {digits}", wiegand.length()))
        }
        Facts::HidProx(HidProx::Unknown(bits)) => both(format!("Generic HID Proximity\nData: {bits:011X}")),
        Facts::HidExtended(_) => both("Type: Generic HID Extended\nData: Unknown".to_owned()),
        // Every card that is sent has 26 bits, whatever the first byte of a file says.
        Facts::Pyramid(_) if data[0] != 26 => both(format!("Format: {}\nData: Unknown", data[0])),
        Facts::Pyramid(card) => both(format!("Format: 26\nFC: {:03}; Card: {:05}", card.facility, card.number)),
        Facts::Viking(card) => both(format!("ID: {:08X}", card.number)),
        Facts::Jablotron(card) => both(format!("Card: {:X}", card.number())),
        Facts::Paradox(facts) => {
            let checksum = card.checks().checksum.expect("it has one");
            let warning = if checksum.found == checksum.right { "" } else { "\nCRC Mismatch, Invalid Card!" };
            let sums = format!("CRC: {}\nCalc CRC: {}", checksum.found, checksum.right);
            (
                format!("FC: {}\nCard: {}\n{sums}{warning}", facts.facility, facts.number),
                format!("FC: {}; Card: {}{warning}", facts.facility, facts.number),
            )
        }
        Facts::PacStanley(card) => both(format!("CIN: {:08X}", card.number)),
        Facts::Keri(card) => {
            let numbers = card.numbers();
            let id = format!("Internal ID: {}", card.id);
            (
                format!("{id}\nFC: {}\nCard: {}", numbers.facility, numbers.number),
                format!("{id}\nFC: {}; Card: {}", numbers.facility, numbers.number),
            )
        }
        Facts::Gallagher(card) => {
            let brief = format!("FC: {}\nCard: {}", card.facility, card.number);
            (format!("{brief}\nRegion: {}\nIssue Level: {}", card.region, card.issue), brief)
        }
        Facts::Nexwatch(card) => {
            let kind = match card.kind {
                Some(NexwatchKind::Quadrakey) => "Quadrakey",
                Some(NexwatchKind::Nexkey) => "Nexkey",
                Some(NexwatchKind::Honeywell) => "Honeywell",
                None => "Unknown",
            };
            let start = format!("ID: {}\nMode: {}", card.number, card.mode);
            (format!("{start}\nType: {kind}"), format!("{start}; Type: {kind}"))
        }
        Facts::RadioKey(RadioKey::Plain { number }) => both(format!("RKKTH Plaintext format\nCard number: {number}")),
        Facts::RadioKey(RadioKey::Door { length, facility, number, .. }) => {
            let length = match length {
                RadioKeyLength::Bits26 => 26,
                RadioKeyLength::Bits32 => 32,
            };
            both(format!("RKKT {length}-bit format\nFacility code: {facility}\nCard number: {number}"))
        }
        Facts::GProx2(card) => both(match card.numbers() {
            Some(Numbers { facility: Some(facility), number }) => format!(
                "FC: {facility} Card: {number} LEN: {}\nXOR: {} CRC: {} P: {:04X}",
                card.length, card.key, card.check, card.profile
            ),
            _ => "Read Error\n".to_owned(),
        }),
        Facts::Noralsy(card) => {
            let century = if card.is_before_2000() { 19 } else { 20 };
            both(format!("Card ID: {:07x}\nYear: {century}{:02x}", card.digits, card.year))
        }
        Facts::InstaFob(card) => (
            format!("InstaFob\nBlk[1]: {:08X}\nBlk[2]: {:08X}", card.mark, card.number),
            format!("Fob {:08X} {:08X}", card.mark, card.number),
        ),
    }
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

fn describe_animal(tag: &FdxB, is_metric: bool) -> (String, String) {
    let id = format!("ID: {:03}-{:012}", tag.country, tag.national);
    let temperature = match tag.temperature() {
        Some(temperature) if is_metric => hundredths(temperature.celsius()) + "C",
        Some(temperature) => hundredths(temperature.fahrenheit()) + "F",
        None => "---".to_owned(),
    };
    let animal = if tag.is_animal { "Yes" } else { "No" };
    let mut details = format!("{id}\nCountry Code: {}\nCountry: Unknown\n", tag.country);
    write!(details, "Temperature: {temperature}\nAnimal: {animal}\nBits: ").expect("a String takes everything");
    let (has_data, is_advanced) = (u8::from(tag.has_data), u8::from(tag.is_advanced));
    write!(details, "{has_data:X}-{is_advanced:X}-{:X}-{:X}-{:X}", tag.reserved, tag.user, tag.replacement)
        .expect("a String takes everything");
    (details, format!("{id}\nCountry: {} Unknown; Temp.: {temperature}", tag.country))
}

fn text(case: &Case, key: &str) -> Option<String> {
    case.find(key).map(|text| String::from_utf8(unquote(text)).expect("it is ASCII"))
}

#[test]
fn a_card_says_what_upstream_says_of_it() {
    for case in oxiflipper_golden::open("lfrfid/cards").cases() {
        let card = card(case.name());
        let (details, brief) = describe(&card, true);
        let recorded = text(case, "details").expect("every card has details");
        assert_eq!(details, recorded, "{}", case.name());
        assert_eq!(brief, text(case, "brief").unwrap_or(recorded), "{}", case.name());
        if let Some(recorded) = text(case, "details_imperial") {
            assert_eq!(describe(&card, false).0, recorded, "{}", case.name());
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

/// What a reader sees: the level, or for the cards that turn the phase of a wave of two cycles, that phase.
fn seen(card: &Card) -> impl Iterator<Item = Pulse> {
    let is_phase = card.protocol().demodulation() == Demodulation::Psk;
    let sent = card.encoder().flat_map(|pulse| (0..pulse.length() / CYCLE).map(move |_| pulse.level()));
    let mut levels = sent.step_by(if is_phase { 2 } else { 1 }).peekable();
    let step = if is_phase { 2 * CYCLE } else { CYCLE };
    std::iter::from_fn(move || {
        let level = levels.next()?;
        let mut length = step;
        while levels.next_if_eq(&level).is_some() {
            length += step;
        }
        Some(Pulse::new(level, length))
    })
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
        if card.as_heard().is_none() {
            // Upstream writes these too, and then reads them back until the person gives up.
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
