// SPDX-License-Identifier: GPL-3.0-only

//! The library against a device that runs the same crates as a real one, over a socket.

mod common;

use std::{sync::mpsc, thread};

use common::{Bench, LONG};
use oxiflipper_client::{
    Device, Done, Error, Save, Wait, operations,
    oxi::{Job, event::What, job::State, problem::Code},
};
use oxiflipper_design::Key;
use oxiflipper_oxi::simulate::{Act, Notice};
use serde_json::{Value, json};

fn run(device: &Device, operation: &str, arguments: Value) -> Result<Value, &'static str> {
    let done = device.run(operation, arguments, &mut Wait::for_the_end());
    done.map(Done::into_json).map_err(|error| error.code())
}

/// Starts it, does the rest while it runs, and gives how it ended.
fn job(bench: &Bench, device: &Device, operation: &str, arguments: Value, during: impl FnOnce()) -> Result<Job, Error> {
    thread::scope(|scope| {
        let runs = scope.spawn(|| device.run(operation, arguments, &mut Wait::at_most(LONG)));
        bench.sees(|notice| matches!(notice, Notice::Started { .. }));
        during();
        runs.join().expect("it does not panic").map(|done| match done {
            Done::Job(job) => *job,
            done => panic!("{operation} is a job, and it gave {done:?}"),
        })
    })
}

fn why(job: &Job) -> Code {
    job.problem.as_ref().map_or(Code::None, |problem| problem.code())
}

#[test]
fn only_the_person_lets_a_program_in() {
    let bench = Bench::new("pairing", false);
    let device = bench.device();
    assert_eq!(run(&device, "files.list", json!({ "path": "/ext" })), Err("NOT_PAIRED"));
    let seen: Vec<_> = bench.notices.lock().expect("one test uses it").try_iter().collect();
    assert_eq!(seen, [], "a program that nobody paired does not make the device ask");

    assert_eq!(bench.answer(&device, Act::No).map_err(|error| error.code()), Err("REFUSED"));
    assert_eq!(device.pair("test", 1).map_err(|error| error.code()), Err("REFUSED"));
    bench.flipper.act(Act::Unplug);
    let device = bench.device();
    bench.answer(&device, Act::Yes).expect("the person changed their mind");
    assert!(run(&device, "files.list", json!({ "path": "/ext" })).is_ok());

    // Another run of the program has the same secret.
    let later = bench.device();
    assert!(later.greeting().expect("it answers").hello.expect("it is ours").is_paired);
    // Both used the files before, and are told, where a program with only the old messages would make the device ask.
    assert!(run(&later, "files.list", json!({ "path": "/ext" })).is_ok());
    bench.flipper.act(Act::Forget);
    for device in [&device, &later] {
        assert_eq!(run(device, "files.list", json!({ "path": "/ext" })), Err("NOT_PAIRED"));
        assert_eq!(run(device, "files.write", json!({ "path": "/ext/a.txt", "text": "a" })), Err("NOT_PAIRED"));
    }
    let asked = bench
        .notices
        .lock()
        .expect("one test uses it")
        .try_iter()
        .any(|notice| matches!(notice, Notice::Asks { code: None, .. }));
    assert!(!asked, "the person is not asked to let in what they just put out");
}

#[test]
fn a_pairing_that_is_given_back_is_gone_on_both_sides() {
    let (bench, device) = Bench::paired("leave", false);
    device.unpair().expect("it is its own");
    assert_eq!(run(&device, "files.list", json!({ "path": "/ext" })), Err("NOT_PAIRED"));
    assert_eq!(device.greeting().expect("it answers").program, None);

    bench.answer(&device, Act::Yes).expect("it can come again");
    assert_eq!(run(&device, "connection.leave", json!({})), Ok(json!({})));
    assert_eq!(device.greeting().expect("it answers").program, None);
    assert_eq!(run(&device, "connection.leave", json!({})), Err("NOT_PAIRED"));
}

