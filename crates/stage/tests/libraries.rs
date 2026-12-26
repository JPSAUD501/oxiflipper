// SPDX-License-Identifier: GPL-3.0-only

//! An app opens an archive from its folder, with a window that is too large for its state.

mod common;
#[path = "common/plain.rs"]
mod plain;

use oxiflipper_archive::{Archive, Event, WINDOW};
use oxiflipper_design::Key;
use oxiflipper_golden::unquote;
use oxiflipper_hash::Md5;
use oxiflipper_kit::{Rights, With};
use plain::{Does, stage};

const PACKED: &str = "it.tgz";

/// OK unpacks the archive next to it.
struct Opener {
    /// Each file with its sum.
    files: Vec<(String, String)>,
}

impl Does for Opener {
    const RIGHTS: Rights = Rights::NONE;
    const ROOM: usize = WINDOW;

    fn open(_with: &mut With<'_>) -> Self {
        Self { files: Vec::new() }
    }

    fn key(&mut self, _key: Key, with: &mut With<'_>) {
        let (mut archive, mut sum, mut last) = (Archive::new(PACKED), Md5::new(), String::new());
        let (mut from, mut piece) = (0, [0; 512]);
        loop {
            let count = with.files.read(PACKED, from, &mut piece).expect("it is there");
            if count == 0 {
                break;
            }
            from += count as u32;
            let mut packed = &piece[..count];
            while let Some(event) = archive.next(&mut packed, with.room).expect("it is whole") {
                match event {
                    Event::Folder(_) => {}
                    Event::File(name, _) => {
                        last = name.to_owned();
                        with.files.add(&last, b"").expect("there is room");
                    }
                    Event::Bytes(bytes) => {
                        sum.add(bytes);
                        with.files.add(&last, bytes).expect("there is room");
                    }
                    Event::End => {
                        let letters = std::mem::replace(&mut sum, Md5::new()).letters();
                        self.files.push((std::mem::take(&mut last), String::from_utf8_lossy(&letters).to_lowercase()));
                    }
                }
            }
        }
        archive.finish().expect("it is whole");
    }
}

#[test]
fn an_app_unpacks_an_archive_and_sums_what_was_in_it() {
    let golden = oxiflipper_golden::open("toolbox/archives");
    let case = golden.cases().iter().find(|case| case.get("path") == PACKED).expect("it was recorded");
    let mut stage = stage::<Opener>();
    stage.change_slot(|slot| slot.put(PACKED, &case.hex("file")));
    // The second time the window has what was there before.
    for _ in 0..2 {
        stage.press(Key::Ok);
        let names = case.all("name").map(|name| String::from_utf8(unquote(name)).expect("a name"));
        for (name, bytes) in names.zip(case.all("bytes")) {
            assert_eq!(stage.slot().bytes(&name), Some(&unquote(bytes)[..]), "{name}");
            stage.change_slot(|slot| oxiflipper_kit::Files::delete(slot, &name).expect("it is there"));
        }
    }
    let hello = ("docs/hello.txt".to_owned(), "746308829575e17c3331bbcb00c0898b".to_owned());
    assert_eq!(stage.app().0.files.iter().filter(|file| **file == hello).count(), 2);
}
