// SPDX-License-Identifier: GPL-3.0-only

//! A script that goes from a computer to a Flipper, with the program as somebody types it.

mod common;

use std::{fs, process::Stdio, thread};

use common::{Bench, json_of, oxi_in, program};
use oxiflipper_design::Key;
use oxiflipper_oxi::simulate::{Act, Notice};
use serde_json::{Value, json};

/// Starts what is in a folder, and does this while it runs.
fn start(bench: &Bench, arguments: &[&str], meanwhile: impl FnOnce()) -> (Option<i32>, Value) {
    thread::scope(|scope| {
        let starts = scope.spawn(|| json_of(bench, &[&["script", "start"], arguments].concat()));
        bench.sees(|notice| matches!(notice, Notice::Started { operation: "script.run", .. }));
        meanwhile();
        starts.join().expect("it does not panic")
    })
}

#[test]
fn a_script_is_begun_sent_and_run() {
    let (bench, device) = Bench::paired("scripts", true);
    for name in ["Hello", "Other"] {
        assert!(oxi_in(&bench, &bench.home, &["script", "new", name]).status.success());
    }
    let [hello, other] = ["Hello", "Other"].map(|name| bench.home.join(name).to_string_lossy().into_owned());
    let ends = || (0..20).for_each(|_| bench.flipper.pass(100));
    let (code, said) = start(&bench, &[&hello], ends);
    assert_eq!((code, &said["end"], &said["path"]), (Some(0), &json!("DONE"), &json!("/ext/apps/Scripts/Hello.ts")));
    assert_eq!(said["printed"], "Nothing runs in a simulated Flipper.\n");
    let there = device.read_file("/ext/apps/Scripts/Hello.ts").expect("it is there");
    assert_eq!(there, fs::read(bench.home.join("Hello/Hello.ts")).expect("it is here"));

    let is_paused = |script: &str| {
        let (code, said) = start(&bench, &[script], || bench.flipper.act(Act::Press(Key::Back)));
        assert_eq!((code, &said["problem"]["code"]), (Some(5), &json!("STOPPED_BY_PERSON")));
        // Back keeps programs out for a while, and the first one that comes after that is told so once more.
        (0..200).for_each(|_| bench.flipper.pass(100));
        assert_eq!(json_of(&bench, &["script", "end"]).0, Some(5));
    };
    is_paused(&hello);
    let (code, said) = json_of(&bench, &["script", "start", &other]);
    assert_eq!((code, &said["problem"]["code"]), (Some(6), &json!("BUSY")), "the other one is paused: {said}");
    assert!(!device.is_there("/ext/apps/Scripts/Other.ts").expect("it answers"), "nothing changed on the card");
    assert_eq!(start(&bench, &[&other, "--replace"], ends).1["end"], "DONE");
    // Once more: the one that is paused is itself, and is in nobody's way.
    is_paused(&other);
    assert_eq!(start(&bench, &[&other], ends).1["end"], "DONE");
}

/// As with Ctrl+C in the terminal.
#[test]
fn a_script_stops_when_the_program_that_began_it_is_gone() {
    let (bench, _) = Bench::paired("gone", true);
    assert!(oxi_in(&bench, &bench.home, &["script", "new", "Hello"]).status.success());
    let mut starts = program(&bench);
    starts.args(["script", "start"]).arg(bench.home.join("Hello")).stdout(Stdio::null()).stderr(Stdio::null());
    let mut starts = starts.spawn().expect("it runs");
    let begun = bench.sees(|notice| matches!(notice, Notice::Started { operation: "script.run", .. }));
    let Notice::Started { job, .. } = begun else { panic!("nothing began") };
    starts.kill().and_then(|()| starts.wait()).expect("it was there");
    bench.sees(|notice| *notice == Notice::Ended { job });
}
