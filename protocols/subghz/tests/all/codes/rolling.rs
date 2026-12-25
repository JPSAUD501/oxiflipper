// SPDX-License-Identifier: GPL-3.0-only

//! The rolling codes that have a cipher of their own.

use oxiflipper_subghz::{Code, Fact, Protocol};

use super::harness::{Tested, find};

fn came_atomo(code: &Code, facts: &[Fact]) -> String {
    let serial = find(facts, |fact| if let Fact::Serial(serial) = *fact { Some(serial) } else { None });
    let button = find(facts, |fact| if let Fact::Button(button, _) = *fact { Some(button) } else { None });
    let counter = find(facts, |fact| if let Fact::Counter(counter) = *fact { Some(counter) } else { None });
    let held = find(facts, |fact| if let Fact::Held(held) = *fact { Some(held) } else { None });
    format!(
        "CAME Atomo {}b\r\nKey:{:016X}\r\nSn:0x{:08X}       Btn:{:X}\r\nCnt:{:04X}\r\nBtn_Cnt:0x{:02X}",
        code.bits(),
        !code.key() << 4,
        serial.expect("it has one"),
        button.expect("it has one"),
        counter.expect("it has one"),
        held.expect("it has one"),
    )
}

#[test]
fn came_atomo_is_as_upstream_has_it() {
    Tested { protocol: Protocol::CameAtomo, text: came_atomo, better: &[] }.check();
}
