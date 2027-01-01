// SPDX-License-Identifier: GPL-3.0-only

//! Who has the radio, and how a command ends.

use oxiflipper_app::{InUse, Job, Needs};
use oxiflipper_design::Key;
use oxiflipper_operations::Settings;
use oxiflipper_protocol::oxi::Effect;

use crate::bench::Bench;

/// Half a minute of light.
fn long() -> String {
    let lengths = "50000 ".repeat(120);
    format!("ir tx RAW F:38000 DC:33 {}", lengths.trim())
}

fn sending() -> Bench {
    sends(&long())
}

fn sends(line: &str) -> Bench {
    let mut bench = Bench::new();
    bench.room.device.coil.set_reader(true);
    bench.room.calls.turns.know(Settings { is_debug: true, ..Settings::default() });
    bench.send(format!("{line}\r").as_bytes());
    bench.wait(1_000);
    assert!(bench.is_sending(), "{line}");
    bench.says();
    bench
}

#[test]
fn what_sends_ends_with_ctrl_c_with_the_cable_and_with_back() {
    type End = fn(&mut Bench);
    let ends: [(&str, End); 3] = [
        ("Ctrl+C", |bench| bench.send(b"\x03")),
        ("the cable", Bench::pull_the_cable),
        ("Back", |bench| bench.press(Key::Back)),
    ];
    let lines = [
        (long(), Needs::INFRARED),
        ("rfid emulate EM4100 123456789A".into(), Needs::RFID),
        ("ikey emulate Dallas 0111223344556693".into(), Needs::IBUTTON),
        ("ikey emulate Cyfral 1234".into(), Needs::IBUTTON),
        ("subghz tx 74BADE 433920000 403 1000 0".into(), Needs::SUBGHZ),
        ("subghz tx_carrier 433920000".into(), Needs::SUBGHZ),
        ("subghz chat 433920000 0".into(), Needs::SUBGHZ),
        ("buzzer note a4 1m".into(), Needs::SPEAKER),
        ("bt tx_carrier 1 1".into(), Needs::NOTHING),
    ];
    for (line, needs) in &lines {
        for (name, end) in ends {
            let mut bench = sends(line);
            end(&mut bench);
            assert!(!bench.is_sending(), "{line}: {name}");
            bench.wait(5_000);
            assert!(!bench.is_sending(), "{line}: {name}");
            // The radio is free again for the screens.
            let job = Job { number: 1, effect: Effect::Sends, needs: *needs, work: () };
            assert_eq!(bench.room.runners.start(job), Ok(()), "{line}: {name}");
        }
    }
}

#[test]
fn the_display_shows_a_command_that_acts() {
    let mut bench = Bench::new();
    assert!(!bench.is_marked());
    bench.send(b"ir rx\r");
    bench.wait(100);
    assert!(bench.is_marked());
    bench.send(b"\x03");
    bench.wait(5_000);
    assert!(!bench.is_marked());
}

#[test]
fn after_back_nothing_acts_for_a_while() {
    let mut bench = sending();
    bench.press(Key::Back);
    let said = bench.says();
    assert!(said.contains("the person pressed Back"), "{said:?}");
    bench.ask("ir tx NEC 04 08");
    assert_eq!(bench.plays(), 1);
    bench.wait(11_000);
    bench.ask("ir tx NEC 04 08");
    assert_eq!(bench.plays(), 2);
}

#[test]
fn who_comes_second_hears_who_has_the_radio() {
    let mut bench = Bench::new();
    let number = 7;
    let order = bench.room.shell.borrow_mut().order(|_| Some(number)).expect("the first screen looks for its rows");
    let job = Job { number, effect: Effect::Listens, needs: Needs::INFRARED, work: () };
    assert_eq!(bench.room.runners.start(job), Ok(()));
    let name = oxiflipper_ui::Work::name(&order.work);
    let said = bench.ask("ir tx NEC 04 08");
    assert!(said.starts_with(&format!("The device is busy with {name}.")), "{said:?}");
    assert_eq!(bench.plays(), 0);
    // What only says something needs no radio.
    assert!(bench.ask("ir").starts_with("Usage:"));

    let bench = sending();
    let job = Job { number: 1, effect: Effect::Sends, needs: Needs::SUBGHZ, work: () };
    assert_eq!(bench.room.runners.start(job), Err(InUse::ByService));
}

#[test]
fn what_did_not_go_out_whole_is_not_a_success() {
    let mut bench = Bench::new();
    bench.room.device.emitter.be_late_after(5);
    let said = bench.ask("ir tx NEC 04 08");
    assert!(said.contains("It did not work"), "{said:?}");
}
