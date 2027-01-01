// SPDX-License-Identifier: GPL-3.0-only

//! A package on its way from the card into memory, whole and in every way that it can be wrong.

use std::{cell::RefCell, convert::Infallible};

use oxiflipper_calls::{DESK, LONGEST_CARD, VERSION, Writer};
use oxiflipper_hash::sha256;
use oxiflipper_kit::{Over, Right, Rights, Trouble};
use oxiflipper_modules::{Bytes, Moves};
use oxiflipper_ports::{Desk, Files as Card, Slot, Unkept, serve};
use oxiflipper_pretend::{Device, Tasks, run};
use oxiflipper_sandbox::{
    Allowed, Checked, Files as _, Head, Home, Kept, List, Listed, Package, Piece, Pieces, Placed, Refusal, Secret,
    Sizes, Vault, load, own_key,
};
use oxiflipper_storage::Storage;

const BASE: u32 = 0x2001_0000;
const CODE: [u8; 40] = [0x11; 40];
const DATA: [u8; 8] = [0x22; 8];
/// Where the code has the address of the data.
const AT: usize = 12;
const SIZES: Sizes = Sizes { code: CODE.len() as u32, stack: 1024, data: DATA.len() as u32, zeros: 16, moves: 2 };

/// Gives as little at once as a card may.
struct File<'a>(&'a [u8]);

impl Bytes for File<'_> {
    type Error = Infallible;

    async fn read(&mut self, into: &mut [u8]) -> Result<usize, Infallible> {
        let count = into.len().min(self.0.len()).min(7);
        let (piece, rest) = self.0.split_at(count);
        into[..count].copy_from_slice(piece);
        self.0 = rest;
        Ok(count)
    }
}

fn card() -> Vec<u8> {
    let mut bytes = [0; LONGEST_CARD];
    let mut to = Writer::new(&mut bytes);
    for text in ["sample", "Sample", "Exemplo", "Is here", "Está aqui"] {
        to.put(text);
    }
    to.put(9_u8);
    to.put("sample");
    [None::<&str>; 2].into_iter().for_each(|text| to.put(text));
    ["1.0", "0.1", "Someone"].into_iter().for_each(|text| to.put(text));
    [None::<&str>; 2].into_iter().for_each(|text| to.put(text));
    to.put(None::<u8>);
    to.put(Rights::NONE.with(Right::Pins).with(Right::Keyboard).bits());
    to.put(None::<u8>);
    to.put(0_u16);
    to.put(None::<u8>);
    to.put(false);
    to.put(".wav\nsubghz/playlist/*.txt");
    let length = to.finish().expect("it is short");
    bytes[..length].to_vec()
}

/// The files that come with the app, by name. There are more of them than fit in one look at the list.
fn files() -> Vec<(String, Vec<u8>)> {
    let many = (0..30).map(|at| (format!("many/{at:02}.txt"), format!("number {at}").into_bytes()));
    let first = ("a.txt".to_owned(), b"first".to_vec());
    [first].into_iter().chain(many).chain([("two/b.txt".to_owned(), b"second".to_vec())]).collect()
}

fn shipped() -> (Vec<u8>, Vec<u8>) {
    let all = files().into_iter().flat_map(|(_, bytes)| bytes).collect::<Vec<u8>>();
    let mut list = List { bytes: all.len() as u32, hash: sha256(&[&all]) }.write().to_vec();
    for (name, bytes) in files() {
        let mut entry = [0; 64];
        let length = Listed { name: &name, bytes: bytes.len() as u32 }.write(&mut entry).expect("it is short");
        list.extend(&entry[..length]);
    }
    (list, all)
}

fn package(change: impl FnOnce(&mut Head)) -> Vec<u8> {
    let (placed, _) = SIZES.place().expect("it is small");
    let card = card();
    let mut code = CODE;
    code[AT..AT + 4].copy_from_slice(&placed.desk.end.to_le_bytes());
    let mut moves = Vec::new();
    Moves::Whole.write(AT as u32, |word| moves.extend(word.to_le_bytes()));
    let (list, files) = shipped();
    let list_length = list.len() as u32;
    let mut head = Head { calls: VERSION, card: card.len() as u16, sizes: SIZES, list: list_length, hash: [0; 32] };
    change(&mut head);
    let body = [&card[..], &code, &DATA, &moves, &list].concat();
    head.hash = sha256(&[&head.write()[..Head::HASHED], &body]);
    [&head.write()[..], &body, &files].concat()
}

fn check(file: &[u8]) -> Result<Allowed, Refusal<Infallible>> {
    let mut room = [0; LONGEST_CARD];
    run(Checked::new(&mut File(file), &mut room)).map(|checked| checked.allow(checked.package().card.rights, None))
}

