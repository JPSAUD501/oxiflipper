// SPDX-License-Identifier: GPL-3.0-only

//! The infrared light and the radio below 1 GHz, as they cross.
//!
//! What they ask and hear is for few apps, and has the names of all protocols in it. So a [`Request`](crate::Request) and
//! an [`Event`](crate::Event) only carry the bytes of it, and an app that names no radio has nothing of this in its program.

use core::fmt;

use oxiflipper_kit::{
    Band, Buttons, Ending, Frequency, Lasts, MADE, News, Part, Pin, Radio, Refusal, Region, Tuning,
    infrared::{self, Message, Raw, Signal},
    signal::{Carrier, Pulse, varint},
    subghz::{Code, Extra, Key, Maker, Name, Pace, Preset, Protocol, Quality, Registers, Step, Strength},
};

use crate::{
    hardware::{Item, Row},
    wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole},
};

/// What an app asks of the two: each is a call of [`Infrared`](oxiflipper_kit::Infrared) or
/// [`SubGhz`](oxiflipper_kit::SubGhz). The answer has nothing more where nothing is said here.
///
/// What is longer than a [`Row`] comes in pieces, and all but the last have `goes_on`. The signal begins with the last one.
/// One that is about something else, or that never comes, ends what the pieces before it began.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OnAir<'a> {
    SendInfrared {
        message: Message,
        lasts: Lasts,
    },
    /// The first length is a mark. All pieces say the same of the others.
    SendRaw {
        carrier: Carrier,
        lengths: Row<'a, u32>,
        lasts: Lasts,
        goes_on: bool,
    },
    /// From now on the app is asked for the signal with [`Event::Pulses`](crate::Event::Pulses).
    MakeInfrared {
        carrier: Carrier,
        lasts: Lasts,
    },
    ListenInfrared,
    ListenInfraredRaw {
        silence: u32,
    },
    SendCode {
        code: Code,
        on: Tuning,
        lasts: Lasts,
    },
    SendPulses {
        pulses: Row<'a, Pulse>,
        on: Tuning,
        lasts: Lasts,
        goes_on: bool,
    },
    SendPacket {
        bytes: &'a [u8],
        on: Tuning,
        lasts: Lasts,
    },
    /// The same as [`OnAir::MakeInfrared`].
    MakeRadio {
        on: Tuning,
        lasts: Lasts,
    },
    SendFile {
        file: &'a str,
        radio: Radio,
        lasts: Lasts,
    },
    PressFile {
        file: &'a str,
        key: Key,
        step: Step,
        radio: Radio,
        lasts: Lasts,
    },
    /// The answer has [`Buttons`].
    Buttons {
        file: &'a str,
    },
    Listen {
        on: Tuning,
    },
    ListenRaw {
        on: Tuning,
        silence: u32,
    },
    ListenForPackets {
        on: Tuning,
    },
    /// The answer has a [`Strength`].
    Strength {
        on: Tuning,
    },
    /// The answer has a [`Band`].
    MaySend {
        frequency: u32,
    },
    /// The answer has a [`Region`], or none.
    Region,
    /// The answer has a [`Frequency`], or none.
    Frequency {
        at: u16,
    },
    /// The answer has a [`Name`] or none, and with the name the [`Preset`].
    Preset {
        at: u16,
    },
    /// The answer has a `bool`.
    Has(Radio),
    Mirror(Option<Pin>),
}