#[test]
fn a_program_has_others_forgotten_only_by_the_person() {
    let (bench, device) = Bench::paired("forget", true);
    let list = || run(&device, "connection.list", json!({})).expect("it is paired")["things"].clone();
    let things = list();
    assert_eq!((&things[0]["name"], &things[0]["is_here"]), (&json!("test"), &json!(true)));
    // The question is there before it takes a key, and goes to the row that does it.
    let answer = |keys: &'static [Key]| {
        job(&bench, &device, "connection.forget", json!({ "all": true }), || {
            bench.flipper.pass(2_000);
            keys.iter().for_each(|key| bench.flipper.act(Act::Press(*key)));
            bench.flipper.pass(1_000);
        })
    };
    assert_eq!(why(&answer(&[Key::Back]).expect("it ended")), Code::Refused);
    assert_eq!(list().as_array().map(Vec::len), Some(1));
    let _ = answer(&[Key::Down, Key::Ok]);
    assert_eq!(run(&device, "connection.list", json!({})), Err("NOT_PAIRED"));
}

#[cfg(unix)]
#[test]
fn a_secret_that_others_can_read_is_not_used() {
    use std::{fs, os::unix::fs::PermissionsExt};

    let (bench, _) = Bench::paired("secret", false);
    let keys: Vec<_> = fs::read_dir(bench.home.join("keys")).expect("the folder").flatten().collect();
    let [key] = &keys[..] else { panic!("one device has one file: {keys:?}") };
    let others = |path| fs::metadata(path).expect("it is there").permissions().mode() & 0o077;
    assert_eq!((others(key.path()), others(bench.home.join("keys"))), (0, 0));

    fs::set_permissions(key.path(), fs::Permissions::from_mode(0o644)).expect("it is ours");
    assert!(matches!(bench.device().greeting(), Err(Error::Exposed(_))));
}

#[test]
fn a_file_is_there_whole_or_not_at_all() {
    let (bench, device) = Bench::paired("files", false);
    // More than the device takes at once, and not text.
    let long: Vec<u8> = (0..40_000_u32).map(|number| (number * 7 % 251) as u8).collect();
    device.save("/ext/nfc/long.bin", &long, Save::New).expect("it is new");
    assert!(device.read_file("/ext/nfc/long.bin").expect("it is there") == long);

    let write = |text: &str| run(&device, "files.write", json!({ "path": "/ext/nfc/long.bin", "text": text }));
    assert_eq!(write("other"), Err("EXISTS"));
    assert!(device.read_file("/ext/nfc/long.bin").expect("it is there") == long);
    let replaced = run(&device, "files.replace", json!({ "path": "/ext/nfc/long.bin", "text": "other" }));
    assert_eq!(replaced, Ok(json!({ "size": 5 })));
    let names: Vec<_> = device.list("/ext/nfc").expect("it is there").into_iter().map(|file| file.name).collect();
    assert_eq!(names, ["long.bin"], "nothing that is half a file stays");

    let moved = |path: &str, to: &str| run(&device, "files.move", json!({ "path": path, "to": to }));
    assert_eq!(moved("/ext/nfc/long.bin", "/ext/infrared/Television.ir"), Err("EXISTS"));
    assert_eq!(moved("/ext/nfc/long.bin", "/ext/nfc/Long.bin"), Ok(json!({})));
    assert_eq!(moved("/ext/nfc", "/ext/NFC"), Ok(json!({})));
    assert_eq!(moved("/ext/nfc", "/ext/nfc/more"), Err("INVALID"));

    let delete = |path: &str, all: bool| run(&device, "files.delete", json!({ "path": path, "with_contents": all }));
    assert_eq!(delete("/ext/nfc/none", false), Err("NOT_FOUND"));
    assert_eq!(delete("/ext/nfc", false), Err("INVALID"));
    assert_eq!(delete("/ext/nfc", true), Ok(json!({})));

    bench.flipper.act(Act::TakeCard);
    assert_eq!(run(&device, "files.list", json!({ "path": "/ext" })), Err("NO_CARD"));
    assert_eq!(run(&device, "files.write", json!({ "path": "/ext/a.txt", "text": "a" })), Err("NO_CARD"));
}

