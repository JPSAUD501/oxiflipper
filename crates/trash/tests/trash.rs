// SPDX-License-Identifier: GPL-3.0-only

//! What goes to the trash comes back as it was, whatever happens to the card in between.

use std::cell::{Cell, RefCell};

use oxiflipper_ports::{Desk, Files, Slot, Stop, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_storage::{Error, Fault, Stamp, Storage};
use oxiflipper_trash::{
    Back, End, MOST, Measured, Put, Who, clear, copy, empty, measure, merge, page, put, read, restore, totals, unpack,
};

const NOW: Stamp = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 30, second: 0 };
const ROOM: u64 = 1 << 20;

struct Room {
    device: Device,
    desk: Desk,
}

impl Room {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let device = Device::new();
        files.iter().for_each(|(path, bytes)| device.card.put(path, bytes));
        Self { device, desk: Desk::new() }
    }

    /// Mounts the card and does something with it, to its end.
    fn run<T>(&self, work: impl AsyncFnOnce(&mut Files<'_>) -> T) -> T {
        let done = Cell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.device.card.clone()));
                serve(async || storage.borrow_mut(), &[&self.desk], &self.device.clock).await
            });
            tasks.add(async {
                Slot::new(&self.desk).mount().await.expect("a card");
                done.set(Some(work(&mut Files::new(&self.desk)).await));
            });
            tasks.settle();
        }
        done.take().expect("it ends")
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let mut names = self.device.card.names(folder);
        names.sort();
        names
    }
}

fn thing<'a>(path: &'a str, parts: &'a [&'a str], bytes: u64) -> Put<'a> {
    Put { path, parts, with: None, who: &Who::Person, when: NOW, bytes, favorite: Some(3) }
}

fn ids(room: &Room) -> Vec<u32> {
    room.run(async |files| {
        let mut ids = [0; 5];
        let count = page(files, u32::MAX, &mut ids).await.expect("a trash");
        ids[..count].to_vec()
    })
}

#[test]
fn a_thing_with_two_files_comes_back_whole_beside_the_one_that_took_its_name() {
    let room = Room::new(&[("nfc/home/Casa.nfc", b"card"), ("nfc/home/Casa.shd", b"shadow")]);
    let parts = [".nfc", ".shd"];
    let id = room.run(async |files| put(files, thing("/ext/nfc/home/Casa.nfc", &parts, 10), ROOM).await);
    let id = id.expect("room");
    assert_eq!(room.names("nfc/home"), [""; 0]);
    let kept = room.run(async |files| read(files, id).await).expect("it is there");
    assert_eq!((kept.name.as_str(), kept.when, kept.who), ("Casa.nfc", Some(NOW), Who::Person));
    assert_eq!(kept.was_in.as_ref().map(|folder| folder.as_str()), Some("/ext/nfc/home"));

    // Another one has the name of the second file by now.
    room.device.card.put("nfc/home/casa.shd", b"other");
    let Back { path, favorite, .. } = room.run(async |files| restore(files, id).await).expect("it is there");
    assert_eq!((path.as_str(), favorite), ("/ext/nfc/home/Casa 2.nfc", Some(3)));
    assert_eq!(room.names("nfc/home"), ["Casa 2.nfc", "Casa 2.shd", "casa.shd"]);
    assert_eq!(room.device.card.file("nfc/home/Casa 2.shd").as_deref(), Some(&b"shadow"[..]));
    assert_eq!(room.names(".trash"), [""; 0]);
}

#[test]
fn what_goes_with_a_thing_comes_back_to_its_own_place() {
    let room = Room::new(&[("apps/Games/snake.oxa", b"mod"), ("apps_data/snake/best.txt", b"40")]);
    room.run(async |files| {
        let whole = Put { with: Some("/ext/apps_data/snake"), ..thing("/ext/apps/Games/snake.oxa", &[], 5) };
        // Nothing goes when a part of it cannot.
        assert_eq!(put(files, Put { with: Some("/ext/.trash"), ..whole }, ROOM).await, Err(Error::Protected));
        let id = put(files, whole, ROOM).await.expect("room");
        assert_eq!(totals(files).await.expect("a trash").things, 1);
        assert_eq!(restore(files, id).await.expect("it is there").path.as_str(), "/ext/apps/Games/snake.oxa");
    });
    assert_eq!(room.names("apps/Games"), ["snake.oxa"]);
    assert_eq!(room.device.card.file("apps_data/snake/best.txt").as_deref(), Some(&b"40"[..]));
    assert_eq!(room.names(".trash"), [""; 0]);
}

