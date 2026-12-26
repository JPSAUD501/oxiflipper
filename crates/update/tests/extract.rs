// SPDX-License-Identifier: GPL-3.0-only

//! An archive that a program sent comes out in pieces, of which any can be dropped.

mod common;

use std::{
    future::poll_fn,
    pin::pin,
    task::{Context, Poll, Waker},
};

use common::{Flipper, ours};
use oxiflipper_bundle::{archive, gzip};
use oxiflipper_pretend::{Card, run};
use oxiflipper_rescue::PAGE;
use oxiflipper_storage::Storage;
use oxiflipper_update::{Extraction, Found, Reason, Workspace};

/// Drops the future of a piece after this many polls, and says so with nothing.
fn run_for<T>(polls: usize, future: impl Future<Output = T>) -> Option<T> {
    let mut future = pin!(future);
    let mut context = Context::from_waker(Waker::noop());
    (0..polls).find_map(|_| match future.as_mut().poll(&mut context) {
        Poll::Ready(done) => Some(done),
        Poll::Pending => None,
    })
}

/// Unpacks into `out`, and drops one piece after so many polls of all of them.
fn extract(card: &Card, name: &str, dropped_after: Option<usize>) -> (Result<Vec<String>, Reason>, bool) {
    let mut storage = Storage::new(card.clone());
    let mut work = Box::new(Workspace::new());
    run(storage.mount()).expect("a card");
    let mut left = dropped_after;
    let mut names = Vec::new();
    let mut open = match run(Extraction::new(&mut storage, name, "/out", &mut work)) {
        Ok(open) => open,
        Err(reason) => return (Err(reason), false),
    };
    let result = loop {
        let mut used = 0;
        let found = {
            let mut piece = pin!(open.step(&mut storage, &mut work));
            let counted = poll_fn(|context| {
                used += 1;
                piece.as_mut().poll(context)
            });
            match left {
                Some(left) => run_for(left, counted),
                None => Some(run(counted)),
            }
        };
        left = left.and_then(|left| found.is_some().then(|| left - used));
        match found {
            None | Some(Ok(Found::Nothing)) => {}
            Some(Ok(Found::File(name))) => names.push(name.to_owned()),
            Some(Ok(Found::Folder(name))) => names.push(format!("{name}/")),
            Some(Ok(Found::End)) => break Ok(names),
            Some(Err(reason)) => break Err(reason),
        }
    };
    run(open.stop(&mut storage)).expect("a card");
    run(storage.unmount()).expect("a card");
    (result, left.is_none())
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
    let mut polls = 1;
    loop {
        let card = Flipper::new(&ours(2, PAGE)).card;
        card.put("it.tar.gz", &gzip(&packed));
        let (names, was_dropped) = extract(&card, "/it.tar.gz", Some(polls));
        assert_eq!(names.expect("an archive"), ["a folder/", "a folder/long.bin", "a folder/empty", "small.txt"]);
        for (name, bytes) in &entries {
            if let Some(bytes) = bytes {
                assert!(card.file(&format!("out/{name}")).as_ref() == Some(bytes), "{name} after {polls}");
            }
        }
        assert_eq!(card.names("out"), ["a folder", "small.txt"], "after {polls}");
        if !was_dropped {
            break;
        }
        polls += 1;
    }
    assert!(polls > 20);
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
