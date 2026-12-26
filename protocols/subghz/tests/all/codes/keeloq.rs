// SPDX-License-Identifier: GPL-3.0-only

//! KeeLoq, the protocols that are built on its cipher, and other long codes.

use oxiflipper_subghz::{
    Code, Extra, Fact, Key, Learning, MakerKey, Model, Name, New, Owner, Press, Protocol, Refused, Remote, Search,
    Secret, Signal, Step,
};

use super::harness::{Tested, find};
use crate::support::{START, codes, hear, joined, open, press};

fn serial(facts: &[Fact]) -> Option<u64> {
    find(facts, |fact| if let Fact::Serial(serial) = *fact { Some(serial.get()) } else { None })
}

fn button(facts: &[Fact]) -> Option<u8> {
    find(facts, |fact| if let Fact::Button(button, _) = *fact { Some(button) } else { None })
}

fn counter(facts: &[Fact]) -> Option<u32> {
    find(facts, |fact| if let Fact::Counter(counter) = *fact { Some(counter) } else { None })
}

fn seed(facts: &[Fact]) -> Option<u32> {
    find(facts, |fact| if let Fact::Seed(seed) = *fact { seed } else { None })
}

fn maker(code: &Code, facts: &[Fact]) -> String {
    assert!(facts.contains(&Fact::Maker));
    code.known_maker().map_or("Unknown".to_owned(), |maker| maker.as_str().to_owned())
}

/// The part that stays the same, and the one that does not.
fn halves(facts: &[Fact]) -> (u32, u32) {
    let fixed = find(facts, |fact| if let Fact::Fixed(fixed) = *fact { Some(fixed) } else { None });
    let hopping = find(facts, |fact| if let Fact::Hopping(hopping) = *fact { Some(hopping) } else { None });
    (fixed.expect("it has one"), hopping.expect("it has one"))
}

fn keeloq(code: &Code, facts: &[Fact]) -> String {
    let (fixed, hopping) = halves(facts);
    format!(
        "KeeLoq {}bit\r\nKey:{:016X}\r\nFix:0x{fixed:08X}    Cnt:{}\r\nHop:0x{hopping:08X}    Btn:{:X}\r\nMF:{}{}",
        code.bits(),
        code.key(),
        counter(facts).map_or("????".to_owned(), |counter| format!("{counter:04X}")),
        button(facts).expect("it has one"),
        maker(code, facts),
        seed(facts).map_or(String::new(), |seed| format!(" Sd:{seed:08X}")),
    )
}

fn star_line(code: &Code, facts: &[Fact]) -> String {
    let (fixed, hopping) = halves(facts);
    format!(
        "Star Line {}bit\r\nKey:{:016X}\r\nFix:0x{fixed:08X}    Cnt:{:04X}\r\nHop:0x{hopping:08X}    Btn:{:02X}\r\nMF:{}\r\n",
        code.bits(),
        code.key(),
        // Upstream says 0 when it does not know.
        counter(facts).unwrap_or(0),
        button(facts).expect("it has one"),
        maker(code, facts),
    )
}

fn faac_slh(code: &Code, facts: &[Fact]) -> String {
    let (seed, counter) = (seed(facts), counter(facts));
    if facts.contains(&Fact::Programming) {
        let (seed, counter) = (seed.expect("it says one"), counter.expect("it says one"));
        return format!(
            "Faac SLH 64bit\r\nMaster Remote Prog Mode\r\nKe:{:X}\r\nKd:520F{seed:08X}{counter:02X}00\r\nSeed:{seed:08X} mCnt:{counter:02X}",
            code.key(),
        );
    }
    let (fixed, hopping) = halves(facts);
    format!(
        "Faac SLH 64bit\r\nKey:{:X}{:08X}\r\nFix:{fixed:08X}{}\r\nHop:{hopping:08X}    Btn:{:X}\r\nSn:{:07X} Sd:{}",
        code.key() >> 32,
        code.key() as u32,
        counter.map_or(String::new(), |counter| format!("    Cnt:{counter:05X}")),
        button(facts).expect("it has one"),
        serial(facts).expect("it has one"),
        seed.map_or("Unknown".to_owned(), |seed| format!("{seed:08X}")),
    )
}

fn king_gates(code: &Code, facts: &[Fact]) -> String {
    let Extra::Rest(rest) = code.extra() else { panic!("it has a second part") };
    let counter = counter(facts);
    // Upstream says who sent it only when it has the key, although that part is not encrypted.
    let if_known = |number: Option<u64>| counter.and(number).unwrap_or(0);
    format!(
        "KingGates Stylo4k\r\nKey:0x{:X}{rest:07X}  {}bit\r\nSn:0x{:08X}  Btn:0x{:01X}\r\nCnt:{:04X}\r\n",
        code.key(),
        code.bits(),
        if_known(serial(facts)),
        if_known(button(facts).map(u64::from)),
        counter.unwrap_or(0),
    )
}

