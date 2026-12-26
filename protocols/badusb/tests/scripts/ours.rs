// SPDX-License-Identifier: GPL-3.0-only

//! What Momentum has no answer for: checking a script, files of any length, and what the person and the computer do.

use crate::player::{Event, STARTED, Seen, Setup, play};
use oxiflipper_badusb::{BuiltIn, Check, Doing, Doubt, End, Fault, Layout, Problem, Run, Step, Summary, Trouble};
use oxiflipper_hid::Lamps;
use proptest::prelude::*;

const DARK: Lamps = Lamps { num_lock: false, caps_lock: false, scroll_lock: false };

fn check(script: &[u8]) -> (Vec<Problem>, Summary) {
    let mut problems = Vec::new();
    let mut check = Check::new(&Layout::US);
    check.read(script, |problem| problems.push(problem));
    let summary = check.finish(|problem| problems.push(problem));
    (problems, summary)
}

fn typed(script: &str) -> String {
    play(script.as_bytes(), &Setup::default()).typed
}

#[test]
fn a_check_finds_each_problem_where_it_is() {
    let long = format!("DELAY {}", "0".repeat(200));
    let lines: &[(&str, Option<Trouble>)] = &[
        ("REM the first command is far below", None),
        ("", None),
        ("  ID 1234:abcd Someone:Something", None),
        ("ID 1234:abcd Someone:Something", Some(Trouble::Doubt(Doubt::IdentityTooLate))),
        ("BLE_ID nobody", Some(Trouble::Doubt(Doubt::IdentityNotUnderstood))),
        ("REPEAT 2", Some(Trouble::Doubt(Doubt::NothingToRepeat))),
        ("STRING ol\u{e1}, fa\u{e7}a", Some(Trouble::Doubt(Doubt::NotTyped('\u{e1}')))),
        ("STRING cd ", Some(Trouble::Doubt(Doubt::SpacesAtEnd))),
        ("ALTSTRING a\tb", Some(Trouble::Doubt(Doubt::NotTyped('\t')))),
        ("STRING", Some(Trouble::Doubt(Doubt::NothingToType))),
        ("DELAY 100ms", Some(Trouble::Doubt(Doubt::MoreText))),
        ("ENTER now", Some(Trouble::Doubt(Doubt::MoreText))),
        ("RELEASE a", Some(Trouble::Doubt(Doubt::NotHeld))),
        ("HELLO", Some(Trouble::Fault(Fault::Unknown))),
        (&long, Some(Trouble::Fault(Fault::LineTooLong))),
        ("MOUSEMOVE 10", Some(Trouble::Fault(Fault::MissingValue))),
        ("MOUSESCROLL", Some(Trouble::Fault(Fault::MissingValue))),
        ("DELAY soon", Some(Trouble::Fault(Fault::NotANumber))),
        ("DELAY 4294967296", Some(Trouble::Fault(Fault::NumberTooBig))),
        ("ALTCHAR 01234567890", Some(Trouble::Fault(Fault::NumberTooBig))),
        ("GUI \u{e7}", Some(Trouble::Fault(Fault::NoKey('\u{e7}')))),
        ("STRING the last line has no end", None),
    ];
    let script = lines.iter().map(|(line, _)| *line).collect::<Vec<_>>().join("\r\n");
    let (problems, summary) = check(script.as_bytes());

    let wanted: Vec<(u32, &str, Trouble)> =
        (1..).zip(lines).filter_map(|(number, (line, what))| Some((number, *line, (*what)?))).collect();
    let found: Vec<(u32, &str, Trouble)> = problems
        .iter()
        .map(|problem| {
            let start = usize::try_from(problem.place.offset).expect("it is small");
            let line = script[start..].lines().next().expect("a line starts there");
            (problem.place.line, line, problem.what)
        })
        .collect();
    assert_eq!(found, wanted);
    assert_eq!(summary.lines, u32::try_from(lines.len()).expect("they are few"));
    assert!(summary.identity.is_some() && !summary.can_finish);
}

