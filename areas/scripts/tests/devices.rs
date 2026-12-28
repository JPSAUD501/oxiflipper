// SPDX-License-Identifier: GPL-3.0-only

//! The modules that act on what is outside of the device, against pretend things on its pins. Momentum's own examples run
//! as they are.

use oxiflipper_area_scripts::{Act, Found, Refusal, Side, Uses, Work};
use oxiflipper_badusb::{BuiltIn, Layout};
use oxiflipper_bluetooth::{Address, AddressKind, Pace};
use oxiflipper_design::Text;
use oxiflipper_hid::{Buttons, Key, Lamps, Modifiers, Mouse, Name, Report, UsbIdentity};
use oxiflipper_ports::disk::End;
use oxiflipper_ports::{ByteFormat, Drives, Me, Parity, Pin, Silent, StopBits, Taken, Uart};
use oxiflipper_script::Fault;

use stage::{Stage, example, room};

#[allow(dead_code, reason = "the tests of the engine want more of it")]
mod stage;

const ON_CARD: &str = "apps/Scripts/x.js";

/// Begins a script whose page says all that it does.
fn begun<'r>(room: &'r stage::Room, script: &[u8]) -> Stage<'r> {
    let mut stage = Stage::new(room, &[(ON_CARD, script)]);
    stage.run.uses = Uses::ALL;
    stage.begin(true);
    stage
}

/// Runs a script to its end, and gives what it printed and what was wrong.
#[track_caller]
fn outcome(room: &stage::Room, script: &str) -> (String, Option<(Fault, String)>) {
    let mut stage = Stage::new(room, &[(ON_CARD, script.as_bytes())]);
    stage.run.uses = Uses::ALL;
    let (text, wrong) = stage.ends();
    (text, wrong.map(|wrong| (wrong.why, wrong.about.as_str().to_owned())))
}

/// How it ends when somebody else has the pins.
fn board() -> Taken {
    Taken { by: Text::of("Wi-Fi board"), is_cable: false }
}

#[test]
fn the_example_of_the_pins_blinks_fades_and_measures_when_the_button_goes_down() {
    let room = room();
    let pins = &room.device.header.pins;
    pins.set_volts(165);
    let mut stage = begun(&room, &example("gpio.js"));
    stage.wait(1000);
    assert_eq!(pins.drives(Pin::C3), Some(Drives::High));
    // The hundredth turn of the other timer.
    assert_eq!(pins.drives(Pin::A7), Some(Drives::Wave { hertz: 10_000, pulse: 99 }));
    stage.wait(1000);
    assert_eq!(pins.drives(Pin::C3), Some(Drives::Low));

    pins.hold(Pin::C1, Some(false));
    stage.wait(200);
    pins.hold(Pin::C1, Some(true));
    stage.wait(200);
    assert_eq!(stage.text().0.lines().skip(3).collect::<Vec<_>>(), ["PC0 is at 1650 mV"]);

    // Nothing stays on while it is paused, and all of it comes back.
    stage.pause();
    assert!(room.device.header.is_free());
    assert_eq!(pins.drives(Pin::A7), None);
    stage.begin(false);
    assert_eq!(pins.drives(Pin::C3), Some(Drives::Low));
    assert!(matches!(pins.drives(Pin::A7), Some(Drives::Wave { .. })));
    stage.pause();
    stage.does(Work::End);
    assert!(room.device.header.is_free());
}

#[test]
fn a_pin_does_what_it_was_told_to_be() {
    let room = room();
    let (text, wrong) = outcome(
        &room,
        r#"
        let gpio = require("gpio");
        let pin = gpio.get("PB2");
        pin.write(true);
        pin.init({ direction: "out", outMode: "push_pull" });
        print(pin.read());
        pin.write(false);
        print(pin.read());
        // It only pulls down, so the resistor makes it high.
        pin.init({ direction: "out", pull: "up" });
        print(pin.read());
        pin.write(true);
        print(pin.read());
        print(pin.isPwmSupported(), gpio.get(4).isPwmSupported());
        let wave = gpio.get(2);
        wave.pwmWrite(200, 50);
        print(wave.isPwmRunning());
        wave.pwmStop();
        print(wave.isPwmRunning());
        pin.pwmWrite(200, 50);
        "#,
    );
    assert_eq!(text.lines().collect::<Vec<_>>(), ["true", "false", "false", "true", "false true", "true", "false"]);
    assert_eq!(wrong, Some((Refusal::WrongPin.fault(), String::new())));
    assert!(room.device.header.is_free());
}

