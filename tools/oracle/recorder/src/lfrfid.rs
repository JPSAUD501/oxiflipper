// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;

use oxiflipper_golden::{Case, pack_pulses, quote};
use oxiflipper_oracle::Oracle;
use serde::Deserialize;

use crate::{Book, bytes, merge, read, words};

const TESTS: &str = "applications/debug/unit_tests/tests/lfrfid/lfrfid_protocols.c";

/// One cycle of the reader's field, in microseconds.
const CYCLE: i32 = 8;

/// The protocols that change their frequency, and how many cycles one round of the card takes.
const FSK: [(&str, u32); 8] = [
    ("H10301", 96 * 50),
    ("IoProxXSF", 64 * 64),
    ("AWID", 96 * 50),
    ("FDX-A", 96 * 50),
    ("HIDProx", 96 * 50),
    ("HIDExt", 192 * 50),
    ("Pyramid", 128 * 50),
    ("Paradox", 96 * 50),
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
struct Card {
    protocol: String,
    data: String,
}

#[derive(Deserialize)]
struct Heard {
    cards: Vec<Card>,
}

#[derive(Deserialize)]
struct Encoded {
    cycles: Vec<i32>,
}

#[derive(Deserialize)]
struct Protocols {
    protocols: Vec<Protocol>,
}

#[derive(Deserialize)]
struct Protocol {
    protocol: String,
    manufacturer: String,
    bytes: usize,
    ask: bool,
    psk: bool,
    rereads: u32,
}

#[derive(Deserialize)]
struct Shown {
    uid: String,
    details: String,
    brief: String,
}

#[derive(Deserialize)]
struct Written {
    t5577: Option<Vec<u32>>,
    em4305: Option<Vec<u32>>,
    em4305_mask: Option<u32>,
    card: Card,
}

#[derive(Deserialize)]
struct Loaded {
    card: Option<Card>,
    saved: Option<String>,
}

impl fmt::Display for Card {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.protocol.replace(' ', "_"), self.data)
    }
}

impl Card {
    /// How a question names it.
    fn question(&self) -> String {
        format!("\"{}\" {}", self.protocol, self.data)
    }
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let protocols: Protocols = oracle.ask("lfrfid protocols").expect("the table has no troubles");
    let mut table = Vec::new();
    for protocol in &protocols.protocols {
        let mut case = Case::new(&protocol.protocol);
        case.add("manufacturer", &protocol.manufacturer);
        case.add("bytes", protocol.bytes);
        case.add("ask", protocol.ask);
        case.add("psk", protocol.psk);
        case.add("rereads", protocol.rereads);
        table.push(case);
    }
    book.write("lfrfid/protocols", table);

    check_the_shim(oracle);
    book.write("lfrfid/cards", cards(oracle, &protocols.protocols));
    book.write("lfrfid/decode", decode(oracle, &protocols.protocols));
    book.write("lfrfid/files", files(oracle));
}

/// Momentum's own tests have the rounds of five cards. When ours differ, the shim is wrong.
fn check_the_shim(oracle: &mut Oracle) {
    let source = read(&oracle.momentum(TESTS));
    for (protocol, array, data) in [
        ("EM4100", "em_test_timings", "5800856402"),
        ("H10301", "hid10301_test_timings", "8D48A8"),
        ("IoProxXSF", "ioprox_xsf_test_timings", "65010539"),
        ("Indala26", "indala26_test_timings", "3B7364A8"),
        ("FDX-B", "fdxb_test_timings", "448823F25A6F0001000000"),
    ] {
        let numbers = source
            .split_once(&format!(" {array}["))
            .and_then(|(_, rest)| rest.split_once('{'))
            .and_then(|(_, rest)| rest.split_once('}'))
            .unwrap_or_else(|| panic!("the tests have no {array}"))
            .0;
        let expected = merge(numbers.split(',').filter_map(|number| number.trim().parse().ok()).collect());
        let card = Card { protocol: protocol.to_owned(), data: data.to_owned() };
        let sent = sent(oracle, &card, expected.len() + 1).expect("a card of the tests can be sent");
        // The last pulse can be cut short on either side.
        if sent[..expected.len() - 1] != expected[..expected.len() - 1] {
            oracle.note(format!("{card} is not sent as Momentum's tests say"));
        }
    }
}

/// What a card sends, in cycles.
fn sent(oracle: &mut Oracle, card: &Card, pulses: usize) -> Option<Vec<i32>> {
    let encoded: Encoded = oracle.ask(&format!("lfrfid encode {} {}", card.question(), pulses * 3)).ok()?;
    Some(encoded.cycles)
}

/// What a card sends in one round.
enum Round {
    /// It sends this again and again.
    Same(Vec<i32>),
    /// Every bit once. The oscillator is somewhere else when the next round starts, so that one differs a little.
    First(Vec<i32>),
}

impl Round {
    fn pulses(&self) -> &[i32] {
        match self {
            Self::Same(pulses) | Self::First(pulses) => pulses,
        }
    }
}

