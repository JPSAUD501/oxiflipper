// SPDX-License-Identifier: GPL-3.0-only

//! What the owner of Bluetooth goes by: who gets the radio, and where the pairings are.

use std::cell::{Cell, RefCell};

use oxiflipper_bluetooth::{Address, AddressKind, Beacon, Name, Pace, Pairings, Power, RootKeys};
use oxiflipper_design::Text;
use oxiflipper_findmy::{Battery, PublicKey, Tag};
use oxiflipper_hid::BluetoothIdentity;
use oxiflipper_ports::{
    Desk, Slot, Unkept,
    finding::{self, Finds, How, KeyRecord, Owner},
    serve,
};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_second_core::{
    AppFolder, AppRole, AppUse, BeaconOf, Book, LeftOn, Me, START, Sheet, Shelf, Table, Taken, Trouble, Use, Wish,
};
use oxiflipper_storage::{Stamp, Storage};

const FLIPPER: Address = Address([0x80, 0xE1, 0x26, 1, 2, 3]);
const HERE: &str = ".int/.bt.keys";

fn me(name: &str) -> Me {
    Me { address: FLIPPER, name: Name::new(name), case: None }
}

fn keyboard(book: Book) -> Use {
    Use::Keyboard { book, profile: BluetoothIdentity::of_remote(FLIPPER, "Oxi", Name::EMPTY).profile() }
}

fn beacon(byte: u8) -> Option<Beacon> {
    let address = Address([0xC0, 1, 2, 3, 4, 5]);
    let beacon =
        Beacon::new(address, AddressKind::RandomStatic, Pace::between(200, 300), Power::up_to_dbm(0), &[2, 0xFF, byte]);
    assert!(beacon.is_some());
    beacon
}

#[test]
fn phones_come_back_after_whoever_took_the_radio() {
    let mut table = Table::new(me("Oxi"));
    assert_eq!(table.wish(), Wish::Nothing);
    table.set_phones(true);
    let phones = table.wish();
    assert_eq!(phones.book(), Some(Book::Phones));

    let remote = table.take("Remote", keyboard(Book::Remote), false).expect("nobody has it");
    assert_eq!(table.wish().book(), Some(Book::Remote));
    assert!(matches!(table.take("Claude", Use::Tests, false), Err(Taken::By(who)) if who.as_str() == "Remote"));
    let script = table.take("Script", keyboard(Book::Scripts), true).expect("the person opened it");
    // The one that lost it ends later.
    table.give_back(remote);
    assert_eq!(table.claim(), Some(script));
    assert!(!table.free("Remote"));
    assert!(table.free("Script"));
    assert_eq!(table.wish(), phones);

    table.set_closed(true);
    assert_eq!(table.wish(), Wish::Nothing);
    assert_eq!(table.take("Remote", Use::Tests, true), Err(Taken::Closed));
    table.set_closed(false);
    assert_eq!(table.wish(), phones);
}

#[test]
fn another_name_waits_until_the_phone_left() {
    let mut table = Table::new(me("Oxi"));
    table.set_phones(true);
    let now = table.wish();
    table.set_me(me("Flip"));
    assert_eq!(table.change(&now, true), None);
    assert_eq!(table.change(&now, false), Some(table.wish()));
    // Whoever takes the radio does not wait for the phone.
    table.take("Remote", keyboard(Book::Remote), true).expect("the person opened it");
    assert_eq!(table.change(&now, true), Some(table.wish()));
}

#[test]
fn the_beacon_for_finding_goes_on_after_that_of_an_app() {
    let mut table = Table::new(me("Oxi"));
    let (app, find) = (beacon(1), beacon(2));
    table.set_beacon(BeaconOf::Find, find);
    assert_eq!((table.wish(), table.beacon()), (Wish::Beacon, find));
    table.set_beacon(BeaconOf::App, app);
    assert_eq!(table.beacon(), app);
    table.set_beacon(BeaconOf::App, None);
    assert_eq!(table.beacon(), find);
    table.set_closed(true);
    assert_eq!(table.beacon(), None);
}

