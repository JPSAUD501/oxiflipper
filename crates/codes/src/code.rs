// SPDX-License-Identifier: GPL-3.0-only

use core::{fmt, str};
use oxiflipper_stays::Stays;

use oxiflipper_files::{Data, Items, Line, write_hex};
use oxiflipper_signal::bits;

use crate::Protocol;
use crate::file::{Lines, lines};

/// One code of a remote, with all that its file keeps of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Code {
    protocol: Protocol,
    bits: u16,
    key: u64,
    extra: Extra,
}

/// What the key alone does not say. Each protocol keeps one of these at most.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub enum Extra {
    #[default]
    None,
    /// Princeton, SMC5326, Holtek HT12X, Legrand: a chip sends as fast as its resistor says.
    Pace(Pace),
    /// KeeLoq, Star Line.
    Maker(Maker),
    /// Faac SLH. Without one, nobody knows it yet.
    Seed(Option<u32>),
    /// Alutech AT-4N.
    Checksum(u8),
    /// Nice One, which is Nice FloR-S with 20 more bits.
    More(u32),
    /// Security+ 2.0: a code comes in two halves, and this is the first.
    FirstHalf(u64),
    /// KingGates Stylo4k: what comes after the first 53 bits.
    Rest(u64),
    /// Somfy Keytis: how long the button was held.
    Held(u32),
    /// Hormann BiSecur: what comes after the first 8 bytes.
    Long([u8; 14]),
}

/// How fast a chip sends.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Pace {
    /// The shortest pulse, in microseconds.
    pub pulse: u32,
    /// How many of those pulses the silence between two codes lasts. Only Princeton keeps it.
    pub guard: Option<u8>,
}

/// Who made the remote, and what else is needed to send as one of that maker.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Maker {
    /// The name that the key has on the card. None when nobody looked for it yet.
    pub name: Option<Name>,
    /// BFT, and whoever else learns with a seed.
    pub seed: Option<u32>,
}

/// A short name, which does not need the text it comes from.
#[derive(Clone, Copy, PartialEq, Eq, Default, Stays)]
pub struct Name {
    bytes: [u8; Name::LONGEST],
    length: u8,
}

impl Code {
    /// None when no code of this protocol has that many bits.
    pub fn new(protocol: Protocol, bits: u16, key: u64) -> Option<Self> {
        protocol.fits(bits).then_some(Self::heard(protocol, bits, key))
    }

    /// For a protocol that has just counted the bits.
    pub const fn heard(protocol: Protocol, bits: u16, key: u64) -> Self {
        Self { protocol, bits, key, extra: Extra::None }
    }

    /// The same code with this beside it, which has to be what its protocol keeps.
    pub const fn with(self, extra: Extra) -> Self {
        Self { extra, ..self }
    }

    pub const fn with_key(self, key: u64) -> Self {
        Self { key, ..self }
    }

    pub const fn set_key(&mut self, key: u64) {
        self.key = key;
    }

    /// As [`with`](Self::with).
    pub const fn set_extra(&mut self, extra: Extra) {
        self.extra = extra;
    }

    pub const fn protocol(&self) -> Protocol {
        self.protocol
    }

    pub const fn bits(&self) -> u16 {
        self.bits
    }

    pub const fn key(&self) -> u64 {
        self.key
    }

    pub const fn extra(&self) -> &Extra {
        &self.extra
    }

    /// The key for whoever reads the bits from the other end.
    pub const fn reversed(&self) -> u64 {
        bits::reversed(self.key, self.bits as u32)
    }

    /// Who made it, as far as the code says.
    pub const fn maker(&self) -> Maker {
        match self.extra {
            Extra::Maker(maker) => maker,
            _ => Maker { name: None, seed: None },
        }
    }

    /// The name of who made it. None when no key on the card fits, and its file does not say it either.
    pub fn known_maker(&self) -> Option<Name> {
        self.maker().name.filter(|name| *name != Name::UNKNOWN)
    }

