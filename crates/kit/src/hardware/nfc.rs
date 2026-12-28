// SPDX-License-Identifier: GPL-3.0-only

use core::fmt;

use crate::{Refusal, nfc};

/// The cards and readers of 13.56 MHz.
///
/// What is on a card gets to the app as the file that the firmware makes of it, so there is one way to read each kind of
/// card and one form to keep it in. An app that talks to a card in its own way has [`talk`](Self::talk) for whole
/// commands, and [`be_reader`](Self::be_reader) for everything else.
pub trait Nfc {
    /// Looks for cards of these families, or of any with none of them. Each one that is held to the device is read whole
    /// and comes as [`News::Card`](crate::News::Card), and then [`News::Gone`](crate::News::Gone) as it leaves. One of
    /// which a part is missing comes as [`News::ReadInPart`](crate::News::ReadInPart), with the reason. It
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
    /// most. When no card is there it is [`Missing::Card`](crate::Missing::Card), and [`Refusal::Card`] is what one did
    /// wrong. Neither side says more than [`LONGEST_COMMAND`] bytes.
    fn exchange(&mut self, layer: Layer, say: &[u8], into: &mut [u8]) -> Result<usize, Refusal>;

    /// The device is this card for a reader. It [`Sends`](crate::Nature::Sends).
    fn be(&mut self, card: Role<'_>) -> Result<(), Refusal>;

    /// The answer to a [`News::Asked`](crate::News::Asked). The reader waits for a few seconds, because the firmware
    /// asks it to.
    fn answer(&mut self, bytes: &[u8]) -> Result<(), Refusal>;

    /// Writes what is in a `.nfc` file, or in the `.shd` with its changes, to the card that comes, when it can take it.
    /// [`News::Progress`] says how far it is.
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

    /// The app is the reader, down to the single frame: how a card is chosen, sent to sleep and woken, bits, parity, times,
    /// and a password that the person gave. From now on [`run`](Self::run) and [`step`](Self::step) work, as often as the
    /// app wants and without another key, so it may wait for a card. Between them the field stays as it is. It
    /// [`Sends`](crate::Nature::Sends).
    fn be_reader(&mut self) -> Result<(), Refusal>;

    /// Does one step of such a reader. What came is in `into`, and [`Came`] says what that is. The gap before a frame is
    /// never shorter than the step says, and often some milliseconds longer, which no card minds.
    ///
    /// A step that takes longer than [`Came::LONGEST_STEP`] is [`Refusal::NotPossible`], and so is a frame that
    /// [is cut](nfc::Frame::is_cut). [`Step::Wait`](nfc::Step::Wait) is, too: the field stays on between two steps, so an
    /// app waits by itself, with [`App::wakes`](crate::App::wakes).
    fn step(&mut self, step: nfc::Step<'_>, into: &mut nfc::Frame) -> Result<Came, Refusal>;

    /// Lets a reader go on for a few frames, and says whether it is over. Until then the app returns
    /// [`Change::Progress`](crate::Change::Progress) and [wakes](crate::App::wakes) at once, so that the keys and the
    /// display get their turn. Every reader of [`nfc`] and of [`cards`](crate::cards) works here. How it ended is a
    /// [`Trouble`](nfc::Trouble), and [`Refusal::Card`] has the sentence for it.
    ///
    /// A reader that borrows the memory that it fills cannot be kept between two calls of the app, so it goes on to its end
    /// in one: `while !nfc.run(&mut reader)? {}`. The keys wait for that, which is about a second with a card and much less
    /// without one. Only Back does not wait: it ends the reader, and the next frame is refused.
    fn run(&mut self, reader: &mut dyn nfc::Reader) -> Result<bool, Refusal> {
        let mut into = nfc::Frame::new();
        for _ in 0..FRAMES {
            let step = reader.next();
            if let nfc::Step::Over = step {
                return Ok(true);
            }
            // The field can be off for a tenth of a second, which is enough for one time.
            let is_reset = matches!(step, nfc::Step::Reset(_));
            let came = self.step(step, &mut into)?;
            if is_reset {
                break;
            }
            reader.heard(came.heard(&into));
        }
        Ok(false)
    }

    /// For [`Role::Frames`]: gets the answer ready for every frame that starts with these bytes. It goes out just as it is,
    /// so the app adds the checksum. It takes the place of the one before for the same start, and with none the card is
    /// silent there again. The longest start that fits counts, and an empty one fits everything.
    /// For ISO15693 a frame with nothing in it is only the end of one from a reader, and only the start of one from a card.
    ///
    /// Together they have about 1,000 bytes. One that has no room is [`Refusal::NotPossible`].
    fn prepare(&mut self, start: &[u8], answer: Option<&nfc::Frame>) -> Result<(), Refusal>;
}

/// The longest command of [`Layer::Command`] and [`News::Asked`](crate::News::Asked), and the longest answer, in bytes.
pub const LONGEST_COMMAND: usize = nfc::blocks::LONGEST_MESSAGE;

/// How many frames [`Nfc::run`] does at a time. Most take less than 5 ms with their answer.
const FRAMES: usize = 8;

/// What came after a [`Step`](nfc::Step).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Came {
    Frame,
    /// Several cards answered at once, and this is the first bit at which they differ.
    Collision {
        at: usize,
    },
    /// Something that is no frame.
    Broken,
    /// Nothing, which is also what comes while the field is off.
    Silence,
}

impl Came {
    /// A little more than the 5 seconds that a card may ask for at most.
    pub const LONGEST_STEP: nfc::Cycles = nfc::Cycles::millis(6_000);