/// What comes of them, as [`News`] has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heard<'a> {
    Ended(Part, Ending),
    Lost(Part, Refusal),
    Progress(Part, u8),
    Infrared(Message),
    Raw(Carrier, Lengths<'a>),
    Pulses(Part, Row<'a, Pulse>),
    Silence(Part),
    Code(Code, Strength),
    Packet(&'a [u8], Strength, Quality),
    Broken(Part, u8),
}

impl<'a> Heard<'a> {
    /// None is that it is not from these two, or that there are more pulses than one row has.
    pub fn of(news: News<'a>) -> Option<Self> {
        Some(match news {
            News::Ended(part, ending) => Self::Ended(part, ending),
            News::Lost(part, refusal) => Self::Lost(part, refusal),
            News::Progress(part, percent) => Self::Progress(part, percent),
            News::Infrared(Signal::Known(message)) => Self::Infrared(message),
            News::Infrared(Signal::Raw(raw)) => Self::Raw(raw.carrier(), Lengths(Values::Here(raw.lengths()))),
            News::Pulses(part, pulses) => Self::Pulses(part, Row::new(pulses)?),
            News::Silence(part) => Self::Silence(part),
            News::Code(code, strength) => Self::Code(*code, strength),
            News::Packet(bytes, strength, quality) => Self::Packet(bytes, strength, quality),
            News::Broken(part, channel) => Self::Broken(part, channel),
            _ => return None,
        })
    }
}

crosses_as!(OnAir<'a> {
    0 => SendInfrared { message, lasts },
    1 => SendRaw { carrier, lengths, lasts, goes_on },
    2 => MakeInfrared { carrier, lasts },
    3 => ListenInfrared,
    4 => ListenInfraredRaw { silence },
    5 => SendCode { code, on, lasts },
    6 => SendPulses { pulses, on, lasts, goes_on },
    7 => SendPacket { bytes, on, lasts },
    8 => MakeRadio { on, lasts },
    9 => SendFile { file, radio, lasts },
    10 => PressFile { file, key, step, radio, lasts },
    11 => Buttons { file },
    12 => Listen { on },
    13 => ListenRaw { on, silence },
    14 => ListenForPackets { on },
    15 => Strength { on },
    16 => MaySend { frequency },
    17 => Region,
    18 => Frequency { at },
    19 => Preset { at },
    20 => Has(radio),
    21 => Mirror(pin),
});

crosses_as!(Heard<'a> {
    0 => Ended(part, ending),
    1 => Lost(part, refusal),
    2 => Progress(part, percent),
    3 => Infrared(message),
    4 => Raw(carrier, lengths),
    5 => Pulses(part, pulses),
    6 => Silence(part),
    7 => Code(code, strength),
    8 => Packet(bytes, strength, quality),
    9 => Broken(part, channel),
});

/// The marks and pauses of a [`Raw`], up to [`Raw::MOST`]. An app gets all of them at once, and there is only room for that
/// because most take two bytes.
#[derive(Clone, Copy)]
pub struct Lengths<'a>(Values<'a>);

#[derive(Clone, Copy)]
enum Values<'a> {
    Here(&'a [u32]),
    /// Each of them was looked at.
    Crossed(&'a [u8]),
}

impl Lengths<'_> {
    pub fn values(self) -> impl Iterator<Item = u32> {
        let (mut here, mut crossed) = match self.0 {
            Values::Here(lengths) => (lengths.iter(), Reader::new(&[])),
            Values::Crossed(bytes) => ([].iter(), Reader::new(bytes)),
        };
        core::iter::from_fn(move || here.next().copied().or_else(|| length(&mut crossed).ok()))
    }

    pub(crate) fn copy_to(self, into: &mut [u32; Raw::MOST]) -> &[u32] {
        let count = into.iter_mut().zip(self.values()).map(|(place, length)| *place = length).count();
        &into[..count]
    }
}

fn length(from: &mut Reader<'_>) -> Result<u32, Bad> {
    let mut number = varint::Reader::new();
    loop {
        if let Some(length) = number.feed(from.take()?).map_err(|varint::TooLarge| Bad)? {
            return Ok(length);
        }
    }
}

impl<'a> Crosses<'a> for Lengths<'a> {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.values().count() as u16);
        self.values().flat_map(varint::bytes).for_each(|byte| to.put(byte));
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let count = usize::from(from.take::<u16>()?);
        if !(1..=Raw::MOST).contains(&count) {
            return Err(Bad);
        }
        let mut ahead = from.clone();
        for _ in 0..count {
            length(&mut ahead)?;
        }
        from.raw(from.rest().len() - ahead.rest().len()).map(|bytes| Self(Values::Crossed(bytes)))
    }
}

impl PartialEq for Lengths<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.values().eq(other.values())
    }
}

impl Eq for Lengths<'_> {}

impl fmt::Debug for Lengths<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.values()).finish()
    }
}

/// How many bytes the answer to [`Event::Pulses`](crate::Event::Pulses) has at most.
pub const LONGEST_MADE: usize = 2 + MADE * Pulse::SIZE;