#[test]
fn a_save_leaves_everything_else_as_it_was() {
    let (bench, device) = Bench::paired("beside", false);
    device.save("/ext/a.txt.part", b"mine", Save::New).expect("it is new");
    device.save("/ext/a.txt", b"other", Save::New).expect("it is new");
    assert_eq!(device.read_file("/ext/a.txt.part").expect("it is still there"), b"mine");

    let names = || device.list("/ext").expect("it is there").into_iter().map(|file| file.name).collect::<Vec<_>>();
    let before = names();
    let over_folder = device.save("/ext/infrared", b"abc", Save::Over);
    assert_eq!(over_folder.map_err(|error| error.code()), Err("EXISTS"));
    assert_eq!(names(), before);

    bench.flipper.act(Act::FillCard);
    let before = names();
    let no_room = device.save("/ext/a.txt", &[7; 5_000], Save::Over);
    assert_eq!(no_room.map_err(|error| error.code()), Err("FAILED"));
    assert_eq!(names(), before);
    assert_eq!(device.read_file("/ext/a.txt").expect("it is still there"), b"other");
}

#[test]
fn what_one_thread_does_leaves_the_job_of_another_alone() {
    let (bench, _) = Bench::paired("threads", true);
    let device = bench.device();
    let events = device.events(0).expect("it is paired");
    bench.flipper.act(Act::FillCard);
    let read = job(&bench, &device, "tag.read", json!({}), || {
        // The first time that this connection uses the files, and one that the library asks more about.
        assert!(run(&device, "files.list", json!({ "path": "/ext" })).is_ok());
        assert_eq!(run(&device, "files.write", json!({ "path": "/ext/a.txt", "text": "a" })), Err("FAILED"));
        bench.flipper.pass(3_000);
    });
    assert_eq!(read.expect("it ended").state(), State::Done);

    bench.flipper.act(Act::TakeCard);
    let mut last = 0;
    for event in events {
        let event = event.expect("the connection holds");
        assert!(event.number > last, "each comes once: {} after {last}", event.number);
        last = event.number;
        if matches!(event.what, Some(What::Card(_))) {
            break;
        }
    }
}

#[test]
fn a_long_folder_comes_in_parts() {
    let (_bench, device) = Bench::paired("folder", false);
    for number in 0..210 {
        device.save(&format!("/ext/nfc/{number:03}.nfc"), &[], Save::New).expect("it is new");
    }
    let list =
        |skip: u32| run(&device, "files.list", json!({ "path": "/ext/nfc", "skip": skip })).expect("it is there");
    let (first, rest) = (list(0), list(200));
    assert_eq!((&first["count"], &first["has_more"]), (&json!(210), &json!(true)));
    assert_eq!((&rest["files"][0]["name"], &rest["has_more"]), (&json!("200.nfc"), &json!(false)));
}

