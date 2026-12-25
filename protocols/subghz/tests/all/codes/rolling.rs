// SPDX-License-Identifier: GPL-3.0-only

//! The rolling codes that have a cipher of their own.

use oxiflipper_subghz::{Action, Code, Extra, Fact, Key, PinKey, Press, Protocol, Secret, Switch, Switches};

use super::harness::{Tested, find, secret};
use crate::support::{hear, joined};

/// Upstream writes zero for what it cannot read.
fn serial(facts: &[Fact]) -> u64 {
    find(facts, |fact| if let Fact::Serial(serial) = *fact { Some(serial) } else { None }).unwrap_or(0)
}

fn button(facts: &[Fact]) -> u8 {
    find(facts, |fact| if let Fact::Button(button, _) = *fact { Some(button) } else { None }).unwrap_or(0)
}

fn action(facts: &[Fact]) -> Option<Action> {
    find(facts, |fact| if let Fact::Button(_, action) = *fact { action } else { None })
}

fn counter(facts: &[Fact]) -> u32 {
    find(facts, |fact| if let Fact::Counter(counter) = *fact { Some(counter) } else { None }).unwrap_or(0)
}

fn own_switches(facts: &[Fact]) -> Switches {
    find(facts, |fact| if let Fact::Switches(switches) = *fact { Some(switches) } else { None }).expect("it has some")
}

/// With a sign for on, middle, off, and where no switch can be.
fn signs(switches: Switches, [on, middle, off, none]: [char; 4]) -> String {
    let sign = |switch| match switches.position(switch) {
        Some(Switch::On) => on,
        Some(Switch::Middle) => middle,
        Some(Switch::Off) => off,
        None => none,
    };
    (0..switches.count).map(sign).collect()
}

/// As upstream writes a key that it has in two halves.
fn two_halves(key: u64) -> String {
    format!("{:X}{:08X}", key >> 32, key as u32)
}

fn alutech_at_4n(code: &Code, facts: &[Fact]) -> String {
    let Extra::Checksum(checksum) = code.extra() else { panic!("{code:?} has none") };
    format!(
        "Alutech AT-4N\r\nKey:0x{:016X}\nCRC:{checksum:02X}  {}bit\r\nSn:0x{:08X}  Btn:0x{:X}\r\nCnt:{:04X}\r\n",
        code.key(),
        code.bits(),
        serial(facts),
        button(facts),
        counter(facts),
    )
}

fn came_atomo(code: &Code, facts: &[Fact]) -> String {
    let held = find(facts, |fact| if let Fact::Held(held) = *fact { Some(held) } else { None });
    format!(
        "CAME Atomo {}b\r\nKey:{:016X}\r\nSn:0x{:08X}       Btn:{:X}\r\nCnt:{:04X}\r\nBtn_Cnt:0x{:02X}",
        code.bits(),
        !code.key() << 4,
        serial(facts),
        button(facts),
        counter(facts),
        held.expect("it has one"),
    )
}

fn came_twee(code: &Code, facts: &[Fact]) -> String {
    let dip = signs(own_switches(facts), ['1', '?', '0', '?']);
    format!("CAME TWEE 54b\r\nKey:0x{}\r\nBtn:{:X}\r\nDIP:{dip}\r\n", two_halves(code.key()), button(facts))
}

fn dickert_mahs(_code: &Code, facts: &[Fact]) -> String {
    const SIGNS: [char; 4] = ['+', '0', '-', '?'];
    let factory = find(facts, |fact| if let Fact::FactorySwitches(switches) = *fact { Some(switches) } else { None });
    let factory = signs(factory.expect("it has some"), SIGNS);
    format!("Dickert_MAHS\r\nUser-Dips:\t{}\r\nFac-Code:\t{factory}\r\n", signs(own_switches(facts), SIGNS))
}

fn kia(code: &Code, facts: &[Fact]) -> String {
    format!(
        "KIA Seed 61bit\r\nKey:{:016X}\r\nSn:{:07X} Btn:{:X}\r\nCntr:{:04X}\r\n",
        code.key(),
        serial(facts),
        button(facts),
        counter(facts),
    )
}

fn nice_flor_s(code: &Code, facts: &[Fact]) -> String {
    let first = match code.extra() {
        Extra::More(more) => format!("Nice One 72bit\r\nKey:{:013X}{more:X}\r\n", code.key()),
        _ => format!("Nice FloR-S 52bit\r\nKey:0x{:013X}\r\n", code.key()),
    };
    format!("{first}Sn:{:05X}\r\nCnt:{:04X} Btn:{:02X}\r\n", serial(facts), counter(facts), button(facts))
}

fn revers_rb2(code: &Code, facts: &[Fact]) -> String {
    format!("Revers_RB2 64b\r\nKey:{}\r\nSn:0x{:08X} \r\n", two_halves(code.key()), serial(facts))
}

fn security_plus_1(code: &Code, facts: &[Fact]) -> String {
    let identity = find(facts, |fact| if let Fact::Identity(identity) = *fact { Some(identity) } else { None });
    let [id0, id1] = identity.expect("it has one");
    let more = |fact: &Fact| match fact {
        Fact::Button(_, Some(Action::Left)) => " Btn:left".to_owned(),
        Fact::Button(_, Some(Action::Middle)) => " Btn:middle".to_owned(),
        Fact::Button(_, Some(Action::Right)) => " Btn:right".to_owned(),
        Fact::Pin(pin) => format!(" pin:{pin}"),
        Fact::PinKey(PinKey::Enter) => " pin:enter".to_owned(),
        Fact::PinKey(PinKey::Hash) => " #".to_owned(),
        Fact::PinKey(PinKey::Star) => " *".to_owned(),
        _ => String::new(),
    };
    format!(
        "Security+ 1.0 42b\r\nKey:{}\r\nid1:{id1} id0:{id0}{}\r\nSn:0x{:08X}\r\nCnt:{:08X} SwID:0x{:X}\r\n",
        two_halves(code.key()),
        facts.iter().map(more).collect::<String>(),
        serial(facts),
        counter(facts),
        button(facts),
    )
}