/// Takes the pulses out of an answer. None of them is the end of the signal.
pub fn read_pulses<'p>(bytes: &[u8], into: &'p mut [Pulse]) -> Result<&'p [Pulse], Bad> {
    let mut from = Reader::new(bytes);
    let pulses = from.take::<Row<'_, Pulse>>()?;
    from.finish()?;
    if pulses.len() <= into.len() { Ok(pulses.copy_to(into)) } else { Err(Bad) }
}

crosses_whole!(Carrier { frequency, duty });

crosses_whole!(Tuning { frequency, preset, radio });

crosses_as!(Radio { 0 => Chosen, 1 => Inside, 2 => Outside });

crosses_whole!(Band { from, to, power, duty });

crosses_whole!(Frequency { frequency, is_first, is_hopped });

crosses_as!(Step { 0 => By(count), 1 => AroundZero });

crosses_as!(Key { 0 => Ok, 1 => Up, 2 => Down, 3 => Left, 4 => Right });

impl Crosses<'_> for Pin {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.number());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let number = from.take::<u8>()?;
        Self::ALL.into_iter().find(|pin| pin.number() == number).ok_or(Bad)
    }
}

impl Crosses<'_> for Region {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.country);
        self.bands.iter().for_each(|band| to.put(*band));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let (country, mut bands) = (from.take()?, [None; Self::BANDS]);
        for band in &mut bands {
            *band = from.take()?;
        }
        Ok(Self { country, bands })
    }
}

/// The highest number of a key, and one more.
const KEYS: u8 = 5;

impl Crosses<'_> for Buttons {
    fn write(&self, to: &mut Writer<'_>) {
        let keys = [Key::Ok, Key::Up, Key::Down, Key::Left, Key::Right].into_iter().filter(|key| self.has(*key));
        to.put(keys.clone().count() as u8);
        keys.for_each(|key| to.put(key));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let count = from.take::<u8>()?;
        if count > KEYS {
            return Err(Bad);
        }
        (0..count).try_fold(Self::NONE, |buttons, _| Ok(buttons.with(from.take()?)))
    }
}

impl Crosses<'_> for Strength {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.take().map(Self)
    }
}

impl Crosses<'_> for Quality {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.0);
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        from.take().map(Self)
    }
}

impl Crosses<'_> for Name {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.as_str());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::new(from.take()?).ok_or(Bad)
    }
}

impl Crosses<'_> for Preset {
    fn write(&self, to: &mut Writer<'_>) {
        match self {
            Self::Am270 => to.put(0_u8),
            Self::Am650 => to.put(1_u8),
            Self::Fm238 => to.put(2_u8),
            Self::Fm476 => to.put(3_u8),
            Self::Custom(registers) => {
                to.put(4_u8);
                to.put(registers.bytes());
            }
        }
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Ok(match from.take::<u8>()? {
            0 => Self::Am270,
            1 => Self::Am650,
            2 => Self::Fm238,
            3 => Self::Fm476,
            4 => Self::Custom(Registers::new(from.take()?).map_err(|_| Bad)?),
            _ => return Err(Bad),
        })
    }
}

/// The name in files, because there are many of them and more to come.
impl Crosses<'_> for Protocol {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.name());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::named(from.take()?).ok_or(Bad)
    }
}

impl Crosses<'_> for Code {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.protocol());
        to.put(self.bits());
        to.put(self.key());
        to.put(*self.extra());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let code = Self::new(from.take()?, from.take()?, from.take()?).ok_or(Bad)?;
        Ok(code.with(from.take()?))
    }
}

crosses_as!(Extra {
    0 => None,
    1 => Pace(pace),
    2 => Maker(maker),
    3 => Seed(seed),
    4 => Checksum(sum),
    5 => More(more),
    6 => FirstHalf(half),
    7 => Rest(rest),
    8 => Held(held),
    9 => Long(rest),
});

crosses_whole!(Pace { pulse, guard });

crosses_whole!(Maker { name, seed });

impl Crosses<'_> for infrared::Protocol {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.name());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::named(from.take()?).ok_or(Bad)
    }
}

impl Crosses<'_> for Message {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.protocol());
        to.put(self.address());
        to.put(self.command());
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        Self::new(from.take()?, from.take()?, from.take()?).ok_or(Bad)
    }
}