#[test]
fn a_program_that_back_stopped_hears_who_did_it_and_waits() {
    let (bench, device) = Bench::paired("back", true);
    let ended = job(&bench, &device, "tag.read", json!({}), || {
        bench.flipper.pass(500);
        bench.flipper.act(Act::Press(Key::Back));
    });
    let ended = ended.expect("a job that was stopped is an answer");
    assert_eq!((ended.state(), why(&ended)), (State::Stopped, Code::StoppedByPerson));

    let write = || run(&device, "files.write", json!({ "path": "/ext/a.txt", "text": "a" }));
    // A file is saved with old messages, which have no word for it.
    assert_eq!(write(), Err("STOPPED_BY_PERSON"));
    let refused = device.run("tag.read", json!({}), &mut Wait::for_the_end()).expect_err("it is too soon");
    assert_eq!((refused.code(), refused.again_after_ms()), ("STOPPED_BY_PERSON", 10_000));
    assert!(run(&device, "files.list", json!({ "path": "/ext" })).is_ok());

    bench.flipper.pass(10_000);
    assert_eq!(write(), Ok(json!({ "size": 1 })));

    // The display still says that it acts, and it is not there any more. It hears of it when it comes back.
    device.close();
    bench.flipper.act(Act::Press(Key::Back));
    bench.flipper.pass(60_000);
    let later = bench.device();
    let last = || run(&later, "history.read", json!({})).expect("it may read")["entries"][0]["number"].clone();
    let before = last();
    let refused = later.save("/ext/b.txt", b"b", Save::New).expect_err("it does not know yet");
    assert_eq!((refused.code(), refused.again_after_ms()), ("STOPPED_BY_PERSON", 0));
    assert_eq!(last(), before, "it does nothing more, though it is free by now");
    assert!(later.save("/ext/b.txt", b"b", Save::New).is_ok());
}

#[test]
fn a_locked_device_says_that_it_is_locked() {
    let (bench, device) = Bench::paired("lock", false);
    let list = || run(&device, "files.list", json!({ "path": "/ext" }));
    assert!(list().is_ok());
    bench.flipper.act(Act::Lock);
    assert_eq!(run(&device, "status", json!({})).expect("it says so")["is_locked"], true);
    assert_eq!(list(), Err("LOCKED"));
    // One that comes now hears the same.
    device.close();
    assert_eq!(list(), Err("LOCKED"));
}

#[test]
fn a_job_is_found_again_after_the_cable_was_out() {
    let (bench, device) = Bench::paired("cable", true);
    let read = job(&bench, &device, "tag.read", json!({}), || {
        bench.flipper.act(Act::Unplug);
        bench.flipper.pass(2_000);
    });
    let read = read.expect("it went on without the cable");
    assert_eq!((read.state(), read.done, read.found.is_some()), (State::Done, 16, true));

    // Nobody could stop it any more, so it stopped by itself.
    let sent = json!({ "path": "/ext/infrared/Television.ir", "button": "Power", "times": 20 });
    let sent = job(&bench, &device, "signal.send", sent, || bench.flipper.act(Act::Unplug)).expect("it is kept");
    assert_eq!((sent.state(), why(&sent)), (State::Stopped, Code::LinkLost));

    let gone = job(&bench, &device, "tag.read", json!({}), || bench.flipper.act(Act::Restart));
    assert!(matches!(gone, Err(Error::Restarted)), "a number from before means another job: {gone:?}");
}

#[test]
fn events_go_on_after_the_cable_was_out() {
    let (bench, device) = Bench::paired("events", false);
    let (hears, heard) = mpsc::channel();
    // It listens until the device is gone.
    thread::spawn(move || {
        for event in device.with_patience(LONG).events(0).expect("it is paired").map_while(Result::ok) {
            if let Some(What::Card(card)) = event.what {
                let _ = hears.send(card.has_card);
            }
        }
    });
    let card = || heard.recv_timeout(LONG).expect("the card changed");
    bench.flipper.act(Act::TakeCard);
    assert!(!card());
    bench.flipper.act(Act::Unplug);
    bench.flipper.act(Act::PutCard);
    assert!(card());
    bench.flipper.act(Act::TakeCard);
    assert!(!card(), "each comes once, and in its order");
}

