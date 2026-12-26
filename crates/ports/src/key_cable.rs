// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_design::Text;

/// What goes over at once, in either direction.
type Packet = [u8; 64];

/// Whoever uses the cable, by the name that the person knows it by, such as "oxi on laptop".
pub type User = Text<48>;

/// The cable, for whoever is a key to log in on it.
pub trait KeyCable {
    /// Whoever uses the cable now. Nobody does while only the command line is there and no program has it open.
    fn user(&self) -> Option<User>;

    /// Becomes a key for the computer, in the place of whatever is there.
    fn start(&mut self);

    /// Ready when this is not so any more: whether there is a computer.
    fn poll_change(&mut self, cx: &mut Context<'_>, is_here: bool) -> Poll<()>;

    /// The next packet from the computer.
    fn poll_read(&mut self, cx: &mut Context<'_>) -> Poll<Packet>;

    /// Ready when it took the packet, so when the computer has the one before it.
    fn poll_write(&mut self, cx: &mut Context<'_>, packet: &Packet) -> Poll<Result<(), NoComputer>>;

    /// Ready when the computer has all of them.
    fn poll_sent(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), NoComputer>>;

    /// Is no key any more, and gives the cable back to what was there before.
    fn rest(&mut self);
}

/// The cable came out, or the computer sleeps.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NoComputer;

/// Is a key until it is dropped.
pub struct Plugged<'p> {
    cable: &'p mut dyn KeyCable,
}

impl<'p> Plugged<'p> {
    /// Somebody may have come since the last look, and they are not cut off without a word: this gives their name. With
    /// `insists` the person knows of them.
    pub fn new(cable: &'p mut dyn KeyCable, insists: bool) -> Result<Self, User> {
        match cable.user() {
            Some(user) if !insists => Err(user),
            _ => {
                cable.start();
                Ok(Self { cable })
            }
        }
    }

    pub fn poll_change(&mut self, cx: &mut Context<'_>, is_here: bool) -> Poll<()> {
        self.cable.poll_change(cx, is_here)
    }

    pub fn poll_read(&mut self, cx: &mut Context<'_>) -> Poll<Packet> {
        self.cable.poll_read(cx)
    }

    /// Ends when the computer has all of them.
    pub async fn send(&mut self, packets: impl IntoIterator<Item = Packet>) -> Result<(), NoComputer> {
        for packet in packets {
            poll_fn(|cx| self.cable.poll_write(cx, &packet)).await?;
        }
        poll_fn(|cx| self.cable.poll_sent(cx)).await
    }
}

impl Drop for Plugged<'_> {
    fn drop(&mut self) {
        self.cable.rest();
    }
}
