// SPDX-License-Identifier: GPL-3.0-only

//! Folders with all that is in them, new names and the images of disks: what takes more than one call of the card, and
//! may be stopped, or go wrong, between any two of them.

use crate::common;

use std::{cell::RefCell, collections::BTreeMap};

use oxiflipper_archive::{END, Event, Tar, filling, header};
use oxiflipper_design::{Key, Line, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Card, Change, Copying, Erasing, Files, Language, NamedBy, Naming, NewDisk, Over, Right, Rights, Scene,
    Trouble, Walk, With, free_file, path_in,
};
use oxiflipper_stage::{Body, CLOCK, Slot, Stage};
use oxiflipper_storage::{BLOCK, Blank};

const LARGE: usize = 20_000;

/// A shop with a large book, a folder in a folder, and one that is empty.
fn shop() -> Slot {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("shop/Book.txt", &large(1));
    slot.put("shop/old/Pen.txt", b"pen");
    slot.put("shop/old/None.txt", b"");
    slot.put("shopping.txt", b"milk");
    slot.make_folder("shop/new/empty").expect("a card");
    slot
}

fn large(seed: u8) -> Vec<u8> {
    (0..LARGE).map(|at| (at / 251) as u8 ^ at as u8 ^ seed).collect()
}

/// Every file with what is in it, and every folder with nothing.
fn all(slot: &mut Slot, top: &str) -> BTreeMap<String, Option<Vec<u8>>> {
    let mut walk = Walk::new(top).expect("a short name");
    let mut found = BTreeMap::new();
    let mut each = |folder: &str, entry: oxiflipper_kit::Entry<'_>| {
        let path = path_in(folder, entry.name).expect("a short name").as_str().to_owned();
        assert!(found.insert(path, entry.is_folder).is_none(), "{} comes twice", entry.name);
        true
    };
    while walk.step(slot, 2, &mut each).expect("a card") {}
    let read = |(path, is_folder): (String, bool)| {
        let bytes = (!is_folder).then(|| slot.bytes(&path).expect("a file").to_vec());
        (path, bytes)
    };
    found.into_iter().map(read).collect()
}

/// What is in one folder is in the other, by the same names.
fn assert_has(slot: &mut Slot, folder: &str, from: &str) {
    let there = all(slot, folder);
    for (path, bytes) in all(slot, from) {
        let path = path.replacen(from, folder, 1);
        assert_eq!(there.get(&path), Some(&bytes), "{path}");
    }
}

/// And once more, which has nothing left to do.
fn finish(files: &mut dyn Files, mut step: impl FnMut(&mut dyn Files) -> Result<bool, Trouble>) -> Result<(), Trouble> {
    while step(files)? {}
    step(files).map(|has_more| assert!(!has_more))
}

#[test]
fn a_copy_keeps_all_that_was_there() {
    let mut slot = shop();
    slot.put("copy/book.txt", b"another");
    slot.put("copy/old/Mine.txt", b"mine");
    let before = all(&mut slot, "shop");
    let mut copying = Copying::new("shop", "copy").expect("short names");
    finish(&mut slot, |files| copying.step(files)).expect("there is room");
    assert_eq!((copying.count(), copying.bytes()), (3, LARGE as u64 + 3));
    assert_eq!(all(&mut slot, "shop"), before);
    let there = all(&mut slot, "copy");
    let names: Vec<_> = there.keys().map(String::as_str).collect();
    let expected = [
        "copy/Book 2.txt",
        "copy/book.txt",
        "copy/new",
        "copy/new/empty",
        "copy/old",
        "copy/old/Mine.txt",
        "copy/old/None.txt",
        "copy/old/Pen.txt",
    ];
    assert_eq!(names, expected);
    assert_eq!(there["copy/book.txt"].as_deref(), Some(&b"another"[..]));
    assert_eq!(there["copy/Book 2.txt"], Some(large(1)));

    // One file beside itself.
    let mut copying = Copying::new("shop/Book.txt", "shop/Book.txt").expect("short names");
    finish(&mut slot, |files| copying.step(files)).expect("there is room");
    assert_eq!(slot.bytes("shop/Book 2.txt"), Some(&large(1)[..]));
}

