// SPDX-License-Identifier: GPL-3.0-only

mod common;

use common::{Flipper, ours};
use oxiflipper_bundle::archive;
use oxiflipper_pretend::{Card, run as finish};
use oxiflipper_rescue::PAGE;
use oxiflipper_storage::Storage;
use oxiflipper_update::{OWN, Reason, Restored, Workspace, restore_settings, save_settings, write_own};

fn save(card: &Card, to: &str, leave_out: &str) -> Result<u64, Reason> {
    let mut storage = Storage::new(card.clone());
    finish(async {
        storage.mount().await.expect("a card");
        save_settings(&mut storage, to, |name| name == leave_out, &mut [0; 512]).await
    })
}

fn restore(card: &Card, from: &str) -> Result<Restored, Reason> {
    let (mut storage, mut work) = (Storage::new(card.clone()), Box::new(Workspace::new()));
    finish(async {
        storage.mount().await.expect("a card");
        restore_settings(&mut storage, from, &mut work).await
    })
}

fn card() -> Card {
    Flipper::new(&ours(2, PAGE)).card
}

#[test]
fn the_settings_come_back_as_they_were() {
    let card = card();
    let long = vec![7; 20_000];
    for (name, bytes) in [(".bt.settings", &b"one"[..]), (".empty", b""), (".long", &long), (".bt.keys", b"secret")] {
        card.put(&format!(".int/{name}"), bytes);
    }
    let size = save(&card, "backup.tar", ".bt.keys").expect("a copy");
    // Three heads, 512 and 20 480 bytes, and two blocks for the end.
    assert_eq!(size, 3 * 512 + 512 + 20_480 + 1024);
    card.put(".int/.bt.settings", b"changed");
    card.put(".int/.bt.keys", b"new keys");
    assert_eq!(restore(&card, "backup.tar"), Ok(Restored { files: 3, has_own: false }));
    assert_eq!(card.file(".int/.bt.settings").as_deref(), Some(&b"one"[..]));
    assert_eq!(card.file(".int/.empty").as_deref(), Some(&b""[..]));
    assert_eq!(card.file(".int/.long"), Some(long));
    assert_eq!(card.file(".int/.bt.keys").as_deref(), Some(&b"new keys"[..]));
}

#[test]
fn a_device_without_settings_still_gets_a_copy_that_momentum_takes() {
    let card = card();
    assert_eq!(save(&card, "backup.tar", ""), Ok(1024));
    assert_eq!(restore(&card, "backup.tar"), Ok(Restored { files: 0, has_own: false }));
}

#[test]
fn a_copy_from_before_the_names_had_a_dot_is_restored_with_it() {
    let card = card();
    let files = [("dolphin.state", "level 30"), ("bt.keys", "keys"), ("mine", "as it is")];
    let files = files.map(|(name, text)| (name.to_owned(), Some(text.as_bytes().to_vec())));
    card.put("old.tar", &archive(&files));
    assert_eq!(restore(&card, "old.tar"), Ok(Restored { files: 3, has_own: false }));
    assert_eq!(card.names(".int"), [".dolphin.state", ".bt.keys", "mine"]);
}

#[test]
fn a_copy_that_is_damaged_changes_nothing() {
    let card = card();
    card.put(".int/.a", b"mine");
    let files = [(".a", "theirs"), (".b", "theirs")];
    let whole = archive(&files.map(|(name, text)| (name.to_owned(), Some(text.as_bytes().to_vec()))));
    let mut wrong = whole.clone();
    wrong[1024 + 3] = b'x';
    let nested = archive(&[("folder/.a".to_owned(), Some(b"theirs".to_vec()))]);
    for (what, bytes) in [("cut", &whole[..1500]), ("wrong", &wrong), ("no copy of settings", &nested)] {
        card.put("copy.tar", bytes);
        assert_eq!(restore(&card, "copy.tar"), Err(Reason::Damaged), "{what}");
        assert_eq!(card.names(".int"), [".a"], "{what}");
        assert_eq!(card.file(".int/.a").as_deref(), Some(&b"mine"[..]), "{what}");
    }
}

#[test]
fn a_copy_has_what_the_store_had_and_nothing_of_another_time_passes_for_it() {
    let card = card();
    let write = |value: &[u8]| {
        let mut storage = Storage::new(card.clone());
        finish(async {
            storage.mount().await.expect("a card");
            // In two pieces, as from the flash, and neither ends where the room does.
            let (first, last) = value.split_at(value.len() / 3);
            let show = |give: &mut dyn FnMut(&[u8])| [first, last].into_iter().for_each(&mut *give);
            write_own(&mut storage, &show, &mut [0; 128]).await.expect("room for it");
        });
        card.file(OWN).expect("it is there")
    };
    let value: Vec<u8> = (0..700_u32).map(|at| (at * 7) as u8).collect();
    let own = write(&value);
    assert_eq!(&own[5..own.len() - 4], value);
    save(&card, "with.tar", "").expect("a copy");
    write(b"");
    assert_eq!(restore(&card, "with.tar"), Ok(Restored { files: 1, has_own: true }));
    assert_eq!(card.file(OWN), Some(own.clone()));

    // One of Momentum has none, so that of before goes too.
    card.put("theirs.tar", &archive(&[(".bt.settings".to_owned(), Some(b"theirs".to_vec()))]));
    assert_eq!(restore(&card, "theirs.tar"), Ok(Restored { files: 1, has_own: false }));
    assert_eq!(card.file(OWN), None);

    // The sums of an archive are only over its names.
    let (mut damaged, mut newer) = (own.clone(), own[..own.len() - 4].to_vec());
    damaged[300] ^= 1;
    newer[4] += 1;
    newer.extend(oxiflipper_rescue::Crc::of(&newer).to_le_bytes());
    for (bytes, reason) in
        [(damaged, Reason::Damaged), (own[..200].to_vec(), Reason::Damaged), (newer, Reason::TooOld(2))]
    {
        card.put(
            "wrong.tar",
            &archive(&[(".bt.settings".to_owned(), Some(b"wrong".to_vec())), (OWN[5..].to_owned(), Some(bytes))]),
        );
        assert_eq!(restore(&card, "wrong.tar"), Err(reason));
        assert_eq!(card.file(".int/.bt.settings").as_deref(), Some(&b"theirs"[..]));
    }
}
