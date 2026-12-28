// SPDX-License-Identifier: GPL-3.0-only

//! Apps and firmwares that go from a computer to a Flipper, with the program as somebody types it.

mod common;

use std::{collections::BTreeMap, fs, path::Path, process::Command, thread};

use common::{Bench, json_of, oxi, oxi_in};
use oxiflipper_bundle::{Parts, archive, gzip, image, updater};
use oxiflipper_calls::{VERSION, Written};
use oxiflipper_design::Key;
use oxiflipper_hash::sha256;
use oxiflipper_oxi::simulate::{Act, Notice};
use oxiflipper_rescue::{PAGE, Page};
use oxiflipper_sandbox::{Head, Sizes};
use oxiflipper_starter::Starter;
use serde_json::{Value, json};

/// The file of an app that never runs: only what it says of itself is true.
fn app(version: &str) -> Vec<u8> {
    let Written { length, bytes } = Written::of::<Starter>(version, "Somebody");
    let card = &bytes[..length.into()];
    let sizes = Sizes { code: 8, stack: 1024, data: 0, zeros: 0, moves: 0 };
    let mut head = Head { calls: VERSION, card: length, sizes, list: 0, hash: [0; 32] };
    let body = [card, &[0; 8]].concat();
    head.hash = sha256(&[&head.write()[..Head::HASHED], &body]);
    [&head.write()[..], &body].concat()
}

/// Puts it in a file of this computer.
fn file(bench: &Bench, name: &str, content: &[u8]) -> String {
    let path = bench.home.join(name);
    fs::write(&path, content).expect("there is room");
    path.to_string_lossy().into_owned()
}

fn names(bench: &Bench, folder: &str) -> Vec<String> {
    let (_, said) = json_of(bench, &["files", "list", folder]);
    let files = said["files"].as_array().expect("a list");
    files.iter().map(|file| file["name"].as_str().expect("a name").into()).collect()
}

#[test]
fn a_new_version_takes_the_place_of_the_old_one() {
    let (bench, _) = Bench::paired("versions", true);
    let (old, new) = (file(&bench, "old.oxi", &app("0.1.0")), file(&bench, "new.oxi", &app("0.2.0")));
    assert_eq!(json_of(&bench, &["app", "put", &old]).1["replaced_version"], "");
    assert_eq!(json_of(&bench, &["app", "put", &new]).1["replaced_version"], "0.1.0");
    assert_eq!(names(&bench, "/ext/apps/Tools"), ["starter.oxi"], "nothing else stays behind");
    let (_, said) = json_of(&bench, &["app", "list"]);
    let apps = said["apps"].as_array().expect("a list");
    assert_eq!((apps.len(), &apps[0]["id"], &apps[0]["version"]), (1, &json!("starter"), &json!("0.2.0")));

    assert!(json_of(&bench, &["app", "remove", "starter"]).1["trash"].as_u64().is_some_and(|number| number > 0));
    assert_eq!(json_of(&bench, &["app", "list"]).1["apps"], json!([]));
    let (code, said) = json_of(&bench, &["app", "remove", "starter"]);
    assert_eq!((code, &said["problem"]["code"]), (Some(1), &json!("NOT_FOUND")));
}

#[test]
fn an_app_that_is_open_closes_for_its_new_version() {
    let (bench, _) = Bench::paired("open", true);
    let (old, new) = (file(&bench, "old.oxi", &app("0.1.0")), file(&bench, "new.oxi", &app("0.2.0")));
    let (first, put) = thread::scope(|scope| {
        let runs = scope.spawn(|| json_of(&bench, &["app", "run", &old]));
        bench.sees(|notice| matches!(notice, Notice::Started { operation: "app.start", .. }));
        assert_eq!(json_of(&bench, &["app", "status"]).1["id"], "starter");
        let put = json_of(&bench, &["app", "put", &new]);
        (runs.join().expect("it does not panic"), put)
    });
    assert_eq!((first.0, &first.1["refusal"]), (Some(0), &json!("")), "it closed as it should");
    assert_eq!((put.0, &put.1["replaced_version"]), (Some(0), &json!("0.1.0")));

    let (code, said) = json_of(&bench, &["app", "run", &new, "--for", "0", "--with", "/ext/infrared/Television.ir"]);
    assert_eq!((code, &said["version"]), (Some(0), &json!("0.2.0")));
    assert_eq!(json_of(&bench, &["app", "status"]).1["state"], "NONE");
    assert_eq!(oxi(&bench, &["app", "run", &new, "--with", "/ext/nothing.txt"]).status.code(), Some(1));

    let stopped = thread::scope(|scope| {
        let runs = scope.spawn(|| json_of(&bench, &["app", "run", &new]));
        bench.sees(|notice| matches!(notice, Notice::Started { operation: "app.start", .. }));
        bench.flipper.act(Act::Press(Key::Back));
        runs.join().expect("it does not panic")
    });
    assert_eq!((stopped.0, &stopped.1["problem"]["code"]), (Some(5), &json!("STOPPED_BY_PERSON")));
}

