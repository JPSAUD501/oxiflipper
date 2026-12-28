// SPDX-License-Identifier: GPL-3.0-only

//! The module `subghz` on a pretend radio. Nothing here is on the air.

use oxiflipper_area_scripts::{Found, Refusal, Use, Uses, Work};
use oxiflipper_cc1101::{Band, Region};
use oxiflipper_design::Line;
use oxiflipper_ports::Untuned;
use oxiflipper_pretend::Play;
use oxiflipper_script::Fault;
use oxiflipper_subghz::{BinRaw, Code, Codes, Engine, New, Protocol, Remote, Saying, Secret, Signal, SubReader};
use oxiflipper_ui::Ending;

use stage::{SCRIPT, Stage, example, room};

#[allow(dead_code, reason = "the tests of the engine want more of it")]
mod stage;

const ON_CARD: &str = "apps/Scripts/x.js";
const AM650: &str = "FuriHalSubGhzPresetOok650Async";
const RECORDING: &str = "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: 315000000\n\
                         Preset: FuriHalSubGhzPreset2FSKDev238Async\nProtocol: RAW\nRAW_Data: 500 -300 700 -20000\n";

fn file(preset: &str, code: &Code) -> String {
    let key: Vec<_> = code.key().to_be_bytes().iter().map(|byte| format!("{byte:02X}")).collect();
    format!(
        "Filetype: Flipper SubGhz Key File\nVersion: 1\nFrequency: 433920000\nPreset: {preset}\nProtocol: {}\n\
         Bit: {}\nKey: {}\n",
        code.protocol().name(),
        code.bits(),
        key.join(" ")
    )
}

/// A remote that says the same each time.
fn doorbell() -> Code {
    Code::new(Protocol::Came, 12, 0x5a3).expect("it fits")
}

/// One whose counter goes on with each press.
fn gate() -> Code {
    let remote = Remote { serial: 0x12_3456, button: 2, counter: Some(7) };
    let new = New { protocol: Protocol::CameAtomo, bits: 62, remote, seed: None };
    Engine::default().create(&new, &Secret::None).expect("it can be made")
}

fn counter(file: &[u8]) -> Option<u32> {
    let mut bits = BinRaw::EMPTY;
    let mut reader = SubReader::new(&mut bits);
    oxiflipper_files::parts(file, |part| reader.read(&part).map(drop)).expect("it is whole");
    let Signal::Code(code) = reader.finish().expect("it is a remote").signal else { panic!("it is no code") };
    Engine::default().remote(&code, &Secret::None)?.counter
}

/// How many pulses it has, one time.
fn pulses(code: &Code) -> usize {
    let mut codes = Engine::default();
    codes.say(code, &Secret::None).expect("it can be sent");
    Saying(&mut codes).count()
}

fn on_air(room: &stage::Room) -> Vec<Play> {
    room.device.radio.emitter.plays()
}

/// A script with the radio set up.
fn with_radio(script: &str) -> String {
    format!("let radio = require(\"subghz\"); radio.setup(); {script}")
}

fn staged<'r>(room: &'r stage::Room, script: &str) -> Stage<'r> {
    let mut stage = Stage::new(
        room,
        &[
            (ON_CARD, script.as_bytes()),
            ("subghz/bell.sub", file(AM650, &doorbell()).as_bytes()),
            ("subghz/gate.sub", file(AM650, &gate()).as_bytes()),
            ("subghz/tape.sub", RECORDING.as_bytes()),
        ],
    );
    stage.run.uses = Uses::ALL;
    stage
}

/// Runs a script to its end, and gives what it printed and what was wrong.
#[track_caller]
fn outcome(room: &stage::Room, script: &str) -> (String, Option<(Fault, String)>) {
    let (text, wrong) = staged(room, script).ends();
    (text, wrong.map(|wrong| (wrong.why, wrong.about.as_str().to_owned())))
}

fn wrong(stage: &Stage<'_>) -> Option<Fault> {
    stage.found.iter().find_map(|found| match found {
        Found::Wrong(wrong) => Some(wrong.why),
        _ => None,
    })
}

#[test]
fn the_example_measures_and_sends_as_it_is() {
    let room = room();
    room.device.radio.set_strength(-725);
    let script = String::from_utf8(example("subghz.js")).expect("it is a text");
    room.device.card.put("subghz/0.sub", file(AM650, &doorbell()).as_bytes());
    let (text, wrong) = outcome(&room, &script);
    assert_eq!(wrong, None);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines[..2], ["IDLE", "RX"]);
    // What the radio is really tuned to, which goes in steps.
    assert!(lines[2].contains("-72.5") && lines[2].contains("433919830") && lines[2].ends_with("false"), "{text}");
    assert_eq!(lines[3..5], ["Sending 0.sub", "Send success"]);
    assert!(lines[5].contains("314999664"), "{text}");
    let [play] = &on_air(&room)[..] else { panic!("it sent once") };
    assert_eq!((play.carrier.frequency, play.pulses.len()), (433_920_000, 10 * pulses(&doorbell())));
}

