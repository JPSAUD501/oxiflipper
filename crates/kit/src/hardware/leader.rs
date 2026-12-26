// SPDX-License-Identifier: GPL-3.0-only

use crate::Refusal;

/// The program that opened the app and leads it, from a computer or a phone, for an app with
/// [`App::IS_LED`](crate::App::IS_LED). What it wants comes as a [`News::Led`](crate::News::Led), one after the other: the
/// next one waits until the app answered.
///
/// The person paired it on the device, so it acts for them, and what it presses counts as a key that sends. The device says
/// that it leads the app, and Back ends that. That the app is open and that it closed is told by the firmware, and when the
/// program goes away the app closes: see [`App::leave`](crate::App::leave).
///
/// Without a program all of it is [`Missing::Computer`](crate::Missing::Computer).
pub trait Leader {
    /// How the last one went. It may take a while, as a file does that is long.
    fn answer(&mut self, answer: Result<(), Mistake<'_>>) -> Result<(), Refusal>;

    /// Gives these bytes to the program, up to [`MESSAGE`] of them. They arrive as one message.
    fn send(&mut self, bytes: &[u8]) -> Result<(), Refusal>;
}

/// How many bytes one message to the program has at most.
pub const MESSAGE: usize = 960;

/// What a program wants from the app that it leads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Led<'a> {
    /// To open this file. The name is as [`Files`](crate::Files) takes it. The app may read it, as one that the person
    /// chose.
    Open(&'a str),
    /// The button goes down, and stays there until the [`Led::Release`].
    Press(Button<'a>),
    /// It comes up again. What lasts [`WhileHeld`](crate::Lasts::WhileHeld) ends by itself.
    Release,
    /// Both at once.
    Tap(Button<'a>),
    /// Something that only the app and the program know, up to 1,024 bytes.
    Bytes(&'a [u8]),
}

/// A button of what the app has open, such as one of a remote.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Button<'a> {
    Named(&'a str),
    /// The first one is 0.
    At(u32),
}

/// Why the app did not do it. Both are for the program: a number that it knows, and a sentence for whoever wrote it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Mistake<'a> {
    pub code: u32,
    pub text: &'a str,
}
