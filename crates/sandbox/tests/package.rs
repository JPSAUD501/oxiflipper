// SPDX-License-Identifier: GPL-3.0-only

//! A package on its way from the card into memory, whole and in every way that it can be wrong.

use std::convert::Infallible;

use oxiflipper_calls::{DESK, LONGEST_CARD, VERSION, Writer};
use oxiflipper_hash::sha256;
use oxiflipper_kit::{Right, Rights};
use oxiflipper_modules::{Bytes, Moves};
use oxiflipper_ports::Unkept;
use oxiflipper_pretend::run;
use oxiflipper_sandbox::{Allowed, Checked, Head, Kept, Package, Placed, Refusal, Secret, Sizes, Vault, load, own_key};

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
    let length = to.finish().expect("it is short");
    bytes[..length].to_vec()
}

fn package(change: impl FnOnce(&mut Head)) -> Vec<u8> {
    let (placed, _) = SIZES.place().expect("it is small");
    let card = card();
    let mut code = CODE;
    code[AT..AT + 4].copy_from_slice(&placed.desk.end.to_le_bytes());
    let mut moves = Vec::new();
    Moves::Whole.write(AT as u32, |word| moves.extend(word.to_le_bytes()));
    let mut head = Head { calls: VERSION, card: card.len() as u16, sizes: SIZES, hash: [0; 32] };
    change(&mut head);
    let body = [&card[..], &code, &DATA, &moves].concat();
    head.hash = sha256(&[&head.write()[..Head::HASHED], &body]);
    [&head.write()[..], &body].concat()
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
    for at in 0..file.len() {
        let cut = &file[..at];
        let refusal = if at < 4 { Refusal::NotAnApp } else { Refusal::Cut };
        assert_eq!(check(cut), Err(refusal), "cut at {at}");
        assert_eq!(put(cut, &allowed).0, Err(refusal), "cut at {at}");
        for bit in [1, 0x80] {
            let mut changed = file.clone();
            changed[at] ^= bit;
            assert!(check(&changed).is_err(), "byte {at}");
            assert!(put(&changed, &allowed).0.is_err(), "byte {at}");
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

/// A device whose secret was written long ago.
struct Device;

impl Vault for Device {
    fn look(&self) -> Kept {
        Kept::Safe(Secret::take(&mut [9; 32]).expect("it is whole"))
    }

    fn keep(&self, _: &[u8; 32]) -> Result<(), Unkept> {
        Err(Unkept)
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
    let key = own_key(&Device, &first);
    assert!(key.is_ok());
    assert_eq!([&newer, &newest].map(|app| own_key(&Device, app)), [key; 2]);
    assert_eq!(own_key(&Device, &allow(&files[0], Some(&newest))), key, "back to the first one");
    assert_ne!(own_key(&Device, &allow(&files[1], None)), key);
}

#[test]
fn an_app_gets_no_right_that_it_did_not_ask_for() {
    let file = package(|_| {});
    let mut room = [0; LONGEST_CARD];
    let checked = run(Checked::new(&mut File(&file), &mut room)).expect("it is whole");
    let given = checked.allow(Rights::NONE.with(Right::Pins).with(Right::AllFiles), None).rights();
    assert_eq!(given, Rights::NONE.with(Right::Pins));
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