#[test]
fn every_edge_of_a_pin_is_heard_with_where_it_went() {
    let room = room();
    let script = r#"
        let gpio = require("gpio");
        let loop = require("event_loop");
        let pin = gpio.get(15);
        pin.init({ direction: "in", inMode: "event", edge: "both" });
        loop.subscribe(pin.interrupt(), (_, level) => { print(level); });
        loop.run();
    "#;
    let mut stage = begun(&room, script.as_bytes());
    let pins = &room.device.header.pins;
    pins.hold(Pin::C1, Some(true));
    pins.hold(Pin::C1, Some(false));
    pins.hold(Pin::C1, Some(true));
    stage.wait(200);
    assert_eq!(stage.text().0, "true\nfalse\ntrue");
}

#[test]
fn who_has_the_pins_is_named() {
    let room = room();
    let script = r#"require("gpio").get(7).init({ direction: "out" });"#;
    room.device.header.pins.use_by(board());
    assert_eq!(outcome(&room, script).1, Some((Refusal::TakenBy.fault(), "Wi-Fi board".into())));
}

#[test]
fn a_pin_that_a_script_cannot_have_is_an_error() {
    let wrong = |pin: &str| outcome(&room(), &format!("require(\"gpio\").get({pin});")).1.map(|wrong| wrong.0);
    // One that is not there, one of 5 V, the two of a debugger, and what is no pin at all.
    for pin in ["\"PZ9\"", "1", "10", "\"PA13\"", "\"PA14\"", "{}"] {
        assert_eq!(wrong(pin), Some(Fault::BadArgument(0)), "{pin}");
    }
}

