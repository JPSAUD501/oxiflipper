// SPDX-License-Identifier: GPL-3.0-only

//! The remotes that always send the same.

use oxiflipper_subghz::{Code, Fact, Protocol};

use super::harness::{Tested, find};

fn title(code: &Code) -> String {
    format!("{} {}bit\r\n", code.protocol().name(), code.bits())
}

fn princeton(code: &Code, facts: &[Fact]) -> String {
    let button = find(facts, |fact| if let Fact::Button(button, _) = *fact { Some(button) } else { None });
    let button = match button.expect("it has one") {
        button @ (0xF3 | 0xFC) => format!("{:02X} (8b)", button & 0xF),
        button @ (0x30 | 0xC0) => format!("{button:02X} (8b)"),
        button => format!("{button:X} (4b)"),
    };
    let serial = find(facts, |fact| if let Fact::Serial(serial) = *fact { Some(serial) } else { None });
    let pulse = find(facts, |fact| if let Fact::Pulse(pulse) = *fact { Some(pulse) } else { None });
    let guard = find(facts, |fact| if let Fact::Guard(guard) = *fact { Some(guard) } else { None });
    format!(
        "{}Key:0x{:08X}\r\nYek:0x{:08X}\r\nSn:0x{:05X} Btn:{button}\r\nTe:{}us  GT:Te*{}\r\n",
        title(code),
        code.key(),
        code.reversed(),
        serial.expect("it has one"),
        pulse.expect("it has one"),
        guard.expect("it has one"),
    )
}

#[test]
fn princeton_is_as_upstream_has_it() {
    Tested { protocol: Protocol::Princeton, text: princeton, better: &[] }.check();
}