#[test]
fn a_folder_that_is_gone_is_made_again_and_nothing_is_said_of_an_unknown_one() {
    let room = Room::new(&[("infrared/old/TV.ir", b"tv"), (".trash/7/by hand.txt", b"?"), (".trash/notes.txt", b"!")]);
    let back = room.run(async |files| {
        let id = put(files, thing("/ext/infrared/old/TV.ir", &[], 2), ROOM).await.expect("room");
        clear(files, "/ext/infrared", &mut |_| {}).await.expect("a folder");
        assert_eq!(id, 8);
        let back = restore(files, id).await.expect("it is there");
        let unknown = restore(files, 7).await.expect("a thing without a record");
        assert_eq!(unknown.path.as_str(), "/ext/by hand.txt");
        back
    });
    assert_eq!(back.path.as_str(), "/ext/infrared/old/TV.ir");
    assert_eq!(room.names(".trash"), ["notes.txt"]);
}

#[test]
fn the_oldest_go_for_a_new_one_and_only_then() {
    let names: Vec<String> = (0..6).map(|at| format!("{at}.txt")).collect();
    let room = Room::new(&names.iter().map(|name| (name.as_str(), &b"1234567890"[..])).collect::<Vec<_>>());
    room.run(async |files| {
        for name in &names[..5] {
            put(files, thing(&format!("/ext/{name}"), &[], 10), 45).await.expect("room");
        }
        assert_eq!(put(files, thing("/ext/5.txt", &[], 46), 45).await, Err(Error::TooLarge));
        assert_eq!(put(files, thing("/ext/.trash/5", &[], 1), 45).await, Err(Error::Protected));
    });
    assert_eq!(ids(&room), [5, 4, 3, 2]);
    assert!(room.names("").contains(&"5.txt".to_owned()));
    let mut told = Vec::new();
    let left = room.run(async |files| empty(files, &mut |done, all| told.push((done, all))).await);
    assert_eq!((left, told.last()), (Ok(0), Some(&(4, 4))));
    const { assert!(MOST == 200) };
}

/// The card goes out after each block that is written, one after the other.
#[test]
fn a_thing_is_in_its_place_or_in_the_trash_wherever_the_card_goes_out() {
    for writes in 0.. {
        let room = Room::new(&[("nfc/a.nfc", b"card")]);
        let done = room.run(async |files| {
            room.device.card.fail_after(writes, Fault::Gone);
            put(files, thing("/ext/nfc/a.nfc", &[], 4), ROOM).await
        });
        room.device.card.heal();
        room.run(async |files| totals(files).await).expect("a card that is whole");
        let is_there = room.device.card.file("nfc/a.nfc").is_some();
        let trashed = ids(&room);
        let is_in_trash = trashed.first().is_some_and(|id| {
            room.run(async |files| read(files, *id).await).is_ok_and(|kept| kept.name.as_str() == "a.nfc")
        });
        assert!(is_there != is_in_trash, "after {writes} blocks");
        if done.is_ok() {
            assert!(is_in_trash && writes > 0);
            return;
        }
    }
}

#[test]
fn a_deep_folder_is_measured_and_goes_whole_also_where_its_paths_became_too_long() {
    let name = "a folder with a long name, and thirty-two";
    let deep = [name; 5].join("/");
    let room =
        Room::new(&[(&format!("{deep}/end of it with some more letters.txt"), b"end"), (&format!("{name}/b"), b"")]);
    room.run(async |files| {
        let all = measure(files, &format!("/ext/{name}"), &mut |_| {}).await;
        assert_eq!(all, Ok(Measured { bytes: 3, files: 2, folders: 4 }));
        let id = put(files, thing(&format!("/ext/{name}"), &[], 3), ROOM).await.expect("room");
        assert_eq!(id, 1);
        assert_eq!(empty(files, &mut |_, _| {}).await, Ok(0));
    });
    assert_eq!(room.names(".trash"), [""; 0]);
}