#[test]
fn six_keys_are_the_most_for_a_check_too() {
    let hold = "HOLD a\nHOLD b\nHOLD c\nHOLD d\nHOLD e\n";
    for (line, wanted) in [
        ("SYSRQ g", Some(Fault::TooManyKeys)),
        ("GLOBE f", None),
        ("HOLD CTRL SHIFT f", None),
        ("HOLD f\nSTRING f", Some(Fault::TooManyKeys)),
        ("HOLD f\nENTER", Some(Fault::TooManyKeys)),
        ("HOLD f\nHOLD LEFTCLICK\nMOUSEMOVE 1 1\nMEDIA MUTE", None),
    ] {
        let (problems, _) = check(format!("{hold}{line}").as_bytes());
        let fault = problems.iter().find_map(|problem| match problem.what {
            Trouble::Fault(fault) => Some(fault),
            Trouble::Doubt(_) => None,
        });
        assert_eq!(fault, wanted, "{line}");
    }
}

#[test]
fn a_text_that_cannot_be_typed_is_not_taken_for_the_one_before_it() {
    let script = "STRING abc\nHOLD a\nHOLD b\nHOLD c\nHOLD d\nHOLD e\nHOLD f\nSTRING def ";
    let found: Vec<(u32, Trouble)> = check(script.as_bytes()).0.iter().map(|p| (p.place.line, p.what)).collect();
    assert_eq!(found, [(8, Trouble::Fault(Fault::TooManyKeys)), (8, Trouble::Doubt(Doubt::SpacesAtEnd))]);
}

#[test]
fn num_lock_is_lit_for_the_keypad_and_put_out_again() {
    let codes = "0104 0104005F 0104 0104005A 0104 01";
    let script = b"ALTCHAR 72\nALTSTRING H\nENTER";
    let after = "01000028 01";
    let with = |lamps| play(script, &Setup { lamps, ..Setup::default() }).typed;
    let tap = "01000053 01";
    assert_eq!(with(None), format!("{codes} {codes} {after}"));
    assert_eq!(with(Some(Lamps { num_lock: true, ..DARK })), format!("{codes} {codes} {after}"));
    assert_eq!(with(Some(DARK)), format!("{tap} {codes} {codes} {after} {tap}"));

    // It is as the person had it for as long as they may type themselves.
    let events = [(100, Event::Pause), (300, Event::Pause)];
    let paused =
        play(b"ALTCHAR 72\nDELAY 200\nALTCHAR 72", &Setup { lamps: Some(DARK), events: &events, ..Setup::default() });
    let code = "0104 0104005F 0104 0104005A 0104 01";
    assert_eq!(paused.typed, format!("{tap} {code} +100 {tap} +200 {tap} +100 {code} {tap}"));
}

#[test]
fn a_text_of_any_length_is_typed_and_repeated_from_the_file() {
    let text = "a  b\t c   ".repeat(500);
    let script = format!("STRING x{text}\nREPEAT 2\nENTER");
    let once = typed(&format!("STRING x{}", text.trim_end()));
    assert_eq!(once.split(' ').count(), (1 + text.trim_end().len()) * 2);
    assert_eq!(typed(&script), format!("{once} {once} {once} 01000028 01"));
}

/// Those in `assets/card`, which go to the card of the person.
#[test]
fn the_examples_run_to_their_end_on_every_keyboard() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/card/badusb/Demos");
    let files = std::fs::read_dir(folder).expect("they are there");
    for file in files.map(|file| file.expect("it is there").path()) {
        let script = std::fs::read(&file).expect("it can be read");
        for keyboard in BuiltIn::ALL {
            let layout = keyboard.layout();
            let mut check = Check::new(&layout);
            let name = file.display();
            check.read(&script, |problem| panic!("{name} with {}: {problem:?}", keyboard.name));
            let Summary { can_finish, .. } = check.finish(|problem| panic!("{name}: {problem:?}"));
            assert!(can_finish, "{name}");
        }
    }
}

#[test]
fn it_waits_until_the_computer_listens() {
    let mut run = Run::new(&Layout::US);
    assert_eq!(run.next(0), Step::Idle);
    run.connected(100);
    assert_eq!(run.next(100), Step::Wait { until: 1600 });
    run.disconnected(800);
    assert_eq!(run.next(1600), Step::Idle);
    assert_eq!(run.status(1600).doing, Doing::AwaitsComputer);
    run.connected(2000);
    assert_eq!(run.next(3500), Step::Read { offset: 0 });
    assert_eq!(run.status(3500).elapsed_ms, 0);
}

