// SPDX-License-Identifier: GPL-3.0-only

//! The cards and readers of 13.56 MHz: what an app asks for, and what it hears of them.

use oxiflipper_design::Fact;
use oxiflipper_kit::{
    CardId, Ending, Family, LONGEST_COMMAND, Layer, MOST_FACTS, News, NfcCard, Part, Refusal, Role, Technology,
    nfc::{self, Cycles, Frame, Front, Receive, Trouble, a, frame::LONGEST_FRAME},
};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

/// Each is a call of [`Nfc`](oxiflipper_kit::Nfc). The answer has an `Option<Refusal>`, and after none what is said here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NfcRequest<'a> {
    Read(Families),
    Save(&'a str),
    Talk(Technology),
    /// The answer has the bytes of the card, at most so many.
    Exchange {
        layer: Layer,
        say: &'a [u8],
        most: u16,
    },
    Be(Role<'a>),
    Answer(&'a [u8]),
    Write(&'a str),
    WatchField,
    HoldField,
    BeReader,
    /// This one and the next are the steps of such a reader. The answer has a [`Came`](oxiflipper_kit::Came), and after one
    /// with a frame that.
    Send {
        technology: nfc::Technology,
        frame: Wave<'a>,
        gap: Cycles,
        within: Cycles,
        receive: Receive,
    },
    Reset(Cycles),
    Prepare {
        start: &'a [u8],
        answer: Option<Wave<'a>>,
    },
    /// [`Hardware::stop`](oxiflipper_kit::Hardware::stop) for this part.
    Stop,
    KeepSending,
}

/// What an app hears of this part. Each is a case of [`News`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NfcNews<'a> {
    Ended(Ending),
    Lost(Refusal),
    Progress(u8),
    Card(NfcCard),
    ReadInPart(NfcCard, Option<Trouble>),
    Gone,
    /// At most [`LONGEST_COMMAND`] bytes.
    Asked(&'a [u8]),
    Field(Option<u32>),
    Chosen,
    Frame(Wave<'a>),
}

/// A [`Frame`] as it is on the desk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Wave<'a> {
    bits: u16,
    bytes: &'a [u8],
    /// A bit for each byte, when some of them is not the odd one.
    parity: Option<[u8; LONGEST_FRAME / 8]>,
}

/// Some kinds of cards.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Families(u16);

/// The number of each is its place here, so one that is new goes at the end.
const FAMILIES: [Family; 12] = [
    Family::TypeA,
    Family::TypeB,
    Family::Iso15693,
    Family::Slix,
    Family::Felica,
    Family::Ultralight,
    Family::Desfire,
    Family::Ntag4xx,
    Family::Type4,
    Family::St25tb,
    Family::Emv,
    Family::PicoPass,
];

const fn number(family: Family) -> u8 {
    let mut at = 0;
    while at < FAMILIES.len() {
        if FAMILIES[at] as u8 == family as u8 {
            return at as u8;
        }
        at += 1;
    }
    panic!("this family has no number yet")
}

impl Families {
    pub const fn of(families: &[Family]) -> Self {
        let (mut bits, mut at) = (0, 0);
        while at < families.len() {
            bits |= 1 << number(families[at]);
            at += 1;
        }
        Self(bits)
    }

    pub const fn bits(self) -> u16 {
        self.0
    }

    pub const fn has(self, family: Family) -> bool {
        self.0 & 1 << number(family) != 0
    }

    pub fn iter(self) -> impl Iterator<Item = Family> {
        FAMILIES.into_iter().filter(move |family| self.has(*family))
    }

    /// Gives them as the calls of [`Nfc`](oxiflipper_kit::Nfc) take them.
    pub fn list(self, room: &mut [Family; FAMILIES.len()]) -> &[Family] {
        let count = room.iter_mut().zip(self.iter()).map(|(place, family)| *place = family).count();
        &room[..count]
    }
}

impl Crosses<'_> for Families {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let bits = from.take::<u16>()?;
        if bits >> FAMILIES.len() == 0 { Ok(Self(bits)) } else { Err(Bad) }
    }
}

impl Crosses<'_> for Family {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(number(*self));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        FAMILIES.get(usize::from(from.take::<u8>()?)).copied().ok_or(Bad)
    }
}