/// A header of tar as `tar --format=ustar` writes it, and the bytes after it.
fn member(name: &str, kind: u8, bytes: &[u8]) -> Vec<u8> {
    let mut block = vec![0; 512];
    let mut put = |at: usize, text: &str| block[at..at + text.len()].copy_from_slice(text.as_bytes());
    put(0, name);
    put(100, "0000644");
    put(124, &format!("{:011o}", bytes.len()));
    put(148, "        ");
    put(257, "ustar");
    put(263, "00");
    block[156] = kind;
    let sum: u32 = block.iter().map(|byte| u32::from(*byte)).sum();
    block[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    block.extend_from_slice(bytes);
    block.resize(block.len().next_multiple_of(512), 0);
    block
}

#[test]
fn an_archive_is_there_whole_or_not_at_all() {
    let long = format!("a/{}.txt", "n".repeat(120));
    let mut tar = member("./a/", b'5', b"");
    tar.extend(member("a/one.txt", b'0', &[7; 600]));
    tar.extend(member("././@LongLink", b'L', long.as_bytes()));
    tar.extend(member("a/nnn", b'0', b"two"));
    let half = tar[..tar.len() - 512].to_vec();
    tar.extend([0; 1024]);
    let out = [member("../out.txt", b'0', b"x"), vec![0; 1024]].concat();
    let room = Room::new(&[("a.tar", &tar), ("half.tar", &half), ("out.tar", &out), ("no.tar", b"nothing")]);
    let unpack = |archive: &str, to: &str| {
        let stop = Stop::new();
        room.run(async |files| unpack(files, archive, to, &stop, &mut |_| {}).await)
    };
    assert_eq!(unpack("/ext/a.tar", "/ext/new"), Ok((End::Whole, 2)));
    assert_eq!(room.device.card.file("new/a/one.txt").as_deref(), Some(&[7; 600][..]));
    assert_eq!(room.device.card.file(&format!("new/{long}")).as_deref(), Some(&b"two"[..]));
    assert_eq!(unpack("/ext/out.tar", "/ext/out"), Err(Error::BadName));
    assert_eq!(unpack("/ext/no.tar", "/ext/no"), Err(Error::Corrupt));
    assert_eq!(room.names(""), ["a.tar", "half.tar", "new", "no.tar", "out.tar"]);
}

#[test]
fn a_copy_that_is_stopped_leaves_nothing() {
    let room = Room::new(&[("nfc/one.nfc", &[1; 40_000]), ("nfc/in/two.nfc", b"2"), ("other/one.nfc", b"3")]);
    let stop = Stop::new();
    let copied = |stop: &Stop, stops_at: u64| {
        let mut each = |done| {
            if done >= stops_at {
                stop.stop();
            }
        };
        room.run(async |files| copy(files, "/ext/nfc", "/ext/new", &[], stop, &mut each).await)
    };
    assert_eq!(copied(&stop, 20_000), Ok(End::Stopped));
    assert_eq!(room.names(""), ["nfc", "other"]);
    assert_eq!(copied(&Stop::new(), u64::MAX), Ok(End::Whole));
    assert_eq!(room.names(""), ["new", "nfc", "other"]);
    assert_eq!(room.device.card.file("new/in/two.nfc").as_deref(), Some(&b"2"[..]));

    // Two folders that become one keep both files of the same name.
    assert_eq!(room.run(async |files| merge(files, "/ext/new", "/ext/other").await), Ok(1));
    assert_eq!(room.names("other"), ["in", "one 2.nfc", "one.nfc"]);
    assert_eq!(room.names(""), ["nfc", "other"]);
}
