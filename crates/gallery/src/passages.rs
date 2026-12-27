// SPDX-License-Identifier: GPL-3.0-only

//! Each way from one whole picture to the next, as the display has it.

use oxiflipper_design::{FRAME, Frame, HOLD, Key};

use crate::{
    BADGE, GATE, Gallery, PASSCODE, Screen,
    guests::{ALARM, BATTERY},
};

/// How many pictures there are of each: the one before, the steps, and the one at rest.
pub const PICTURES: usize = 8;

/// What the person finds, and what happens then.
pub struct Passage {
    pub name: &'static str,
    before: fn(Gallery) -> Gallery,
    then: fn(&mut Gallery),
}

pub const PASSAGES: &[Passage] = &[
    Passage {
        name: "into",
        before: |gallery| gallery.press_slowly(&[Key::Down; 2]),
        then: |gallery| gallery.tap(Key::Ok),
    },
    Passage {
        name: "back",
        before: |gallery| gallery.press_slowly(&[Key::Down, Key::Down, Key::Ok]),
        then: |gallery| gallery.tap(Key::Back),
    },
    Passage { name: "tab", before: |gallery| gallery, then: |gallery| gallery.tap(Key::Right) },
    Passage { name: "panel", before: almost_held, then: |gallery| gallery.pass(10) },
    Passage {
        name: "panel-closes",
        before: |gallery| gallery.hold(Key::Back).after(400),
        then: |gallery| gallery.tap(Key::Back),
    },
    Passage {
        name: "into-from-a-word",
        before: |gallery| gallery.show(Screen::Thing(BADGE)).press_slowly(&[Key::Down]),
        then: |gallery| gallery.tap(Key::Ok),
    },
    Passage {
        name: "more",
        before: |gallery| gallery.show(Screen::Thing(GATE)).after(400),
        then: |gallery| gallery.tap(Key::Down),
    },
    Passage {
        name: "keyboard",
        before: |gallery| gallery.show(Screen::Thing(BADGE)).press_slowly(&[Key::Down, Key::Ok]),
        then: |gallery| gallery.tap(Key::Ok),
    },
    Passage {
        name: "question",
        before: |gallery| gallery.after(400),
        then: |gallery| {
            gallery.arrives(&BATTERY);
            gallery.pass(10);
        },
    },
    Passage {
        name: "question-goes",
        before: |gallery| gallery.comes(&BATTERY),
        then: |gallery| gallery.tap(Key::Back),
    },
    Passage {
        name: "alarm",
        before: |gallery| gallery.locked().after(400),
        then: |gallery| {
            gallery.arrives(&ALARM);
            gallery.pass(10);
        },
    },
    Passage {
        name: "result",
        before: |gallery| gallery.show(Screen::Reading { parts: 16 }).after(50),
        then: |gallery| {
            while let Some(Screen::Reading { .. }) = gallery.shell.app().stack.last() {
                gallery.pass(10);
            }
        },
    },
    Passage { name: "locks", before: |gallery| gallery.after(400), then: |gallery| gallery.shell.lock() },
    Passage { name: "passcode", before: |gallery| gallery.locked().after(400), then: |gallery| gallery.tap(Key::Back) },
    Passage {
        name: "unlocks",
        before: |gallery| {
            let gallery = gallery.show(Screen::Thing(GATE)).locked().press_slowly(&[Key::Back]);
            gallery.press_slowly(&PASSCODE[..PASSCODE.len() - 1])
        },
        then: |gallery| gallery.tap(PASSCODE[PASSCODE.len() - 1]),
    },
    Passage {
        name: "turns",
        before: |gallery| gallery.hold(Key::Back).press_slowly(&[Key::Down; 3]),
        then: |gallery| gallery.tap(Key::Ok),
    },
    Passage {
        name: "start",
        before: |mut gallery| {
            gallery.shell.settings.code = None;
            gallery.start_up();
            gallery.after(1200)
        },
        then: |gallery| gallery.tap(Key::Ok),
    },
    Passage {
        name: "off",
        before: |mut gallery| {
            gallery = gallery.hold(Key::Back).press_slowly(&[Key::Up]);
            let ok = gallery.turn().pressed(Key::Ok);
            gallery.down(ok);
            gallery.after(HOLD - 10)
        },
        then: |gallery| gallery.pass(10),
    },
];

/// The quick panel comes with the next hundredth of a second.
fn almost_held(mut gallery: Gallery) -> Gallery {
    let back = gallery.turn().pressed(Key::Back);
    gallery.down(back);
    gallery.after(HOLD - 10)
}

impl Passage {
    pub fn film(&self, gallery: Gallery) -> [Frame; PICTURES] {
        let mut gallery = (self.before)(gallery);
        let mut shown = gallery.draw();
        core::array::from_fn(|at| {
            match at {
                0 => return shown.clone(),
                1 => (self.then)(&mut gallery),
                _ => gallery.pass(FRAME),
            }
            if let Some(picture) = gallery.shell.picture() {
                shown = picture.clone();
            }
            shown.clone()
        })
    }
}