impl<'a> Wave<'a> {
    /// None when it is cut, because nobody sends that.
    pub fn new(frame: &'a Frame) -> Option<Self> {
        let parity = frame.has_own_parity().then(|| {
            let mut parity = [0; _];
            for at in (0..frame.bytes().len()).filter(|at| frame.parity(*at) == Some(true)) {
                parity[at / 8] |= 1 << (at % 8);
            }
            parity
        });
        (!frame.is_cut()).then_some(Self { bits: frame.bits() as u16, bytes: frame.bytes(), parity })
    }

    pub fn put_in(&self, frame: &mut Frame) {
        let bits = usize::from(self.bits);
        let Some(parity) = &self.parity else {
            return frame.receive(bits, |into| into.copy_from_slice(self.bytes));
        };
        frame.clear();
        for (at, byte) in self.bytes.iter().enumerate() {
            if at < bits / 8 {
                frame.push_with_parity(*byte, parity[at / 8] >> (at % 8) & 1 != 0);
            } else {
                frame.push_bits(*byte, (bits % 8) as u8);
            }
        }
    }
}

impl<'a> Crosses<'a> for Wave<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.bits);
        to.raw(self.bytes);
        to.put(self.parity.is_some());
        if let Some(parity) = &self.parity {
            to.raw(&parity[..self.bytes.len().div_ceil(8)]);
        }
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let bits = from.take::<u16>()?;
        let count = usize::from(bits).div_ceil(8);
        if count > LONGEST_FRAME {
            return Err(Bad);
        }
        let bytes = from.raw(count)?;
        let parity = if from.take()? {
            let mut parity = [0; _];
            let taken = from.raw(count.div_ceil(8))?;
            parity[..taken.len()].copy_from_slice(taken);
            Some(parity)
        } else {
            None
        };
        Ok(Self { bits, bytes, parity })
    }
}

impl<'a> NfcNews<'a> {
    /// None is that it is no news of this part.
    pub fn of(news: &News<'a>) -> Option<Self> {
        Some(match *news {
            News::Ended(Part::Nfc, ending) => Self::Ended(ending),
            News::Lost(Part::Nfc, refusal) => Self::Lost(refusal),
            News::Progress(Part::Nfc, percent) => Self::Progress(percent),
            News::Card(card) => Self::Card(card),
            News::ReadInPart(card, trouble) => Self::ReadInPart(card, trouble),
            News::Gone(Part::Nfc) => Self::Gone,
            News::Asked(command) => Self::Asked(command),
            News::Field(Part::Nfc, field) => Self::Field(field),
            News::Chosen => Self::Chosen,
            News::Frame(frame) => Self::Frame(Wave::new(frame)?),
            _ => return None,
        })
    }

    /// The other way, with what does not fit in a word in the place that whoever hears it has.
    pub(crate) fn news<'r>(self, bytes: &'r mut [u8; LONGEST_COMMAND], frame: &'r mut Frame) -> Option<News<'r>> {
        Some(match self {
            Self::Ended(ending) => News::Ended(Part::Nfc, ending),
            Self::Lost(refusal) => News::Lost(Part::Nfc, refusal),
            Self::Progress(percent) => News::Progress(Part::Nfc, percent),
            Self::Card(card) => News::Card(card),
            Self::ReadInPart(card, trouble) => News::ReadInPart(card, trouble),
            Self::Gone => News::Gone(Part::Nfc),
            Self::Asked(command) => {
                let bytes = bytes.get_mut(..command.len())?;
                bytes.copy_from_slice(command);
                News::Asked(bytes)
            }
            Self::Field(field) => News::Field(Part::Nfc, field),
            Self::Chosen => News::Chosen,
            Self::Frame(wave) => {
                wave.put_in(frame);
                News::Frame(frame)
            }
        })
    }
}