#[test]
fn a_file_goes_out_as_often_as_it_has_to() {
    let sent = |call: &str| {
        let room = room();
        let (text, wrong) = outcome(&room, &with_radio(&format!("print(radio.transmitFile({call}));")));
        assert_eq!((text.as_str(), wrong), ("true", None), "{call}");
        on_air(&room)
    };
    let [bell] = &sent(r#""/ext/subghz/bell.sub", 3"#)[..] else { panic!("one press") };
    assert_eq!(bell.pulses.len(), 3 * pulses(&doorbell()));
    // None is what is usual, as in Momentum. That is one for a remote that says something new each time.
    let [gates] = &sent(r#""/ext/subghz/gate.sub", 0"#)[..] else { panic!("one press") };
    assert_eq!(gates.pulses.len(), pulses(&gate()));

    let [tape] = &sent(r#""/ext/subghz/tape.sub""#)[..] else { panic!("once") };
    assert_eq!((tape.carrier.frequency, tape.pulses.len()), (315_000_000, 4));
    let [first, second] = &sent(r#""/any/subghz/tape.sub", 2"#)[..] else { panic!("twice") };
    // One is 21.5 ms long, and the clock of the test counts whole ones.
    let gap = second.started_at - first.started_at;
    assert!((221_000..=223_000).contains(&gap), "{gap}");
}

#[test]
fn a_counter_goes_on_in_its_file_before_it_goes_out() {
    let room = room();
    let script =
        with_radio(r#"radio.transmitFile("/ext/subghz/gate.sub"); radio.transmitFile("/ext/subghz/gate.sub");"#);
    assert_eq!(outcome(&room, &script).1, None);
    assert_eq!(counter(&room.device.card.file("subghz/gate.sub").expect("it is there")), Some(9));
    assert_eq!(on_air(&room).len(), 2);
}

#[test]
fn a_file_goes_out_however_it_was_recorded() {
    let own = "FuriHalSubGhzPresetCustom\nCustom_preset_module: CC1101\n\
               Custom_preset_data: 02 0D 03 07 08 32 0B 06 14 00 13 00 12 30 11 32 10 07 18 18 19 18 1D 91 1C 00 1B 07 \
               20 FB 22 11 21 B6 00 00 00 C0 00 00 00 00 00 00";
    let usual = ["Ook270Async", "Ook650Async", "2FSKDev238Async", "2FSKDev476Async"];
    let usual = usual.map(|preset| format!("FuriHalSubGhzPreset{preset}"));
    for preset in usual.iter().map(String::as_str).chain([own]) {
        let room = room();
        room.device.card.put("own.sub", file(preset, &doorbell()).as_bytes());
        assert_eq!(outcome(&room, &with_radio(r#"radio.transmitFile("/ext/own.sub");"#)).1, None, "{preset}");
        assert_eq!(on_air(&room).len(), 1);
    }
}

#[test]
fn back_silences_it_and_what_was_stopped_is_not_sent_again() {
    let room = room();
    let mut stage = staged(
        &room,
        &with_radio(r#"print(radio.transmitFile("/ext/subghz/bell.sub", 100)); print(radio.getState());"#),
    );
    stage.begin(true);
    stage.wait(300);
    assert!(room.device.radio.emitter.is_sending());
    stage.pause();
    assert!(!room.device.radio.emitter.is_sending());
    let before = on_air(&room);
    stage.begin(false);
    stage.wait(10_000);
    assert_eq!(on_air(&room), before);
    stage.does(Work::Printed { from: u32::MAX });
    assert_eq!(stage.text().0, "false\nIDLE");

    // Between two times of a recording it is the same.
    let mut stage = staged(&room, &with_radio(r#"print(radio.transmitFile("/ext/subghz/tape.sub", 3));"#));
    stage.begin(true);
    stage.wait(100);
    stage.pause();
    stage.begin(false);
    stage.wait(10_000);
    assert_eq!(on_air(&room).len(), before.len() + 1);
}

#[test]
fn to_listen_needs_nobody_and_to_send_does() {
    let listens = with_radio("radio.setRx(); print(radio.getRssi());");
    let sends = with_radio(r#"radio["transmit" + "File"]("/ext/subghz/bell.sub");"#);
    let says = |script: &str| {
        let room = room();
        let mut stage = staged(&room, script);
        stage.does(Work::Read { path: Line::of(SCRIPT), from: 0 });
        let Found::Script(uses) = stage.found[0] else { panic!("it is not said") };
        uses
    };
    let listening = Uses::default().with(Use::Listening).with(Use::Power);
    assert_eq!((says(&listens), says(&sends)), (listening, listening));
    assert_eq!(says(&with_radio("radio.transmitFile(path);")), listening.with(Use::Radio));

    let room = room();
    let mut stage = staged(&room, &listens);
    stage.run.uses = listening;
    room.has_yes.set(false);
    assert_eq!(stage.ends(), ("-100".to_owned(), None));

    // Its page does not say that it sends, so it stops before that. From then on the page does.
    let mut stage = staged(&room, &sends);
    stage.run.uses = listening;
    assert_eq!(stage.ends().1.expect("nobody said yes to that").why, Refusal::Unsaid.fault());
    stage.does(Work::Read { path: Line::of(SCRIPT), from: 0 });
    assert_eq!(stage.found[0], Found::Script(listening.with(Use::Radio)));
    // Whatever the page said, without the yes of somebody nothing goes out.
    stage.run.uses = Uses::ALL;
    assert_eq!(stage.ends().1.expect("nobody said yes to that").why, Refusal::Unsaid.fault());
    assert_eq!(on_air(&room), []);
}

#[test]
fn it_listens_again_after_a_pause() {
    let room = room();
    let script = with_radio(
        r#"
        radio.setFrequency(868350000);
        radio.setRx("FM476");
        for (;;) { delay(100); print(radio.getState(), radio.getRssi(), radio.getFrequency() > 868000000); }
    "#,
    );
    let mut stage = staged(&room, &script);
    stage.begin(true);
    stage.wait(150);
    stage.pause();
    room.device.radio.set_strength(-500);
    stage.begin(false);
    stage.wait(150);
    stage.pause();
    stage.does(Work::Printed { from: u32::MAX });
    let text = stage.text().0;
    let lines: Vec<_> = text.lines().collect();
    assert_eq!((lines[0], *lines.last().expect("it printed")), ("RX -100 true", "RX -50 true"));
}

#[test]
fn the_module_outside_is_the_one_that_works_until_the_script_says_otherwise() {
    let room = room();
    room.device.radio.set_module(true);
    assert_eq!(outcome(&room, &with_radio("print(radio.isExternal());")).0, "true");
    let inside = r#"let radio = require("subghz"); radio.setup({ radio: "internal" }); print(radio.isExternal());"#;
    assert_eq!(outcome(&room, inside).0, "false");

    // One that is pulled out is not another one in its place.
    let mut stage = staged(&room, &with_radio("radio.setRx(); delay(1000); radio.getRssi();"));
    stage.begin(true);
    room.device.radio.set_module(false);
    stage.wait(2000);
    assert_eq!(wrong(&stage), Some(Refusal::NoRadio.fault()));
    let outside = r#"require("subghz").setup({ radio: "external" });"#;
    assert_eq!(outcome(&room, outside).1, Some((Refusal::NoOutsideRadio.fault(), String::new())));
}

#[test]
fn a_script_hears_what_it_did_wrong_with_the_radio() {
    let wrong = |script: &str| outcome(&room(), script).1;
    let of = |refusal: Refusal| Some((refusal.fault(), String::new()));
    for call in [
        "end()",
        "setRx()",
        "setIdle()",
        "getState()",
        "getRssi()",
        "getFrequency()",
        "setFrequency(1)",
        "isExternal()",
    ] {
        assert_eq!(wrong(&format!("require(\"subghz\").{call};")), of(Refusal::NotSetUp), "{call}");
    }
    assert_eq!(wrong(&with_radio("radio.setup();")), of(Refusal::SetUp));
    assert_eq!(wrong(&with_radio("radio.end(); radio.setup(); radio.end(); radio.end();")), of(Refusal::NotSetUp));
    assert_eq!(wrong(&with_radio("radio.setRx(); radio.setFrequency(433920000);")), of(Refusal::NotIdle));
    assert_eq!(wrong(&with_radio("radio.setFrequency(500000000);")), of(Refusal::OutOfReach));
    assert!(matches!(wrong(&with_radio("radio.setFrequency(\"1\");")), Some((Fault::WrongArgument { .. }, _))));
    assert!(matches!(wrong(&with_radio("radio.setRx(\"AM\");")), Some((Fault::BadArgument(0), _))));
    assert!(matches!(wrong(&with_radio("radio.transmitFile(5);")), Some((Fault::WrongArgument { .. }, _))));
    let nothing = with_radio("print(radio.getRssi()); radio.setRx(); radio.setIdle(); print(radio.getRssi());");
    assert_eq!(outcome(&room(), &nothing), ("undefined\nundefined".to_owned(), None));
}

#[test]
fn a_script_hears_why_a_file_did_not_go_out() {
    let sends = |room: &stage::Room, path: &str| {
        let wrong = outcome(room, &with_radio(&format!("radio.transmitFile(\"{path}\");"))).1;
        assert_eq!(on_air(room), [], "{path}");
        wrong.expect("it cannot be sent")
    };
    let whole = file(AM650, &doorbell());
    let without = |field: &str| whole.lines().filter(|line| !line.starts_with(field)).collect::<Vec<_>>().join("\n");
    let silent = whole.replace("CAME", "iDo 117/111").replace("Bit: 12", "Bit: 48");
    let odd = "Preset: FuriHalSubGhzPresetCustom\nCustom_preset_module: CC1101\nCustom_preset_data: 02 0D 0B";
    let named = |refusal: Refusal, name: &str| (refusal.fault(), name.to_owned());
    let of = |refusal: Refusal| named(refusal, "/ext/a.sub");
    for (text, why) in [
        (without("Frequency"), named(Refusal::LacksField, "Frequency")),
        (without("Preset"), named(Refusal::LacksField, "Preset")),
        (without("Protocol"), named(Refusal::LacksField, "Protocol")),
        (without("Filetype"), named(Refusal::LacksField, "Filetype")),
        (whole.replace("SubGhz Key", "NFC"), of(Refusal::NotASignal)),
        (whole.replace("Version: 1", "Version: 9"), of(Refusal::NotASignal)),
        (whole.replace(AM650, "FuriHalSubGhzPresetNone"), of(Refusal::UnknownSignal)),
        (whole.replace(&format!("Preset: {AM650}"), odd), of(Refusal::BadSignal)),
        (whole.replace("Bit: 12", "Bit: 99"), of(Refusal::BadSignal)),
        (silent, of(Refusal::CannotBeSent)),
    ] {
        let room = room();
        room.device.card.put("a.sub", text.as_bytes());
        assert_eq!(sends(&room, "/ext/a.sub"), why, "{text}");
    }
    assert_eq!(sends(&room(), "/ext/none.sub"), named(Refusal::Unopened, "/ext/none.sub"));
    assert_eq!(sends(&room(), "/ext/u2f/key.sub").0, Fault::BadArgument(0));

    let bell = "/ext/subghz/bell.sub";
    for (region, why) in [(Some(Region::JAPAN), Refusal::NotInRegion), (None, Refusal::NoRegion)] {
        let room = room();
        room.device.radio.set_region(region);
        assert_eq!(sends(&room, bell), named(why, bell));
    }

    // One percent of an hour are 36 seconds, and this has more.
    let long = RECORDING.replace("500 -300 700 -20000", &format!("500 {}500 -500", "-1000000 ".repeat(45)));
    let band = Band { from: 314_000_000, to: 316_000_000, power: 14, duty: 1 };
    let portugal = room();
    portugal.device.radio.set_region(Some(Region::new(*b"PT", [band])));
    portugal.device.card.put("long.sub", long.as_bytes());
    let up = outcome(&portugal, &with_radio("radio.transmitFile(\"/ext/long.sub\");")).1;
    assert_eq!(up, Some(named(Refusal::RegionLimit(65), "/ext/long.sub")));

    let room = room();
    let mut stage = staged(&room, &with_radio("delay(100); radio.transmitFile(\"/ext/subghz/bell.sub\");"));
    stage.begin(true);
    room.device.radio.fail(Some(Untuned::NoRadio));
    stage.wait(1000);
    assert_eq!(wrong(&stage), Some(Refusal::NoRadio.fault()));
    assert_eq!(room.ending.take(), Some(Ending::Done));
}

#[test]
fn no_key_of_a_maker_is_heard_by_a_script() {
    let room = room();
    let flor = Code::new(Protocol::NiceFlorS, 52, 0x000e_dcba_9876_5432).expect("it fits");
    room.device.card.put("flor.sub", file(AM650, &flor).as_bytes());
    let sends = with_radio(r#"radio.transmitFile("/ext/flor.sub");"#);
    // Only that it is missing, and for which file.
    assert_eq!(outcome(&room, &sends).1, Some((Refusal::NoMakerKey.fault(), "/ext/flor.sub".to_owned())));
    assert_eq!(on_air(&room), []);
}
