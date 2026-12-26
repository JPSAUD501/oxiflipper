// SPDX-License-Identifier: GPL-3.0-only

//! Paint. A picture of large cells, which are easy to hit and to see.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;

use oxiflipper_kit::{About, Both, Card, Group, License, Origin, Scene};
use oxiflipper_sketch::{Kind, Sketch, keys};

pub type App = Sketch<Paint>;

pub struct Paint;

/// The face of a cat, but for its right half.
macro_rules! half {
    () => {
        "llllll ddddd h uuuuuuuuuu drdrdr rrrrrr rururu dddd"
    };
}
macro_rules! cat {
    () => {
        concat!(half!(), "dddddd llllllllllll o uuuurrr o rrrrrr o llldd o")
    };
}

impl Kind for Paint {
    const ABOUT: About = About {
        id: "paint",
        name: Both { english: "Paint", portuguese: "Pintura" },
        purpose: Both { english: "Draw with large dots", portuguese: "Desenhe com pontos grandes" },
        group: Group::Media,
        folder: "paint",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/paint",
            authors: "n-o-T-I-n-s-a-n-e",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "with the pencil down", card: Card::In(&[]), steps: keys!(half!()) },
        Scene { name: "with the pencil up", card: Card::In(&[]), steps: keys!(cat!()) },
        Scene { name: "the menu", card: Card::In(&[]), steps: keys!(concat!(cat!(), "b")) },
        Scene { name: "the name of a picture", card: Card::In(&[]), steps: keys!(concat!(cat!(), "bdo")) },
        Scene { name: "a picture that the card does not keep", card: Card::Out, steps: keys!(concat!(cat!(), "b")) },
        Scene { name: "why it does not", card: Card::Out, steps: keys!(concat!(cat!(), "bo")) },
    ];
    const CELL: i32 = 4;
}
