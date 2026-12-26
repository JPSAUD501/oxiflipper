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

/// A PNG with a letter for each dot: "#" is dark, "." is light, and a blank is not there.
fn png(rows: &[&str]) -> Vec<u8> {
    let dots = rows.iter().flat_map(|row| row.bytes()).flat_map(|dot| match dot {
        b'#' => [0, 0, 0, 255],
        b'.' => [255; 4],
        _ => [0; 4],
    });
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, rows[0].len() as u32, rows.len() as u32);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().expect("a header");
    writer.write_image_data(&dots.collect::<Vec<u8>>()).expect("the dots");
    writer.finish().expect("the end");
    file
}

#[test]
fn a_folder_of_pictures_becomes_a_theme() {
    const LIST: &str = "Filetype: Flipper Animation Manifest\r\nVersion: 1\r\n\r\nName: Wave\r\nMin butthurt: 0\r\n\
        Max butthurt: 14\r\nMin level: 1\r\nMax level: 30\r\nWeight: 3\r\n";
    const META: &str = "Filetype: Flipper Animation\nVersion: 1\n\nWidth: 9\nHeight: 2\nPassive frames: 2\n\
        Active frames: 0\nFrames order: 0 1\nActive cycles: 0\nFrame rate: 2\nDuration: 3600\nActive cooldown: 0\n\n\
        Bubble slots: 0\n";
    let bench = Bench::new("theme", false);
    let theme = bench.home.join("Rain");
    let put = |path: &str, bytes: &[u8]| {
        let path = theme.join(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("there is room");
        fs::write(path, bytes).expect("a file");
    };
    let picture = png(&["#.#.#.#.#", "## .    #"]);
    let letters = oxiflipper_golden::open("packs/letters");
    let font =
        letters.cases().iter().find(|case| case.get("path").ends_with("/Secondary.u8f")).expect("it was recorded");
    let font = font.hex("font");
    // As in C, where each text has a zero at its end.
    let text: String =
        font.strip_suffix(&[0]).unwrap_or(&font).iter().map(|byte| format!("\\{byte:o}\"\n  \"")).collect();
    put("Fonts/Secondary.c", format!("const uint8_t it[9] U8G2_FONT_SECTION(\"it\") = \n  \"{text}\";\n").as_bytes());
    put("Icons/Archive/dir_10px.png", &picture);
    put("Icons/Archive/ir_10px.png", &png(&[&"#".repeat(129)]));
    put("Icons/Archive/Nfc_10px/frame_rate", b"3\n");
    put("Icons/Archive/Nfc_10px/frame_2.png", &picture);
    put("Icons/Archive/Nfc_10px/frame_10.png", &png(&["#########", "#########"]));
    put("Anims/manifest.txt", LIST.as_bytes());
    put("Anims/Wave/meta.txt", META.as_bytes());
    put("Anims/Wave/frame_0.png", &picture);
    put("Anims/Wave/frame_01.PNG", &picture);
    put("Anims/Other/meta.txt", META.as_bytes());

    let folder = theme.to_string_lossy();
    let (code, _) = json_of(&bench, &["theme", "pack", &folder]);
    let to = bench.home.join("asset_packs/Rain");
    assert!(code == Some(1) && !to.exists(), "nobody said yes");

    let expected = json!({
        "name": "Rain", "letters": 1, "icons": 2, "animations": 1, "unused_icons": 0,
        "left_out": [
            { "file": "Anims/Other", "why": "NOT_LISTED" },
            { "file": "Icons/Archive/ir_10px.png", "why": "TOO_BIG" },
        ],
    });
    assert_eq!(json_of(&bench, &["theme", "check", &folder]), (Some(0), expected.clone()));
    let (code, said) = json_of(&bench, &["theme", "pack", &folder, "--yes"]);
    let mut made = expected;
    made["folder"] = json!(to.canonicalize().expect("it was made"));
    assert_eq!((code, &said["themes"][0]), (Some(0), &made));

    let file = |path: &str| fs::read(to.join(path)).expect("it was made");
    let rows = [0b0101_0101, 1, 0b0000_0011, 1];
    assert_eq!(file("Icons/Archive/dir_10px.bmx"), [&[9, 0, 0, 0, 2, 0, 0, 0, 0][..], &rows].concat());
    assert_eq!(file("Icons/Archive/Nfc_10px/frame_00.bm"), [&[0][..], &rows].concat());
    assert_eq!(file("Icons/Archive/Nfc_10px/meta"), [9_u32, 2, 3, 2].map(u32::to_le_bytes).concat());
    assert_eq!(file("Anims/Wave/frame_1.bm"), [&[0][..], &rows].concat());
    assert_eq!(file("Anims/manifest.txt"), LIST.replace('\r', "").as_bytes());
    assert!(file("Fonts/Secondary.u8f") == [font.strip_suffix(&[0]).unwrap_or(&font), &[0]].concat());

    // It is a theme already, so all of it is there again, and nothing is wrong with it.
    let (code, said) = json_of(&bench, &["theme", "check", &to.to_string_lossy()]);
    assert_eq!((code, &said["left_out"], &said["animations"]), (Some(0), &json!([]), &json!(1)));
}