fn tag(number: u8) -> Tag {
    Tag::of_key(&PublicKey([number; 28]))
}

#[test]
fn only_the_beacon_that_the_person_left_on_comes_back() {
    let store = Device::new().store;
    let agent = || Owner::Agent(Text::of("claude"));
    let full = Battery::Full;
    let mut left_on = LeftOn::read(&store);
    assert_eq!((left_on.beacon(full), left_on.finds()), (None, &Finds::default()));

    // A program has it, so only the tag stays.
    left_on.replace(tag(1), 1, 7);
    left_on.begin(agent());
    assert!(left_on.beacon(full).is_some());
    left_on.keep(&store).expect("room");
    let mut left_on = LeftOn::read(&store);
    assert_eq!((left_on.beacon(full), left_on.finds().tag), (None, Some(tag(1))));

    // The person has it on, and a program that comes later does not take it. Later it is another tag.
    left_on.begin(Owner::Person);
    left_on.begin(agent());
    let how = How { shows_address: true, ..How::default() };
    left_on.set(how);
    left_on.replace(tag(2), 1, 8);
    left_on.keep(&store).expect("room");
    // The device turns off. The switch of the person stays as it is.
    left_on.end(true);
    assert_eq!(left_on.beacon(full), None);
    left_on.keep(&store).expect("room");
    let mut left_on = LeftOn::read(&store);
    let finds = Finds {
        tag: Some(tag(2)),
        keys: 1,
        how,
        owner: Some(Owner::Person),
        is_on: true,
        card: Some(8),
        is_ahead: false,
    };
    assert_eq!(left_on.finds(), &finds);
    assert_ne!(left_on.beacon(full), left_on.beacon(Battery::Low));

    // It is off, and that is tried again until there is room to write it.
    left_on.end(false);
    store.set_busy(true);
    assert!(left_on.keep(&store).is_err());
    store.set_busy(false);
    left_on.keep(&store).expect("room");
    assert_eq!(LeftOn::read(&store).finds(), &Finds { owner: None, is_on: false, is_ahead: true, ..finds });
}

#[test]
fn a_tag_goes_through_more_keys_than_the_device_keeps() {
    let store = Device::new().store;
    let key = |number: u32| {
        let mut key = PublicKey([0xC0; 28]);
        key.0[1..5].copy_from_slice(&number.to_le_bytes());
        key
    };
    let all = (0..1000).map(key).collect::<Vec<_>>();
    LeftOn::keep_keys(&store, &all[..finding::KEYS]).expect("room");
    let mut left_on = LeftOn::read(&store);
    left_on.replace(Tag::of_key(&all[0]), 1000, 7);
    let mut heard = Vec::new();
    for quarter in 0..7 * 96 {
        let (day, hour, minute) = (quarter / 96 + 1, quarter / 4 % 24, quarter % 4 * 15);
        let [day, hour, minute] = [day, hour, minute].map(|number| u8::try_from(number).expect("it is small"));
        let date = Stamp { year: 2026, month: 12, day, hour, minute, second: 0 };
        let place = left_on.go_on(&store, date);
        // Without a card it is one of those that are kept.
        let on_device = left_on.finds().tag.expect("it has one");
        assert!(all[..finding::KEYS].iter().any(|key| Tag::of_key(key) == on_device));
        if let Some(place) = place {
            let wanted = &all[usize::try_from(place.at).expect("it is small") / KeyRecord::LENGTH];
            left_on.take(place, &KeyRecord::of(wanted, &all[1]));
            assert_eq!(left_on.finds().tag, Some(on_device), "the card has it for another file");
            left_on.take(place, &KeyRecord::of(wanted, &all[0]));
            assert_eq!(left_on.finds().tag, Some(Tag::of_key(wanted)));
        }
        assert_eq!(left_on.go_on(&store, date), None, "until the next quarter it stays");
        heard.push(left_on.finds().tag.expect("it has one").address());
    }
    let turns = heard.len();
    heard.sort_by_key(|address| address.0);
    heard.dedup();
    assert_eq!(heard.len(), turns, "nobody hears one twice in a week");
}