fn put(file: &[u8], allowed: &Allowed) -> (Result<Placed, Refusal<Infallible>>, Vec<u8>) {
    let mut memory = vec![0xA5; SIZES.place().expect("it is small").1.size()];
    (run(load(&mut File(file), allowed, &mut memory, BASE)), memory)
}

#[test]
fn a_package_is_put_in_its_place() {
    let file = package(|_| {});
    let allowed = check(&file).expect("it is whole");
    let (placed, memory) = put(&file, &allowed);
    let placed = placed.expect("it is whole");
    let data = placed.desk.end as usize;
    assert_eq!(placed.desk.len(), DESK);
    assert!(placed.stack.len() >= 1024 && placed.stack.end == placed.desk.start);
    let mut expected = vec![0; memory.len()];
    expected[..CODE.len()].copy_from_slice(&CODE);
    expected[AT..AT + 4].copy_from_slice(&(BASE + data as u32).to_le_bytes());
    expected[data..data + DATA.len()].copy_from_slice(&DATA);
    assert_eq!(memory, expected, "and nothing is left of what was there before");
    let covers = placed.regions(BASE).expect("the memory protection can cover it");
    assert!(covers.iter().flatten().count() >= 2);
}

#[test]
fn a_file_that_is_not_as_it_was_made_never_runs() {
    let file = package(|_| {});
    let allowed = check(&file).expect("it is whole");
    // What comes with the app never runs, so it is looked at once, and not each time that the app opens.
    let program = file.len() - shipped().1.len();
    for at in 0..file.len() {
        let cut = &file[..at];
        let refusal = if at < 4 { Refusal::NotAnApp } else { Refusal::Cut };
        assert_eq!(check(cut), Err(refusal), "cut at {at}");
        if at < program {
            assert_eq!(put(cut, &allowed).0, Err(refusal), "cut at {at}");
        }
        for bit in [1, 0x80] {
            let mut changed = file.clone();
            changed[at] ^= bit;
            assert!(check(&changed).is_err(), "byte {at}");
            assert_eq!(put(&changed, &allowed).0.is_err(), at < program, "byte {at}");
        }
    }
}

#[test]
fn a_refusal_says_what_to_do() {
    let with = |change: fn(&mut Head)| check(&package(change));
    assert_eq!(with(|head| head.calls = VERSION + 1), Err(Refusal::TooNew));
    assert_eq!(with(|head| head.calls = 0), Err(Refusal::TooOld));
    for size in [0x7FFF_FFF8, u32::MAX - 7] {
        let changes: [fn(&mut Sizes) -> &mut u32; 3] =
            [|sizes| &mut sizes.code, |sizes| &mut sizes.stack, |sizes| &mut sizes.data];
        for part in changes {
            let file = package(|head| *part(&mut head.sizes) = size);
            assert_eq!(check(&file), Err(Refusal::NoRoom));
        }
    }
    let mut other_format = package(|_| {});
    other_format[7] += 1;
    assert_eq!(check(&other_format), Err(Refusal::TooNew));
    assert_eq!(check(&[b"\x7FELF\x01\x01\x01".as_slice(), &[0; 300]].concat()), Err(Refusal::OtherFirmware));
    assert_eq!(check(b"Filetype: Flipper NFC device\nVersion: 4\n"), Err(Refusal::NotAnApp));
    assert_eq!(check(b""), Err(Refusal::NotAnApp));
}

/// The person said yes to one file. A newer one of the same app may be anything.
#[test]
fn what_a_person_allowed_is_one_file() {
    let (file, newer) = (package(|_| {}), package(|head| head.sizes.zeros = 24));
    let allowed = check(&file).expect("it is whole");
    let kept = Allowed::from_bytes(&allowed.to_bytes()).expect("it was just written");
    assert!(put(&file, &kept).0.is_ok());
    assert_eq!(put(&newer, &kept).0, Err(Refusal::NotAllowed));
}

/// What a device keeps whose secret was written long ago.
struct Old;

impl Vault for Old {
    fn look(&self) -> Kept {
        Kept::Safe(Secret::take(&mut [9; 32]).expect("it is whole"))
    }

    fn keep(&self, _: &[u8; 32]) -> Result<(), Unkept> {
        Err(Unkept::Never)
    }
}

