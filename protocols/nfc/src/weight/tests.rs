// SPDX-License-Identifier: GPL-3.0-only

use super::{
    KnownTag,
    Weight::{self, Changes, Final, Looks},
};
use crate::{Frame, Technology};

fn frame(bytes: &[u8]) -> Frame {
    let mut frame = Frame::new();
    frame.extend(bytes);
    frame
}

fn all(tag: KnownTag, technology: Technology, frames: &[(&[u8], Weight)]) {
    for (bytes, weight) in frames {
        assert_eq!(tag.weigh(technology, &frame(bytes)), *weight, "{technology:?} {bytes:02X?}");
    }
}

#[test]
fn what_locks_a_tag_for_ever_is_known_by_its_page() {
    let any = KnownTag::NONE;
    assert_eq!(any.weigh(Technology::A, &Frame::short(0x26, 7)), Looks);
    all(
        any,
        Technology::A,
        &[
            (&[0x93, 0x20], Looks),
            (&[0x30, 4, 0, 0], Looks),
            (&[0xA2, 4, 1, 2, 3, 4, 0, 0], Changes),
            (&[0xA2, 2, 4, 0x48, 0, 0, 0, 0], Changes),
            (&[0xA2, 2, 4, 0x48, 1, 0, 0, 0], Final),
            (&[0xA2, 3, 0xE1, 0x10, 0x12, 0, 0, 0], Final),
            (&[0xA0, 3, 0, 0], Final),
            (&[0xA0, 4, 0, 0], Changes),
            // Any of them may have its locks there.
            (&[0xA2, 0x28, 1, 0, 0, 0, 0, 0], Final),
            (&[0xA2, 0x82, 1, 0, 0, 0, 0, 0], Final),
            (&[0xAC, 0, 0, 0], Final),
            (&[0x1B, 0, 0, 0, 0, 0, 0], Changes),
            (&[0x1A, 0, 0, 0], Looks),
        ],
    );
}

/// A wrong one can be the last one that such a tag takes.
#[test]
fn the_password_of_the_maker_is_only_tried_where_no_tries_are_counted() {
    let version = (frame(&[0x60, 0xF8, 0x32]), frame(&[0, 4, 4, 2, 1, 0, 0x0F, 3, 0, 0]));
    let settings = |access| {
        let mut pages = [0; 18];
        pages[8] = access;
        frame(&pages)
    };
    let (factory, other) = (&[0x1B, 0xFF, 0xFF, 0xFF, 0xFF, 0, 0][..], &[0x1B, 0xFF, 0xFF, 0xFF, 0xFE, 0, 0][..]);
    let said = |answer: &Frame| {
        let mut tag = KnownTag::NONE;
        tag.heard(Technology::A, &version.0, &version.1);
        tag.heard(Technology::A, &frame(&[0x30, 0x28, 0, 0]), answer);
        tag
    };
    all(said(&settings(0x80)), Technology::A, &[(factory, Looks), (other, Changes)]);
    all(said(&settings(0x03)), Technology::A, &[(factory, Changes)]);
    all(said(&Frame::short(0, 4)), Technology::A, &[(factory, Changes)]);
    let mut next = said(&settings(0));
    next.heard(Technology::A, &Frame::short(0x26, 7), &Frame::new());
    all(next, Technology::A, &[(factory, Changes)]);
}

#[test]
fn a_tag_that_says_which_it_is_has_its_locks_in_one_place() {
    let mut tag = KnownTag::NONE;
    let (version, ntag215) = (frame(&[0x60, 0xF8, 0x32]), frame(&[0, 4, 4, 2, 1, 0, 0x11, 3, 0, 0]));
    let locks = (&[0xA2, 0x82, 1, 0, 0, 0, 0, 0][..], &[0xA2, 0x84, 0x40, 0, 0, 0, 0, 0][..]);
    tag.heard(Technology::A, &version, &ntag215);
    all(
        tag,
        Technology::A,
        &[
            (locks.0, Final),
            (locks.1, Final),
            (&[0xA2, 0x28, 1, 0, 0, 0, 0, 0], Changes),
            (&[0xA2, 0x84, 0x05, 0, 0, 0, 0, 0], Changes),
        ],
    );
    // Another card may have come.
    tag.heard(Technology::A, &Frame::short(0x52, 7), &Frame::new());
    all(tag, Technology::A, &[(&[0xA2, 0x28, 1, 0, 0, 0, 0, 0], Final)]);
    // One that nobody here knows.
    tag.heard(Technology::A, &version, &frame(&[0, 4, 4, 5, 2, 2, 0x15, 3, 0, 0]));
    all(tag, Technology::A, &[(locks.0, Final), (&[0xA2, 0x28, 1, 0, 0, 0, 0, 0], Final)]);
}

#[test]
fn a_card_of_files_is_read_and_its_settings_are_final() {
    for technology in [Technology::A, Technology::B] {
        all(
            KnownTag::NONE,
            technology,
            &[
                (&[0x02, 0x00, 0xA4, 0x04, 0x00, 0x00, 0, 0], Looks),
                (&[0x0B, 1, 0x00, 0xB0, 0x00, 0x00, 0x10, 0, 0], Looks),
                (&[0x03, 0x00, 0xD6, 0x00, 0x00, 0x01, 0xAA, 0, 0], Changes),
                // A command in pieces.
                (&[0x12, 0x00, 0xA4, 0x04, 0x00, 0, 0], Changes),
                (&[0x02, 0x60, 0, 0], Looks),
                (&[0x02, 0x90, 0x5C, 0, 0, 1, 0, 0, 0, 0], Final),
                (&[0x02, 0x54, 0x0B, 0, 0], Final),
                (&[0x02, 0x3D, 1, 0, 0], Changes),
                (&[0xA2, 0, 0], Looks),
                (&[0xF2, 1, 0, 0], Looks),
            ],
        );
    }
}

#[test]
fn the_locks_of_the_other_families_are_known() {
    let tag = KnownTag::NONE;
    all(
        tag,
        Technology::B,
        &[
            (&[0x05, 0, 0, 0, 0], Looks),
            (&[0x08, 7, 0, 0], Looks),
            (&[0x09, 7, 1, 2, 3, 4, 0, 0], Changes),
            (&[0x09, 5, 1, 2, 3, 4, 0, 0], Final),
            (&[0x09, 0xFF, 1, 2, 3, 4, 0, 0], Final),
        ],
    );
    let number = [0; 8];
    let write = |list: &[u8]| [&[0, 8][..], &number, &[1, 9, 0], list, &[0; 16]].concat();
    all(
        tag,
        Technology::F,
        &[
            (&[0, 0, 0xFF, 0xFF, 0, 0], Looks),
            (&write(&[1, 0x80, 0x05]), Changes),
            (&write(&[1, 0x80, 0x88]), Final),
            (&write(&[2, 0x00, 0x05, 0x00, 0x80, 0x88]), Final),
            // It says more blocks than it has.
            (&write(&[255, 0x80, 0x05]), Changes),
        ],
    );
    all(
        tag,
        Technology::V,
        &[
            (&[0x26, 1, 0, 0, 0], Looks),
            (&[0x02, 0x20, 3, 0, 0], Looks),
            (&[0x02, 0x21, 3, 1, 2, 3, 4, 0, 0], Changes),
            (&[0x42, 0x22, 3, 0, 0], Final),
            (&[0x02, 0xB9, 4, 1, 2, 3, 4, 0, 0], Final),
        ],
    );
}
