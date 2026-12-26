// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::Cycles;
use oxiflipper_stays::Stays;

/// How long to wait at least. The chip notices the start of an answer late, and Momentum waits this long for all of them.
pub(crate) const PATIENCE: Cycles = Cycles(200_000);
/// What the waiting times of a card are counted in.
const WAITING: u32 = 256 * 16;

/// Who a card says it is.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Identity {
    /// The number of the card. The first four bits are the number of the system that answered.
    pub idm: [u8; 8],
    /// Which chip it is, and how long it takes.
    pub pmm: [u8; 8],
}

/// What can be done with a card.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub enum Kind {
    Standard,
    Lite,
    /// It is a FeliCa, and nobody knows more.
    #[default]
    Other,
}

/// What a chip is called.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ic {
    pub family: Family,
    /// The model, or the generation of one that is in a phone.
    pub model: Option<&'static str>,
    /// Whether it is known from the cards of Japanese trains.
    pub is_for_transit: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Family {
    Standard,
    /// In a phone.
    Mobile,
    /// For devices, which put into it what a reader gets.
    Plug,
    /// The same, and how the device has set it.
    LinkAsPlug,
    LinkAsLite,
    LinkAsPeer,
    Lite,
    LiteS,
}

/// What a card takes its time for. The number is the byte of the PMm that says how much.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Work {
    Read = 5,
    Write = 6,
    Other = 7,
}

impl Identity {
    /// Whether it is the same card, whichever of its systems answered.
    pub fn is_same_card(&self, other: &Self) -> bool {
        self.for_system(0) == other.for_system(0)
    }

    /// The number by which one of its systems is asked.
    pub(crate) fn for_system(&self, system: u8) -> [u8; 8] {
        let mut idm = self.idm;
        idm[0] = idm[0] & 0x0F | system << 4;
        idm
    }

    /// Momentum has this from the Proxmark.
    pub fn kind(&self) -> Kind {
        match self.pmm[1] {
            ..=0x48 | 0xA2 => Kind::Standard,
            0xF0..=0xF2 => Kind::Lite,
            _ => Kind::Other,
        }
    }

    /// What its chip is, when Momentum has a name for it. The two first bytes of the PMm say it, and are what there is to
    /// show for the others.
    pub fn ic(&self) -> Option<Ic> {
        let [rom, code, ..] = self.pmm;
        let (_, _, family, model) = IC.iter().find(|(first, last, ..)| (*first..=*last).contains(&code))?;
        if code == 0xFF && rom != 0xFF {
            return None;
        }
        let is_for_transit = matches!(code, 0x0B | 0x16 | 0x31 | 0x36);
        Some(Ic { family: *family, model: *model, is_for_transit })
    }

    /// How long an answer can take to start.
    pub(crate) fn wait(&self, work: Work, blocks: u32) -> Cycles {
        let byte = u32::from(self.pmm[work as usize]);
        let (each, always) = ((byte >> 3 & 7) + 1, (byte & 7) + 1);
        PATIENCE.max(Cycles((WAITING * (each * blocks + always)) << (2 * (byte >> 6))))
    }
}

/// The codes from the first to the last, and what they are. From Momentum, which has them from the Proxmark.
const IC: [(u8, u8, Family, Option<&str>); 35] = [
    (0x00, 0x00, Family::Standard, Some("RC-S830")),
    (0x01, 0x01, Family::Standard, Some("RC-S915")),
    (0x02, 0x02, Family::Standard, Some("RC-S919")),
    (0x06, 0x07, Family::Mobile, Some("V1.0")),
    (0x08, 0x08, Family::Standard, Some("RC-S952")),
    (0x09, 0x09, Family::Standard, Some("RC-S953")),
    (0x0B, 0x0B, Family::Standard, Some("RC-S9X4")),
    (0x0C, 0x0C, Family::Standard, Some("RC-S954")),
    (0x0D, 0x0D, Family::Standard, Some("RC-S960")),
    (0x10, 0x13, Family::Mobile, Some("V2.0")),
    (0x14, 0x15, Family::Mobile, Some("V3.0")),
    (0x16, 0x16, Family::Mobile, None),
    (0x17, 0x17, Family::Mobile, Some("V4.0")),
    (0x18, 0x1F, Family::Mobile, Some("V4.1")),
    (0x20, 0x20, Family::Standard, Some("RC-S962")),
    (0x31, 0x31, Family::Standard, Some("RC-S104")),
    (0x32, 0x32, Family::Standard, Some("RC-SA00/1")),
    (0x33, 0x33, Family::Standard, Some("RC-SA00/2")),
    (0x34, 0x34, Family::Standard, Some("RC-SA01/1")),
    (0x35, 0x35, Family::Standard, Some("RC-SA01/2")),
    (0x36, 0x36, Family::Standard, Some("RC-SA04/1")),
    (0x3E, 0x3E, Family::Standard, Some("RC-SA08/1")),
    (0x43, 0x43, Family::Standard, Some("RC-SA24/1")),
    (0x44, 0x44, Family::Standard, Some("RC-SA20/1")),
    (0x45, 0x45, Family::Standard, Some("RC-SA20/2")),
    (0x46, 0x46, Family::Standard, Some("RC-SA21/2")),
    (0x47, 0x47, Family::Standard, Some("RC-SA24/1x1")),
    (0x48, 0x48, Family::Standard, Some("RC-SA21/2x1")),
    (0xA2, 0xA2, Family::Standard, Some("RC-SA14")),
    (0xE0, 0xE0, Family::Plug, Some("RC-S926")),
    (0xE1, 0xE1, Family::LinkAsPlug, Some("RC-S967")),
    (0xF0, 0xF0, Family::Lite, Some("RC-S965")),
    (0xF1, 0xF1, Family::LiteS, Some("RC-S966")),
    (0xF2, 0xF2, Family::LinkAsLite, Some("RC-S967")),
    (0xFF, 0xFF, Family::LinkAsPeer, Some("RC-S967")),
];