fn round_of(protocol: &Protocol, pulses: &[i32]) -> Option<Round> {
    if let Some((_, cycles)) = FSK.iter().find(|(name, _)| *name == protocol.protocol) {
        let mut passed = 0;
        let count = pulses.iter().take_while(|pulse| {
            let before = passed;
            passed += pulse.unsigned_abs();
            before < *cycles
        });
        return Some(Round::First(pulses[..count.count().next_multiple_of(2)].to_vec()));
    }
    // The first and the last can be shorter, because the start and the end cut them.
    let whole = &pulses[1..pulses.len() - 1];
    let size = (2..whole.len() / 2)
        .step_by(2)
        .find(|size| whole.iter().zip(&whole[*size..]).all(|(one, next)| one == next))?;
    Some(Round::Same(pulses[size..2 * size].to_vec()))
}

/// Enough pulses for some rounds of any card.
const PULSES: usize = 10_000;

/// What a reader sees of a card, in microseconds: the level itself, or for a card that turns the phase, the phase.
/// That one is computed from what the card sends, because Momentum has no recorded one.
fn seen(protocol: &Protocol, sent: &[i32]) -> Vec<i32> {
    if protocol.ask {
        return sent.iter().map(|cycles| cycles * CYCLE).collect();
    }
    let levels: Vec<i32> =
        sent.iter().flat_map(|cycles| std::iter::repeat_n(cycles.signum(), cycles.unsigned_abs() as usize)).collect();
    merge(levels.iter().step_by(2).map(|level| level * 2 * CYCLE).collect())
}

/// One round as a reader sees it.
fn round_seen(oracle: &mut Oracle, protocol: &Protocol, card: &Card) -> Option<Vec<i32>> {
    let sent = sent(oracle, card, PULSES)?;
    if protocol.ask {
        round_of(protocol, &sent).map(|round| seen(protocol, round.pulses()))
    } else {
        round_of(protocol, &seen(protocol, &sent)).map(|round| round.pulses().to_vec())
    }
}

fn hear(oracle: &mut Oracle, protocol: &Protocol, pulses: &[i32]) -> Option<Vec<Card>> {
    let demodulation = if protocol.ask { "ASK" } else { "PSK" };
    oracle.ask(&format!("lfrfid decode {demodulation} {}", words(pulses))).ok().map(|heard: Heard| heard.cards)
}

/// Data that moves every bit, and first some that adds up for the protocols that check it.
fn data(protocol: &Protocol) -> Vec<String> {
    const PATTERNS: [&str; 6] = [
        "5800856402FC31EA7D90B6431C2E5F08A1D76B94",
        "8D48A81B5E03F72C96E1407ADB3582CF6E19B054",
        "C3A51E7294D80B6F3517E9428CFD60A1B25E7409",
        "0123456789ABCDEF0123456789ABCDEF01234567",
        "0000000000000000000000000000000000000000",
        "FFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFFF",
    ];
    // From the comments and the tests of each protocol in upstream, and the parities worked out by hand for the others.
    let good: &[&str] = match protocol.protocol.as_str() {
        "AWID" => &["1ABA80474000000000", "25C3A51E7294D80B40", "32580085640200FC00"],
        "GProxII" => &["F812D7A12048120481204012", "F85A5225A1685A04A4AF284A"],
        "IoProxXSF" => &["65010539", "0100FF80", "0101FFF0"],
        "Noralsy" => &["BB0214FF0110002233070000"],
        "Indala26" => &["3B7364A8"],
        "Pyramid" => &["1A008564", "1AA51E72", "1A2F0001", "1A0103E8"],
        "Radio Key" => &["001B1F310F60", "02652DAB16E0", "00002B1D044A"],
        "FDX-B" => &["448823F25A6F0001000000"],
        _ => &[],
    };
    let patterns = PATTERNS.iter().map(|pattern| &pattern[..2 * protocol.bytes]);
    good.iter().copied().chain(patterns).map(str::to_owned).collect()
}

fn cards(oracle: &mut Oracle, protocols: &[Protocol]) -> Vec<Case> {
    let hex = |words: &[u32]| words.iter().map(|word| format!("{word:08X}")).collect::<Vec<_>>().join(" ");
    let mut cases = Vec::new();
    for protocol in protocols {
        for data in data(protocol) {
            let card = Card { protocol: protocol.protocol.clone(), data };
            let mut case = Case::new(card.to_string());

            if let Some(sent) = sent(oracle, &card, PULSES) {
                match round_of(protocol, &sent) {
                    Some(Round::Same(round)) => case.add("round", pack_pulses(&round)),
                    Some(Round::First(round)) => case.add("first_round", pack_pulses(&round)),
                    None => oracle.note(format!("{card} never sends the same round twice")),
                }
                let mut heard = hear(oracle, protocol, &seen(protocol, &sent)).unwrap_or_default();
                heard.dedup();
                if heard != [card.clone()] {
                    if heard.is_empty() {
                        case.add("heard", "nothing");
                    }
                    for other in heard.iter().take(3) {
                        case.add("heard", other);
                    }
                }
            }

            if let Ok(shown) = oracle.ask::<Shown>(&format!("lfrfid show {}", card.question())) {
                if !shown.uid.is_empty() {
                    case.add("uid", quote(&bytes(&shown.uid)));
                }
                case.add("details", quote(&bytes(&shown.details)));
                if shown.brief != shown.details {
                    case.add("brief", quote(&bytes(&shown.brief)));
                }
                let imperial = oracle.ask::<Shown>(&format!("lfrfid show {} imperial", card.question()));
                if let Some(imperial) = imperial.ok().filter(|imperial| imperial.details != shown.details) {
                    case.add("details_imperial", quote(&bytes(&imperial.details)));
                }
            }

            if let Ok(written) = oracle.ask::<Written>(&format!("lfrfid write {}", card.question())) {
                if let Some(blocks) = written.t5577 {
                    case.add("t5577", hex(&blocks));
                }
                if let (Some(words), Some(mask)) = (written.em4305, written.em4305_mask) {
                    let written: Vec<String> = (0..words.len())
                        .filter(|i| mask >> i & 1 == 1)
                        .map(|i| format!("{i}={:08X}", words[i]))
                        .collect();
                    case.add("em4305", written.join(" "));
                }
                if written.card != card {
                    case.add("corrected", written.card);
                }
            }
            cases.push(case);
        }
    }
    cases
}