#[test]
fn what_is_no_app_stays_on_the_computer() {
    let (bench, _) = Bench::paired("no-app", true);
    let whole = app("0.1.0");
    for (content, words) in [
        (&b"\x7FELF and more"[..], "another firmware"),
        (b"hello", "not an app"),
        (&whole[..whole.len() - 1], "not whole"),
    ] {
        let (code, said) = json_of(&bench, &["app", "put", &file(&bench, "it.oxi", content)]);
        let said = said["problem"]["says"].as_str().expect("a sentence");
        assert!(code == Some(1) && said.contains(words), "{said}");
    }
    assert!(!names(&bench, "/ext").contains(&"apps".into()));
}

/// Without a checkout beside it, as whoever gets only `oxi` has it: but for where the crates come from, which a test may
/// not fetch.
#[test]
fn an_app_of_somebody_else_is_made_built_and_opened() {
    let (bench, _) = Bench::paired("somebody", true);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").to_string_lossy().into_owned();
    let made = oxi_in(&bench, &bench.home, &["app", "new", "Lap timer", "--maker", "Somebody", "--crates", &root]);
    assert!(made.status.success(), "{made:?}");
    let folder = bench.home.join("lap_timer");
    assert!(folder.join("pictures/lap_timer.portrait.pt-BR.png").is_file());

    let tests = Command::new("cargo").env_remove("RUSTUP_TOOLCHAIN").current_dir(&folder).args(["test", "-q"]).output();
    let tests = tests.expect("cargo runs");
    assert!(tests.status.success(), "{tests:?}");

    let ran = oxi_in(&bench, &folder, &["--json", "app", "run", "--for", "0"]);
    let said: Value = serde_json::from_slice(&ran.stdout).unwrap_or_else(|error| panic!("{error}: {ran:?}"));
    assert_eq!((ran.status.code(), &said["id"], &said["version"]), (Some(0), &json!("lap_timer"), &json!("0.1.0")));
    let (_, there) = json_of(&bench, &["app", "list"]);
    assert_eq!(there["apps"][0]["name"], "Lap timer");
}

/// A package whose firmware nobody could run.
fn package(bench: &Bench, name: &str, info: &str, spoil: bool) -> String {
    let program = |address: u32, length: usize| {
        let mut bytes = vec![7; length];
        bytes[..4].copy_from_slice(&0x2002_0000_u32.to_le_bytes());
        bytes[4..8].copy_from_slice(&(address + 0x101).to_le_bytes());
        bytes
    };
    let firmware = program(Page::START + u32::from(Page::FIRMWARE) * PAGE as u32, 3_000);
    let parts = Parts {
        info: info.into(),
        image: Some(image(&program(Page::START, 2_000), &firmware)),
        updater: updater(&program(0x2000_0000, 900)),
        resources: Some(BTreeMap::from([("music/a.txt".to_owned(), b"a song".to_vec())])),
        time: 1_766_620_800,
        news: [None, None],
        pictures: None,
    };
    let mut files = parts.files();
    if spoil {
        files.get_mut("firmware.dfu").expect("a firmware")[400] ^= 1;
    }
    let folder = bench.home.join(name);
    fs::create_dir(&folder).expect("there is room");
    files.iter().try_for_each(|(name, content)| fs::write(folder.join(name), content)).expect("there is room");
    folder.to_string_lossy().into_owned()
}