/// The card goes away after each number of writes that there can be, and comes back.
#[test]
fn a_copy_that_is_cut_short_has_no_half_file_and_goes_on() {
    for writes in 0.. {
        let mut slot = shop();
        slot.writes = Some(writes);
        let mut copying = Copying::new("shop", "copy").expect("short names");
        let cut = finish(&mut slot, |files| copying.step(files));
        (slot.writes, slot.trouble) = (None, None);
        if cut.is_ok() {
            assert!(writes > LARGE / BLOCK);
            return;
        }
        if slot.list("copy", &mut |_| true).is_ok() {
            let whole = all(&mut slot, "shop");
            for (path, bytes) in all(&mut slot, "copy").into_iter().filter(|(path, _)| !path.ends_with(".part")) {
                assert_eq!(whole.get(&path.replacen("copy", "shop", 1)), Some(&bytes), "{path} after {writes}");
            }
        }
        let mut stopped = slot.clone();
        copying.clone().stop(&mut stopped).expect("a card");
        // Only the call that made it can have left one that the app does not know of.
        assert!(stopped.names().filter(|name| name.ends_with(".part")).count() <= 1);

        finish(&mut slot, |files| copying.step(files)).expect("the card is back");
        assert_has(&mut slot, "copy", "shop");
    }
}

#[test]
fn a_full_card_loses_nothing_and_a_stop_leaves_no_draft() {
    let mut slot = shop();
    slot.room = Some(LARGE / 2);
    let mut copying = Copying::new("shop", "copy").expect("short names");
    assert_eq!(finish(&mut slot, |files| copying.step(files)), Err(Trouble::Full));
    assert!(slot.bytes(".oxiflip-copy.part").is_some_and(|bytes| !bytes.is_empty()));
    let mut again = (slot.clone(), copying.clone());
    copying.stop(&mut slot).expect("a card");
    assert!(all(&mut slot, "copy").keys().all(|path| !path.ends_with(".txt") && !path.ends_with(".part")));
    // The person made room.
    again.0.room = None;
    finish(&mut again.0, |files| again.1.step(files)).expect("there is room");
    assert_has(&mut again.0, "copy", "shop");
}

/// By either of the names that an app has for its own folder. It would go on until the card is full.
#[test]
fn a_folder_is_never_copied_into_itself() {
    let into_itself = [
        ("shop", "shop"),
        ("shop", "Shop/copy"),
        ("", "copy"),
        ("shop", "/ext/apps_data/test/shop/copy"),
        ("/ext/apps_data/test/shop", "shop/new/copy"),
        ("/ext/apps_data/test", "copy"),
        ("/ext/apps_data", "copy"),
        ("/ext", "copy"),
        ("/ext/apps_data/test/", "/ext/apps_data/test/copy"),
    ];
    let elsewhere = [("shop", "shop 2"), ("shop/old", "shop"), ("/ext/nfc", "nfc/copy"), ("shop", "/ext/shop/new")];
    let act = move |with: &mut With<'_>| {
        for (from, to) in into_itself {
            let done = finish(with.files, |files| Copying::new(from, to)?.step(files).map(|_| false));
            assert_eq!(done, Err(Trouble::BadName), "{from:?} to {to:?}");
        }
        for (from, to) in elsewhere {
            let mut copying = Copying::new(from, to).expect("short names");
            assert_eq!(finish(with.files, |files| copying.step(files)), Ok(()), "{from:?} to {to:?}");
        }
    };
    let mut slot = shop();
    slot.put("/ext/nfc/Tag.nfc", b"tag");
    let stage = run(slot, Body::default(), act);
    assert_eq!(stage.slot().text("nfc/copy/Tag.nfc"), Some("tag"));
    assert_eq!(stage.slot().text("/ext/shop/new/old/Pen.txt"), Some("pen"));
}

