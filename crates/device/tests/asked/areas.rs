// SPDX-License-Identifier: GPL-3.0-only

//! What no dialog with Momentum can show: where it is not as careful as ours, or has other words.

use oxiflipper_device::{Still, secrets::NotStored};

use crate::{
    commands::{Terminal, empty_card},
    fake::Fake,
};

fn terminal() -> Terminal {
    let device = Fake::default();
    device.is_debug.set(true);
    let terminal = Terminal::ready(empty_card(), device);
    terminal.files.save("tag.raw", b"RIFL");
    terminal
}

#[test]
fn what_sends_ends_with_ctrl_c_and_with_the_cable() {
    for line in [
        "subghz tx 74BADE 433920000 403 10 0",
        "subghz tx_carrier 433920000",
        "bt tx_carrier 1 6",
        "bt tx_packet 0 5 2",
        "rfid emulate EM4100 123456789A",
        "rfid raw_emulate /ext/tag.raw",
        "ikey emulate Cyfral 1234",
        "nfc\rfield",
    ] {
        for is_cable_out in [false, true] {
            let mut terminal = terminal();
            let sends = terminal.world.sends.clone();
            terminal.send(format!("{line}\r").as_bytes());
            terminal.wait(100);
            assert!(sends.get(), "{line}");
            if is_cable_out {
                terminal.close();
            } else {
                terminal.send(b"\x03");
            }
            assert!(!sends.get(), "{line}, {is_cable_out}");
        }
    }
}

#[test]
fn a_key_is_stored_only_after_a_yes_on_the_device() {
    const KEY: &str = "00112233445566778899aabbccddeeff";
    for line in ["11 master 128", "1 simple 128", "10 encrypted 256", "0 simple 128", "100 simple 128", "12 simple 64"]
    {
        let mut terminal = terminal();
        terminal.says(&format!("crypto store_key {line} {KEY}"));
        assert!(terminal.world.did.borrow().is_empty(), "{line}");
    }
    // The pretend one has keys up to the slot 11.
    for (slot, says) in [(11, "Key slot 11 is already used"), (13, "Slot 12 before 13 is empty, which is not allowed")]
    {
        let mut terminal = terminal();
        assert_eq!(terminal.says(&format!("crypto store_key {slot} simple 128 {KEY}")), says);
        assert!(terminal.world.did.borrow().is_empty());
    }

    let asked = "ask about slot 12 00112233445566778899aabbccddeeff";
    for (answer, says) in [
        (Ok(12), "Success. Stored to slot: 12"),
        (Err(NotStored::Refused), "Not allowed on the Flipper"),
        (Err(NotStored::Failed), "Failure"),
    ] {
        let mut terminal = terminal();
        terminal.send(format!("crypto store_key 12 simple 128 {KEY}\r").as_bytes());
        assert_eq!(terminal.wait(5_000), b"");
        assert_eq!(*terminal.world.did.borrow(), [asked]);
        terminal.world.answer.set(Some(answer));
        assert_eq!(String::from_utf8_lossy(&terminal.wait(1_000)), format!("{says}\r\n>: "));
    }

    let mut terminal = terminal();
    terminal.send(format!("crypto store_key 12 simple 128 {KEY}\r").as_bytes());
    terminal.send(b"\x03");
    assert_eq!(*terminal.world.did.borrow(), [asked, "ask no more"]);
}

#[test]
fn a_quiet_device_says_why_it_stays_quiet() {
    for (still, says) in [
        (Still::Silent, ["Flipper is in stealth mode.", "Flipper is in stealth mode."]),
        (Still::TurnedOff, ["Sound is disabled in settings.", "Vibro is disabled in settings."]),
    ] {
        let mut terminal = Terminal::ready(empty_card(), Fake { still: Some(still), ..Fake::default() });
        for (line, says) in ["buzzer freq 440", "vibro 1"].into_iter().zip(says) {
            let seen = terminal.says(line);
            assert!(seen.starts_with(says), "{line}: {seen}");
        }
        assert!(terminal.world.did.borrow().is_empty());
    }
}

#[test]
fn a_script_says_what_it_prints_and_where_it_broke() {
    let mut terminal = terminal();
    terminal.files.save("good.js", b"one\ntwo");
    terminal.files.save("bad.js", b"one\n!no such thing");
    let first = |name: &str| format!("Running script /ext/{name}.js, press CTRL+C to stop\r\none\r\n");
    assert_eq!(terminal.says("js /ext/good.js"), first("good") + "two\r\nScript done!\r\n");
    assert_eq!(
        terminal.says("js /ext/bad.js"),
        first("bad") + "---- ERROR ----\r\nno such thing\r\nTrace:\r\nat line 3\r\n"
    );
    assert_eq!(terminal.says("js /ext/none.js"), "Can not open file /ext/none.js\r\n");
    assert_eq!(terminal.says("js"), "Usage:\r\njs <path>\r\n");
    assert_eq!(terminal.world.did.take(), ["the script ends", "the script ends"]);

    terminal.files.save("long.js", b"?");
    terminal.send(b"js /ext/long.js\r");
    assert_eq!(terminal.wait(5_000), b"");
    terminal.send(b"\x03");
    assert_eq!(terminal.world.did.take(), ["the script ends"]);
}

#[test]
fn the_picture_has_a_line_for_each_fact() {
    let mut terminal = terminal();
    let seen = terminal.says("neofetch");
    let color = "\x1b[38;2;255;130;0m";
    let facts: Vec<String> =
        seen.lines().filter_map(|line| line.strip_prefix(color)).map(|line| line.chars().skip(53).collect()).collect();
    assert_eq!(facts.len(), 16);
    assert_eq!(facts[3], "Host\x1b[0m: Flipper Zero Lontra");
    assert_eq!(facts[5], "Uptime\x1b[0m: 1h2m5s");
    assert!(facts[11].starts_with("Disk (/ext)\x1b[0m: 0 / "), "{}", facts[11]);
}
