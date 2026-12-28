// SPDX-License-Identifier: GPL-3.0-only

//! What the card has of the links, as another Flipper, an older version and a power cut leave it. The blocks of the card
//! are pretend ones, and the files on it are real.

use std::cell::{Cell, RefCell};

use oxiflipper_area_connection::{
    Book,
    kept::{
        Mark, OnCard, PAIRINGS_ROOM, forget_in_apps, load_pairings, load_switch, move_old, save_pairings, save_switch,
    },
};
use oxiflipper_bluetooth::{Pairings, RootKeys, switch};
use oxiflipper_design::Text;
use oxiflipper_ports::{Deed, DeedState, Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_storage::{Stamp, Storage};

const PATH: &str = ".int/.bt.keys";
const KEYS: RootKeys = RootKeys { encryption: [1; 16], identity: [2; 16] };

struct Card {
    device: Device,
    desks: [Desk; 2],
}

impl Card {
    fn new() -> Self {
        Self { device: Device::new(), desks: [Desk::new(), Desk::new()] }
    }

    fn put(&self, path: &str, bytes: &[u8]) {
        self.device.card.put(path, bytes);
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.device.card.file(path)
    }

    fn run<T>(&self, work: impl AsyncFnOnce(&mut Files<'_>) -> T) -> T {
        let done = Cell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.device.card.clone()));
                serve(
                    async || storage.borrow_mut(),
                    &[&self.desks[0], &self.desks[1]],
                    Box::leak(Box::default()),
                    &self.device.clock,
                )
                .await
            });
            tasks.add(async {
                Slot::new(&self.desks[1]).mount().await.expect("a card");
                done.set(Some(work(&mut Files::new(&self.desks[0])).await));
            });
            tasks.settle();
        }
        done.take().expect("it ends")
    }

    fn loads(&self, last: Option<Mark>, is_it: impl FnOnce(OnCard<'_>) -> bool) -> bool {
        let mut room = [0; PAIRINGS_ROOM];
        self.run(async |files| is_it(load_pairings(files, last, &mut room).await.expect("a card")))
    }
}

fn file_of(devices: &[u8]) -> Vec<u8> {
    [&Pairings { keys: KEYS, devices }.start()[..], devices].concat()
}

#[test]
fn a_card_that_comes_in_brings_only_the_pairings_of_others() {
    let card = Card::new();
    assert!(card.loads(None, |found| found == OnCard::Nothing));

    let ours = Pairings { keys: KEYS, devices: &[7; 300] };
    let mark = card.run(async |files| save_pairings(files, &ours).await).expect("it fits");
    assert_eq!(card.file(PATH), Some(file_of(&[7; 300])));
    assert!(card.loads(Some(mark), |found| found == OnCard::Ours));
    assert!(card.loads(None, |found| found == OnCard::Others(ours)));

    let theirs = [9; Pairings::MOST_DEVICE_BYTES];
    card.put(PATH, &file_of(&theirs));
    assert!(card.loads(Some(mark), |found| found == OnCard::Others(Pairings { keys: KEYS, devices: &theirs })));
}

#[test]
fn a_broken_file_of_pairings_is_kept_beside_and_said_once() {
    let mut cut = file_of(&[7; 300]);
    cut.truncate(200);
    for broken in [cut, file_of(&[9; Pairings::MOST_DEVICE_BYTES + 1]), b"notes".to_vec()] {
        let card = Card::new();
        card.put(PATH, &broken);
        assert!(card.loads(None, |found| found == OnCard::Lost));
        assert!(card.loads(None, |found| found == OnCard::Nothing));
        let new = Pairings { keys: KEYS, devices: &[] };
        card.run(async |files| save_pairings(files, &new).await).expect("it fits");
        assert_eq!(card.file(".int/.bt.keys.bad"), Some(broken));
    }
}

#[test]
fn the_files_of_older_versions_move_and_take_no_place() {
    let card = Card::new();
    card.put(".config/bt.keys", b"old");
    card.put(".config/bt.settings", &switch(true));
    card.run(async |files| move_old(files).await).expect("they move");
    assert_eq!(card.run(async |files| load_switch(files).await), Ok(Some(true)));
    assert_eq!(card.file(PATH), Some(b"old".to_vec()));

    card.run(async |files| save_switch(files, false).await).expect("it fits");
    card.put(".config/bt.settings", &switch(true));
    card.run(async |files| move_old(files).await).expect("they move");
    assert_eq!(card.run(async |files| load_switch(files).await), Ok(Some(false)));
    assert!(card.device.card.names(".config").is_empty());
}