/// How many bytes the answer to [`Event::Explain`](crate::Event::Explain) has at most.
pub const LONGEST_FACTS: usize = 1024;

/// Takes the facts out of such an answer. None of them is heard when one is wrong, or when there are too many.
pub fn read_facts(bytes: &[u8], hear: &mut dyn FnMut(Fact<'_>)) -> Result<(), Bad> {
    let facts = || {
        let mut from = Reader::new(bytes);
        core::iter::from_fn(move || (!from.rest().is_empty()).then(|| from.take::<Fact<'_>>()))
    };
    let mut count = 0;
    for fact in facts() {
        fact?;
        count += 1;
    }
    if count > MOST_FACTS {
        return Err(Bad);
    }
    facts().flatten().for_each(hear);
    Ok(())
}

crosses_as!(NfcRequest<'a> {
    0 => Read(families),
    1 => Save(file),
    2 => Talk(technology),
    3 => Exchange { layer, say, most },
    4 => Be(card),
    5 => Answer(bytes),
    6 => Write(file),
    7 => WatchField,
    8 => HoldField,
    9 => BeReader,
    10 => Send { technology, frame, gap, within, receive },
    11 => Reset(time),
    12 => Prepare { start, answer },
    13 => Stop,
    14 => KeepSending,
});

crosses_as!(NfcNews<'a> {
    0 => Ended(ending),
    1 => Lost(refusal),
    2 => Progress(percent),
    3 => Card(card),
    4 => ReadInPart(card, trouble),
    5 => Gone,
    6 => Asked(command),
    7 => Field(field),
    8 => Chosen,
    9 => Frame(frame),
});

crosses_as!(Technology { 0 => A, 1 => B, 2 => F, 3 => V, 4 => PicoPass });

crosses_as!(Layer { 0 => Bare, 1 => Checked, 2 => Command });

crosses_as!(Receive { 0 => Checked, 1 => Kept, 2 => Collisions });

crosses_as!(Role<'a> {
    0 => File(file),
    1 => Ntag { id, memory },
    2 => Id(card),
    3 => Program { card, history },
    4 => Frames(front),
});

crosses_as!(Front { 0 => A(card), 1 => F { system, number, abilities }, 2 => V });

crosses_whole!(NfcCard { family, id, kind });

impl Crosses<'_> for nfc::Technology {
    fn write(&self, to: &mut Writer<'_>) {
        to.put::<u8>(match self {
            Self::A => 0,
            Self::B => 1,
            Self::F => 2,
            Self::V => 3,
        });
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        [Self::A, Self::B, Self::F, Self::V].get(usize::from(from.take::<u8>()?)).copied().ok_or(Bad)
    }
}

impl Crosses<'_> for Cycles {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.take().map(Self)
    }
}

impl Crosses<'_> for CardId {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.as_slice());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::new(from.take()?).ok_or(Bad)
    }
}

impl Crosses<'_> for a::Identity {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.uid.bytes());
        to.put(self.atqa);
        to.put(self.sak);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Ok(Self { uid: a::Uid::new(from.take()?).ok_or(Bad)?, atqa: from.take()?, sak: from.take()? })
    }
}

/// The first answer of a card of type A.
impl Crosses<'_> for ([u8; 2], u8) {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
        to.put(self.1);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Ok((from.take()?, from.take()?))
    }
}

impl Crosses<'_> for oxiflipper_kit::Came {
    fn write(&self, to: &mut Writer<'_>) {
        match *self {
            Self::Frame => to.put::<u8>(0),
            // A frame has fewer bits than that.
            Self::Collision { at } => {
                to.put::<u8>(1);
                to.put(at as u16);
            }
            Self::Broken => to.put::<u8>(2),
            Self::Silence => to.put::<u8>(3),
        }
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Ok(match from.take::<u8>()? {
            0 => Self::Frame,
            1 => Self::Collision { at: from.take::<u16>()?.into() },
            2 => Self::Broken,
            3 => Self::Silence,
            _ => return Err(Bad),
        })
    }
}
