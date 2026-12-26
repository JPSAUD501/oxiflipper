// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;

use crate::{News, Part, Pin, signal::Level};

/// A way to get to a screen, for its picture in docs/screens/apps. It starts with the app that has just opened.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    /// What the picture shows, for who has to find it when its words do not fit.
    pub name: &'static str,
    pub card: Card,
    pub steps: &'static [Step],
}

#[derive(Clone, Copy, Debug)]
pub enum Card {
    Out,
    /// The files in the folder of the app, by name, and the text in each.
    In(&'static [(&'static str, &'static str)]),
}

/// What something outside says when the app asks it this. For [`Part::I2c`] the address of the chip is in front of what
/// was asked: one byte, or for one of 10 bits the two that go over the wire when it is written to.
#[derive(Clone, Copy, Debug)]
pub struct Reply {
    pub from: Part,
    pub asked: &'static [u8],
    pub answer: &'static [u8],
}

#[derive(Clone, Copy, Debug)]
pub enum Step {
    /// The key as the person means it, whichever way the device is held. Then they look at what it did.
    Press(Key),
    /// For as long as it takes to count as held.
    Hold(Key),
    /// In milliseconds.
    Wait(u32),
    /// Puts this in the keyboard that is on the screen, or in the place of the number, and saves it.
    Type(&'static str),
    /// Something comes from outside, for an app that listens to it.
    News(News<'static>),
    /// From now on a card, or a chip on the pins, answers like this, and all else that it is asked it does not know.
    Answers(&'static [Reply]),
    /// Something outside makes a pin high or low.
    Level(Pin, Level),
    Millivolts(Pin, u16),
    /// Someone pulls the card out.
    PullCard,
}
