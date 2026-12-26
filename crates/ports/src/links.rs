// SPDX-License-Identifier: GPL-3.0-only

use core::task::{Context, Poll};
use oxiflipper_stays::Stays;

use oxiflipper_design::Text;
use oxiflipper_storage::Stamp;

use crate::Permit;

/// The phones, the computers and the programs that the person let in, what they did, and the second core's Bluetooth.
/// They are all in one place, however they came and whichever part of the firmware keeps their secrets, which it never
/// tells here.
pub trait Links {
    /// What is on the second core.
    fn stack(&self) -> Stack;

    /// One of those that were let in, in the order in which they were. The last one is a computer that was allowed until
    /// its cable comes out, while there is one.
    fn peer(&self, at: usize) -> Option<Peer>;

    /// Waits until something else than at `seen` is let in, is here, is called or is on the second core, and gives the number
    /// of that. It is never 0, so with 0 it is ready at once.
    fn poll_changed(&self, cx: &mut Context<'_>, seen: u32) -> Poll<u32>;

    /// The person came to see who is let in, so whoever heard a no may ask once more.
    fn ask_again(&self);

    /// Shows one of the things that programs did, the last one first, of all of them or of the program with this name.
    /// It says how many there are, which is also how far `at` goes.
    fn poll_deed(&self, cx: &mut Context<'_>, of: Option<&str>, at: usize, show: &mut dyn FnMut(Deed)) -> Poll<usize>;

    /// Takes away what lets them in, ends their connection and stops what they do. With [`Which::All`] it also empties the
    /// files of pairings that the apps of Momentum keep on the card.
    ///
    /// It is called again with the same until it is ready. Whoever drops it finds it done or not done at all.
    fn poll_forget(&self, cx: &mut Context<'_>, which: Which, permit: &dyn Permit) -> Poll<Result<(), LinkTrouble>>;

    /// Stops whoever has what the person wants to use, as Back does, and is ready once that is free. The name is the one
    /// that [`Peer::name`] has.
    fn poll_free(&self, cx: &mut Context<'_>, who: &str, permit: &dyn Permit) -> Poll<Result<(), LinkTrouble>>;
}

/// The longest name of a program or a phone, in bytes. Of a longer one there is the start.
pub const PEER_NAME: usize = 32;

/// Who was let in.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Peer {
    /// Its number. It is of no other one while the device is on, and never 0.
    pub id: u32,
    /// What it calls itself. A phone that did not say it is "Phone 3F2A", with the end of its address. Empty for whatever
    /// is at the other end of the cable and cannot say who it is.
    pub name: Text<PEER_NAME>,
    pub kind: PeerKind,
    pub way: LinkWay,
    pub is_here: bool,
    /// When it was here last.
    pub seen: Stamp,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum PeerKind {
    /// It said who it is, and the person let it act for good.
    Program,
    Phone,
    Computer,
    /// A phone or a computer.
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum LinkWay {
    Cable,
    Bluetooth,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Which {
    /// The one with this [`Peer::id`].
    One(u32),
    All,
}

/// Something that a program did.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Deed {
    /// Its [`Peer::name`].
    pub who: Text<PEER_NAME>,
    /// The name of the operation: "signal.send".
    pub operation: Text<32>,
    /// What it was done to, such as the path of a file. Of a long one there is the end.
    pub target: Text<48>,
    /// How often it was done in a row.
    pub times: u32,
    pub at: Stamp,
    pub state: DeedState,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum DeedState {
    Done,
    GoesOn,
    /// The person or the program stopped it.
    Stopped,
    Failed,
}

/// The Bluetooth of the second core, which is a program of the maker of the chip.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Stack {
    /// None when there is none.
    pub found: Option<StackVersion>,
    pub needed: StackVersion,
    /// Whether it does what the device needs.
    pub is_fit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct StackVersion {
    pub major: u8,
    pub minor: u8,
    pub patch: u8,
    pub kind: StackKind,
}

/// Which of the programs of its maker it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum StackKind {
    Light,
    Full,
    Hci,
    Beacon,
    Basic,
    FullExtended,
    HciExtended,
    Other,
}

impl StackKind {
    /// As its maker calls it, the same in every language.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Full => "full",
            Self::Hci => "HCI",
            Self::Beacon => "beacon",
            Self::Basic => "basic",
            Self::FullExtended => "full extended",
            Self::HciExtended => "HCI extended",
            Self::Other => "other",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LinkTrouble {
    /// It is not there any more.
    NotFound,
    /// The second core, or whoever has it, did not do it.
    Failed,
}
