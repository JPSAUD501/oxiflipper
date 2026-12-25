// SPDX-License-Identifier: GPL-3.0-only

//! `.nfc` files of DESFire cards against what Momentum makes of them.

mod common;

use common::save_again;
use oxiflipper_desfire::{Contents, FileKind, Generation, Loading, Made, Memory, Reason, Status, Storage};
use oxiflipper_files::Fault;
use oxiflipper_golden::open;
use oxiflipper_nfc::Protocol;
use oxiflipper_nfc::file::load;

fn recorded(name: &str) -> (Vec<u8>, String) {
    let golden = open("nfc/files");
    let case = golden.cases().iter().find(|case| case.name() == name).expect("it was recorded");
    let saved = String::from_utf8(case.quoted("saved")).expect("it is text");
    (case.quoted("file"), format!("Filetype: Flipper NFC device\nVersion: 4\n{saved}"))
}

fn without_types(file: &str) -> String {
    file.lines().filter(|line| !line.starts_with("# Device type can be")).flat_map(|line| [line, "\n"]).collect()
}

const WHOLE: &str = "Mifare DESFire";

#[test]
fn a_card_is_saved_as_momentum_saves_it() {
    for name in [WHOLE, "Mifare DESFire without applications, with 1 keys"] {
        let (file, saved) = recorded(name);
        let mut room = [0; 1024];
        let ours = save_again(&file, &mut room).expect("Momentum opens it");
        assert_eq!(without_types(&ours), saved, "{name}");
        assert_eq!(save_again(ours.as_bytes(), &mut room), Ok(ours), "{name}, opened again");
    }
}

#[test]
fn a_file_says_what_is_in_the_card() {
    let (file, _) = recorded(WHOLE);
    let mut room = [0; 1024];
    let mut loading = Loading::new(Memory::new(&mut room));
    load(&file, Protocol::Desfire, &mut loading).expect("Momentum opens it");
    let memory = loading.memory();

    let version = memory.version().expect("it has one");
    assert_eq!(version.generation(), Some(Generation::Ev1));
    assert_eq!(version.storage(), Some(Storage { bytes: 4096, is_more: false }));
    assert_eq!(version.made(), Some(Made { year: 2021, week: 1 }));
    assert_eq!(memory.free(), Some(7424));
    assert_eq!(memory.keys().versions(), [0x10]);

    let ids: Vec<_> = memory.applications().map(|application| application.id).collect();
    assert_eq!(ids, [[1, 2, 3], [0xF4, 0x84, 0x40]]);
    let application = memory.application([1, 2, 3]).expect("it is there");
    assert_eq!(application.keys().versions(), [0x10, 0x11]);
    let file = |id| application.file(id).expect("it is there");
    assert_eq!(file(1).contents(), Contents::All(&[1, 2, 3, 4, 5, 6, 7, 8]));
    assert_eq!(file(2).contents(), Contents::NeedsKey);
    assert_eq!(file(2).rights().count(), 2);
    assert_eq!(file(4).records().collect::<Vec<_>>(), [[1, 2, 3, 4], [5, 6, 7, 8]]);
    assert_eq!(file(10).kind(), FileKind::TransactionMac { option: 2, version: 1, limit: 100 });
}

/// What Momentum saves of a card whose list and one of whose applications only a key opens.
const LOCKED: &str = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: Mifare DESFire\nUID: 04 11 22 33 44 55 80\n\
    ATQA: 03 44\nSAK: 20\nPICC Version: 04 01 01 01 00 18 05 04 01 01 02 01 11 05 04 11 22 33 44 55 80 00 11 22 33 44 \
    01 21\nPICC Change Key ID: 00\nPICC Config Changeable: false\nPICC Free Create Delete: false\nPICC Free Directory \
    List: false\nPICC Key Changeable: false\nPICC Flags: 00\nPICC Max Keys: 01\nPICC Key 0 Version: 00\nApplication \
    Count: 0\n";

#[test]
fn what_only_a_key_opens_is_not_taken_for_nothing() {
    let mut room = [0; 256];
    let mut loading = Loading::new(Memory::new(&mut room));
    load(LOCKED.as_bytes(), Protocol::Desfire, &mut loading).expect("Momentum opens it");
    assert!(loading.memory().is_list_locked());
    assert!(loading.memory().is_whole());
    assert_eq!(loading.memory().keys().settings(), None);
}