#[test]
fn the_time_at_work_has_no_pauses() {
    let script = b"DELAY 500\nWAIT_FOR_BUTTON_PRESS\nDELAY 100";
    let events = [(200, Event::Pause), (900, Event::Pause), (5000, Event::Ok)];
    let Seen { end, line, elapsed, .. } = play(script, &Setup { events: &events, ..Setup::default() });
    assert_eq!((end, line, elapsed), (Some(End::Done), 3, 600));
}

/// Lines that are good, and some that are not, so that scripts of them get far.
fn line() -> impl Strategy<Value = String> {
    prop_oneof![
        "(STRING|STRINGLN|ALTSTRING|REM) [ -~\u{e9}\t]{0,40}",
        "(HOLD|RELEASE|GLOBE|) ?(CTRL |SHIFT-|ALT |){0,2}(a|b|c|ENTER|LEFTCLICK|\\+)",
        "(DELAY|DEFAULT_DELAY|STRING_DELAY|DEFAULT_STRING_DELAY|REPEAT) [0-3]{1,2}",
        "(MOUSEMOVE -?[0-9]{1,3} [0-9]{1,3}|MOUSESCROLL -?[0-9]{1,3}|MEDIA MUTE|SYSRQ b|ALTCHAR [0-9]{1,4})",
        "[ -~]{0,8}",
        "",
    ]
}

fn script() -> impl Strategy<Value = String> {
    (prop::collection::vec(line(), 0..12), "(\n|\r\n)").prop_map(|(lines, end)| lines.join(&end))
}

/// What is pressed after all these reports.
fn is_pressed_in_the_end(typed: &str) -> bool {
    let last = |number: &str| typed.split(' ').rfind(|word| word.starts_with(number)).map(str::to_owned);
    // The bytes after the buttons of a mouse are how far it goes, and it does not go on by itself.
    let buttons = last("02").is_some_and(|word| word.get(2..4).is_some_and(|buttons| buttons != "00"));
    buttons || last("01").is_some_and(|word| word != "01") || last("03").is_some_and(|word| word != "03")
}

fn last_event() -> impl Strategy<Value = Event> {
    prop::sample::select(vec![Event::Ok, Event::Pause, Event::Unreadable])
}

proptest! {
    #[test]
    fn how_a_file_is_cut_changes_nothing(script in script(), part in 1..300_usize) {
        let whole = play(script.as_bytes(), &Setup::default());
        let cut = play(script.as_bytes(), &Setup { part, ..Setup::default() });
        prop_assert_eq!(whole.typed, cut.typed);
        prop_assert_eq!(whole.end, cut.end);
    }

    #[test]
    fn a_script_stops_where_the_check_says(script in script()) {
        let (problems, summary) = check(script.as_bytes());
        let fault = problems.iter().find_map(|problem| match problem.what {
            Trouble::Fault(fault) => Some(End::Fault(problem.place, fault)),
            Trouble::Doubt(_) => None,
        });
        prop_assert_eq!(summary.can_finish, fault.is_none());
        let seen = play(script.as_bytes(), &Setup::default());
        prop_assert_eq!(seen.end, Some(fault.unwrap_or(End::Done)));
        if summary.can_finish {
            prop_assert_eq!(seen.elapsed, summary.length.waits_ms);
        }
    }

    #[test]
    fn no_key_stays_down(script in script(), pause in 0..50_u64, stop in 0..200_u64, last in last_event()) {
        let events = [(pause, Event::Pause), (pause + stop, last)];
        for lamps in [None, Some(DARK)] {
            let seen = play(script.as_bytes(), &Setup { lamps, events: &events, ..Setup::default() });
            prop_assert!(seen.end.is_some());
            prop_assert!(!is_pressed_in_the_end(&seen.typed), "{}", seen.typed);
        }
    }

    /// Whatever the file holds, each call ends, and says something.
    #[test]
    fn any_bytes_are_a_script(script in prop::collection::vec(any::<u8>(), 0..400)) {
        check(&script);
        let mut run = Run::new(&Layout::US);
        run.connected(0);
        let mut now = STARTED;
        for _ in 0..2000 {
            match run.next(now) {
                Step::Read { offset } => run.read(&script[usize::try_from(offset).expect("it is small")..]),
                Step::Wait { until } => now = until,
                Step::Send(_) => {}
                Step::Idle | Step::Over(_) => break,
            }
        }
    }
}
