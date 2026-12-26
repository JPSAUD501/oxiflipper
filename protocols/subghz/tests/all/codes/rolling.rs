// SPDX-License-Identifier: GPL-3.0-only

//! The rolling codes that have a cipher of their own.

use oxiflipper_signal::Pulse;
use oxiflipper_subghz::{
    Action, Code, Extra, Fact, Key, New, PinKey, Press, Protocol, Refused, Remote, Secret, Step, Switch, Switches,
};

use super::harness::{Tested, find, secret};
use crate::support::{codes, hear, joined, press, say};

/// Upstream writes zero for what it cannot read.
fn serial(facts: &[Fact]) -> u64 {
    find(facts, |fact| if let Fact::Serial(serial) = *fact { Some(serial.get()) } else { None }).unwrap_or(0)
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
    let tested = Tested { protocol: Protocol::CameTwee, text: came_twee, better: &[] };
    tested.check();
    tested.makes_what_is_added_by_hand();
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
    let tested = Tested { protocol: Protocol::ReversRb2, text: revers_rb2, better: &[] };
    tested.check();
    tested.makes_what_is_added_by_hand();
}

#[test]
fn security_plus_1_is_as_upstream_has_it() {
    // In each of these upstream comes to an odd counter that does not fit in the code, such as E6A38BCF, and sends another
    // one. We go on to the next that does.
    let better = &["step 3", "step 5", "step 65535", "step -2147483647", "step -1", "step -3", "step -5"];
    Tested { protocol: Protocol::SecurityPlus1, text: security_plus_1, better }.check();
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

/// The bits after it are right, and they are not a whole code.
#[test]
fn a_code_of_revers_with_a_bit_too_long_is_not_heard() {
    let code = Code::new(Protocol::ReversRb2, 64, 0xFFFF_FFFF_39F9_0A00).expect("it has these bits");
    let sent = joined(say(&code));
    let mut silences = (0..sent.len()).filter(|at| sent[*at].length() > 500);
    let start = silences.next().expect("it is between two codes");
    let one = &sent[start..=silences.next().expect("it is before the third")];
    assert_eq!(hear(one.iter().copied()), [code]);
    for bit in 1..32 {
        let mut damaged = one.to_vec();
        damaged[bit * 2] = Pulse::low(500);
        damaged[bit * 2 + 1] = Pulse::high(500);
        assert_eq!(hear(damaged), [], "{bit}");
    }
}

/// These send other bits in each code of a press, and a history that has a line for each of them would only have one
/// remote in it. Every code is heard. The first one of a CAME TWEE has no silence before it here.
#[test]
fn all_that_a_press_sends_is_one_code() {
    let remotes = [
        (Code::new(Protocol::CameTwee, 54, 0x003F_FF72_E0E0_E0EE), 14),
        (Code::new(Protocol::CameAtomo, 62, 0x1234_5678_9ABC_DEF0), 8),
        (Code::new(Protocol::NiceFlorS, 52, 0x2_8E12_3456_789A), 16),
        (Code::new(Protocol::NiceFlorS, 72, 0x2_8E12_3456_789A).map(|code| code.with(Extra::More(0))), 16),
    ];
    for (code, count) in remotes {
        let (code, secret) = secret(&code.expect("it has these bits"));
        let pressed = |code: &Code| press(code, &Press::of(Key::Ok), &secret).expect("it can be sent");
        let first = pressed(&code);
        let heard = hear(joined(first.said));
        assert!(heard.len() == count && heard[0] != heard[1], "{} of {count}: {heard:?}", heard.len());
        assert!(heard.iter().all(|code| codes().is_same(code, &heard[0])), "{heard:?}");
        // This one says the same each time.
        if code.protocol() != Protocol::CameTwee {
            let next = hear(joined(pressed(&first.kept).said));
            assert!(!codes().is_same(&next[0], &heard[0]), "{code:?}");
        }
    }
}

/// One code of a new remote, with the silence before each of its halves.
fn halves(protocol: Protocol, bits: u16, serial: u64, counter: u32) -> (Code, [Vec<Pulse>; 2]) {
    let remote = Remote { serial, button: 0, counter: Some(counter) };
    let code = codes().create(&New { protocol, bits, remote, seed: None }, &Secret::None).expect("it can be made");
    let sending = press(&code, &Press { step: Step::By(0), ..Press::of(Key::Ok) }, &Secret::None);
    let said = sending.expect("it can be sent").said;
    let pulses = joined(said.clone().chain(said.clone()).chain(said));
    let parts = pulses.split_inclusive(|pulse| pulse.length() > 50_000).filter(|part| part.len() > 1);
    let mut parts = parts.map(<[Pulse]>::to_vec);
    let mut next = || parts.next().expect("it is sent three times");
    (code, [next(), next()])
}

/// These codes have no checksum, so a pulse that is lost in the first half can change what is heard. What another remote
/// said before cannot.
#[test]
fn halves_of_two_remotes_are_never_one_code() {
    for (protocol, bits, counter) in
        [(Protocol::SecurityPlus1, 42, 0xE600_0100), (Protocol::SecurityPlus2, 62, 0xE50_0100)]
    {
        let (_, [mut before, _]) = halves(protocol, bits, 0x0A_AAAA, counter);
        let (code, [first, second]) = halves(protocol, bits, 0x05_1234, counter + 0x10_0100);
        let silence = second[second.len() - 1];
        let hear = |parts: &[&[Pulse]]| hear(joined([&[Pulse::high(500), silence][..], &parts.concat()].concat()));
        assert_eq!(hear(&[&first, &second]), [code]);
        assert_eq!(hear(&[&first, &first]), []);
        for between in [60_000, 100_000, 1_000_000, 60_000_000] {
            *before.last_mut().expect("it has pulses") = Pulse::low(between);
            // After the silence of one code, nobody can tell whose half it is.
            assert_eq!(hear(&[&before, &second]).is_empty(), between > 76_000, "{between} us later");
            for lost in 0..first.len() - 1 {
                let mut damaged = first.clone();
                damaged.remove(lost);
                let alone = hear(&[&damaged, &second]);
                assert_eq!(hear(&[&before, &damaged, &second]), alone, "without pulse {lost}, {between} us later");
            }
        }
    }
}

#[test]
fn whatever_security_plus_1_counts_to_is_what_it_sends() {
    let steps = [1, 2, 3, 4, 5, 10, 50, 65535, 0, -1, -2, -3, -4, -5, -10, -50].map(Step::By);
    for step in steps.into_iter().chain([Step::AroundZero]) {
        let mut code = Code::new(Protocol::SecurityPlus1, 42, 0x1234_5679_E600_0000).expect("it has these bits");
        for _ in 0..100 {
            let sending = press(&code, &Press { step, ..Press::of(Key::Ok) }, &Secret::None).expect("it can be sent");
            assert_eq!(hear(sending.said.clone().chain(sending.said))[..1], [sending.kept], "{step:?}");
            code = sending.kept;
        }
    }
    // Upstream may have left such a counter in a file. It can be counted on from there.
    let code = Code::new(Protocol::SecurityPlus1, 42, 0x1234_5679_E600_000F).expect("it has these bits");
    let pressed = |step| press(&code, &Press { step: Step::By(step), ..Press::of(Key::Ok) }, &Secret::None);
    assert_eq!(pressed(0).err(), Some(Refused::CannotBeSent));
    assert_eq!(pressed(1).expect("it can be sent").kept.key() as u32, 0xE600_0011);
}

/// Upstream says so of both, and its counter of Security+ 1.0 goes on from zero.
#[test]
fn a_counter_of_security_plus_that_is_over_starts_where_its_remotes_do() {
    let around = |mut code: Code, step| {
        [(); 4].map(|()| {
            code = press(&code, &Press { step, ..Press::of(Key::Ok) }, &Secret::None).expect("it can be sent").kept;
            codes().remote(&code, &Secret::None).and_then(|remote| remote.counter).expect("it counts")
        })
    };
    let (one, _) = halves(Protocol::SecurityPlus1, 42, 0x05_1234, 0xFFFF_FFFA);
    let counters = [0xFFFF_FFFC, 0xFFFF_FFFE, 0xE600_0000, 0xE600_0002];
    assert_eq!(around(one, Step::By(1)), counters);
    assert_eq!(around(one, Step::AroundZero), counters);
    let (two, _) = halves(Protocol::SecurityPlus2, 62, 0x05_1234, 0xFFF_FFFD);
    assert_eq!(around(two, Step::By(1)), [0xFFF_FFFE, 0xFFF_FFFF, 0xE50_0000, 0xE50_0001]);
}

/// Upstream has the checksum of a Keytis right in the code before this one, and hears it.
#[test]
fn a_code_of_somfy_with_a_wrong_checksum_is_not_heard() {
    for (protocol, bits, extra) in
        [(Protocol::SomfyTelis, 56, Extra::None), (Protocol::SomfyKeytis, 80, Extra::Held(0xC4_0019))]
    {
        let code = Code::new(protocol, bits, 0x00A4_5353_7C4B_9855).expect("it has these bits").with(extra);
        let remote = codes().remote(&code, &Secret::None).expect("it has one");
        let good = codes().with_remote(&code, &remote, &Secret::None).expect("it can be made");
        let hear = |code: Code| hear(joined(say(&code)));
        assert_eq!(hear(good), [good; 3]);
        assert_eq!(hear(good.with_key(good.key() ^ 1)), []);
    }
}

#[test]
fn without_its_table_no_new_code_of_a_remote_can_be_made() {
    for (protocol, bits, extra) in
        [(Protocol::NiceFlorS, 52, Extra::None), (Protocol::AlutechAt4n, 72, Extra::Checksum(0x27))]
    {
        let code = Code::new(protocol, bits, 0x62BE_361C_5D2D_9E35).expect("it has these bits").with(extra);
        assert_eq!(codes().remote(&code, &Secret::None), None);
        let remote = Remote { serial: 1, button: 1, counter: Some(1) };
        let new = New { protocol, bits, remote, seed: None };
        assert_eq!(codes().create(&new, &Secret::None).err(), Some(Refused::NoTable));
    }
}

/// The two codes of upstream's capture, and the five that its source gives as examples.
#[test]
fn the_checksum_of_kia_fits_every_code_that_is_known() {
    let keys: [u64; 7] = [
        0x0F05_4A43_B04E_C109,
        0x0F05_4B43_B04E_C1AB,
        0x0F01_1243_B04E_C17D,
        0x0F01_1343_B04E_C1DF,
        0x0F01_1443_B04E_C130,
        0x0F01_1543_B04E_C213,
        0x0F01_1643_B04E_C3F5,
    ];
    for key in keys {
        let mut checksum = None;
        codes().facts(&Code::new(Protocol::Kia, 61, key).expect("it has these bits"), &Secret::None, &mut |fact| {
            if let Fact::Checksum(_, is_right) = fact {
                checksum = is_right;
            }
        });
        assert_eq!(checksum, Some(true), "{key:X}");
    }
}
