// SPDX-License-Identifier: GPL-3.0-only

//! The program itself, as a script runs it.

mod common;

use std::{
    fs,
    process::{Command, Output},
    thread,
};

use common::Bench;
use oxiflipper_design::Key;
use oxiflipper_oxi::simulate::{Act, Notice};
use serde_json::{Value, json};

fn oxi(bench: &Bench, arguments: &[&str]) -> Output {
    let mut program = Command::new(env!("CARGO_BIN_EXE_oxi"));
    program.env("OXI_HOME", &bench.home).env("OXI_DEVICE", bench.flipper.address().to_string());
    program.args(arguments).output().expect("it runs")
}

/// The exit code, and what it says to a program.
fn json_of(bench: &Bench, arguments: &[&str]) -> (Option<i32>, Value) {
    let output = oxi(bench, &[&["--json"], arguments].concat());
    let said = serde_json::from_slice(&output.stdout);
    (output.status.code(), said.unwrap_or_else(|error| panic!("{error}: {output:?}")))
}

#[test]
fn a_script_knows_how_it_ended() {
    let bench = Bench::new("script", true);
    let list = ["files", "list", "/ext/infrared"];
    let (code, said) = json_of(&bench, &list);
    assert_eq!((code, &said["problem"]["code"]), (Some(4), &json!("NOT_PAIRED")));

    let paired = thread::scope(|scope| {
        let pairs = scope.spawn(|| oxi(&bench, &["pair", "--name", "script"]));
        bench.sees(|notice| matches!(notice, Notice::Asks { program, .. } if program == "script"));
        bench.flipper.act(Act::Yes);
        pairs.join().expect("it does not panic")
    });
    assert!(paired.status.success(), "{paired:?}");
    let (code, said) = json_of(&bench, &list);
    assert_eq!((code, &said["files"][0]["name"]), (Some(0), &json!("Television.ir")));

    assert_eq!(oxi(&bench, &["files", "list"]).status.code(), Some(2));
    assert_eq!(json_of(&bench, &["--device", "nowhere", "status"]).0, Some(2));
    assert_eq!(json_of(&bench, &["screen", "look"]).0, Some(7));

    let stopped = thread::scope(|scope| {
        let reads = scope.spawn(|| json_of(&bench, &["tag", "read"]));
        bench.sees(|notice| matches!(notice, Notice::Started { .. }));
        bench.flipper.act(Act::Press(Key::Back));
        reads.join().expect("it does not panic")
    });
    assert_eq!((stopped.0, &stopped.1["state"]), (Some(5), &json!("STOPPED")));
    let (code, said) = json_of(&bench, &["job", "get", "1"]);
    assert_eq!((code, &said["problem"]), (Some(5), &stopped.1["problem"]));
}

#[test]
fn a_file_goes_there_and_comes_back() {
    let (bench, _) = Bench::paired("copies", false);
    let path = |name: &str| bench.home.join(name).to_string_lossy().into_owned();
    let content: Vec<u8> = (0..=255).cycle().take(3_000).collect();
    fs::write(path("there"), &content).expect("a file");
    assert!(oxi(&bench, &["files", "put", &path("there"), "/ext/a.bin"]).status.success());
    assert!(oxi(&bench, &["files", "get", "/ext/a.bin", &path("back")]).status.success());
    assert!(fs::read(path("back")).expect("a file") == content);
    assert_eq!(
        oxi(&bench, &["files", "get", "/ext/a.bin", &path("back")]).status.code(),
        Some(1),
        "it is there already"
    );
    assert!(oxi(&bench, &["files", "get", "/ext/a.bin", "-"]).stdout == content);
}
