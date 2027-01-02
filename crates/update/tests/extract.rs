// SPDX-License-Identifier: GPL-3.0-only

//! An archive that a program sent comes out in pieces, of which any can be dropped.

mod common;

use core::ops::ControlFlow;

use common::{Flipper, ours};
use oxiflipper_bundle::{archive, gzip};
use oxiflipper_pretend::{Card, run};
use oxiflipper_rescue::PAGE;
use oxiflipper_storage::{Error, File, Info, Place, Storage};
use oxiflipper_update::{Extraction, Files, Found, Reason, Workspace};

/// A card whose answers stop coming after so many, as when whoever asked is gone.
struct Left<'s> {
    storage: &'s mut Storage<Card>,
    asks: Option<usize>,
}

impl Left<'_> {
    fn ask(&mut self) -> Result<&mut dyn Files, Error> {
        if let Some(asks) = &mut self.asks {
            *asks = asks.checked_sub(1).ok_or(Error::Gone)?;
        }
        Ok(self.storage)
    }
}

impl Files for Left<'_> {
    fn open(&mut self, name: &str) -> Result<File, Error> {
        self.ask()?.open(name)
    }

    fn create(&mut self, name: &str) -> Result<File, Error> {
        self.ask()?.create(name)
    }

    fn stat(&mut self, name: &str) -> Result<Info, Error> {
        self.ask()?.stat(name)
    }

    fn read(&mut self, file: &mut File, at: u64, into: &mut [u8]) -> Result<usize, Error> {
        self.ask()?.read(file, at, into)
    }

    fn write(&mut self, file: &mut File, at: u64, bytes: &[u8]) -> Result<usize, Error> {
        self.ask()?.write(file, at, bytes)
    }

    fn list(
        &mut self,
        folder: &str,
        from: Place,
        each: &mut dyn FnMut(&str, Info) -> ControlFlow<()>,
    ) -> Result<Option<Place>, Error> {
        self.ask()?.list(folder, from, each)
    }

    fn make_folder(&mut self, name: &str) -> Result<(), Error> {
        self.ask()?.make_folder(name)
    }

    fn delete(&mut self, name: &str) -> Result<(), Error> {
        self.ask()?.delete(name)
    }

    fn rename(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.ask()?.rename(from, to)
    }

    fn replace(&mut self, from: &str, to: &str) -> Result<(), Error> {
        self.ask()?.replace(from, to)
    }
}

/// Unpacks into `out`, and drops one piece after so many questions to the card. Says whether it came to that.
fn extract(card: &Card, name: &str, dropped_after: Option<usize>) -> (Result<Vec<String>, Reason>, bool) {
    let mut storage = Storage::new(card.clone());
    let mut work = Box::new(Workspace::new());
    run(storage.mount()).expect("a card");
    let mut open = match Extraction::new(&mut storage, name, "/out", &mut work) {
        Ok(open) => open,
        Err(reason) => return (Err(reason), false),
    };
    let (mut left, mut names) = (Left { storage: &mut storage, asks: dropped_after }, Vec::new());
    let mut was_dropped = false;
    let result = loop {
        let found = open.step(&mut left, &mut work);
        if left.asks == Some(0) && found.is_err() {
            (left.asks, was_dropped) = (None, true);
            continue;
        }
        match found {
            Ok(Found::Nothing) => {}
            Ok(Found::File(name)) => names.push(name.to_owned()),
            Ok(Found::Folder(name)) => names.push(format!("{name}/")),
            Ok(Found::End) => break Ok(names),
            Err(reason) => break Err(reason),
        }
    };
    open.stop(&mut storage).expect("a card");
    run(storage.unmount()).expect("a card");
    (result, was_dropped)
}

/// A folder has no bytes.
type Entries = Vec<(String, Option<Vec<u8>>)>;

fn made_up() -> (Entries, Vec<u8>) {
    let long: Vec<u8> = (0..20_000_u32).map(|at| (at * at / 7) as u8).collect();
    let entries = vec![
        ("/".into(), None),
        ("a folder".into(), None),
        ("a folder/long.bin".into(), Some(long)),
        ("a folder/empty".into(), Some(Vec::new())),
        ("small.txt".into(), Some(b"small".to_vec())),
    ];
    let packed = archive(&entries);
    (entries, packed)
}

#[test]
fn any_piece_can_be_dropped_and_all_files_are_whole() {
    let (entries, packed) = made_up();
    let mut asks = 1;
    loop {
        let card = Flipper::new(&ours(2, PAGE)).card;
        card.put("it.tar.gz", &gzip(&packed));
        let (names, was_dropped) = extract(&card, "/it.tar.gz", Some(asks));
        assert_eq!(names.expect("an archive"), ["a folder/", "a folder/long.bin", "a folder/empty", "small.txt"]);
        for (name, bytes) in &entries {
            if let Some(bytes) = bytes {
                assert!(card.file(&format!("out/{name}")).as_ref() == Some(bytes), "{name} after {asks}");
            }
        }
        assert_eq!(card.names("out"), ["a folder", "small.txt"], "after {asks}");
        if !was_dropped {
            break;
        }
        asks += 1;
    }
    assert!(asks > 20);
}

#[test]
fn what_ends_too_soon_leaves_no_half_file() {
    let (_, packed) = made_up();
    let card = Flipper::new(&ours(2, PAGE)).card;
    card.put("it.tar", &packed[..10_000]);
    assert_eq!(extract(&card, "it.tar", None).0, Err(Reason::Damaged));
    assert_eq!(card.names("out"), ["a folder"]);
    assert_eq!(card.names("out/a folder"), Vec::<String>::new());
    card.put("it.ths", &packed);
    assert_eq!(extract(&card, "it.ths", None).0, Err(Reason::Damaged));
}