    /// Whether this step is one that is done: it ends in time, and its frame is whole.
    pub fn is_done(step: &nfc::Step<'_>) -> bool {
        match step {
            nfc::Step::Send(send) => send.gap.plus(send.listen.within) <= Self::LONGEST_STEP && !send.frame.is_cut(),
            nfc::Step::Reset(time) => *time <= Self::LONGEST_STEP,
            nfc::Step::Wait(_) => false,
            nfc::Step::Over => true,
        }
    }

    /// Puts what was heard in `into`.
    pub fn of(heard: nfc::Heard<'_>, into: &mut nfc::Frame) -> Self {
        let (frame, came) = match heard {
            nfc::Heard::Frame(frame) => (frame, Self::Frame),
            nfc::Heard::Collision { frame, at } => (frame, Self::Collision { at }),
            nfc::Heard::Broken => return Self::Broken,
            nfc::Heard::Silence => return Self::Silence,
        };
        into.clone_from(frame);
        came
    }

    /// The same, for the reader that asked.
    pub const fn heard(self, frame: &nfc::Frame) -> nfc::Heard<'_> {
        match self {
            Self::Frame => nfc::Heard::Frame(frame),
            Self::Collision { at } => nfc::Heard::Collision { frame, at },
            Self::Broken => nfc::Heard::Broken,
            Self::Silence => nfc::Heard::Silence,
        }
    }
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
    /// The one in this `.nfc` file, with all that it has. The file stays as it is: what a reader changes is in the `.shd`
    /// beside it, which looks the same inside, and from then on the card opens with that, here and in the NFC area. One
    /// that is larger than what the device keeps is [`Refusal::NotPossible`].
    File(&'a str),
    /// An NTAG21x with this in the memory that is free to use, which begins at page 4. It is the smallest one that has
    /// room for it, up to the [`Role::LONGEST_MEMORY`] of an NTAG216. No reader can write to it.
    Ntag { id: CardId, memory: &'a [u8] },
    /// Only its number, and nothing more to read.
    Id(NfcCard),
    /// A card that takes commands, ISO 14443-4, with this number and this to say of itself (its historical bytes). Each
    /// command comes as [`News::Asked`](crate::News::Asked), and the app gives the answer with [`Nfc::answer`].
    Program { card: NfcCard, history: &'a [u8] },
    /// A card that the app makes up frame by frame, below ISO 14443-4. The device answers the search for it as the
    /// [`Front`](nfc::Front) says. A frame after that gets the answer that is [prepared](Nfc::prepare) for it, or silence,
    /// and comes as [`News::Frame`](crate::News::Frame). With nothing prepared, the app hears what a reader wants.
    ///
    /// What the app works out after a frame is too late for it, because a reader waits for less than a tenth of a
    /// millisecond in type A. It is there when the reader asks again.
    Frames(nfc::Front),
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