/// Two connections: one changes things, and the other hears of it.
#[test]
fn a_program_puts_together_what_the_person_has_at_hand() {
    let (bench, device) = Bench::paired("home", false);
    let (hears, heard) = mpsc::channel();
    let follows = bench.device();
    thread::spawn(move || {
        for event in follows.with_patience(LONG).events(0).expect("it is paired").map_while(Result::ok) {
            let _ = match event.what {
                Some(What::Home(home)) => hears.send(format!("{:?} {}", home.list(), home.revision)),
                Some(What::Dolphin(dolphin)) => hears.send(format!("level {}", dolphin.level)),
                _ => continue,
            };
        }
    });
    let hear = || heard.recv_timeout(LONG).expect("something changed");

    let television = json!({ "kind": "THING", "to": "/ext/infrared/Television.ir" });
    let added = run(&device, "favorites.add", television.clone()).expect("there is room");
    assert_eq!((&added["name"], added["is_gone"] == true), (&json!("Television"), false));
    let list = run(&device, "favorites.list", json!({})).expect("it was read");
    assert_eq!(hear(), format!("Favorites {}", list["revision"]));
    assert_eq!(list["entries"][0]["to"], television["to"]);
    let opened = run(&device, "home.open", television).expect("it is there");
    assert!(opened["screen"].as_str().is_some_and(|screen| screen.starts_with("infrared.")), "{opened}");

    let menu = run(&device, "menu.list", json!({})).expect("it was read");
    let away = json!({ "id": 0, "revision": menu["revision"] });
    let changed = run(&device, "menu.remove", away.clone()).expect("it is the one that was read");
    assert_eq!(hear(), format!("Menu {}", changed["revision"]));
    assert_eq!(run(&device, "menu.remove", away), Err("CHANGED"));
    let reset = run(&device, "menu.reset", json!({ "revision": changed["revision"] })).expect("it is read");
    assert_eq!(reset["revision"], menu["revision"]);
    let old = device.read_file(reset["path"].as_str().expect("a path")).expect("the one of before is kept");
    assert!(String::from_utf8_lossy(&old).contains("Menu: "));
    assert_eq!(hear(), format!("Menu {}", menu["revision"]));

    run(&device, "dolphin.set", json!({ "what": "LEVEL", "number": 3 })).expect("there is such a level");
    assert_eq!(hear(), "level 3");
    // It is on the card, so it is there when the device is on again.
    bench.flipper.act(Act::Restart);
    let device = bench.device();
    assert_eq!(run(&device, "dolphin.read", json!({})).expect("it can be read")["level"], 3);
    assert_eq!(run(&device, "lock.now", json!({ "keys_only": true })).expect("nothing goes on")["is_locked"], true);
    assert_eq!(run(&device, "lock.open", json!({})), Err("LOCKED"));
}

#[test]
fn a_program_sets_an_alarm_answers_it_and_turns_the_device_off() {
    let (bench, device) = Bench::paired("alarm", false);
    let (hears, heard) = mpsc::channel();
    let follows = bench.device();
    thread::spawn(move || {
        for event in follows.with_patience(LONG).events(0).expect("it is paired").map_while(Result::ok) {
            let _ = match event.what {
                Some(What::Setting(setting)) => hears.send(format!("{} {}", setting.key, setting.value)),
                Some(What::Alarms(alarms)) => hears.send(format!("rings {}", alarms.is_ringing)),
                _ => continue,
            };
        }
    });
    let hear = || heard.recv_timeout(LONG).expect("something changed");

    let set = json!({ "key": "display.light", "value": "40" });
    assert_eq!(run(&device, "settings.set", set).expect("it can be that")["after"], "40");
    // It says so once whoever set it is done with it.
    bench.flipper.pass(3_000);
    assert_eq!(hear(), "display.light 40");

    let alarm = run(&device, "alarm.save", json!({ "hour": 12, "minute": 1 })).expect("there is room");
    assert_eq!(alarm["rings_in"], 1);
    bench.flipper.pass(3_000);
    assert_eq!(hear(), "rings false");
    bench.flipper.pass(60_000);
    bench.sees(|notice| *notice == Notice::Rings { hour: 12, minute: 1 });
    assert_eq!(hear(), "rings true");
    let answered = run(&device, "alarm.answer", json!({ "answer": "LATER" })).expect("it rings");
    assert_eq!(answered["rings_in"], 9);
    assert_eq!(hear(), "rings false");

    run(&device, "device.off", json!({})).expect("nothing goes on");
    bench.flipper.pass(5_000);
    bench.sees(|notice| *notice == Notice::TurnedOff);
    bench.flipper.act(Act::Press(Key::Ok));
    let light = run(&bench.device(), "settings.get", json!({ "key": "display.light" }));
    assert_eq!(light.expect("it is on again")["value"], "40");
}