#[test]
fn a_folder_is_erased_with_all_that_is_in_it_and_nothing_else() {
    let mut slot = shop();
    for number in 0..40 {
        slot.put(&format!("shop/old/{number}.txt"), b"x");
    }
    let whole = slot.clone();
    assert_eq!(slot.delete("shop"), Err(Trouble::Protected));
    let mut erasing = Erasing::new("shop/").expect("a short name");
    finish(&mut slot, |files| erasing.step(files)).expect("a card");
    // 43 files, and the folders shop, old, new and empty.
    assert_eq!(erasing.count(), 47);
    assert_eq!(all(&mut slot, "").into_keys().collect::<Vec<_>>(), ["shopping.txt"]);

    let mut erasing = Erasing::new("shopping.txt").expect("a short name");
    finish(&mut slot, |files| erasing.step(files)).expect("a card");
    assert!(all(&mut slot, "").is_empty());
    assert_eq!(Erasing::new("gone.txt").expect("a short name").step(&mut slot), Err(Trouble::Gone));
    for name in ["", "/", "/ext", "/EXT/"] {
        assert!(Erasing::new(name).is_err(), "{name:?}");
    }

    // It goes on where the card went away.
    let (mut slot, mut erasing) = (whole, Erasing::new("shop").expect("a short name"));
    slot.writes = Some(7);
    assert_eq!(finish(&mut slot, |files| erasing.step(files)), Err(Trouble::NoCard));
    (slot.writes, slot.trouble) = (None, None);
    finish(&mut slot, |files| erasing.step(files)).expect("the card is back");
    assert_eq!(erasing.count(), 47);
}

#[test]
fn a_walk_only_goes_where_it_is_let_and_past_what_is_too_long() {
    let mut slot = shop();
    let long = "l".repeat(120);
    slot.put(&format!("{long}/{long}/{long}/deep.txt"), b"");
    slot.put("zoo.txt", b"");
    let mut walk = Walk::new("").expect("a short name");
    let (mut names, mut troubles) = (Vec::new(), 0);
    loop {
        let step = walk.step(&mut slot, 100, &mut |folder, entry| {
            names.push(format!("{folder}:{}", entry.name));
            entry.name != "old"
        });
        match step {
            Ok(true) => {}
            Ok(false) => break,
            Err(trouble) => {
                assert_eq!(trouble, Trouble::BadName);
                troubles += 1;
            }
        }
    }
    let twice = format!("{long}/{long}");
    let expected = [
        format!(":{long}"),
        format!("{long}:{long}"),
        format!("{twice}:{long}"),
        ":shop".into(),
        "shop:Book.txt".into(),
        "shop:new".into(),
        "shop/new:empty".into(),
        "shop:old".into(),
        ":shopping.txt".into(),
        ":zoo.txt".into(),
    ];
    assert_eq!((names, troubles), (expected.to_vec(), 1));
}

/// A whole folder goes into an archive, which needs no more than the walk and what makes the archive.
#[test]
fn a_folder_goes_into_an_archive() {
    let mut slot = shop();
    let mut tar = Vec::new();
    for (path, bytes) in all(&mut slot, "shop") {
        let size = bytes.as_ref().map(|bytes| bytes.len() as u64);
        tar.extend(header(&path, size).expect("a short name"));
        tar.extend(bytes.unwrap_or_default());
        tar.extend(filling(size.unwrap_or(0)));
    }
    tar.extend(END);
    let (mut names, mut size) = (Vec::new(), 0);
    let (mut input, mut reader) = (&tar[..], Tar::new());
    while let Some(event) = reader.next(&mut input).expect("a good one") {
        match event {
            Event::Folder(name) | Event::File(name, _) => names.push(name.trim_end_matches('/').to_owned()),
            Event::Bytes(bytes) => size += bytes.len(),
            Event::End => {}
        }
    }
    assert_eq!(names, all(&mut slot, "shop").into_keys().collect::<Vec<_>>());
    assert_eq!(size, LARGE + 3);
}