    /// Its lines in a file, from `Protocol` on, in the order in which upstream writes them.
    pub fn lines(&self) -> Lines<'_> {
        let [one, other] = self.extra.fields().map(|field| field.map(|(key, data)| Line::Field(key, data)));
        lines(&[
            Some(Line::Field("Protocol", Data::Text(self.protocol.name()))),
            Some(Line::Field("Bit", Data::Number(self.bits.into()))),
            Some(Line::Field("Key", self.key_data())),
            one,
            other,
        ])
    }

    pub(crate) fn key_data(&self) -> Data<'_> {
        match self.extra {
            Extra::Long(_) => Data::Items(self),
            _ => Data::EightBytes(self.key.to_be_bytes()),
        }
    }
}

/// The bytes of a key that has more than eight of them.
impl Items for Code {
    fn count(&self) -> usize {
        match &self.extra {
            Extra::Long(rest) => 8 + rest.len(),
            _ => 8,
        }
    }

    fn write(&self, at: usize, out: &mut dyn fmt::Write) -> fmt::Result {
        let first = self.key.to_be_bytes();
        let byte = match &self.extra {
            Extra::Long(rest) => first.iter().chain(rest).nth(at),
            _ => first.get(at),
        };
        write_hex(byte.copied().unwrap_or_default(), out)
    }
}

impl Pace {
    /// The guard of Princeton when the one that was heard cannot be it.
    pub const GUARD: u8 = 30;

    /// The guard that this can be: 15 to 72.
    pub fn guard(guard: u32) -> Option<u8> {
        u8::try_from(guard).ok().filter(|guard| (15..=72).contains(guard))
    }
}

impl Extra {
    pub(crate) fn fields(&self) -> [Option<(&'static str, Data<'_>)>; 2] {
        let eight = |bytes: u64| Data::EightBytes(bytes.to_be_bytes());
        let seed = |seed: Option<u32>| Some(("Seed", Data::FourBytes(seed?.to_be_bytes())));
        match self {
            Self::None | Self::Long(_) => [None, None],
            Self::Pace(pace) => {
                let guard = pace.guard.map(|guard| ("Guard_time", Data::Number(guard.into())));
                [Some(("TE", Data::Number(pace.pulse))), guard]
            }
            Self::Maker(maker) => {
                [seed(maker.seed), maker.name.as_ref().map(|name| ("Manufacture", Data::Text(name.as_str())))]
            }
            // Upstream writes zero when it does not know the seed, and has a field for a remote whose seed is known, which
            // may be zero too.
            Self::Seed(number) => [seed(number.or(Some(0))), number.map(|_| ("AllowZeroSeed", Data::Switch(true)))],
            Self::Checksum(sum) => [Some(("CRC", Data::Number((*sum).into()))), None],
            Self::More(more) => [Some(("Data", Data::Number(*more))), None],
            Self::FirstHalf(half) => [Some(("Secplus_packet_1", eight(*half))), None],
            Self::Rest(rest) => [Some(("Data", eight(*rest))), None],
            Self::Held(held) => [Some(("Duration_Counter", Data::Number(*held))), None],
        }
    }
}

impl Name {
    /// In bytes. The longest one that upstream ships has 17. It reads up to 64, but with that every code in the list of
    /// what was heard would take 33 bytes more. A key with a longer name is an error in its line of the card, where
    /// whoever wrote it can make it shorter.
    pub const LONGEST: usize = 31;
    /// What a file says when somebody looked for the maker, and no key was the right one.
    pub const UNKNOWN: Self = Self::literal("Unknown");

    pub(crate) const NONE: Self = Self::literal("");

    pub(crate) const fn literal(text: &str) -> Self {
        let mut bytes = [0; Self::LONGEST];
        bytes.split_at_mut(text.len()).0.copy_from_slice(text.as_bytes());
        Self { bytes, length: text.len() as u8 }
    }

    /// None when it is longer than that.
    pub fn new(text: &str) -> Option<Self> {
        let mut bytes = [0; Self::LONGEST];
        bytes.get_mut(..text.len())?.copy_from_slice(text.as_bytes());
        Some(Self { bytes, length: text.len() as u8 })
    }

    pub fn as_str(&self) -> &str {
        str::from_utf8(&self.bytes[..self.length.into()]).unwrap_or_default()
    }
}

impl fmt::Debug for Name {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.as_str().fmt(f)
    }
}