#[test]
fn a_program_uses_the_areas_that_no_firmware_has_yet() {
    let (bench, device) = Bench::paired("areas", true);
    let done = |operation: &str, arguments: Value| {
        let job = job(&bench, &device, operation, arguments, || bench.flipper.pass(5_000)).expect("it began");
        (why(&job), oxiflipper_client::job(&job))
    };

    // The key of a tag comes from the program that made it. Then the device is that tag, until the person says no.
    let key = "Private key: AAAA\nPublic key: AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHA==\n";
    run(&device, "files.write", json!({ "path": "/ext/a.keys", "text": key })).expect("it is new");
    assert_eq!(run(&device, "find.start", json!({})), Err("INVALID"));
    assert_eq!(run(&device, "find.save", json!({ "path": "/ext/a.keys" })).expect("it is a key")["has_tag"], true);
    assert_eq!(run(&device, "find.start", json!({})).expect("it has a tag")["owner"], "AGENT");
    bench.flipper.act(Act::Press(Key::Back));
    let after = run(&device, "find.read", json!({})).expect("it can be read");
    assert_eq!((&after["owner"], &after["has_tag"]), (&json!("NOBODY"), &json!(true)));
    bench.flipper.pass(60_000);

    let television = json!({ "path": "/ext/infrared/Television.ir", "to": "/ext/nfc/TV.ir" });
    assert_eq!(run(&device, "file.copy", television.clone()), Err("STOPPED_BY_PERSON"), "it hears of the key once");
    assert_eq!(done("file.copy", television.clone()).0, Code::None);
    let (code, again) = done("file.copy", television);
    assert_eq!((code, &again["problem"]["subject"]), (Code::Exists, &json!("TV 2.ir")));
    assert_eq!(done("file.delete", json!({ "path": "/ext/nfc/TV.ir" })).0, Code::None);
    let trash = done("trash.list", json!({})).1["found"]["trash_list"]["rows"].to_string();
    assert!(trash.contains("/ext/nfc/TV.ir"), "{trash}");

    run(&device, "login.open", json!({})).expect("nothing goes on");
    bench.flipper.pass(5_000);
    let login = || run(&device, "login.read", json!({})).expect("it can be read")["state"].to_string();
    assert_eq!(login(), "\"NO_KEY\"", "only the person makes one");
    bench.flipper.act(Act::Press(Key::Ok));
    bench.flipper.pass(5_000);
    assert_eq!(login(), "\"READY\"");
    bench.flipper.act(Act::Press(Key::Back));
    bench.flipper.pass(60_000);

    assert_eq!(done("light.set", json!({ "red": 255, "lasts_ms": 100 })).0, Code::None);
    let (code, red) = done("light.set", json!({ "red": 256 }));
    assert_eq!((code, &red["problem"]["subject"]), (Code::Invalid, &json!("red")));
    let log = done("log.read", json!({ "level": "TRACE" })).1["found"]["log_read"]["lines"].to_string();
    assert!(log.contains("The device started"), "{log}");
    assert_eq!(done("app.get", json!({ "id": "nobody/nothing" })).0, Code::NotFound);
}