#[test]
fn a_disk_has_its_name_once_it_is_whole() {
    const SIZE: u32 = 1_474_560;
    let blank = Blank::new(SIZE / BLOCK as u32, "Shop", 7).expect("a size of a disk");
    // The file, the parts of its room, the blocks and the name.
    for writes in (0..=1 + SIZE.div_ceil(1 << 18) as usize + blank.blocks().count()).chain([usize::MAX]) {
        let mut slot = shop();
        slot.writes = Some(writes);
        let mut disk = NewDisk::new("disks/Shop.img", SIZE + 1, "Shop", 7).expect("a size of a disk");
        let made = finish(&mut slot, |files| disk.step(files));
        assert_eq!(made.is_ok(), slot.bytes("disks/Shop.img").is_some());
        (slot.writes, slot.trouble) = (None, None);
        if made.is_err() {
            disk.clone().stop(&mut slot.clone()).expect("a card");
            finish(&mut slot, |files| disk.step(files)).expect("the card is back");
        }
        assert_eq!(disk.percent(), 100);
        assert_eq!(all(&mut slot, "disks").len(), 1);
        let bytes = slot.bytes("disks/Shop.img").expect("a file");
        assert_eq!(bytes.len(), SIZE as usize);
        let mut expected = vec![0; SIZE as usize];
        for (at, block) in blank.blocks() {
            expected[at as usize * BLOCK..][..BLOCK].copy_from_slice(&block);
        }
        assert!(bytes == expected);
        assert_eq!(
            NewDisk::new("disks/shop.IMG", SIZE, "", 7).expect("a size of a disk").step(&mut slot),
            Err(Trouble::Taken)
        );
    }
    for (name, size, label) in [("a", 1000, ""), ("a", SIZE, "a:b"), (&"a".repeat(300)[..], SIZE, "")] {
        assert!(NewDisk::new(name, size, label, 7).is_none());
    }
}

#[test]
fn a_file_says_when_it_was_changed_and_a_new_one_follows_the_person() {
    let mut slot = shop();
    slot.put("/ext/nfc/Tag.nfc", b"tag");
    let act = move |with: &mut With<'_>| {
        let files = &mut *with.files;
        assert_eq!(files.shorten("shop/old/Pen.txt", 5), Ok(()));
        let changed = |files: &mut dyn Files, folder: &str, name: &str| {
            let mut changed = None;
            let mut each = |entry: oxiflipper_kit::Entry<'_>| {
                if entry.name == name {
                    changed = Some((entry.size, entry.changed));
                }
                true
            };
            files.list(folder, &mut each).expect("a folder");
            changed.expect("it is there")
        };
        assert_eq!(changed(files, "shop/old", "Pen.txt"), (3, None));
        assert_eq!(files.shorten("shop/old/Pen.txt", 2), Ok(()));
        let (size, time) = changed(files, "shop/old", "Pen.txt");
        assert_eq!((size, time.map(|time| time.date())), (2, Some([2026, 12, 25])));
        files.rename("shop/old", "shop/older").expect("a card");
        assert_eq!(changed(files, "shop/older", "Pen.txt"), (2, time));
        let space = files.space().expect("a card");
        assert!(space.free < space.total && space.free > space.total / 2);

        for file in ["Gate 25-12-2026 14.32.sub", "Gate 25-12-2026 14.32 2.sub"] {
            let name = with.new_name("Gate");
            let free = free_file(with.files, "", &format!("{}.sub", name.as_str())).expect("a card");
            assert_eq!(free.as_str(), file);
            with.files.save(free.as_str(), Over::Nothing, &mut |_| 0).expect("a card");
        }
    };
    run(slot, Body::default(), act);

    let mut body = Body::default();
    body.naming = Naming { by: NamedBy::Words, is_word_first: false };
    let act = move |with: &mut With<'_>| {
        let (one, other) = (with.new_name("Gate"), with.new_name("Gate"));
        assert!(one.as_str().ends_with(" Gate") && one.as_str().split(' ').count() == 3, "{one:?}");
        assert_ne!(one, other);
    };
    run(shop(), body, act);
}

