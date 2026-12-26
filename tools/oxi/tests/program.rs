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

/// A PNG of one row, dark at its ends.
fn png() -> Vec<u8> {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, 8, 1);
    encoder.set_color(png::ColorType::Grayscale);
    encoder.set_depth(png::BitDepth::One);
    let mut writer = encoder.write_header().expect("a header");
    writer.write_image_data(&[0b0111_1110]).expect("the dots");
    writer.finish().expect("the end");
    file
}

#[test]
fn a_folder_of_pictures_becomes_a_theme() {
    let bench = Bench::new("theme", false);
    let theme = bench.home.join("Rain");
    let icons = theme.join("Icons/Archive");
    fs::create_dir_all(&icons).expect("there is room");
    fs::write(icons.join("dir_10px.png"), png()).expect("a file");
    let folder = theme.to_string_lossy();
    let (code, said) = json_of(&bench, &["theme", "pack", &folder]);
    let made = bench.home.join("asset_packs/Rain").canonicalize().expect("it was made");
    let theme = &said["themes"][0];
    assert_eq!(
        (code, &theme["saved"], &theme["icons"], &theme["problems"]),
        (Some(0), &json!(made), &json!(1), &json!([]))
    );
    let icon = fs::read(made.join("Icons/Archive/dir_10px.bmx")).expect("it was made");
    assert_eq!(icon, [8, 0, 0, 0, 1, 0, 0, 0, 0, 0b1000_0001]);

    // Somebody else changes it, and a picture is damaged.
    fs::write(made.join("Icons/Archive/mine.txt"), "mine").expect("a file");
    let (code, said) = json_of(&bench, &["theme", "pack", &folder]);
    assert_eq!((code, said["problem"]["code"].is_string()), (Some(1), true));
    fs::write(icons.join("ir_10px.png"), &png()[..30]).expect("a file");
    let (code, said) = json_of(&bench, &["theme", "pack", &folder, "--over"]);
    let theme = &said["themes"][0];
    assert_eq!((code, &theme["saved"]), (Some(1), &Value::Null));
    assert_eq!(theme["problems"][0]["files"], json!(["Icons/Archive/ir_10px.png"]));
    assert!(made.join("Icons/Archive/mine.txt").exists(), "nothing was made, so what was there stays");

    let picture = bench.home.join("look.png").to_string_lossy().into_owned();
    let (code, said) = json_of(&bench, &["theme", "check", &made.to_string_lossy(), "--preview", &picture]);
    assert_eq!((code, &said["preview"]["rows"]), (Some(0), &json!(["icons"])));
    assert!(fs::read(&picture).expect("it was drawn").starts_with(b"\x89PNG"));
}