/// Does something with the shelf of a device that has its card.
fn with_shelf(device: &Device, work: impl AsyncFnOnce(&mut Shelf<'_>, &mut Sheet)) {
    let desks = [Desk::new(), Desk::new()];
    let is_done = Cell::new(false);
    let storage = RefCell::new(Storage::new(device.card.clone()));
    let mut tasks = Tasks::new();
    tasks.add(async {
        serve(async || storage.borrow_mut(), &[&desks[0], &desks[1]], Box::leak(Box::default()), &device.clock).await
    });
    tasks.add(async {
        Slot::new(&desks[1]).mount().await.expect("a card");
        work(&mut Shelf::new(&device.store, &desks[0]), &mut [0; Pairings::LONGEST]).await;
        is_done.set(true);
    });
    tasks.settle();
    drop(tasks);
    assert!(is_done.get());
}

const KEYS: RootKeys = RootKeys { encryption: [1; 16], identity: [2; 16] };
const THEIRS: RootKeys = RootKeys { encryption: [3; 16], identity: [4; 16] };

fn file(keys: RootKeys, devices: &[u8]) -> Vec<u8> {
    [&Pairings { keys, devices }.start()[..], devices].concat()
}

#[test]
fn pairings_are_on_the_device_and_on_the_card_as_momentum_has_them() {
    let device = Device::new();
    with_shelf(&device, async |shelf, sheet| {
        for (book, id) in [(Book::Phones, 7), (Book::Remote, 8), (Book::Scripts, 9)] {
            assert_eq!(shelf.open(book, true, sheet).await, (None, None));
            shelf.begin(book, KEYS, sheet).expect("room");
            // The second core wrote a device there.
            sheet[START + 100] = id;
            assert_eq!(shelf.keep(book, sheet), Ok(true));
            assert_eq!(shelf.keep(book, sheet), Ok(false));
            shelf.write(book).await.expect("a card");
        }
    });
    for (path, id) in [(HERE, 7), ("apps_data/hid_ble/.bt_hid.keys", 8), ("apps_data/bad_kb/.bt_hid.keys", 9)] {
        let file = device.card.file(path).expect("it is there");
        let pairings = Pairings::read(&file).expect("Momentum would take it");
        assert_eq!((pairings.keys, pairings.devices[100]), (KEYS, id), "{path}");
    }
    let written = device.card.written();
    with_shelf(&device, async |shelf, sheet| {
        assert_eq!(shelf.open(Book::Remote, false, sheet).await, (Some(KEYS), None));
        assert_eq!(sheet[START + 100], 8);
        shelf.write(Book::Remote).await.expect("a card");
    });
    assert_eq!(device.card.written(), written, "nothing was new");
}

#[test]
fn the_card_counts_when_another_firmware_wrote_it() {
    let device = Device::new();
    device.card.put(HERE, &file(THEIRS, &[5; 200]));
    with_shelf(&device, async |shelf, sheet| {
        assert!(shelf.has_another(Book::Phones).await);
        assert_eq!(shelf.open(Book::Phones, true, sheet).await, (Some(THEIRS), None));
        assert_eq!((sheet[START + 199], sheet[START + 200]), (5, 0));
        assert!(!shelf.has_another(Book::Phones).await);
        shelf.write(Book::Phones).await.expect("a card");
    });
    assert_eq!(device.card.file(HERE), Some(file(THEIRS, &[5; 200])), "it is still the same");

    // Something pairs while the card is away. Then it comes back as it was, and what is here is newer.
    with_shelf(&device, async |shelf, sheet| {
        shelf.open(Book::Phones, false, sheet).await;
        sheet[START] = 6;
        shelf.keep(Book::Phones, sheet).expect("room");
        assert!(!shelf.has_another(Book::Phones).await);
        shelf.write(Book::Phones).await.expect("a card");
    });
    assert_eq!(device.card.file(HERE).expect("it is there")[START], 6);

    // Momentum paired something. It is not written over while nobody took it.
    let newer = file(THEIRS, &[9; 300]);
    device.card.put(HERE, &newer);
    with_shelf(&device, async |shelf, sheet| {
        shelf.write(Book::Phones).await.expect("a card");
        assert_eq!(device.card.file(HERE).as_ref(), Some(&newer));
        shelf.open(Book::Phones, true, sheet).await;
        assert_eq!(sheet[START + 299], 9);
    });
}

#[test]
fn files_of_older_versions_are_taken_and_moved() {
    // The first version had no keys.
    let devices = [5; 200];
    let sum = devices.iter().fold(0, |sum: u8, byte| sum.wrapping_add(*byte));
    let file = [&[0x18, 0, sum, 0, 0, 0, 0, 0], &devices[..]].concat();
    for (book, old, new) in [
        (Book::Phones, ".config/bt.keys", HERE),
        (Book::Remote, "apps/Tools/.bt_hid.keys", "apps_data/hid_ble/.bt_hid.keys"),
    ] {
        let device = Device::new();
        device.card.put(old, &file);
        with_shelf(&device, async |shelf, sheet| {
            assert_eq!(shelf.open(book, true, sheet).await, (Some(RootKeys::OF_EVERYONE), None));
            assert_eq!((sheet[START], sheet[START + 199], sheet[START + 200]), (5, 5, 0));
            shelf.write(book).await.expect("a card");
        });
        assert_eq!(device.card.file(old), None);
        let moved = device.card.file(new).expect("it is in the new place");
        assert_eq!(Pairings::read(&moved).expect("a file").keys, RootKeys::OF_EVERYONE);
    }
}

#[test]
fn a_file_that_makes_no_sense_stays_beside() {
    let mut damaged = file(THEIRS, &[5; 200]);
    damaged[60] ^= 1;
    for broken in [damaged, vec![0x18; Pairings::LONGEST + 1]] {
        let device = Device::new();
        device.card.put(HERE, &broken);
        with_shelf(&device, async |shelf, sheet| {
            let trouble = Some(Trouble::Unreadable(Book::Phones));
            assert_eq!(shelf.open(Book::Phones, true, sheet).await, (None, trouble));
            shelf.begin(Book::Phones, KEYS, sheet).expect("room");
            shelf.write(Book::Phones).await.expect("a card");
        });
        assert_eq!(device.card.file(".int/.bt.keys.bad"), Some(broken));
        assert_eq!(device.card.file(HERE), Some(file(KEYS, &[0; Pairings::MOST_DEVICE_BYTES])));
    }
}

#[test]
fn what_was_forgotten_does_not_come_back_from_the_card() {
    let device = Device::new();
    let of_an_app = "apps_data/totp/.bt_hid_00.keys";
    device.card.put(of_an_app, b"pairings");
    with_shelf(&device, async |shelf, sheet| {
        shelf.begin(Book::Phones, KEYS, sheet).expect("room");
        shelf.write(Book::Phones).await.expect("a card");
        // The card is away.
        shelf.clear(false).await.expect("room");
        assert_eq!(shelf.open(Book::Phones, true, sheet).await, (None, None), "the file is an old one of ours");
        shelf.begin(Book::Phones, THEIRS, sheet).expect("room");
        shelf.write(Book::Phones).await.expect("a card");
    });
    let after = device.card.file(HERE).expect("a new one");
    assert_eq!(Pairings::read(&after).expect("a file").keys, THEIRS);
    with_shelf(&device, async |shelf, _| shelf.clear(true).await.expect("room"));
    assert_eq!((device.card.file(HERE), device.card.file(of_an_app)), (None, None));
}

fn app(folder: &str) -> AppFolder {
    AppFolder::new(folder)
}

#[test]
fn an_app_that_says_the_same_again_is_something_new() {
    let mut table = Table::new(me("Oxi"));
    let profile = BluetoothIdentity::of_remote(FLIPPER, "Oxi", Name::EMPTY).profile();
    let what = Use::App(AppUse::new(app("mouse"), AppRole::Controls, profile));
    let first = table.take("mouse", what, true).expect("nobody has it");
    let now = table.wish();
    assert_eq!(table.change(&now, true), None);
    table.take("mouse", what, true).expect("it is the same app");
    assert_eq!(table.change(&now, true), Some(table.wish()));
    table.give_back(first);
    assert_ne!(table.wish(), Wish::Nothing);
    table.end_app();
    assert_eq!(table.wish(), Wish::Nothing);
}

/// Opens it as the owner does, and gives the first byte of its devices.
async fn open_app(shelf: &mut Shelf<'_>, folder: &str, sheet: &mut Sheet) -> Option<u8> {
    shelf.open_app(&app(folder), true, sheet).await.map(|keys| {
        assert_eq!(keys, KEYS);
        sheet[START]
    })
}

/// Somebody pairs with an app that nobody knew, or changes something.
fn pair(shelf: &mut Shelf<'_>, folder: &str, sheet: &mut Sheet, id: u8, count: usize) -> Result<bool, Unkept> {
    shelf.begin_app(KEYS, sheet);
    sheet[START..START + count].fill(id);
    shelf.keep_app(&app(folder), sheet)
}

#[test]
fn each_app_has_its_own_pairings_and_forgets_no_others() {
    let device = Device::new();
    with_shelf(&device, async |shelf, sheet| {
        assert_eq!(open_app(shelf, "mouse", sheet).await, None);
        for (folder, id) in [("mouse", 1), ("sensor", 2), ("clock", 3)] {
            assert_eq!(pair(shelf, folder, sheet, id, 300), Ok(true));
            assert_eq!(pair(shelf, folder, sheet, id, 300), Ok(false));
        }
        assert_eq!(pair(shelf, "sensor", sheet, 4, 310), Ok(true));
        shelf.forget_app(&app("mouse"), true).await.expect("room");
        assert_eq!(open_app(shelf, "mouse", sheet).await, None);
        assert_eq!(open_app(shelf, "sensor", sheet).await, Some(4));
        assert_eq!((sheet[START + 309], sheet[START + 310]), (4, 0));
        assert_eq!(open_app(shelf, "clock", sheet).await, Some(3));
        // The books are others, and go with the rest when the person forgets all.
        assert_eq!(shelf.open(Book::Remote, true, sheet).await, (None, None));
        shelf.clear(true).await.expect("room");
        assert_eq!(open_app(shelf, "clock", sheet).await, None);
    });
}

#[test]
fn the_app_that_changed_longest_ago_gives_up_its_room() {
    let device = Device::new();
    with_shelf(&device, async |shelf, sheet| {
        for (folder, id) in [("a", 1), ("b", 2), ("c", 3), ("dungeon", 4)] {
            pair(shelf, folder, sheet, id, 400).expect("room");
        }
        assert_eq!(open_app(shelf, "dungeon", sheet).await, Some(4));
        assert_eq!((open_app(shelf, "c", sheet).await, open_app(shelf, "b", sheet).await), (Some(3), Some(2)));
        assert_eq!(open_app(shelf, "a", sheet).await, None);
        // More than there is room for changes nothing.
        assert_eq!(pair(shelf, "dungeon", sheet, 5, Pairings::MOST_DEVICE_BYTES), Err(Unkept::Never));
        assert_eq!(open_app(shelf, "dungeon", sheet).await, Some(4));
    });
}

#[test]
fn an_app_takes_the_pairings_of_momentum_once() {
    let device = Device::new();
    let there = "apps_data/totp/.bt_hid_00.keys";
    device.card.put(there, &file(KEYS, &[7; 200]));
    with_shelf(&device, async |shelf, sheet| {
        assert_eq!(open_app(shelf, "totp", sheet).await, Some(7));
        device.card.put(there, &file(KEYS, &[8; 200]));
        assert_eq!(open_app(shelf, "totp", sheet).await, Some(7), "what is here counts");
        // It is forgotten while the card is away, and does not come back with it.
        shelf.forget_app(&app("totp"), false).await.expect("room");
        assert_eq!(open_app(shelf, "totp", sheet).await, None);
        shelf.forget_app(&app("totp"), true).await.expect("room");
    });
    assert_eq!(device.card.file(there), None);
}
