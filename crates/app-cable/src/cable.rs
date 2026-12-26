// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};

use oxiflipper_ccid::Atr;
use oxiflipper_design::Line;
use oxiflipper_hid::UsbIdentity;
use oxiflipper_kit::{Refusal, Trouble, UsbClass};
use oxiflipper_ports::{
    Path,
    disk::{self, Image},
};
use oxiflipper_usb::{Cards, Desk, State, User};

/// The cable of the device, for the one app that is open. Whatever this is asked was allowed before.
///
/// It is one [`Role`] at a time. Between the app and a role that moves something there is a [`Desk`], which is there from
/// [`begin`](Self::begin) to [`end`](Self::end).
pub trait Cable {
    /// Where a file is on the card that the app gives to the computer, if the app may read it, or change it.
    fn image<'n>(&self, name: &str, is_read_only: bool, whole: &'n mut Line) -> Result<Path<'n>, Trouble>;

    /// Becomes this, as soon as there is a cable. What it was before has [ended](Self::end).
    ///
    /// With `takes_over`, which is a yes of the person, whoever uses the cable has to go. Otherwise it is
    /// [`InUse`](Refusal::InUse) by them.
    fn begin(&mut self, role: Role<'_>, takes_over: bool) -> Result<(), Refusal>;

    /// The same as a disk with what is in this file.
    fn lend(&mut self, image: &Image<'_>, takes_over: bool) -> Result<(), Refusal>;

    /// Is nothing any more, and gives the cable back.
    fn end(&mut self);

    /// Who uses the cable. Only somebody else counts while the app is nothing on it.
    fn user(&self) -> Option<User>;

    fn state(&self) -> State;

    /// Ready when it is not `known` any more.
    fn poll_state(&mut self, cx: &mut Context<'_>, known: State) -> Poll<State>;

    /// For all but a disk and a [`Role::Card`].
    fn desk(&self) -> Option<&Desk>;

    /// For a file that is [lent](Self::lend): ready when it is not `known` any more.
    fn poll_disk(&mut self, cx: &mut Context<'_>, known: Option<disk::State>) -> Poll<disk::State>;

    /// For [`Role::Card`].
    fn cards(&self) -> &Cards;
}

/// What the device is at the cable for an app, besides a disk.
#[derive(Clone, Copy, Debug)]
pub enum Role<'a> {
    /// A keyboard, a mouse and media keys. None is the identity that the person chose.
    Controls(Option<UsbIdentity>),
    /// One port of the app beside the console, or two that are both of the app.
    Ports {
        is_two: bool,
    },
    Own(&'a UsbClass<'a>),
    /// A reader for this card. None is the reader of the firmware.
    Card(Option<UsbIdentity>, Atr),
}
