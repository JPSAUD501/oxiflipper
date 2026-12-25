// SPDX-License-Identifier: GPL-3.0-only

//! What our engine does with a script, against what mJS did with it. `tools/mjs` says how the answers are recorded.

extern crate alloc;

mod shell;

use shell::cases;

#[test]
fn every_script_does_what_it_does_on_mjs() {
    let mut wrong = String::new();
    for topic in cases::TOPICS {
        let golden = oxiflipper_golden::open(&format!("script/{topic}"));
        let scripts = cases::read(topic);
        assert_eq!(scripts.len(), golden.cases().len(), "{topic} was changed and not recorded again");
        for (case, recorded) in scripts.iter().zip(golden.cases()) {
            assert_eq!(case.name, recorded.name(), "{topic} was changed and not recorded again");
            let theirs = String::from_utf8_lossy(&recorded.quoted("output")).into_owned();
            let ours = cases::run_ours(&case.source).to_string();
            match &case.ours {
                None if ours != theirs => {
                    wrong += &format!("{topic} {}\n{}mJS:\n{theirs}ours:\n{ours}\n", case.name, case.source);
                }
                Some(meant) if cases::trimmed(&ours) != *meant => {
                    wrong += &format!("{topic} {}\n{}meant:\n{meant}ours:\n{ours}\n", case.name, case.source);
                }
                Some(_) => assert_ne!(ours, theirs, "{topic} {} is no difference", case.name),
                None => {}
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// Momentum's own examples, in a made-up world that answers from a list, with the memory that a script has on the device.
#[test]
fn every_example_does_what_it_does_on_mjs() {
    let golden = oxiflipper_golden::open("script/sessions");
    let names: Vec<&str> = golden.cases().iter().map(|case| case.name()).collect();
    assert_eq!(cases::session_names(), names, "a session was added and not recorded");
    for case in golden.cases() {
        let ours = cases::run_session(case.name(), 48 * 1024, 97);
        let mut ours = ours.lines();
        for theirs in case.all("line").map(oxiflipper_golden::unquote) {
            let theirs = String::from_utf8_lossy(&theirs).into_owned();
            assert_eq!(ours.next(), Some(theirs.as_str()), "{}", case.name());
        }
        assert_eq!(ours.next(), None, "{}", case.name());
    }
}
