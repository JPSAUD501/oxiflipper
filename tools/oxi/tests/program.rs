// SPDX-License-Identifier: GPL-3.0-only

//! The program itself, as a script runs it.

mod common;

use std::{
    fs::{self, File},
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
fn the_flipper_gets_the_keys_without_the_secret_part() {
    let (bench, _) = Bench::paired("find", false);
    let folder = bench.home.join("folder");
    fs::create_dir(&folder).expect("there is room");
    let made = Command::new(env!("CARGO_BIN_EXE_oxi"))
        .env("OXI_HOME", &bench.home)
        .env("OXI_DEVICE", bench.flipper.address().to_string())
        .current_dir(&folder)
        .args(["--json", "find", "keys", "--name", "bag", "--rotate", "2", "--to-flipper"])
        .output()
        .expect("it runs");
    let said: Value = serde_json::from_slice(&made.stdout).unwrap_or_else(|error| panic!("{error}: {made:?}"));
    let path = |part: &str| said["keys"][0][part].as_str().expect("where it is").to_owned();
    let private = fs::read_to_string(folder.join(path("private"))).expect("it is here");
    let (_, there) = json_of(&bench, &["files", "read", &path("public")]);
    let public = there["text"].as_str().expect("it is text");
    assert_eq!(public.lines().filter(|line| line.starts_with("Public key: ")).count(), 2);
    let without: Vec<_> = private.lines().filter(|line| !line.starts_with("Private")).collect();
    assert_eq!(public.lines().collect::<Vec<_>>(), without);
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

#[test]
fn a_picture_is_on_the_display_until_back() {
    let (bench, _) = Bench::paired("draw", false);
    let path = bench.home.join("half.png");
    let mut png = png::Encoder::new(File::create(&path).expect("a file"), 128, 64);
    png.set_color(png::ColorType::Grayscale);
    let dots: Vec<u8> = (0..128 * 64).map(|at| if at % 128 < 64 { 0 } else { 255 }).collect();
    png.write_header().and_then(|mut png| png.write_image_data(&dots)).expect("a picture");
    let path = path.to_string_lossy().into_owned();
    let middle = || bench.flipper.show().lines().nth(16).unwrap_or_default().to_owned();

    let ended = thread::scope(|scope| {
        let draws = scope.spawn(|| oxi(&bench, &["--json", "screen", "draw", &path]));
        bench.sees(|notice| *notice == Notice::Acts("test".into()));
        assert!(!middle().contains(&"\u{2588}".repeat(60)), "the person reads first who has the display");
        bench.flipper.act(Act::Press(Key::Up));
        bench.flipper.pass(2_000);
        let shown = middle();
        assert!(shown.contains(&"\u{2588}".repeat(60)) && shown.chars().skip(64).take(60).all(|dot| dot == ' '));
        bench.flipper.act(Act::Press(Key::Ok));
        bench.flipper.act(Act::Press(Key::Back));
        draws.join().expect("it does not panic")
    });
    assert_eq!(ended.status.code(), Some(5), "{ended:?}");
    let said = String::from_utf8(ended.stdout).expect("it is text");
    let said: Vec<Value> = said.lines().map(|line| line.parse().expect("each line is JSON")).collect();
    let pressed = ["PRESS", "SHORT", "RELEASE"].map(|r#type| json!({ "key": "OK", "type": r#type }));
    let (last, keys) = said.split_last().expect("it says why it ended");
    assert_eq!(keys, pressed, "a key that came before the picture is for nobody");
    assert_eq!(last["problem"]["code"], "STOPPED_BY_PERSON");
    assert!(!middle().contains(&"\u{2588}".repeat(60)));
}
