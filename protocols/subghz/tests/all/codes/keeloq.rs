// SPDX-License-Identifier: GPL-3.0-only

//! KeeLoq, and the protocols that are built on its cipher.

use oxiflipper_subghz::{Code, Fact, Key, Press, Protocol, Refused, Secret};

use super::harness::{Tested, find};
use crate::support::hear;

fn keeloq(code: &Code, facts: &[Fact]) -> String {
    let fixed = find(facts, |fact| if let Fact::Fixed(fixed) = *fact { Some(fixed) } else { None });
    let hopping = find(facts, |fact| if let Fact::Hopping(hopping) = *fact { Some(hopping) } else { None });
    let button = find(facts, |fact| if let Fact::Button(button, _) = *fact { Some(button) } else { None });
    let counter = find(facts, |fact| if let Fact::Counter(counter) = *fact { Some(counter) } else { None });
    let maker = find(facts, |fact| if let Fact::Maker(maker) = *fact { Some(maker) } else { None });
    let seed = find(facts, |fact| if let Fact::Seed(seed) = *fact { seed } else { None });
    format!(
        "KeeLoq {}bit\r\nKey:{:016X}\r\nFix:0x{:08X}    Cnt:{}\r\nHop:0x{:08X}    Btn:{:X}\r\nMF:{}{}",
        code.bits(),
        code.key(),
        fixed.expect("it has one"),
        counter.map_or("????".to_owned(), |counter| format!("{counter:04X}")),
        hopping.expect("it has one"),
        button.expect("it has one"),
        maker.flatten().as_ref().map_or("Unknown", |maker| maker.as_str()),
        seed.map_or(String::new(), |seed| format!(" Sd:{seed:08X}")),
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

#[test]
fn keeloq_is_as_upstream_has_it() {
    KEELOQ.check();
}

/// The key can be missing on this card, or nobody has it.
#[test]
fn without_the_key_of_its_maker_a_code_is_only_said_again() {
    let code = Code::new(Protocol::KeeLoq, 64, 0x0123_4567_89AB_CDEF).expect("it has 64 bits");
    let sending = code.press(&Press::of(Key::Ok), &Secret::None).expect("it can be sent");
    assert_eq!((sending.sent, sending.kept), (code, code));
    assert_eq!(hear(sending.sender).first().map(Code::key), Some(code.key()));
    assert_eq!(code.press(&Press::of(Key::Up), &Secret::None).err(), Some(Refused::NoMaker));
}