fn phoenix(code: &Code, facts: &[Fact]) -> String {
    format!(
        "V2 Phoenix {}bit\r\nKey:{:05X}{:08X}\r\nSn:0x{:07X} \r\nCnt:{:04X}\r\nBtn:{:X}\r\n",
        code.bits(),
        code.key() >> 32,
        code.key() as u32,
        serial(facts).expect("it has one"),
        counter(facts).expect("it has one"),
        button(facts).expect("it has one"),
    )
}

fn scher_khan(code: &Code, facts: &[Fact]) -> String {
    let model = find(facts, |fact| if let Fact::Model(model) = *fact { Some(model) } else { None });
    let model = match model {
        Some(Model::MagicCodeStatic) => "MAGIC CODE, Static",
        Some(Model::MagicCodeDynamic) => "MAGIC CODE, Dynamic",
        Some(Model::MagicCodePro) => "MAGIC CODE PRO/PRO2",
        Some(Model::MagicCodeResponse) => "MAGIC CODE, Response",
        Some(Model::MagicCodeProResponse) => "MAGIC CODE PRO,\n Response",
        Some(Model::MagicarResponse) => "MAGICAR, Response",
        _ => "Unknown",
    };
    format!(
        "Scher-Khan {}bit\r\nKey:0x{:X}{:08X}\r\nSn:{:07X} Btn:{:X}\r\nCntr:{:04X}\r\nPt: {model}\r\n",
        code.bits(),
        code.key() >> 32,
        code.key() as u32,
        serial(facts).unwrap_or(0),
        button(facts).unwrap_or(0),
        counter(facts).unwrap_or(0),
    )
}

fn hormann_bisecur(code: &Code, facts: &[Fact]) -> String {
    let Extra::Long(rest) = code.extra() else { panic!("it has 22 bytes") };
    let bytes = [&code.key().to_be_bytes()[..], rest].concat();
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02X}")).collect::<String>();
    let sum = find(facts, |fact| if let Fact::Checksum(sum, is_right) = *fact { Some((sum, is_right)) } else { None });
    let kind = find(facts, |fact| if let Fact::Kind(kind) = *fact { Some(kind) } else { None });
    let (sum, is_right) = sum.expect("it has one");
    format!(
        "Hormann BiSecur\r\n{}bit CRC:0x{sum:02X} {}\r\nType:0x{:02X} Sn:0x{:08X}\r\nKey:{}\r\nKey:{}\r\n",
        code.bits(),
        // Upstream calls it wrong when it does not know how to check it.
        if is_right == Some(true) { "OK" } else { "WRONG" },
        kind.expect("it has one"),
        serial(facts).expect("it has one"),
        hex(&bytes[5..13]),
        hex(&bytes[13..21]),
    )
}

const KEELOQ: Tested = Tested {
    protocol: Protocol::KeeLoq,
    text: keeloq,
    better: &[
        // Upstream hears these two ways to learn and cannot send them. It says the code that it heard once more.
        "KeeLoq of Test_Serial_2",
        "KeeLoq of Test_Serial_3",
        // It finds this key when it turns its bytes around, and forgets that when it sends.
        "KeeLoq of Test_Any that learns as 1, with the key backwards",
    ],
};

const FAAC_SLH: Tested = Tested {
    protocol: Protocol::FaacSlh,
    text: faac_slh,
    // To count back, upstream goes to 0 and close to the last number in turns, and a receiver would follow it there.
    better: &[
        "step -1", "step -2", "step -3", "step -4", "step -5", "step -10", "step -50", "up -1", "up -2", "up -3",
        "up -4", "up -5", "up -10", "up -50",
    ],
};

#[test]
fn keeloq_is_as_upstream_has_it() {
    KEELOQ.check();
}

#[test]
fn faac_slh_is_as_upstream_has_it() {
    FAAC_SLH.check();
}

#[test]
fn star_line_is_as_upstream_has_it() {
    Tested { protocol: Protocol::StarLine, text: star_line, better: &[] }.check();
}

#[test]
fn king_gates_stylo_4k_is_as_upstream_has_it() {
    Tested { protocol: Protocol::KingGatesStylo4k, text: king_gates, better: &[] }.check();
}

#[test]
fn phoenix_v2_is_as_upstream_has_it() {
    Tested { protocol: Protocol::PhoenixV2, text: phoenix, better: &[] }.check();
}

#[test]
fn scher_khan_is_as_upstream_has_it() {
    Tested { protocol: Protocol::ScherKhan, text: scher_khan, better: &[] }.check();
}

#[test]
fn hormann_bisecur_is_as_upstream_has_it() {
    Tested { protocol: Protocol::HormannBiSecur, text: hormann_bisecur, better: &[] }.check();
}

