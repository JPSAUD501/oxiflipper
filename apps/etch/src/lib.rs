// SPDX-License-Identifier: GPL-3.0-only

//! Etch. Fine lines on a toy with a glass and two knobs, which is shaken to begin again.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;

use oxiflipper_design::{Area, Canvas, Drawing, drawing};
use oxiflipper_kit::{About, Both, Card, Group, License, Note, Origin, Pitch, Rgb, Scene};
use oxiflipper_sketch::{Kind, Sketch, keys};

pub type App = Sketch<Etch>;

pub struct Etch;

const KNOB: Drawing = drawing!(
    "..#####.."
    ".#.....#."
    "#...#...#"
    "#...#...#"
    "#...#...#"
    "#.......#"
    "#.......#"
    ".#.....#."
    "..#####.."
);
/// How far the glass is from the edge of the toy.
const EDGE: i32 = 2;

const E5: Pitch = Pitch::key(76);
const G5: Pitch = Pitch::key(79);
const C6: Pitch = Pitch::key(84);

macro_rules! spiral {
    () => {
        "h rr dd llll uuuu rrrrrr dddddd llllllll uuuuuuuu rrrrrrrrrr dddddddddd llllllllllll uuuuuuuuuuuu rrrrrrrrrrrrrr"
    };
}

impl Kind for Etch {
    const ABOUT: About = About {
        id: "etch",
        name: Both { english: "Etch", portuguese: "Etch" },
        purpose: Both { english: "Draw fine lines, and shake", portuguese: "Desenhe linhas finas e agite" },
        group: Group::Media,
        folder: "etch",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/etch_a_sketch",
            authors: "SimplyMinimal",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "with the pencil down", card: Card::In(&[]), steps: keys!(spiral!()) },
        Scene { name: "with the pencil up", card: Card::In(&[]), steps: keys!(concat!(spiral!(), "o ddd rr")) },
        Scene { name: "with the eraser", card: Card::In(&[]), steps: keys!(concat!(spiral!(), "bddddo lllllll")) },
        Scene { name: "the menu", card: Card::In(&[]), steps: keys!(concat!(spiral!(), "bu")) },
        Scene { name: "the pictures on the card", card: Card::In(&[]), steps: keys!("rbdo") },
    ];
    const CELL: i32 = 2;
    const LOWERED: &'static [Note] = &[Note::new(G5, 50), Note::new(C6, 50)];
    const LIFTED: &'static [Note] = &[Note::new(G5, 50), Note::new(E5, 50)];
    const LIGHT: Option<Rgb> = Some(Rgb::RED);
    const SHAKES: bool = true;

    /// The toy, with the words behind its glass and a knob in each corner under it.
    fn welcome(canvas: &mut Canvas<'_>) -> Area {
        let toy = canvas.area();
        canvas.outline(toy);
        let mut glass = toy.inset(EDGE, EDGE);
        glass.take_bottom(KNOB.height() + 1);
        canvas.outline(glass);
        let y = glass.bottom() + 1;
        canvas.draw(&KNOB, EDGE + 1, y);
        canvas.draw(&KNOB, toy.right() - KNOB.width() - EDGE - 1, y);
        glass.inset(2, 1)
    }
}
