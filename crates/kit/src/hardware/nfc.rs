// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use crate::Refusal;

/// The cards and readers of 13.56 MHz.
///
/// What is on a card gets to the app as the file that the firmware makes of it, so there is one way to read each kind of
/// card and one form to keep it in. An app that talks to a card in its own way has [`talk`](Self::talk).
pub trait Nfc {
    /// Looks for cards of these families, or of any with none of them. Each one that is held to the device is read whole
    /// and comes as [`News::Card`](crate::News::Card), and then [`News::Gone`](crate::News::Gone) as it leaves. It
    /// [`Listens`](crate::Nature::Listens).
    fn read(&mut self, families: &[Family]) -> Result<(), Refusal>;

    /// Puts all that was read of the last card in a `.nfc` file, in the place of the one with this name. The name is as
    /// [`Files`](crate::Files) takes it.
    fn save(&mut self, file: &str) -> Result<(), Refusal>;

    /// The app does the talking: from now on [`exchange`](Self::exchange) gets to the card that is there. One that comes is
    /// a [`News::Card`](crate::News::Card), and it is only chosen and not read. What is said to a card can change it, so it
    /// [`Sends`](crate::Nature::Sends).
    fn talk(&mut self, with: Technology) -> Result<(), Refusal>;

    /// Says this to the card, and gives how much it answered. It takes as long as the card does, which is a second at
    /// most.
    fn exchange(&mut self, layer: Layer, say: &[u8], into: &mut [u8]) -> Result<usize, Refusal>;

    /// The device is this card for a reader. It [`Sends`](crate::Nature::Sends).
    fn be(&mut self, card: Role<'_>) -> Result<(), Refusal>;

    /// The answer to a [`News::Asked`](crate::News::Asked). The reader waits for a few seconds, because the firmware
    /// asks it to.
    fn answer(&mut self, bytes: &[u8]) -> Result<(), Refusal>;

    /// Writes what is in a `.nfc` file to the card that comes, when it can take it. [`News::Progress`] says how far it is.
    /// It [`Sends`](crate::Nature::Sends).
    ///
    /// [`News::Progress`]: crate::News::Progress
    fn write(&mut self, file: &str) -> Result<(), Refusal>;

    /// From now on [`News::Field`](crate::News::Field) says when a reader is there, and when it is not any more. It
    /// [`Listens`](crate::Nature::Listens).
    fn watch_field(&mut self) -> Result<(), Refusal>;

    /// Keeps the field of a reader on, and says nothing in it: a chip under a skin lights up. It
    /// [`Sends`](crate::Nature::Sends).
    fn hold_field(&mut self) -> Result<(), Refusal>;
}

/// The kinds of cards that the firmware reads whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Family {
    /// One of [`Technology::A`] of which no more is known than its number.
    TypeA,
    /// The same of [`Technology::B`].
    TypeB,
    /// The same of [`Technology::V`].
    Iso15693,
    Slix,
    Felica,
    /// Also the NTAG21x, such as those of figures and stickers.
    Ultralight,
    Desfire,
    /// The NTAG 4xx.
    Ntag4xx,
    /// One that talks as a file system does: a passport, a badge.
    Type4,
    St25tb,
    /// A bank card.
    Emv,
    PicoPass,
}

/// How a card talks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Technology {
    /// ISO 14443 A.
    A,
    /// ISO 14443 B.
    B,
    /// FeliCa.
    F,
    /// ISO 15693.
    V,
    /// As V, without the checks of ISO 15693, which these cards have in a way of their own.
    PicoPass,
}

/// How much of the talking the firmware does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    /// These bytes and nothing else. The app adds the checksum, when there is one, and gets that of the card.
    Bare,
    /// The firmware adds the checksum and tests that of the card.
    Checked,
    /// A command for a card that takes them in blocks, ISO 14443-4. The firmware cuts it, puts the answer together and
    /// waits as long as the card asks for.
    Command,
}

/// What a card says of itself before anybody asks it for more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NfcCard {
    pub family: Family,
    pub id: CardId,
    /// The first answer of a card of [`Technology::A`], ATQA and SAK. None for the others.
    pub kind: Option<([u8; 2], u8)>,
}

/// The number of a card. It has from 1 to 10 bytes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CardId {
    bytes: [u8; 10],
    length: u8,
}

/// The card that the device is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role<'a> {
    /// The one in this `.nfc` file, with all that it has. What a reader changes is in the file afterwards.
    File(&'a str),
    /// An NTAG21x with this in the memory that is free to use, which begins at page 4. It is the smallest one that has
    /// room for it, up to the [`Role::LONGEST_MEMORY`] of an NTAG216. No reader can write to it.
    Ntag { id: CardId, memory: &'a [u8] },
    /// Only its number, and nothing more to read.
    Id(NfcCard),
    /// A card that takes commands, ISO 14443-4, with this number and this to say of itself (its historical bytes). Each
    /// command comes as [`News::Asked`](crate::News::Asked), and the app gives the answer with [`Nfc::answer`].
    Program { card: NfcCard, history: &'a [u8] },
}

impl Role<'_> {
    pub const LONGEST_MEMORY: usize = 888;
}

impl CardId {
    /// None when it is empty or longer than a card has it.
    pub const fn new(id: &[u8]) -> Option<Self> {
        let mut bytes = [0; 10];
        if id.is_empty() || id.len() > bytes.len() {
            return None;
        }
        let mut at = 0;
        while at < id.len() {
            bytes[at] = id[at];
            at += 1;
        }
        Some(Self { bytes, length: id.len() as u8 })
    }

    pub fn as_slice(&self) -> &[u8] {
        self.bytes.get(..usize::from(self.length)).unwrap_or(&[])
    }
}

impl fmt::Debug for CardId {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "{:02X?}", self.as_slice())
    }
}