/// All of these name the same app and the same folder, as anybody can.
#[test]
fn only_a_newer_version_that_the_person_said_yes_to_gets_the_same_key() {
    let files = [0, 24, 32].map(|zeros| package(|head| head.sizes.zeros += zeros));
    let allow = |file: &[u8], before: Option<&Allowed>| {
        let mut room = [0; LONGEST_CARD];
        let allowed = run(Checked::new(&mut File(file), &mut room)).expect("it is whole").allow(Rights::NONE, before);
        Allowed::from_bytes(&allowed.to_bytes()).expect("it was just written")
    };
    let first = allow(&files[0], None);
    let newer = allow(&files[1], Some(&first));
    let newest = allow(&files[2], Some(&newer));
    let key = own_key(&Old, &first);
    assert!(key.is_ok());
    assert_eq!([&newer, &newest].map(|app| own_key(&Old, app)), [key; 2]);
    assert_eq!(own_key(&Old, &allow(&files[0], Some(&newest))), key, "back to the first one");
    assert_ne!(own_key(&Old, &allow(&files[1], None)), key);
}

#[test]
fn an_app_gets_no_right_that_it_did_not_ask_for() {
    let file = package(|_| {});
    let mut room = [0; LONGEST_CARD];
    let checked = run(Checked::new(&mut File(&file), &mut room)).expect("it is whole");
    let given = checked.allow(Rights::NONE.with(Right::Pins).with(Right::AllFiles), None).rights();
    assert_eq!(given, Rights::NONE.with(Right::Pins));
}

/// Gives nothing to save.
struct Nothing;

impl Pieces for Nothing {
    async fn next(&mut self) -> Piece<'_> {
        Piece::End
    }
}

#[test]
fn an_app_reads_what_comes_with_it() {
    let file = package(|_| {});
    let mut room = [0; LONGEST_CARD];
    let shelf = run(Package::look(&mut File(&file), &mut room)).expect("it is whole").shelf().expect("it has files");
    let device = Device::new();
    device.card.put("apps/Tools/sample.oxi", &file);
    let desks = [Desk::new(), Desk::new()];
    let everything = Rights::NONE.with(Right::AllFiles).with(Right::Write);
    let home = Home::new(Card::new(&desks[0]), "sample", everything, None).expect("the name is short");
    let mut home = home.with_shipped("/ext/apps/Tools/sample.oxi", shelf).expect("the name is short");
    let mut tasks = Tasks::new();
    tasks.add(async {
        let storage = RefCell::new(Storage::new(device.card.clone()));
        serve(async || storage.borrow_mut(), &[&desks[0], &desks[1]], Box::leak(Box::default()), &device.clock).await
    });
    let is_done = RefCell::new(false);
    tasks.add(async {
        Slot::new(&desks[1]).mount().await.expect("a card");
        for (name, bytes) in files() {
            let name = format!("/assets/{name}");
            let mut into = [0; 16];
            assert_eq!(home.size(&name).await, Ok(bytes.len() as u32), "{name}");
            // Never into the file that comes after it.
            let count = home.read(&name, 2, &mut into).await.expect("it is there");
            assert_eq!(into[..count], bytes[2..], "{name}");
            assert_eq!(home.read(&name, 90, &mut into).await, Ok(0), "{name}");
        }
        let mut found = Vec::new();
        for folder in ["/assets", "/assets/two"] {
            let each = &mut |entry: oxiflipper_kit::Entry<'_>| {
                found.push((entry.name.to_owned(), entry.is_folder, entry.size));
                true
            };
            assert_eq!(home.list(folder, 0, each).await, Ok(()));
        }
        let expected = [("a.txt", false, 5), ("many", true, 0), ("two", true, 0), ("b.txt", false, 6)];
        assert_eq!(found, expected.map(|(name, is_folder, size)| (name.to_owned(), is_folder, size)));
        assert_eq!(home.size("/assets/c.txt").await, Err(Trouble::Gone));
        assert_eq!(home.list("/assets/tw", 0, &mut |_| true).await, Err(Trouble::Gone));
        assert_eq!(home.save("/assets/a.txt", Over::Itself, &mut Nothing).await, Err(Trouble::Protected));
        assert_eq!(home.delete("/assets/a.txt").await, Err(Trouble::Protected));
        *is_done.borrow_mut() = true;
    });
    tasks.settle();
    drop(tasks);
    assert!(is_done.into_inner());
}

/// A list of apps reads the start of each file and no more.
#[test]
fn a_look_takes_only_the_card() {
    let file = package(|_| {});
    let mut room = [0; LONGEST_CARD];
    let mut start = File(&file[..Head::LENGTH + card().len()]);
    let package = run(Package::look(&mut start, &mut room)).expect("the start is there");
    assert_eq!((package.card.id, package.card.maker), ("sample", "Someone"));
}
