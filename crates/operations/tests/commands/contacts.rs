// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ibutton::{Decoder, Key, Rom};
use oxiflipper_pretend::HeldKey;
use oxiflipper_signal::Decoder as _;

use crate::bench::Bench;

/// Its check is wrong, as the recording made it up.
const TOUCHED: Rom = Rom([0x01, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x93]);
const PROBE: Rom = Rom([0x28, 0xFF, 0x64, 0x1E, 0x82, 0x16, 0x03, 0x0A]);
const EMPTY: Rom = Rom([1, 0, 0, 0, 0, 0, 0, 0]);

/// What is held to the pins when somebody types this. The second byte of a key says what the blank does with it.
pub fn is_near(bench: &Bench, line: &str) {
    let mut pins = bench.room.device.contacts.pins();
    let words: Vec<_> = line.split_ascii_whitespace().collect();
    pins.asks = usize::from(matches!(words[..], ["ikey", "emulate", _, _]));
    pins.keys = match words[..] {
        ["onewire", "search"] => vec![HeldKey::new(TOUCHED, &[]), HeldKey::new(PROBE, &[])],
        ["ikey", "read"] => vec![HeldKey::new(TOUCHED.corrected(), &[])],
        ["ikey", "write", _, key] if key.starts_with("01BB") => vec![HeldKey::new(TOUCHED, &[])],
        ["ikey", "write", _, key] if !key.starts_with("01AA") => vec![HeldKey::blank(EMPTY.corrected())],
        _ => Vec::new(),
    };
}

/// What a key became, or what a reader took the device for, as the recordings say it.
pub fn what_happened(bench: &Bench, line: &str) -> Vec<String> {
    let mut pins = bench.room.device.contacts.pins();
    let say = |does: &str, bytes: &[u8]| {
        let bytes: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        vec![does.to_owned(), format!("key {bytes}")]
    };
    match line.split_ascii_whitespace().collect::<Vec<_>>()[..] {
        ["ikey", "write", _, key] => {
            let now = pins.keys.first().map(|key| key.rom().0);
            let is_it = |rom: &[u8; 8]| rom.iter().map(|byte| format!("{byte:02X}")).collect::<String>() == key;
            now.filter(is_it).map_or(Vec::new(), |rom| say("write DS1990", &rom))
        }
        ["ikey", "emulate", kind, _] => {
            if let Some(rom) = pins.read.pop() {
                let name = match kind {
                    "Dallas" => "DS1990",
                    "DSGeneric" => "(non-specific)",
                    name => name,
                };
                return say(&format!("emulate {name}"), &rom.0);
            }
            let mut decoder = Decoder::new();
            match pins.said.drain(..).find_map(|pulse| decoder.feed(pulse)) {
                Some(Key::Cyfral(key)) => say("emulate Cyfral", &key.0),
                Some(Key::Metakom(key)) => say("emulate Metakom", &key.0),
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

#[test]
fn a_search_gives_power_only_while_it_goes_on() {
    let mut bench = Bench::new();
    let power = bench.room.device.header.power.clone();
    is_near(&bench, "onewire search");
    let said = bench.ask("onewire search");
    assert_eq!(said.matches("Found: ").count(), 2, "{said}");
    assert_eq!((power.is_on(), power.turns()), (false, 1));

    // The person turned it on for something else.
    let mut on = power.clone();
    let _ = oxiflipper_ports::Power::poll_on(&mut on, &mut std::task::Context::from_waker(std::task::Waker::noop()));
    bench.ask("onewire search");
    assert!(power.is_on());
}

#[test]
fn a_key_that_is_held_badly_does_not_end_the_command() {
    let mut bench = Bench::new();
    bench.room.device.contacts.pins().keys = vec![HeldKey::new(Rom([1, 2, 3, 4, 5, 6, 7, 8]), &[])];
    assert_eq!(bench.ask("ikey read"), "Reading iButton...\r\nPress Ctrl+C to abort\r\n");
    is_near(&bench, "ikey read");
    bench.wait(1_000);
    assert_eq!(bench.says(), "Dallas 0111223344556675\r\n\r\n>: ");

    // Nor does a blank that comes late.
    bench.room.device.contacts.pins().keys.clear();
    bench.ask("ikey write Dallas 0111223344556693");
    bench.wait(10_000);
    is_near(&bench, "ikey write Dallas 0111223344556693");
    bench.wait(1_000);
    assert_eq!(bench.says(), "Write success\r\n\r\n>: ");
}