#[test]
fn a_fault_says_what_it_is() {
    let (file, _) = recorded(WHOLE);
    let file = String::from_utf8(file).expect("it is text");
    let fault = |from: &str, to: &str| {
        assert_eq!(file.matches(from).count(), 1, "{from}");
        save_again(file.replace(from, to).as_bytes(), &mut [0; 1024]).map_err(|error| error.fault).err()
    };
    assert_eq!(fault("PICC Max Keys: 01\n", ""), Some(Fault::Missing("Max Keys")));
    assert_eq!(fault("Application 010203 Key 1 Version: 11\n", ""), Some(Fault::Missing("Key Version")));
    assert_eq!(fault("Application Count: 2", "Application Count: 3"), Some(Fault::TooFew));
    assert_eq!(fault("Application 010203 File 5 Max: 3\n", ""), Some(Fault::Missing("Access Rights")));
    assert_eq!(fault("Access Rights: 12 34 56 78", "Access Rights: 12 34 56"), Some(Fault::TooFew));
    // Momentum opens these too.
    assert_eq!(fault("PICC Flags: 00\n", ""), None);
    assert_eq!(fault("PICC Free Memory: 7424\n", ""), None);
    assert_eq!(fault("Application 010203 File 1: 01 02 03 04 05 06 07 08\n", ""), None);
    // The first line of two is the one that counts.
    assert_eq!(fault("PICC Free Memory: 7424\n", "PICC Free Memory: 7424\nPICC Free Memory: 1\n"), None);

    let small = save_again(file.as_bytes(), &mut [0; 200]).expect_err("it does not fit");
    assert_eq!(small.fault, Fault::TooLong);
}

#[test]
fn a_reason_is_kept_in_the_file() {
    let (file, _) = recorded(WHOLE);
    let line = "Application 010203 File 1: 01 02 03 04 05 06 07 08\n";
    let cut = "Application 010203 File 1 Part: 01 02\nApplication 010203 File 1 Not Read: BD 00\n";
    let file = String::from_utf8(file).expect("it is text").replace(line, cut);
    let mut room = [0; 1024];
    let ours = save_again(file.as_bytes(), &mut room).expect("it opens");
    assert!(ours.contains(cut));

    let mut loading = Loading::new(Memory::new(&mut room));
    load(file.replace("BD 00", "BD CA").as_bytes(), Protocol::Desfire, &mut loading).expect("it opens");
    let application = loading.memory().application([1, 2, 3]).expect("it is there");
    let file = application.file(1).expect("it is there");
    assert_eq!(file.contents(), Contents::Beginning(&[1, 2]));
    let gaps: Vec<_> = loading.memory().gaps().map(|gap| (gap.file, gap.reason)).collect();
    assert_eq!(gaps, [(Some(1), Reason::Refused(Status(0xCA)))]);
    assert!(!loading.memory().is_whole());
}

/// The card refused the versions of its keys and said that it has no files, which no line says.
#[test]
fn an_application_without_files_opens_again() {
    let settings = "PICC Change Key ID: 00\nPICC Config Changeable: false\nPICC Free Create Delete: false\nPICC Free \
        Directory List: false\nPICC Key Changeable: false\nPICC Flags: 00\nPICC Max Keys: 01\n";
    let of_application = settings.replace("PICC", "Application 010203").replace("List: false", "List: true");
    let file = LOCKED.replace(
        "Application Count: 0\n",
        &format!(
            "Application Count: 1\nApplication IDs: 01 02 03\n{of_application}Application 010203 Not Read: 64 AE\n"
        ),
    );
    let mut room = [0; 256];
    let ours = save_again(file.as_bytes(), &mut room).expect("it opens");
    assert!(ours.contains("Application 010203 Not Read: 64 AE\n"));
    let mut loading = Loading::new(Memory::new(&mut room));
    load(ours.as_bytes(), Protocol::Desfire, &mut loading).expect("it opens again");
    let application = loading.memory().application([1, 2, 3]).expect("it is there");
    assert!(!application.is_locked());
    assert_eq!(application.files().count(), 0);
}