/// A remote says its code again and again, and upstream misses the one after a break.
#[test]
fn a_code_of_bisecur_that_breaks_off_does_not_cost_the_next() {
    let file =
        "Protocol: Hormann BiSecur\nBit: 176\nKey: 50 1C 84 A5 5B 24 54 0D E5 44 C0 70 69 73 7F 2C 7E B3 43 18 BB 1C\n";
    let Signal::Code(code) = open(&format!("{START}{file}")).expect("it is good").signal else {
        panic!("it has a code")
    };
    let round = joined(press(&code, &Press::of(Key::Ok), &Secret::None).expect("it can be sent").said);
    for broken in (0..round.len()).step_by(2) {
        assert_eq!(hear(round[..broken].iter().chain(&round).copied()), [code], "after {broken} pulses");
    }
}

/// The key can be missing on this card, or nobody has it.
#[test]
fn without_the_key_of_its_maker_a_code_is_only_said_again() {
    let code = Code::new(Protocol::KeeLoq, 64, 0x0123_4567_89AB_CDEF).expect("it has 64 bits");
    let sending = press(&code, &Press::of(Key::Ok), &Secret::None).expect("it can be sent");
    assert_eq!((sending.sent, sending.kept), (code, code));
    assert_eq!(hear(sending.said).first().map(Code::key), Some(code.key()));
    assert_eq!(press(&code, &Press::of(Key::Up), &Secret::None).err(), Some(Refused::NoMaker));
}

/// No key has such a name, so another one that seems to fit is not the right one. The code is still good.
#[test]
fn a_remote_whose_maker_has_too_long_a_name_opens_without_one() {
    let name = "A".repeat(Name::LONGEST + 1);
    let file = format!("{START}Protocol: KeeLoq\nBit: 64\nKey: 01 23 45 67 89 AB CD EF\nManufacture: {name}\n");
    let Signal::Code(code) = open(&file).expect("it is good").signal else { panic!("it has a code") };
    assert_eq!((code.key(), code.maker().name), (0x0123_4567_89AB_CDEF, Some(Name::UNKNOWN)));
}

fn faac_remote(counter: u32) -> (MakerKey, New) {
    let name = Name::new("Test_Mine").expect("it is short");
    let remote = Remote { serial: 0x123_4567, button: 5, counter: Some(counter) };
    let new = New { protocol: Protocol::FaacSlh, bits: 64, remote, seed: Some(0xCAFE_F00D) };
    (MakerKey { name, learning: Learning::Faac, key: 0x0102_0304_0506_0708 }, new)
}

/// A person holds the master remote to the Flipper once, and then every other remote of that gate can be read.
#[test]
fn a_master_remote_of_faac_says_the_seed_of_the_others() {
    let (maker, new) = faac_remote(0x2A41);
    let secret = Secret::Maker(Owner::of(&maker).expect("the key says how it is used"));
    let code = codes().create(&new, &secret).expect("it can be made");
    // A code is over with the header of the next one.
    let hear = |key| {
        let said = press(&code, &Press::of(key), &secret).expect("it can be sent").said;
        hear(said.clone().chain(said))[0]
    };

    let mut told = None;
    codes().facts(&hear(Key::Up), &Secret::None, &mut |fact| {
        if let Fact::Seed(seed) = fact {
            told = seed;
        }
    });
    assert_eq!(told, new.seed);

    let read = |seed| {
        let codes = codes();
        let mut search = Search::new(&*codes, &hear(Key::Ok).with(Extra::Seed(seed)));
        search.offer(&*codes, &maker);
        let (code, secret) = search.finish(&*codes);
        let counter = codes.remote(&code, &secret).and_then(|remote| remote.counter);
        (counter, press(&code, &Press::of(Key::Up), &secret).err())
    };
    assert_eq!(read(told), (Some(0x2A42), None));
    assert_eq!(read(None), (None, Some(Refused::NoSeed)));
    // Somebody typed another one.
    assert_eq!(read(Some(0xCAFE_F00E)), (None, Some(Refused::NoMaker)));
}

#[test]
fn a_remote_of_faac_counts_back_as_far_as_a_person_chose() {
    let (maker, new) = faac_remote(0x12);
    let secret = Secret::Maker(Owner::of(&maker).expect("the key says how it is used"));
    let back = Press { step: Step::By(-10), ..Press::of(Key::Ok) };
    let mut code = codes().create(&new, &secret).expect("it can be made");
    let counters = [(); 3].map(|()| {
        code = press(&code, &back, &secret).expect("it can be sent").kept;
        codes().remote(&code, &secret).and_then(|remote| remote.counter)
    });
    assert_eq!(counters, [Some(8), Some(0), Some(0)]);
}
