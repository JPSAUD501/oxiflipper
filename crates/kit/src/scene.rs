// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::Key;

use crate::News;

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
    /// Someone pulls the card out.
    PullCard,
}