fn decode(oracle: &mut Oracle, protocols: &[Protocol]) -> Vec<Case> {
    const ROUNDS: usize = 5;
    let mut cases = Vec::new();
    for protocol in protocols {
        // Of the made-up cards, the first that is heard. Some protocols refuse most data, because it does not add up.
        let found = data(protocol).into_iter().find_map(|data| {
            let card = Card { protocol: protocol.protocol.clone(), data };
            let round = round_seen(oracle, protocol, &card)?;
            let heard = hear(oracle, protocol, &round.repeat(ROUNDS))?;
            heard.iter().any(|heard| heard.protocol == card.protocol).then_some((card, round))
        });
        let Some((card, round)) = found else {
            oracle.note(format!("{} is never heard", protocol.protocol));
            continue;
        };

        let mut signals = vec![(card.to_string(), round.clone())];
        for percent in [85, 92, 96, 104, 108, 115] {
            signals.push((
                format!("{card} at {percent} percent"),
                round.iter().map(|pulse| pulse * percent / 100).collect(),
            ));
        }
        for skew in [-48, -24, 24, 48] {
            let pulses: Vec<i32> = round.iter().map(|pulse| pulse + skew).collect();
            if pulses.iter().zip(&round).all(|(now, before)| now.signum() == before.signum()) {
                signals.push((format!("{card} with highs {skew:+}"), pulses));
            }
        }
        for (name, pulses) in signals {
            let Some(heard) = hear(oracle, protocol, &pulses.repeat(ROUNDS)) else { continue };
            let mut case = Case::new(name);
            case.add("demodulation", if protocol.ask { "ASK" } else { "PSK" });
            case.add("rounds", ROUNDS);
            case.add("pulses", pack_pulses(&pulses));
            for card in heard {
                case.add("heard", card);
            }
            cases.push(case);
        }
    }
    cases
}

fn files(oracle: &mut Oracle) -> Vec<Case> {
    let file = |kind: &str, data: &str| {
        format!("Filetype: Flipper RFID key\nVersion: 1\nKey type: {kind}\nData: {data}\n").into_bytes()
    };
    let good = "Filetype: Flipper RFID key\nVersion: 1\n# Key type can be EM4100, H10301 or I40134\nKey type: EM4100\n\
        # Data size for EM4100 is 5, for H10301 is 3, for I40134 is 3\nData: 01 23 45 67 89\n";
    let texts: [(&str, Vec<u8>); 12] = [
        ("with comments, as old firmware wrote it", good.into()),
        ("a name with a space", file("Radio Key", "00 01 02 03 04 05")),
        ("the old name of Indala26", file("I40134", "0A 12 34")),
        ("the old name of Indala26, with other parities", file("I40134", "FF 00 01")),
        ("a type that nobody knows", file("EM5000", "01 02 03 04 05")),
        ("a type in lower case", file("em4100", "01 02 03 04 05")),
        ("too little data", file("EM4100", "01 02 03 04")),
        ("too much data", file("EM4100", "01 02 03 04 05 06")),
        ("another version", good.replace("Version: 1", "Version: 2").into()),
        ("another type of file", good.replace("Flipper RFID key", "Flipper iButton key").into()),
        ("the data before the type", {
            "Filetype: Flipper RFID key\nVersion: 1\nData: 01 02 03 04 05\nKey type: EM4100\n".into()
        }),
        ("an empty file", Vec::new()),
    ];
    let mut cases = Vec::new();
    for (name, text) in texts {
        let Ok(loaded) = oracle.ask::<Loaded>(&format!("lfrfid file {}", quote(&text))) else { continue };
        let mut case = Case::new(name);
        case.add("file", quote(&text));
        match loaded.card {
            Some(card) => case.add("card", card),
            None => case.add("card", "none"),
        }
        if let Some(saved) = loaded.saved {
            case.add("saved", quote(&bytes(&saved)));
        }
        cases.push(case);
    }
    cases
}