fn security_plus_2(code: &Code, facts: &[Fact]) -> String {
    let Extra::FirstHalf(first) = code.extra() else { panic!("{code:?} has none") };
    format!(
        "Security+ 2.0 62b\r\nPk1:0x{}\r\nPk2:0x{}\r\nSn:0x{:08X}  Btn:0x{:X}\r\nCnt:{:07X}\r\n",
        two_halves(*first),
        two_halves(code.key()),
        serial(facts),
        button(facts),
        counter(facts),
    )
}

/// What Somfy's remotes have in common after the key.
fn somfy(facts: &[Fact]) -> String {
    let button = match (action(facts), button(facts)) {
        (Some(Action::Program), _) => "Prog".to_owned(),
        (Some(Action::Key(key)), _) => format!("Key_{key}"),
        (Some(Action::My), _) => "My".to_owned(),
        (Some(Action::Up), _) => "Up".to_owned(),
        (Some(Action::MyUp), _) => "My+Up".to_owned(),
        (Some(Action::Down), _) => "Down".to_owned(),
        (Some(Action::MyDown), _) => "My+Down".to_owned(),
        (Some(Action::UpDown), _) => "Up+Down".to_owned(),
        (Some(Action::SunWind), _) => "Sun+Flag".to_owned(),
        (Some(Action::Wind), _) => "Flag".to_owned(),
        (_, 0) => "Unknown".to_owned(),
        (_, button) => format!("0x{button:02X}"),
    };
    format!("Sn:0x{:06X} \r\nCnt:{:04X}\r\nBtn:{button}\r\n", serial(facts), counter(facts))
}

fn somfy_telis(code: &Code, facts: &[Fact]) -> String {
    format!("Somfy Telis 56b\r\nKey:0x{}\r\n{}", two_halves(code.key()), somfy(facts))
}

fn somfy_keytis(code: &Code, facts: &[Fact]) -> String {
    let Extra::Held(held) = code.extra() else { panic!("{code:?} has none") };
    format!("Somfy Keytis 80b\r\n{}{held:06X}\r\n{}", two_halves(code.key()), somfy(facts))
}

#[test]
fn alutech_at_4n_is_as_upstream_has_it() {
    Tested { protocol: Protocol::AlutechAt4n, text: alutech_at_4n, better: &[] }.check();
}

#[test]
fn came_atomo_is_as_upstream_has_it() {
    Tested { protocol: Protocol::CameAtomo, text: came_atomo, better: &[] }.check();
}

#[test]
fn came_twee_is_as_upstream_has_it() {
    Tested { protocol: Protocol::CameTwee, text: came_twee, better: &[] }.check();
}

#[test]
fn dickert_mahs_is_as_upstream_has_it() {
    Tested { protocol: Protocol::DickertMahs, text: dickert_mahs, better: &[] }.check();
}

#[test]
fn kia_is_as_upstream_has_it() {
    Tested { protocol: Protocol::Kia, text: kia, better: &[] }.check();
}

#[test]
fn nice_flor_s_is_as_upstream_has_it() {
    Tested { protocol: Protocol::NiceFlorS, text: nice_flor_s, better: &[] }.check();
}

#[test]
fn revers_rb2_is_as_upstream_has_it() {
    Tested { protocol: Protocol::ReversRb2, text: revers_rb2, better: &[] }.check();
}

#[test]
fn security_plus_1_is_as_upstream_has_it() {
    Tested { protocol: Protocol::SecurityPlus1, text: security_plus_1, better: &[] }.check();
}

#[test]
fn security_plus_2_is_as_upstream_has_it() {
    Tested { protocol: Protocol::SecurityPlus2, text: security_plus_2, better: &[] }.check();
}

#[test]
fn somfy_keytis_is_as_upstream_has_it() {
    Tested { protocol: Protocol::SomfyKeytis, text: somfy_keytis, better: &[] }.check();
}

#[test]
fn somfy_telis_is_as_upstream_has_it() {
    Tested { protocol: Protocol::SomfyTelis, text: somfy_telis, better: &[] }.check();
}

/// These send other bits in each code of a press, and a history that has a line for each of them would only have one
/// remote in it.
#[test]
fn all_that_a_press_sends_is_one_code() {
    let codes = [
        Code::new(Protocol::CameTwee, 54, 0x003F_FF72_E0E0_E0EE),
        Code::new(Protocol::CameAtomo, 62, 0x1234_5678_9ABC_DEF0),
        Code::new(Protocol::NiceFlorS, 52, 0x2_8E12_3456_789A),
        Code::new(Protocol::NiceFlorS, 72, 0x2_8E12_3456_789A).map(|code| code.with(Extra::More(0))),
    ];
    for code in codes {
        let (code, secret) = secret(&code.expect("it has these bits"));
        let press = |code: &Code, secret: &Secret| code.press(&Press::of(Key::Ok), secret).expect("it can be sent");
        let first = press(&code, &secret);
        let heard = hear(joined(first.sender));
        assert!(heard.len() > 1 && heard[0] != heard[1], "{heard:?}");
        assert!(heard.iter().all(|code| code.is_same(&heard[0])), "{heard:?}");
        // This one says the same each time.
        if code.protocol() != Protocol::CameTwee {
            let next = hear(joined(press(&first.kept, &secret).sender));
            assert!(!next[0].is_same(&heard[0]), "{code:?}");
        }
    }
}