#[test]
fn forgetting_all_reaches_every_app_and_only_the_pairings_there() {
    let card = Card::new();
    let gone = ["apps_data/hid_ble/.bt_hid.keys", "apps_data/totp/.bt_hid_00.keys", "apps_data/mine/.bt_serial.keys"];
    let stays = ["apps_data/totp/totp.conf", "apps_data/mine/a.keys", "apps_data/notes.txt"];
    gone.iter().chain(&stays).for_each(|path| card.put(path, b"some"));
    card.run(async |files| forget_in_apps(files).await).expect("a card");
    assert_eq!(gone.map(|path| card.file(path)), [None, None, None]);
    assert!(stays.iter().all(|path| card.file(path).is_some()));
    // A card without apps has nothing to forget.
    Card::new().run(async |files| forget_in_apps(files).await).expect("a card");
}

fn deed(who: &str, target: &str, state: DeedState) -> Deed {
    let at = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 32, second: 58 };
    Deed { who: Text::of(who), operation: Text::of("signal.send"), target: Text::of(target), times: 1, at, state }
}

#[test]
fn the_record_outlives_the_device_being_off() {
    let card = Card::new();
    let gate = deed("claude", "/ext/subghz/Portão.sub", DeedState::GoesOn);
    card.run(async |files| {
        let mut book = Book::open(files).await?;
        book.write(files, 1, &deed("codex", "first", DeedState::Done)).await?;
        book.write(files, 2, &gate).await?;
        // The same thing again, with how it ended, and one more after it.
        book.write(files, 3, &deed("codex", "a\nname", DeedState::Failed)).await?;
        book.write(files, 1, &Deed { times: 12, ..deed("codex", "first", DeedState::Done) }).await?;
        assert_eq!(book.read(files, None, 1).await?, (Some(gate.clone()), 3));
        Ok::<_, oxiflipper_storage::Error>(())
    })
    .expect("a card");
    let text = card.file("oxiflipper/record.txt").expect("it is there");
    assert_eq!(text.iter().filter(|byte| **byte == b'\n').count(), 3);
    // The power went off in the middle of a line.
    card.put("oxiflipper/record.txt", &[&text[..], b"2026-12-25"].concat());

    card.run(async |files| {
        let mut book = Book::open(files).await?;
        // The numbers begin again, and what went on did not get to its end.
        book.write(files, 1, &deed("claude", "last", DeedState::Done)).await?;
        let mut all = Vec::new();
        for at in 0..5 {
            let (deed, count) = book.read(files, None, at).await?;
            assert_eq!(count, 4);
            all.extend(deed.map(|deed| (deed.target.as_str().to_owned(), deed.times, deed.state)));
        }
        let had = |target: &str, times, state| (target.to_owned(), times, state);
        let stopped = had("/ext/subghz/Portão.sub", 1, DeedState::Stopped);
        let (first, failed) = (had("first", 12, DeedState::Done), had("a name", 1, DeedState::Failed));
        assert_eq!(all, [had("last", 1, DeedState::Done), failed, stopped, first]);
        // Of one program, in any order.
        for (at, target) in [(1, Some("first")), (0, Some("a name")), (1, Some("first")), (2, None)] {
            let (deed, count) = book.read(files, Some("codex"), at).await?;
            assert_eq!((deed.as_ref().map(|deed| deed.target.as_str()), count), (target, 2));
        }
        Ok::<_, oxiflipper_storage::Error>(())
    })
    .expect("a card");
}

#[test]
fn a_full_record_begins_again_and_the_last_ones_are_still_there() {
    let card = Card::new();
    let line = |at: u32| deed("claude", &format!("{at}"), DeedState::Done);
    card.run(async |files| Book::open(files).await?.write(files, 1, &line(0)).await).expect("a card");
    let one = card.file("oxiflipper/record.txt").expect("it is there");
    let most = 256 * 1024 / one.len();
    card.put("oxiflipper/record.txt", &one.repeat(most));
    card.run(async |files| {
        let mut book = Book::open(files).await?;
        book.write(files, 1, &line(1)).await?;
        book.write(files, 2, &line(2)).await?;
        let mut found = Vec::new();
        for at in [0, 1, 2, 299, 300] {
            let (deed, count) = book.read(files, None, at).await?;
            assert_eq!(count, 300);
            found.push(deed.map(|deed| deed.target.as_str().to_owned()));
        }
        assert_eq!(found, [Some("2"), Some("1"), Some("0"), Some("0"), None].map(|text| text.map(str::to_owned)));
        Ok::<_, oxiflipper_storage::Error>(())
    })
    .expect("a card");
    assert_eq!(card.file("oxiflipper/record.old.txt").map(|old| old.len()), Some(most * one.len()));
}