/// A program that knows only what every Flipper understands can press a key, and never the one that lets it in.
#[test]
fn an_old_program_uses_the_device_and_cannot_say_yes_for_the_person() {
    use oxiflipper_client::{
        Connection,
        pb::main::Content,
        pb_gui::{InputKey, InputType, SendInputEventRequest},
        pb_system::PlayAudiovisualAlertRequest,
    };
    let bench = Bench::new("old", false);
    let old = Connection::over(bench.flipper.address().open().expect("it listens"));
    let alert = || old.ask_old([Content::SystemPlayAudiovisualAlertRequest(PlayAudiovisualAlertRequest {})], |_| {});
    let ok = || {
        [InputType::Press, InputType::Short, InputType::Release].map(|r#type| {
            let press = SendInputEventRequest { key: InputKey::Ok.into(), r#type: r#type.into() };
            old.ask_old([Content::GuiSendInputEventRequest(press)], |_| {}).is_ok()
        })
    };
    thread::scope(|scope| {
        let asks = scope.spawn(alert);
        bench.sees(|notice| matches!(notice, Notice::Asks { code: None, .. }));
        bench.flipper.act(Act::Yes);
        asks.join().expect("it does not panic").expect("the person let it in");
    });
    bench.sees(|notice| *notice == Notice::IsHere);

    let device = bench.device();
    thread::scope(|scope| {
        let asks = scope.spawn(|| device.pair("friend", 1234));
        bench.sees(|notice| matches!(notice, Notice::Asks { code: Some(1234), .. }));
        ok();
        bench.flipper.act(Act::No);
        let answer = asks.join().expect("it does not panic");
        assert_eq!(answer.map_err(|error| error.code()), Err("REFUSED"), "only the person answers");
    });

    let before = bench.flipper.show();
    assert_eq!(ok(), [true; 3]);
    bench.flipper.pass(1_000);
    assert_ne!(bench.flipper.show(), before, "the key opened something");
}

#[test]
fn what_is_longer_than_a_message_goes_whole() {
    let (_bench, device) = Bench::paired("long", true);
    run(&device, "home.open", json!({ "kind": "PLACE", "to": "settings" })).expect("there is such a place");
    let screen = run(&device, "screen.look", json!({})).expect("it can be read");
    let rows = screen["rows"]["rows"].as_array().expect("it is a list");
    assert!(rows.len() > 5 && json!(rows.len()) == screen["rows"]["count"], "{screen}");

    // The simulated device is no keyboard. Before it says so, the text is there, and afterwards it is not.
    let text = "a long text ".repeat(100);
    assert_eq!(run(&device, "computer.type", json!({ "text": text })), Err("UNSUPPORTED"));
    assert_eq!(device.list("/ext/badusb/.oxi").expect("it was made").len(), 0);
}

#[test]
fn what_is_not_marked_as_planned_works() {
    let (_bench, device) = Bench::paired("promises", false);
    // The last one is over for this program, and so are the others after it.
    let (leaves, others): (Vec<_>, Vec<_>) =
        operations().iter().partition(|operation| operation.name == "connection.leave");
    for operation in others.into_iter().chain(leaves) {
        // The first two are how a connection starts, and `events` holds the last two.
        if ["hello", "pair", "events.follow", "events.leave"].contains(&operation.name) {
            continue;
        }
        let required = operation.input["required"].as_array().into_iter().flatten().filter_map(Value::as_str);
        let given = |name: &str| match &operation.input["properties"][name] {
            field if field["type"] == "integer" => json!(1),
            field if field["contentEncoding"] == "base64" => json!("AQID"),
            field => {
                let text = "/ext/infrared/Television.ir";
                let longest = field["maxLength"].as_u64().map_or(text.len(), |most| text.len().min(most as usize));
                json!(text[..longest])
            }
        };
        let arguments: Value = required.map(|name| (name.to_owned(), given(name))).collect();
        let done = run(&device, operation.name, arguments);
        assert_eq!(done == Err("UNSUPPORTED"), operation.is_planned, "{}: {done:?}", operation.name);
    }
}
