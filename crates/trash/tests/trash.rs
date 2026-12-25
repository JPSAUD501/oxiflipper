// SPDX-License-Identifier: GPL-3.0-only

//! What goes to the trash comes back as it was, whatever happens to the card in between.

use std::cell::Cell;

use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_storage::{Error, Fault, Stamp, Storage};
use oxiflipper_trash::{Back, MOST, Measured, Put, Who, clear, empty, measure, page, put, read, restore, totals};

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
                let mut storage = Storage::new(self.device.card.clone());
                serve(&mut storage, &[&self.desk], &self.device.clock).await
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
    Put { path, parts, who: &Who::Person, when: NOW, bytes, favorite: Some(3) }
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
    let room = Room::new(&[(&format!("{deep}/end of it with some more letters.txt"), b"end"), (&format!("{name}/b"), b"")]);
    room.run(async |files| {
        let all = measure(files, &format!("/ext/{name}"), &mut |_| {}).await;
        assert_eq!(all, Ok(Measured { bytes: 3, files: 2, folders: 4 }));
        let id = put(files, thing(&format!("/ext/{name}"), &[], 3), ROOM).await.expect("room");
        assert_eq!(id, 1);
        assert_eq!(empty(files, &mut |_, _| {}).await, Ok(0));
    });
    assert_eq!(room.names(".trash"), [""; 0]);
}