#[test]
fn a_script_whose_page_does_not_name_the_pins_does_not_get_them() {
    let room = room();
    let mut stage = Stage::new(&room, &[(ON_CARD, br#"require("gpio").get(7).init({ direction: "out" });"#)]);
    let (_, wrong) = stage.ends();
    assert_eq!(wrong.map(|wrong| wrong.why), Some(Refusal::Unsaid.fault()));
}

#[test]
fn the_examples_of_the_serial_port_give_back_what_they_hear() {
    for (name, parity) in [("uart_echo.js", Parity::None), ("uart_echo_8e1.js", Parity::Even)] {
        let room = room();
        let mut stage = begun(&room, &example(name));
        let ear = &room.device.header.ear;
        let line = ear.line().expect("it has the port");
        assert_eq!((line.uart, line.speed), (Uart::First, 230_400));
        assert_eq!(line.format, ByteFormat { bits: 8, parity, stop: StopBits::One });
        ear.say(&[0x41, 0xff]);
        stage.wait(200);
        assert_eq!(ear.sent(), [0x41, 0xff]);
        assert_eq!(stage.text().0, "0x41\n0xff");
        stage.pause();
        assert_eq!(ear.line(), None);
        stage.begin(false);
        assert_eq!(ear.line(), Some(line));
    }
}

#[test]
fn the_example_that_asks_a_router_finds_its_key() {
    let room = room();
    let mut stage = begun(&room, &example("bad_uart.js"));
    let ear = &room.device.header.ear;
    assert_eq!(ear.line().map(|line| line.uart), Some(Uart::Second));
    assert_eq!(ear.sent(), b"\n");
    let mut says = |answer: &[u8]| {
        for piece in answer.chunks(3) {
            ear.say(piece);
            stage.wait(10);
        }
    };
    says(b"\r\nBusyBox\r\nroot@OpenWrt:/# ");
    says(b"uci\r\nUsage: uci [<options>]\r\nroot@OpenWrt:/# ");
    says(b"uci show wireless\r\nwireless.default.key='made up'\r\nroot@OpenWrt:/# ");
    stage.wait(1000);
    assert_eq!(ear.sent(), b"\nuci\nuci show wireless\n");
    stage.does(Work::Printed { from: u32::MAX });
    assert_eq!(stage.text().0, "key: 'made up'");
}

#[test]
fn what_a_serial_port_hears_is_read_in_every_way() {
    let room = room();
    let script = r#"
        let serial = require("serial");
        let loop = require("event_loop");
        serial.setup("usart", 9600, { dataBits: "7", parity: "odd", stopBits: "1.5" });
        print(serial.read(3, 100));
        serial.write("", "ok ", 33, [1, 2], new Uint8Array([3, 4]));
        print(serial.read(3), serial.readln(), serial.readln(), serial.readAny());
        print(serial.expect([[120, 121], [122]], 50), serial.readAny(10));
        loop.subscribe(serial.data, () => { print("heard", serial.readAny(0)); serial.end(); loop.stop(); });
        loop.run();
        serial.setup("lpuart", 9600, { stopBits: "0.5" });
    "#;
    let mut stage = begun(&room, script.as_bytes());
    let ear = &room.device.header.ear;
    stage.wait(100);
    assert_eq!(ear.sent(), b"ok !\x01\x02\x03\x04");
    ear.say(b"abcdef\r\n\nrest");
    stage.wait(10);
    ear.say(b"--x-xz!");
    stage.wait(30);
    ear.say(b"later");
    stage.wait(10);
    stage.does(Work::Printed { from: u32::MAX });
    assert_eq!(stage.text().0, "undefined\nabc def undefined rest\n1 !\nheard later");
}

#[test]
fn a_serial_port_says_what_is_wrong_with_its_setup() {
    let wrong = |script: &str| outcome(&room(), script).1.map(|wrong| wrong.0);
    assert_eq!(wrong(r#"require("serial").readAny();"#), Some(Refusal::NotSetUp.fault()));
    let twice = r#"let serial = require("serial"); serial.setup("usart", 9600); serial.setup("usart", 9600);"#;
    assert_eq!(wrong(twice), Some(Refusal::SetUp.fault()));
    let half = r#"require("serial").setup("lpuart", 9600, { stopBits: "0.5" });"#;
    assert_eq!(wrong(half), Some(Fault::BadArgument(2)));
}

#[test]
fn a_serial_port_that_is_taken_away_is_an_error_for_who_reads() {
    let room = room();
    let script = r#"let serial = require("serial"); serial.setup("usart", 9600); serial.readAny();"#;
    let mut stage = begun(&room, script.as_bytes());
    room.device.header.ear.take_away(board());
    stage.wait(100);
    let wrong = stage.found.iter().find_map(|found| match found {
        Found::Wrong(wrong) => Some((wrong.why, wrong.about.clone())),
        _ => None,
    });
    assert_eq!(wrong, Some((Refusal::TakenBy.fault(), Text::of("Wi-Fi board"))));
}

#[test]
fn the_example_of_i2c_finds_a_memory_writes_to_it_and_reads_it_back() {
    let room = room();
    room.device.header.wires.plug(0x50, vec![0; 4096]);
    let (text, wrong) = outcome(&room, &String::from_utf8(example("i2c.js")).expect("it is a text"));
    assert_eq!(wrong, None);
    let read = "Read bytes: 3\ndata[0] = 42\ndata[1] = 43\ndata[2] = 44\nRead bytes: 2\ndata[0] = 45\ndata[1] = 46";
    assert_eq!(text, format!("I2C device found at address: a0\n{read}"));
    assert_eq!(room.device.header.wires.registers(0x50).expect("it is there")[..8], *b"ABCDEFG\0");
}

#[test]
fn a_chip_that_is_not_there_is_no_error() {
    let room = room();
    let script = r#"
        let i2c = require("i2c");
        print(i2c.isDeviceReady(0xa0), i2c.isDeviceReady(0xa1), i2c.write(0xa0, [1]), i2c.read(0xa0, 2));
        i2c.read(0xa0, 257);
    "#;
    let (text, wrong) = outcome(&room, script);
    assert_eq!(text, "false false false undefined");
    assert_eq!(wrong, Some((Fault::BadArgument(1), String::new())));
    assert!(room.device.header.is_free());
}

#[test]
fn i2c_says_which_argument_it_cannot_use() {
    let wrong = |call: &str| outcome(&room(), &format!("require(\"i2c\").{call};")).1.map(|wrong| wrong.0);
    for (call, at) in [
        ("write(0xa0, [])", 1),
        ("write(0xa0, [1, 256])", 1),
        ("write(0xa0, [1, \"2\"])", 1),
        ("read(0xa0, 0)", 1),
        ("writeRead(0xa0, [1], 0)", 2),
    ] {
        assert_eq!(wrong(call), Some(Fault::BadArgument(at)), "{call}");
    }
    for (call, at) in [
        ("isDeviceReady(\"a0\")", 0),
        ("write(0xa0, \"text\")", 1),
        ("read(0xa0, \"2\")", 1),
        ("read(0xa0, 2, \"long\")", 2),
    ] {
        assert!(matches!(wrong(call), Some(Fault::WrongArgument { index, .. }) if index == at), "{call}");
    }
}

/// What a computer with this layout reads, with the names of the keys that are no letters. Each has to be let go before the
/// next one, unless it is a modifier.
fn typed(reports: &[Report], layout: &Layout) -> String {
    let mut text = String::new();
    let letters: Vec<_> = (' '..='~').chain(['\n']).filter_map(|one| Some((layout.stroke(one)?, one))).collect();
    let mut before = None;
    for report in reports {
        let Report::Keyboard(keyboard) = report else { panic!("{report:?} is no key") };
        let key = keyboard.keys.places().iter().flatten().next().copied();
        if let (Some(key), None) = (key, before) {
            let letter = letters.iter().find(|one| one.0 == (keyboard.modifiers, key)).map(|one| one.1);
            match letter {
                Some(letter) => text.push(letter),
                None => text += &format!("<{:02x}+{:02x}>", keyboard.modifiers.bits(), key.usage()),
            }
        }
        before = key;
    }
    text
}

#[test]
fn the_example_of_the_keyboard_types_on_a_computer() {
    let room = room();
    room.device.card.put("badusb/assets/layouts/en-US.kl", &std::fs::read(layout_file("en-US")).expect("it is there"));
    let keyboard = &room.device.keyboard;
    keyboard.connect();
    let mut stage = begun(&room, &example("badusb_demo.js"));
    let usb =
        UsbIdentity { vendor: 0xaaaa, product: 0xbbbb, manufacturer: Name::new("Flipper"), name: Name::new("Zero") };
    assert_eq!(keyboard.me(), Some(Me::Cable(usb)));
    stage.act(Act::Answer(Side::Center));
    stage.wait(10_000);
    assert!(!keyboard.is_typing(), "it gave the cable back");
    let reports = keyboard.take();
    assert_eq!(reports.last(), Some(&Report::Keyboard(Default::default())));
    let text = typed(&reports, &Layout::US);
    let (plain, by_number) = text.split_once("<00+53>").expect("Num Lock goes on");
    let keys = "<01+04><01+06><00+51><01+19><01+19>";
    let lines = "Flipper Model: Flipper Zero\nFlipper Name: Oxi\nBattery level: 80%\n";
    assert_eq!(plain, format!("Hello, world!\n{keys}1234\n{lines}"));
    // "T" is 84, which are the keys 8 and 4 of the keypad with Alt.
    assert!(by_number.starts_with("<04+60><04+5c>") && by_number.ends_with('\n'), "{by_number}");
    stage.does(Work::Printed { from: u32::MAX });
    assert_eq!(stage.text().0, "USB is connected");
}

fn layout_file(name: &str) -> String {
    format!("{}/../../protocols/badusb/layouts/{name}.kl", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn keys_have_the_places_of_the_layout_and_stay_down_until_they_are_let_go() {
    let room = room();
    room.device.card.put("fr.kl", &std::fs::read(layout_file("fr-FR")).expect("it is there"));
    room.device.keyboard.connect();
    let (_, wrong) = outcome(
        &room,
        r#"
        let badusb = require("badusb");
        badusb.setup({ layoutPath: "/ext/fr.kl" });
        badusb.print("Aqw 1é");
        badusb.hold("RSHIFT", "F13");
        badusb.press("NUM7");
        badusb.release("F13");
        badusb.release();
        badusb.press("CTRL", "ALT", 0x4c);
        badusb.hold(4, 5, 6, 7, 8, 9);
        badusb.hold(10);
        "#,
    );
    assert_eq!(wrong, Some((Refusal::TooMany.fault(), String::new())));
    let reports = room.device.keyboard.take();
    let (text, held) = reports.split_at(10);
    let french = BuiltIn::find("fr-FR").expect("it is there").layout();
    assert_eq!(typed(text, &french), "Aqw 1");
    let keys = |report: &Report| match report {
        Report::Keyboard(all) => {
            (all.modifiers.bits(), all.keys.places().iter().flatten().map(|key| key.usage()).collect::<Vec<_>>())
        }
        _ => panic!("no key"),
    };
    let right = Modifiers::RIGHT_SHIFT.bits();
    let seven = Key::keypad(7).expect("it is a digit").usage();
    let held: Vec<_> = held.iter().map(keys).collect();
    assert_eq!(
        held[..5],
        [(right, vec![0x68]), (right, vec![0x68, seven]), (right, vec![0x68]), (right, vec![]), (0, vec![])]
    );
    assert_eq!(held[5..], [(5, vec![0x4c]), (0, vec![]), (0, vec![4, 5, 6, 7, 8, 9])]);
}

/// The names of Momentum's scripts, with the modifiers and the number of the key that a computer hears.
#[test]
fn every_name_of_a_key_is_the_key_that_it_says() {
    let mut names: Vec<(String, u8, u8)> = [
        ("CTRL", 1, 0),
        ("SHIFT", 2, 0),
        ("ALT", 4, 0),
        ("GUI", 8, 0),
        ("ENTER", 0, 0x28),
        ("ESC", 0, 0x29),
        ("BACKSPACE", 0, 0x2a),
        ("TAB", 0, 0x2b),
        ("SPACE", 0, 0x2c),
        ("CAPSLOCK", 0, 0x39),
        ("PRINTSCREEN", 0, 0x46),
        ("SCROLLLOCK", 0, 0x47),
        ("PAUSE", 0, 0x48),
        ("INSERT", 0, 0x49),
        ("HOME", 0, 0x4a),
        ("PAGEUP", 0, 0x4b),
        ("DELETE", 0, 0x4c),
        ("END", 0, 0x4d),
        ("PAGEDOWN", 0, 0x4e),
        ("RIGHT", 0, 0x4f),
        ("LEFT", 0, 0x50),
        ("DOWN", 0, 0x51),
        ("UP", 0, 0x52),
        ("NUMLOCK", 0, 0x53),
        ("NUM0", 0, 0x62),
        ("MENU", 0, 0x65),
        ("a", 0, 0x04),
        ("A", 2, 0x04),
    ]
    .map(|(name, modifiers, key)| (name.to_owned(), modifiers, key))
    .into();
    names.extend((1..=12).map(|number| (format!("F{number}"), 0, 0x39 + number)));
    names.extend((13..=24).map(|number| (format!("F{number}"), 0, 0x5b + number)));
    names.extend((1..=9).map(|number| (format!("NUM{number}"), 0, 0x58 + number)));

    let room = room();
    room.device.keyboard.connect();
    let all = names.iter().map(|name| name.0.as_str()).collect::<Vec<_>>().join(" ");
    let script = format!(
        "let badusb = require(\"badusb\"); badusb.setup(); for (const name of \"{all}\".split(\" \")) badusb.press(name);"
    );
    assert_eq!(outcome(&room, &script).1, None);
    let reports = room.device.keyboard.take();
    let pressed = reports.iter().filter_map(|report| match report {
        Report::Keyboard(all) if *all != Default::default() => {
            Some((all.modifiers.bits(), all.keys.places()[0].map_or(0, |key| key.usage())))
        }
        _ => None,
    });
    let wanted = names.iter().map(|name| (name.1, name.2));
    assert_eq!(pressed.collect::<Vec<_>>(), wanted.collect::<Vec<_>>());
}

#[test]
fn a_mouse_goes_as_far_as_it_is_told() {
    let room = room();
    room.device.keyboard.connect();
    let script = r#"
        let badusb = require("badusb");
        badusb.setup();
        badusb.move(200, -5);
        badusb.click("right");
        badusb.scroll(-3);
        badusb.media("VOLUME_UP");
        badusb.media("LOUDER");
    "#;
    assert_eq!(outcome(&room, script).1, Some((Fault::BadArgument(0), String::new())));
    let mouse = |buttons, x, y, wheel| Report::Mouse(Mouse { buttons, x, y, wheel });
    let none = Buttons::NONE;
    let reports = room.device.keyboard.take();
    let moves = [mouse(none, 127, -5, 0), mouse(none, 73, 0, 0)];
    assert_eq!(reports[..2], moves);
    assert_eq!(reports[2..5], [mouse(Buttons::RIGHT, 0, 0, 0), mouse(none, 0, 0, 0), mouse(none, 0, 0, -3)]);
    assert!(matches!(reports[5..], [Report::Media(down), Report::Media(up)] if !down.is_empty() && up.is_empty()));
}

#[test]
fn a_text_goes_on_after_a_pause_with_the_letter_where_it_was() {
    let room = room();
    let keyboard = &room.device.keyboard;
    keyboard.connect();
    keyboard.set_lamps(Lamps { num_lock: true, ..Lamps::default() });
    let script = r#"let badusb = require("badusb"); badusb.setup(); badusb.println("abcd", 100); print("done");"#;
    let mut stage = begun(&room, script.as_bytes());
    stage.wait(150);
    stage.pause();
    assert!(!keyboard.is_typing());
    stage.wait(5000);
    assert_eq!(typed(&keyboard.take(), &Layout::US), "ab");
    stage.begin(false);
    stage.wait(1000);
    assert_eq!(typed(&keyboard.take(), &Layout::US), "cd\n");
}

#[test]
fn a_keyboard_that_is_not_set_up_types_nothing() {
    let wrong = |script: &str| outcome(&room(), script).1;
    let not_yet = Some((Refusal::NotSetUp.fault(), String::new()));
    assert_eq!(wrong(r#"require("badusb").print("a");"#), not_yet);
    assert_eq!(wrong(r#"require("badusb").quit();"#), not_yet);
    let twice = r#"let badusb = require("badusb"); badusb.setup(); badusb.setup();"#;
    assert_eq!(wrong(twice), Some((Refusal::SetUp.fault(), String::new())));
    let two = r#"let badusb = require("badusb"); badusb.setup(); badusb.press("CTRL", "a", "b");"#;
    assert_eq!(wrong(two), Some((Fault::BadArgument(2), String::new())));
    let missing = r#"require("badusb").setup({ layoutPath: "/ext/none.kl" });"#;
    assert_eq!(wrong(missing), Some((Refusal::Unopened.fault(), "/ext/none.kl".into())));
    let large = r#"require("badusb").setup({ vid: 65536, pid: 1 });"#;
    assert_eq!(wrong(large), Some((Refusal::BadProperty.fault(), "vid".into())));
}

#[test]
fn a_beacon_is_what_the_script_says_and_rests_with_it() {
    let room = room();
    let script = r#"
        let beacon = require("blebeacon");
        beacon.setConfig(Uint8Array([6, 5, 4, 3, 2, 1]), 31, 1000, 400);
        beacon.setData(Uint8Array([2, 1, 6]));
        beacon.start();
        print(beacon.isActive());
        delay(1000);
        beacon.setData(Uint8Array([3, 9, 79, 107]));
        delay(1000);
        beacon.stop();
        print(beacon.isActive());
        beacon.setConfig(Uint8Array([6, 5, 4, 3, 2, 1]));
        beacon.start();
        beacon.start();
    "#;
    let mut stage = begun(&room, script.as_bytes());
    let sent = || room.device.beacons.sent();
    let first = sent().expect("it goes out");
    assert_eq!((first.address, first.kind), (Address([1, 2, 3, 4, 5, 6]), AddressKind::Public));
    assert_eq!((first.pace, first.power.step(), first.data()), (Pace { least: 1600, most: 1600 }, 31, &[2, 1, 6][..]));
    stage.pause();
    assert_eq!(sent(), None);
    stage.begin(false);
    assert_eq!(sent(), Some(first));
    stage.wait(1000);
    assert_eq!(sent().expect("it goes on").data(), [3, 9, 79, 107]);
    stage.wait(1000);
    assert_eq!(sent(), None);
    let wrong = stage.found.iter().find_map(|found| match found {
        Found::Wrong(wrong) => Some(wrong.why),
        _ => None,
    });
    assert_eq!(wrong, Some(Refusal::IsOn.fault()));
    stage.does(Work::Printed { from: u32::MAX });
    assert_eq!(stage.text().0, "true\nfalse");
}

#[test]
fn a_beacon_that_is_kept_goes_on_until_the_person_stops_it() {
    let room = room();
    let script = r#"
        let beacon = require("blebeacon");
        beacon.setConfig(Uint8Array([6, 5, 4, 3, 2, 1]));
        beacon.setData(Uint8Array([2, 1, 6]));
        beacon.keepAlive(true);
        beacon.start();
    "#;
    let mut stage = begun(&room, script.as_bytes());
    stage.wait(3 * 60 * 60 * 1000);
    let sent = room.device.beacons.sent().expect("it goes on");
    assert_eq!((sent.pace, sent.power.step()), (Pace { least: 80, most: 240 }, 25));
    stage.pause();
    assert_eq!(room.device.beacons.sent(), None);
}

#[test]
fn a_beacon_says_what_is_wrong_with_it() {
    let wrong = |script: &str| outcome(&room(), &format!("let beacon = require(\"blebeacon\"); {script}")).1;
    let of = |refusal: Refusal| Some((refusal.fault(), String::new()));
    assert_eq!(wrong("beacon.start();"), of(Refusal::NotSetUp));
    assert_eq!(wrong("beacon.stop();"), of(Refusal::IsOff));
    assert_eq!(wrong("beacon.setConfig(Uint8Array([1, 2, 3]));"), of(Refusal::WrongLength(6)));
    assert_eq!(wrong("beacon.setConfig(Uint8Array(6), 32);"), Some((Fault::BadArgument(1), String::new())));
    assert_eq!(wrong("beacon.setData(Uint8Array(32));"), Some((Fault::BadArgument(0), String::new())));
    assert!(matches!(wrong("beacon.setData(5);"), Some((Fault::WrongArgument { .. }, _))));
    let room = room();
    room.device.beacons.set_silent(Some(Silent::NoStack));
    let script = r#"
        let beacon = require("blebeacon");
        beacon.setConfig(Uint8Array(6));
        beacon.setData(Uint8Array([2, 1, 6]));
        beacon.start();
    "#;
    assert_eq!(outcome(&room, script).1, of(Refusal::NoBluetooth));
}

const IMAGE: &str = "apps_data/mass_storage/128MB.img";

/// The example of the drive, with an image that a test has room for.
fn drive() -> String {
    let script = String::from_utf8(example("usbdisk.js")).expect("it is a text");
    script.replace("128 * 1024 * 1024", "2 * 1024 * 1024")
}

#[test]
fn the_example_of_the_drive_makes_an_image_and_takes_it_away_once_it_was_ejected() {
    let room = room();
    let mut stage = begun(&room, drive().as_bytes());
    stage.wait(3000);
    let disk = &room.device.disk;
    assert_eq!(disk.lent(), Some((IMAGE.to_owned(), false)));
    let image = room.device.card.file(IMAGE).expect("it is made");
    assert_eq!((image.len(), &image[510..512]), (2 * 1024 * 1024, &[0x55, 0xaa][..]));
    disk.end(End::Ejected);
    stage.wait(2000);
    assert_eq!(disk.lent(), None);
    assert!(room.device.card.file(IMAGE).is_none(), "it is of the script, so it does not go to the trash");
    stage.does(Work::Printed { from: u32::MAX });
    assert!(
        stage.text().0.ends_with("Ejected, stopping UsbDisk...\nRemoving disk image...\nDone"),
        "{}",
        stage.text().0
    );
}

#[test]
fn a_drive_is_away_while_its_script_is_paused_and_says_when_it_is_ejected() {
    let room = room();
    room.device.card.put("a.img", &[0; 4096]);
    let script = r#"
        let disk = require("usbdisk");
        let loop = require("event_loop");
        disk.start("/ext/a.img");
        loop.subscribe(disk.ejected, () => { print("ejected"); loop.stop(); });
        loop.run();
        print(disk.wasEjected());
        disk.stop();
        disk.wasEjected();
    "#;
    let mut stage = begun(&room, script.as_bytes());
    let disk = &room.device.disk;
    assert!(disk.lent().is_some());
    stage.pause();
    assert!(disk.lent().is_none());
    stage.begin(false);
    assert!(disk.lent().is_some());
    disk.end(End::Ejected);
    stage.wait(100);
    let wrong = stage.found.iter().find_map(|found| match found {
        Found::Wrong(wrong) => Some(wrong.why),
        _ => None,
    });
    assert_eq!(wrong, Some(Refusal::IsOff.fault()));
    stage.does(Work::Printed { from: u32::MAX });
    assert_eq!(stage.text().0, "ejected\ntrue");
}

#[test]
fn a_drive_says_what_is_in_its_way() {
    let wrong = |room: &stage::Room, script: &str| {
        outcome(room, &format!("let disk = require(\"usbdisk\"); {script}")).1.expect("it is wrong")
    };
    let about = |refusal: Refusal, about: &str| (refusal.fault(), about.to_owned());
    let room = room();
    room.device.card.put("a.img", &[0; 4096]);
    assert_eq!(wrong(&room, "disk.createImage(\"/ext/a.img\", 65536);"), about(Refusal::Exists, "/ext/a.img"));
    assert_eq!(room.device.card.file("a.img").expect("it stays").len(), 4096);
    assert_eq!(wrong(&room, "disk.createImage(\"/ext/b.img\", 511);").0, Fault::BadArgument(1));
    assert!(matches!(
        wrong(&room, "disk.createImage(\"/ext/b.img\", \"512\");").0,
        Fault::WrongArgument { index: 1, .. }
    ));
    assert_eq!(room.device.card.file("b.img"), None);
    assert!(matches!(wrong(&room, "disk.start(5);").0, Fault::WrongArgument { index: 0, .. }));
    assert_eq!(wrong(&room, "disk.start(\"/ext/b.img\");"), about(Refusal::Unopened, "/ext/b.img"));
    let twice = "disk.start(\"/ext/a.img\"); disk.start(\"/ext/a.img\");";
    assert_eq!(wrong(&room, twice), about(Refusal::IsOn, ""));
    room.device.disk.set_user(Some("qFlipper"));
    assert_eq!(wrong(&room, "disk.start(\"/ext/a.img\");"), about(Refusal::TakenBy, "qFlipper"));
}