#[test]
fn a_firmware_is_installed_with_the_yes_of_the_person() {
    let bench = Bench::new("firmware", true);
    // The person can say yes once all of it went by on the display.
    let name = "oxi on the computer upstairs";
    bench.answer_as(name, &bench.device(), Act::Yes).expect("the person said yes");
    let package = package(&bench, "new one", "Oxiflipper 9.8.7", false);
    let send = |answer| {
        thread::scope(|scope| {
            let sends = scope.spawn(|| json_of(&bench, &["update", "send", &package]));
            bench.sees(|notice| matches!(notice, Notice::AsksToInstall { name, .. } if name == "Oxiflipper 9.8.7"));
            assert!(bench.flipper.show().chars().any(|letter| letter != ' '), "it is on the display");
            bench.flipper.act(answer);
            (0..30).for_each(|_| bench.flipper.pass(1_000));
            sends.join().expect("it does not panic")
        })
    };
    let (code, said) = send(Act::No);
    assert_eq!((code, &said["problem"]["code"]), (Some(4), &json!("REFUSED")));
    assert_eq!(json_of(&bench, &["status"]).1["version"], env!("CARGO_PKG_VERSION"));

    let (code, said) = send(Act::Yes);
    assert_eq!((code, &said["result"], &said["to"]), (Some(0), &json!("done"), &json!("Oxiflipper 9.8.7")), "{said}");
    assert_eq!(json_of(&bench, &["status"]).1["version"], "9.8.7");
    assert_eq!(names(&bench, "/ext/update/new-one").len(), 4);
}

/// The names are those of a release, and beside the package is all the rest of it.
#[test]
fn a_release_is_sent_as_it_was_downloaded() {
    let (bench, _) = Bench::paired("release", true);
    let folder = package(&bench, "oxiflipper-9.8.7", "Oxiflipper 9.8.7", false);
    let inside = fs::read_dir(&folder).expect("it is there").map(|file| {
        let file = file.expect("it is there");
        let name = file.file_name().into_string().expect("a name");
        (format!("oxiflipper-9.8.7/{name}"), Some(fs::read(file.path()).expect("it is there")))
    });
    let all = archive(&[("oxiflipper-9.8.7/".to_owned(), None)].into_iter().chain(inside).collect::<Vec<_>>());
    let downloads = bench.home.join("downloads");
    fs::create_dir(&downloads).expect("there is room");
    for (name, content) in [
        ("oxiflipper-9.8.7.tgz", gzip(&all)),
        ("oxiflipper-9.8.7.tar", all),
        ("oxiflipper-9.8.7.dfu", b"DfuSe".to_vec()),
        ("oxi-9.8.7-linux-x86_64.tar.gz", gzip(b"a program")),
        ("SHA256SUMS", b"sums".to_vec()),
    ] {
        fs::write(downloads.join(name), content).expect("there is room");
    }
    for which in ["", "oxiflipper-9.8.7.tgz", "oxiflipper-9.8.7.tar"] {
        let package = downloads.join(which).to_string_lossy().into_owned();
        thread::scope(|scope| {
            let sends = scope.spawn(|| json_of(&bench, &["update", "send", &package]));
            bench.sees(|notice| matches!(notice, Notice::AsksToInstall { name, .. } if name == "Oxiflipper 9.8.7"));
            bench.flipper.act(Act::No);
            (0..30).for_each(|_| bench.flipper.pass(1_000));
            assert_eq!(sends.join().expect("it does not panic").0, Some(4), "{which}");
        });
    }
    assert_eq!(names(&bench, "/ext/update/oxiflipper-9.8.7").len(), 4);
}

#[test]
fn a_package_that_is_damaged_stays_on_the_computer() {
    let (bench, _) = Bench::paired("damaged", true);
    let (code, said) = json_of(&bench, &["update", "send", &package(&bench, "bad", "Oxiflipper 9.8.7", true)]);
    let said = said["problem"]["says"].as_str().expect("a sentence");
    assert!(code == Some(1) && said.contains("firmware.dfu is damaged"), "{said}");
    assert!(!names(&bench, "/ext").contains(&"update".into()));
}
