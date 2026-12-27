// SPDX-License-Identifier: GPL-3.0-only

//! An app that locks a file in its folder with the key that it gets, and one that has a file which a key inside the chip
//! locked. What it does is said by the file that it is opened with, and its screen says what came of it. It is for
//! `firmware/examples/app_secrets_test.rs`.

#![no_std]
#![no_main]

use oxiflipper_design::{Content, Icon, Message, Picture, Touch, View};
use oxiflipper_firmware_apps::app;
use oxiflipper_kit::{
    About, App, Block, Both, Change, Crypt, Group, KeyMark, Language, NoKey, Origin, Over, SLOTS, Scene, With,
};

app!(Locker, stack: 8192);

const FILE: &str = "locked";
const TEXT: &[u8; 32] = b"only this app can read this text";

/// AES-256-CBC of "made in Momentum" with the key that run.py puts in slot 12. OpenSSL made it.
const START: Block = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
const OLD: Block = 0xda1f_8321_26e9_152e_87a9_7cce_e61f_6263_u128.to_be_bytes();

struct Locker {
    said: &'static str,
}

impl App for Locker {
    const ABOUT: About = About {
        id: "locker",
        name: Both { english: "Locker", portuguese: "Trancado" },
        purpose: Both { english: "Locks a file", portuguese: "Tranca um arquivo" },
        group: Group::Tools,
        folder: "locker",
        old_folder: None,
        origin: Origin::Behavior { source: "", authors: "" },
    };
    const SCENES: &'static [Scene] = &[];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let said = match file {
            Some("/lock") => lock(with),
            Some("/open") => open(with),
            Some("/slot 12") => use_slot(with),
            Some("/other slots") => use_other_slots(with),
            _ => "nothing",
        };
        Self { said }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let picture = Picture::Icon(Icon::Lock);
        let message = Message { picture, heading: self.said, body: "", progress: None };
        show(&View::new(*Self::ABOUT.name.of(language), Content::Message(message)));
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut With<'_>) -> Change {
        Change::Stay
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }
}

/// Locks a text, or opens one. A real app has a cipher for it.
fn turn(key: &[u8; 32], text: &[u8; 32]) -> [u8; 32] {
    let sum = oxiflipper_hash::sha256(&[b"locker", key]);
    core::array::from_fn(|at| text[at] ^ sum[at])
}

fn lock(with: &mut With<'_>) -> &'static str {
    let Ok(key) = with.device.own_key() else { return "no key" };
    let (mark, locked) = (KeyMark::of(&key).0, turn(&key, TEXT));
    let mut left = mark.into_iter().chain(locked);
    let saved = with.files.save(FILE, Over::Itself, &mut |room| {
        room.iter_mut().zip(&mut left).map(|(place, byte)| *place = byte).count()
    });
    if saved.is_ok() { "locked" } else { "not saved" }
}

/// It tries the key whatever the mark says, as one would that wants to read what is not its own.
fn open(with: &mut With<'_>) -> &'static str {
    let mut file = [0; 8 + TEXT.len()];
    if with.files.read(FILE, 0, &mut file) != Ok(file.len()) {
        return "no file";
    }
    let Ok(key) = with.device.own_key() else { return "no key" };
    let (Some((mark, _)), Some((_, locked))) = (file.split_first_chunk(), file.split_last_chunk()) else {
        return "no file";
    };
    match (KeyMark(*mark).check(&key).is_ok(), turn(&key, locked) == *TEXT) {
        (true, true) => "opened",
        (false, false) => "another key",
        _ => "the mark is wrong",
    }
}

fn use_slot(with: &mut With<'_>) -> &'static str {
    let mut blocks = [OLD];
    match with.device.use_slot(12, Crypt::Decrypt, &START, &mut blocks) {
        Ok(()) if blocks == [*b"made in Momentum"] => "opened",
        Ok(()) => "something else",
        Err(NoKey::Empty) => "empty",
        Err(NoKey::Silent) => "silent",
    }
}

/// None of those that are not for apps does anything, and the block comes back empty.
fn use_other_slots(with: &mut With<'_>) -> &'static str {
    let is_refused = (0..=u8::MAX).filter(|slot| !SLOTS.contains(slot)).all(|slot| {
        let mut blocks = [OLD];
        let answer = with.device.use_slot(slot, Crypt::Decrypt, &START, &mut blocks);
        answer == Err(NoKey::Empty) && blocks == [Block::default()]
    });
    if is_refused { "refused" } else { "not refused" }
}