/// Each needs what its calls need, and one that may not do it all does nothing.
#[test]
fn a_folder_of_somebody_else_takes_a_right() {
    let mut slot = shop();
    slot.put("/ext/nfc/Tag.nfc", b"tag");
    let act = move |with: &mut With<'_>| {
        let mut copy = |from: &str, to: &str| {
            let mut copying = Copying::new(from, to).expect("short names");
            finish(with.files, |files| copying.step(files))
        };
        assert_eq!(copy("shop", "/ext/shop"), Err(Trouble::NotAllowed));
        assert_eq!(copy("/ext/nfc", "nfc"), Err(Trouble::NotAllowed));
        assert_eq!(copy("shop/old", "older"), Ok(()));
        assert_eq!(Erasing::new("/ext/nfc").expect("a short name").step(with.files), Err(Trouble::NotAllowed));
        assert_eq!(
            Walk::new("/ext/nfc").expect("a short name").step(with.files, 1, &mut |_, _| true),
            Err(Trouble::NotAllowed)
        );
        assert_eq!(with.files.make_folder("/ext/new"), Err(Trouble::NotAllowed));
        assert_eq!(with.files.shorten("/ext/nfc/Tag.nfc", 0), Err(Trouble::NotAllowed));
    };
    let stage = run_with(slot, Body::default(), Rights::NONE, act);
    assert_eq!(stage.slot().text("/ext/nfc/Tag.nfc"), Some("tag"));
    assert_eq!(stage.slot().text("older/Pen.txt"), Some("pen"));
}

type Act = Box<dyn FnOnce(&mut With<'_>)>;

thread_local! {
    /// What OK does.
    static ACT: RefCell<Option<Act>> = const { RefCell::new(None) };
}

/// Does [`ACT`], with all that an app has.
struct Tool;

impl App for Tool {
    const ABOUT: About = common::ABOUT;
    const RIGHTS: Rights = Rights::NONE.with(Right::AllFiles).with(Right::Write);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, _: &mut With<'_>) -> Self {
        Self
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&common::screen("Tool"));
    }

    fn touch(&mut self, touch: Touch, _: bool, with: &mut With<'_>) -> Change {
        if touch == Touch::Press(Key::Down)
            && let Some(act) = ACT.take()
        {
            act(with);
        }
        Change::Stay
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }
}

fn run(slot: Slot, body: Body, act: impl FnOnce(&mut With<'_>) + 'static) -> Stage<Tool> {
    run_with(slot, body, Tool::RIGHTS, act)
}

fn run_with(slot: Slot, body: Body, rights: Rights, act: impl FnOnce(&mut With<'_>) + 'static) -> Stage<Tool> {
    assert_eq!(CLOCK.time.date(), [2026, 12, 25]);
    let mut stage = Stage::<Tool>::with_body(slot, body, Language::English, Turn::Landscape);
    stage.allow(rights);
    ACT.set(Some(Box::new(act)));
    stage.press(Key::Down);
    assert!(ACT.take().is_none(), "nothing was done");
    stage
}

#[test]
fn a_path_is_whole_or_there_is_none() {
    assert_eq!(path_in("", "a.txt").as_ref().map(Line::as_str), Ok("a.txt"));
    assert_eq!(path_in("/ext/nfc", "a.nfc").as_ref().map(Line::as_str), Ok("/ext/nfc/a.nfc"));
    assert_eq!(path_in(&"a".repeat(200), &"b".repeat(56)), Err(Trouble::BadName));
}
