// SPDX-License-Identifier: GPL-3.0-only

use crate::{Refusal, nfc};

/// The cards and readers of 13.56 MHz, frame by frame.
///
/// The firmware has the radio, its times and the search for a card, and knows which few commands nobody can take back.
/// What a family of cards says is for the app, which brings it in its own package: every reader of [`nfc`] and of
/// [`cards`](crate::cards) works with [`run`](Self::run), and `oxiflipper-kit-nfc` reads, keeps, writes and is whole cards.
pub trait Nfc {
    /// The app is a reader that only looks: frames that change nothing on a card reach it, and all others are refused with
    /// [`Ban::Key`](crate::Ban::Key). What the firmware does not know is among those. It [`Listens`](crate::Nature::Listens).
    fn look(&mut self) -> Result<(), Refusal>;

    /// The app is the reader, down to the single frame: how a card is chosen, sent to sleep and woken, bits, parity, times,
    /// and a password that the person gave. From now on [`run`](Self::run) and [`step`](Self::step) work, as often as the
    /// app wants and without another key, so it may wait for a card. Between them the field stays as it is. It
    /// [`Sends`](crate::Nature::Sends).
    ///
    /// A frame that locks something for ever takes a key of its own, which says on the picture that it sends and that it
    /// [`commits`](oxiflipper_design::Action::commits).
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
    /// display get their turn. How it ended is a [`Trouble`](nfc::Trouble), and [`Refusal::Card`] has the sentence for it.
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

    /// From now on [`News::Field`](crate::News::Field) says when a reader is there, and when it is not any more. It
    /// [`Listens`](crate::Nature::Listens).
    fn watch_field(&mut self) -> Result<(), Refusal>;

    /// Keeps the field of a reader on, and says nothing in it: a chip under a skin lights up. It
    /// [`Sends`](crate::Nature::Sends).
    fn hold_field(&mut self) -> Result<(), Refusal>;

    /// The device is a card that the app makes up frame by frame. It answers the search for it as the front says. A frame
    /// after that gets the answer that is [prepared](Self::prepare) for it, or silence, and comes as
    /// [`News::Frame`](crate::News::Frame). With nothing prepared, the app hears what a reader wants. It
    /// [`Sends`](crate::Nature::Sends).
    ///
    /// What the app works out after a frame is too late for it, because a reader waits for less than a tenth of a
    /// millisecond in type A. It is there when the reader asks again. A card of ISO 14443-4 can ask its reader for more
    /// time: a prepared answer that does so goes out after 20 ms, as often as the app needs.
    fn be(&mut self, front: nfc::Front) -> Result<(), Refusal>;

    /// Gets the answer ready for every frame that starts with these bytes. It goes out just as it is, so the app adds the
    /// checksum. It takes the place of the one before for the same start, and with none the card is silent there again. The
    /// longest start that fits counts, and an empty one fits everything.
    /// For ISO15693 a frame with nothing in it is only the end of one from a reader, and only the start of one from a card.
    ///
    /// Together they have about 1,000 bytes. One that has no room is [`Refusal::NotPossible`].
    fn prepare(&mut self, start: &[u8], answer: Option<&nfc::Frame>) -> Result<(), Refusal>;

    /// The same for the next such frame only, before any other answer to it.
    fn prepare_once(&mut self, start: &[u8], answer: &nfc::Frame) -> Result<(), Refusal>;

    /// Gets a whole memory ready, in pages of four bytes: every reading of four pages (`30`) or of a part of them (`3A`), as
    /// the tags of type 2 answer it. It is among the answers, and takes their room.
    fn prepare_pages(&mut self, pages: &[u8]) -> Result<(), Refusal>;

    /// Gets a whole memory ready that is asked for block by block, as the cards of ISO 15693 and FeliCa are. It is among the
    /// answers too, one for each start, and here the checksum comes by itself.
    fn prepare_blocks(&mut self, blocks: nfc::Blocks<'_>) -> Result<(), Refusal>;
}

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

/// The kinds of cards that an app can say something about, and that `oxiflipper-kit-nfc` reads whole.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Family {
    /// One of ISO 14443 A of which no more is known than its number.
    TypeA,
    /// The same of ISO 14443 B.
    TypeB,
    /// The same of ISO 15693.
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
