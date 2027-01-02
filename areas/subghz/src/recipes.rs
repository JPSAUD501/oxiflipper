// SPDX-License-Identifier: GPL-3.0-only

//! The remotes that the device can make: the makers, the kinds that each of them has, and the first numbers of one.
//!
//! What is chance in a number and what every remote of that kind has there are those of upstream (Read,
//! `applications/main/subghz/helpers/subghz_gen_info.c`), so that a receiver takes this remote as it takes that one.

use oxiflipper_ports::codes::{Code, Codes, Extra, New, Owner, Pace, Preset, Protocol, Radio, Refused, Remote, Secret};
use oxiflipper_ports::{NoneLeft, Random};
use oxiflipper_protocol::oxi::{ProblemCode, SubghzKind, SubghzMaker};
use oxiflipper_ui::{
    Both, Choice, Stays,
    packed::{Names, Pack, packed},
};

use crate::Modulation;

/// A maker, in the order of the list.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Brand(u8);

/// One of the kinds of remote that a maker has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Model {
    brand: Brand,
    at: u8,
}

/// How a remote of one kind is made.
#[derive(Clone, Copy, Debug)]
pub struct Recipe {
    /// What tells it from the others of its maker, beside its frequency. It is a name, so it is the same in both
    /// languages, and empty when there is only one.
    kind: &'static str,
    pub protocol: Protocol,
    pub bits: u16,
    pub frequency: u32,
    pub modulation: Modulation,
    /// Whose key it needs, by the name that this key has on the card. A protocol that needs a table says so itself.
    pub key: Option<&'static str>,
    begins: Begins,
    /// The person has to know its frequency to choose it.
    says_band: bool,
}

/// How the first numbers of a remote come to be.
#[derive(Clone, Copy, Debug)]
enum Begins {
    /// It always says the same. The pace is only there for a chip that can have any.
    Code(Dice, Option<Pace>),
    Remote {
        serial: Dice,
        button: u8,
        counter: u32,
        /// Only for a maker whose remotes have one, and all of it is chance but for these bits.
        seed: Option<u32>,
    },
}

#[derive(Clone, Copy, Debug)]
enum Dice {
    Bits {
        chance: u64,
        always: u64,
    },
    /// Any number up to this one.
    UpTo(u64),
}

/// The numbers of a remote that nobody saved yet. A kind that does not have one of them leaves it at zero.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Numbers {
    /// The serial, or all of a code that never changes.
    pub first: u64,
    pub button: u8,
    pub counter: u32,
    pub seed: u32,
}

/// One of the numbers, for who wants to type it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Part {
    Code,
    Serial,
    Button,
    Counter,
    Seed,
}

/// The numbers that a program chose for a new remote. The rest of them is chance.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Given {
    pub code: Option<u64>,
    pub serial: Option<u32>,
    pub button: Option<u32>,
    pub counter: Option<u32>,
    pub seed: Option<u32>,
}

struct Maker {
    name: &'static str,
    recipes: &'static [Recipe],
}

const MHZ_433: u32 = 433_920_000;
const MHZ_868: u32 = 868_350_000;
const MHZ_315: u32 = 315_000_000;
const MHZ_390: u32 = 390_000_000;

/// The largest serial of a Security+ 1.0, whose fixed part has twenty digits from 0 to 2. The serial has all but the last
/// three of them.
const SECURITY_1: u64 = 3_u64.pow(17) - 1;

const fn recipe(kind: &'static str, protocol: Protocol, bits: u16, begins: Begins) -> Recipe {
    let (frequency, modulation) = (MHZ_433, Modulation::Am650);
    Recipe { kind, protocol, bits, frequency, modulation, key: None, begins, says_band: true }
}

const fn fixed(kind: &'static str, protocol: Protocol, bits: u16, chance: u64, always: u64) -> Recipe {
    recipe(kind, protocol, bits, Begins::Code(Dice::Bits { chance, always }, None))
}

/// The chip of cheap remotes, with how long its short pulse is, in microseconds.
const fn princeton(chance: u64, always: u64, pulse: u32) -> Recipe {
    let pace = Pace { pulse, guard: Some(30) };
    recipe("", Protocol::Princeton, 24, Begins::Code(Dice::Bits { chance, always }, Some(pace)))
}

const fn rolling(
    kind: &'static str,
    protocol: Protocol,
    bits: u16,
    serial: Dice,
    [button, counter]: [u32; 2],
) -> Recipe {
    recipe(kind, protocol, bits, Begins::Remote { serial, button: button as u8, counter, seed: None })
}

const fn keeloq(kind: &'static str, key: &'static str, chance: u64, always: u64, first: [u32; 2]) -> Recipe {
    let recipe = rolling(kind, Protocol::KeeLoq, 64, Dice::Bits { chance, always }, first);
    Recipe { key: Some(key), ..recipe }
}

const fn security_1(frequency: u32) -> Recipe {
    rolling("1.0", Protocol::SecurityPlus1, 42, Dice::UpTo(SECURITY_1), [0, 0xE600_0000]).at(frequency)
}

/// The bits of the serial that are left out are how the receiver tells a remote from the other things of this maker.
const fn security_2(frequency: u32) -> Recipe {
    let serial = Dice::Bits { chance: 0x7FFF_F3FC, always: 0 };
    rolling("2.0", Protocol::SecurityPlus2, 62, serial, [0x68, 0xE50_0000]).at(frequency)
}

impl Recipe {
    const fn at(self, frequency: u32) -> Self {
        Self { frequency, ..self }
    }

    const fn over(self, modulation: Modulation) -> Self {
        Self { modulation, ..self }
    }

    const fn seeded(self, bits: u32) -> Self {
        match self.begins {
            Begins::Remote { serial, button, counter, .. } => {
                Self { begins: Begins::Remote { serial, button, counter, seed: Some(bits) }, ..self }
            }
            Begins::Code(..) => self,
        }
    }

    /// All kinds of this maker have the same frequency, and names of their own.
    const fn without_band(self) -> Self {
        Self { says_band: false, ..self }
    }
}

const MAKERS: &[Maker] = &[
    Maker {
        name: "Allmatic",
        // They have the key of Beninca.
        recipes: &[
            keeloq("", "Beninca", 0x00FF_FF00, 0x0100_0011, [0xC, 5]),
            keeloq("", "Beninca", 0x00FF_FF00, 0x0100_0011, [0xC, 5]).at(MHZ_868),
        ],
    },
    Maker {
        name: "Alutech",
        recipes: &[rolling(
            "AT4N",
            Protocol::AlutechAt4n,
            72,
            Dice::Bits { chance: 0x000F_FFFF, always: 0x0010_0000 },
            [0x44, 3],
        )],
    },
    Maker { name: "AN-Motors", recipes: &[keeloq("AT4", "AN-Motors", 0x000F_FFFF, 0x0470_0000, [2, 0x2121])] },
    Maker { name: "Aprimatic", recipes: &[keeloq("", "Aprimatic", 0x000F_FFFF, 0x0060_0000, [8, 3])] },
    Maker {
        name: "Beninca",
        recipes: &[
            keeloq("", "Beninca", 0x000F_FF00, 0x0080_0080, [1, 5]),
            keeloq("", "Beninca", 0x000F_FF00, 0x0080_0080, [1, 5]).at(MHZ_868),
        ],
    },
    Maker { name: "BETT", recipes: &[fixed("", Protocol::Bett, 18, 0xFFF0, 0)] },
    Maker { name: "BFT", recipes: &[keeloq("Mitto", "BFT", 0x000F_FFFF, 0, [2, 2]).seeded(0x000F_FFFF)] },
    Maker {
        name: "CAME",
        recipes: &[
            fixed("12 bits", Protocol::Came, 12, 0xFF0, 0x1),
            fixed("12 bits", Protocol::Came, 12, 0xFF0, 0x1).at(MHZ_868),
            fixed("24 bits", Protocol::Came, 24, 0xFF_FFF0, 0x4),
            fixed("24 bits", Protocol::Came, 24, 0xFF_FFF0, 0x4).at(MHZ_868),
            ATOMO,
            ATOMO.at(MHZ_868),
            fixed("Twee", Protocol::CameTwee, 54, 0x0FFF_FFF0, 0x003F_FF72_E000_000E),
            keeloq("Space", "Came_Space", 0x00FF_FFFF, 0, [4, 3]),
        ],
    },
    Maker { name: "Centurion", recipes: &[keeloq("", "Centurion", 0xFFFF, 0, [2, 3])] },
    Maker {
        name: "Comunello",
        recipes: &[
            keeloq("", "Comunello", 0x00FF_FFFF, 0, [8, 5]),
            keeloq("", "Comunello", 0x00FF_FFFF, 0, [8, 5]).at(868_460_000),
        ],
    },
    Maker { name: "DEA", recipes: &[keeloq("Mio", "Dea_Mio", 0x0FFF_F000, 0x869, [2, 3])] },
    Maker {
        name: "DoorHan",
        recipes: &[
            keeloq("", "DoorHan", 0x0FFF_FFFF, 0, [2, 3]),
            keeloq("", "DoorHan", 0x0FFF_FFFF, 0, [2, 3]).at(MHZ_315),
        ],
    },
    Maker { name: "DTM Neo", recipes: &[keeloq("", "DTM_Neo", 0x000F_FFFF, 0, [2, 5])] },
    Maker { name: "Elmes", recipes: &[keeloq("", "Elmes_Poland", 0x00FF_FFFF, 0x0200_0000, [2, 3])] },
    Maker {
        name: "FAAC",
        recipes: &[
            FAAC_SLH,
            FAAC_SLH.at(MHZ_868),
            keeloq("RC/XT", "FAAC_RC,XT", 0xFFFF, 0x0010_0000, [2, 3]),
            keeloq("RC/XT", "FAAC_RC,XT", 0xFFFF, 0x0010_0000, [2, 3]).at(MHZ_868),
        ],
    },
    Maker { name: "GangQi", recipes: &[fixed("", Protocol::GangQi, 34, 0xFFFF << 18, 0xDD << 10)] },
    Maker { name: "Gate TX", recipes: &[fixed("", Protocol::GateTx, 24, 0x00_FF0F, 0x02_00F0)] },
    Maker { name: "Genius", recipes: &[keeloq("Bravo", "Genius_Bravo", 0x00FF_FFFF, 0, [6, 3])] },
    Maker { name: "Gibidi", recipes: &[keeloq("", "Gibidi", 0x00FF_FFFF, 0, [2, 3])] },
    Maker { name: "GSN", recipes: &[keeloq("", "GSN", 0x0FFF_FFFF, 0, [2, 3])] },
    Maker { name: "HCS101", recipes: &[keeloq("", "HCS101", 0x000F_FFFF, 0, [2, 3])] },
    Maker { name: "Hollarm", recipes: &[fixed("", Protocol::Hollarm, 42, 0x0FFF_0000, 0xF0_B000_2200)] },
    Maker { name: "Hormann", recipes: &[keeloq("EcoStar", "EcoStar", 0x000F_FFFF, 0x0220_0000, [4, 3])] },
    Maker {
        name: "IronLogic",
        recipes: &[
            keeloq("", "IronLogic", 0x00FF_FFF0, 0, [4, 5]),
            keeloq("SM", "IL-100(Smart)", 0x00FF_FFF0, 0, [4, 5]),
        ],
    },
    Maker { name: "JCM Tech", recipes: &[keeloq("", "JCM_Tech", 0x00FF_FFFF, 0, [2, 3])] },
    Maker { name: "Jolly Mot.", recipes: &[keeloq("", "Jolly_Motors", 0x000F_FFFF, 0, [2, 3])] },
    Maker { name: "Linear", recipes: &[fixed("", Protocol::Linear, 10, 0x3FF, 0).at(300_000_000)] },
    Maker {
        name: "Marantec",
        recipes: &[
            fixed("49 bits", Protocol::Marantec, 49, 0xFFFFF << 20, 0x0001_3000_0004_8600),
            fixed("49 bits", Protocol::Marantec, 49, 0xFFFFF << 20, 0x0001_3000_0004_8600).at(MHZ_868),
            fixed("24 bits", Protocol::Marantec24, 24, 0xFF_FFF0, 0x8).at(MHZ_868),
        ],
    },
    Maker { name: "Mhouse", recipes: &[keeloq("", "NICE_MHOUSE", 0x00FF_FFFF, 0, [9, 3])] },
    Maker { name: "Monarch", recipes: &[keeloq("", "Monarch", 0xFFFF, 0, [0xA, 3])] },
    Maker { name: "Motorline", recipes: &[keeloq("", "Motorline", 0x0FFF_FFFF, 0, [1, 3])] },
    Maker {
        name: "Nice",
        recipes: &[
            fixed("Flo 12 bits", Protocol::NiceFlo, 12, 0xFF0, 0x1).without_band(),
            fixed("Flo 24 bits", Protocol::NiceFlo, 24, 0xFF_FFF0, 0x4).without_band(),
            rolling("FloR-S", Protocol::NiceFlorS, 52, NICE, [1, 3]).without_band(),
            rolling("One", Protocol::NiceFlorS, 72, NICE, [1, 3]).without_band(),
            keeloq("Smilo", "NICE_Smilo", 0x00FF_FFFF, 0, [2, 3]).without_band(),
        ],
    },
    Maker { name: "Normstahl", recipes: &[keeloq("", "Normstahl", 0xFFFF, 0, [4, 3])] },
    Maker { name: "Novoferm", recipes: &[keeloq("", "Novoferm", 0xFFFF, 0x018F_0000, [1, 3])] },
    Maker {
        name: "Phoenix",
        // The last digit of its serial is never sent, so a remote that does not have a zero there would not be heard as
        // itself.
        recipes: &[rolling(
            "V2",
            Protocol::PhoenixV2,
            52,
            Dice::Bits { chance: 0x0FFF_FFF0, always: 0xB000_0000 },
            [1, 0x025D],
        )],
    },
    Maker { name: "Princeton", recipes: &[princeton(0xFF_FFF0, 0x4, 400), princeton(0xFF_FFF0, 0x4, 400).at(MHZ_315)] },
    Maker {
        name: "Revers",
        recipes: &[fixed("RB2", Protocol::ReversRb2, 64, 0x0000_0FFF_FFFF_F000, 0xFFFF_F000_0000_0A00)],
    },
    Maker { name: "Roger", recipes: &[fixed("", Protocol::Roger, 28, 0xFFF_F000, 0x101)] },
    Maker {
        name: "Security+",
        recipes: &[
            security_1(MHZ_315),
            security_1(MHZ_390),
            security_1(MHZ_433),
            security_2(310_000_000),
            security_2(MHZ_315),
            security_2(MHZ_390),
            security_2(MHZ_433),
        ],
    },
    Maker {
        name: "Somfy",
        recipes: &[rolling("Telis", Protocol::SomfyTelis, 56, Dice::Bits { chance: 0x00FF_FFFF, always: 0 }, [2, 3])
            .at(433_420_000)],
    },
    Maker {
        name: "Sommer",
        recipes: &[
            sommer("FM476", 0x0170_0000).over(Modulation::Fm476),
            sommer("FM476", 0x0170_0000).over(Modulation::Fm476).at(868_800_000),
            sommer("FM238", 0).over(Modulation::Fm238),
            sommer("FM238", 0).over(Modulation::Fm238).at(868_800_000),
        ],
    },
    Maker { name: "Stilmatic", recipes: &[keeloq("", "Stilmatic", 0x0FFF_FFFF, 0, [1, 3])] },
    Maker { name: "ZKTeco", recipes: &[princeton(0xFF_FF00, 0x30, 357).at(430_500_000)] },
];

const ATOMO: Recipe =
    rolling("Atomo", Protocol::CameAtomo, 62, Dice::Bits { chance: 0x0FFF_FFFF, always: 0x1000_0000 }, [1, 3]);
const NICE: Dice = Dice::Bits { chance: 0x0FFF_FFFF, always: 0 };
const FAAC_SLH: Recipe = Recipe {
    key: Some("FAAC_SLH"),
    ..rolling("SLH", Protocol::FaacSlh, 64, Dice::Bits { chance: 0xF_FFFF, always: 0x0A00_0000 }, [6, 2])
        .seeded(u32::MAX)
};

const fn sommer(kind: &'static str, always: u64) -> Recipe {
    keeloq(kind, "Sommer(fsk476)", 0xFFFF, always, [2, 3]).at(434_420_000)
}

impl Given {
    fn of(&self, part: Part) -> Option<u64> {
        match part {
            Part::Code => self.code,
            Part::Serial => self.serial.map(u64::from),
            Part::Button => self.button.map(u64::from),
            Part::Counter => self.counter.map(u64::from),
            Part::Seed => self.seed.map(u64::from),
        }
    }
}

/// How many kinds all makers before this one have.
const fn kinds_before(maker: usize) -> usize {
    let (mut count, mut at) = (0, 0);
    while at < maker {
        count += MAKERS[at].recipes.len();
        at += 1;
    }
    count
}

/// Where the kinds of each maker begin, and after the last one where they end.
static FROM: [u8; MAKERS.len() + 1] = {
    let mut from = [0; MAKERS.len() + 1];
    let mut at = 0;
    while at < from.len() {
        from[at] = kinds_before(at) as u8;
        at += 1;
    }
    from
};

/// The frequencies of all kinds, apart from the rest of them, because the part that looks for one has no recipes.
static FREQUENCIES: [u32; kinds_before(MAKERS.len())] = {
    let mut all = [0; kinds_before(MAKERS.len())];
    let mut at = 0;
    while at < all.len() {
        all[at] = KINDS[at].frequency;
        at += 1;
    }
    all
};

/// The kinds of all makers as a program gets them, one maker after the other. A list of them cannot be made in the area,
/// which stays when these words go.
static KINDS: [SubghzKind<'static>; kinds_before(MAKERS.len())] = {
    let mut told = [MAKERS[0].recipes[0].told(); kinds_before(MAKERS.len())];
    let (mut maker, mut at) = (0, 0);
    while maker < MAKERS.len() {
        let recipes = MAKERS[maker].recipes;
        let mut kind = 0;
        while kind < recipes.len() {
            told[at] = recipes[kind].told();
            (kind, at) = (kind + 1, at + 1);
        }
        maker += 1;
    }
    told
};

impl Brand {
    pub(crate) const FIRST: Self = Self(0);

    /// The names, as a program gets them.
    pub(crate) const TOLD: &'static [SubghzMaker<'static>] = &{
        let mut told = [SubghzMaker { name: "" }; MAKERS.len()];
        let mut at = 0;
        while at < told.len() {
            told[at].name = MAKERS[at].name;
            at += 1;
        }
        told
    };

    pub(crate) fn named(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|brand| brand.name() == name)
    }

    const EACH: [Self; MAKERS.len()] = {
        let mut each = [Self(0); MAKERS.len()];
        let mut at = 1;
        while at < each.len() {
            each[at] = Self(at as u8);
            at += 1;
        }
        each
    };

    fn maker(self) -> &'static Maker {
        &MAKERS[usize::from(self.0)]
    }

    pub fn name(self) -> &'static str {
        self.maker().name
    }

    pub(crate) const fn row(self) -> usize {
        self.0 as usize
    }

    /// Its kinds, as a program gets them.
    pub(crate) fn told(self) -> &'static [SubghzKind<'static>] {
        let from = usize::from(FROM[self.row()]);
        KINDS.get(from..from + self.maker().recipes.len()).unwrap_or_default()
    }

    /// Those that a person asks for most come first.
    pub fn models(self) -> impl ExactSizeIterator<Item = Model> {
        (0..self.maker().recipes.len()).map(move |at| Model { brand: self, at: at as u8 })
    }

    /// Whether two of them are the same but for the frequency, which somebody with an old remote can find out.
    pub(crate) fn asks_for_frequency(self) -> bool {
        let recipes = self.maker().recipes;
        let is_same = |one: &Recipe, other: &Recipe| {
            let what = |recipe: &Recipe| (recipe.kind, recipe.protocol, recipe.bits, recipe.modulation);
            what(one) == what(other) && one.frequency != other.frequency
        };
        recipes.iter().any(|one| recipes.iter().any(|other| is_same(one, other)))
    }

    /// The row of the kind that is closest to this frequency.
    pub(crate) fn near(self, hertz: u32) -> usize {
        let [from, to] = [0, 1].map(|next| usize::from(FROM[self.row() + next]));
        let each = FREQUENCIES[from..to].iter().enumerate();
        each.min_by_key(|(_, frequency)| frequency.abs_diff(hertz)).map_or(0, |(row, _)| row)
    }
}

/// The one that was used last is kept by its name, so that one more never changes which it was.
impl Choice for Brand {
    const ALL: &'static [Self] = &Self::EACH;

    const KEYS: Names = {
        const fn write<const ROOM: usize>(maker: &Maker, to: &mut Pack<ROOM>) {
            to.text(maker.name);
        }
        Names::of(packed!(write, MAKERS))
    };

    const WORDS: &'static [Both] = &{
        let mut words = [Both("", ""); MAKERS.len()];
        let mut at = 0;
        while at < words.len() {
            words[at] = Both(MAKERS[at].name, MAKERS[at].name);
            at += 1;
        }
        words
    };

    fn place(self) -> usize {
        self.row()
    }
}

impl Model {
    /// All kinds of all makers.
    pub fn all() -> impl Iterator<Item = Self> {
        Brand::ALL.iter().flat_map(|brand| brand.models())
    }

    pub const fn brand(self) -> Brand {
        self.brand
    }

    /// The one that a program means. A frequency of zero is the first that there is, and without the name of a kind the
    /// maker may only have one.
    pub(crate) fn named(maker: &str, kind: &str, frequency: u32) -> Result<Self, ProblemCode> {
        let brand = Brand::named(maker).ok_or(ProblemCode::NotFound)?;
        let mut kinds = brand.models().map(|model| model.recipe().kind);
        let first = kinds.next().unwrap_or("");
        if kind.is_empty() && !first.is_empty() && kinds.any(|kind| kind != first) {
            return Err(ProblemCode::Invalid);
        }
        let kind = if kind.is_empty() { first } else { kind };
        let is_it = |model: &Self| {
            let recipe = model.recipe();
            recipe.kind == kind && (frequency == 0 || recipe.frequency == frequency)
        };
        brand.models().find(is_it).ok_or(ProblemCode::NotFound)
    }

    pub fn recipe(self) -> &'static Recipe {
        &self.brand.maker().recipes[usize::from(self.at)]
    }
}

impl Dice {
    fn roll(self, random: &dyn Random) -> Result<u64, NoneLeft> {
        let mut bytes = [0; 8];
        random.fill(&mut bytes)?;
        let number = u64::from_le_bytes(bytes);
        Ok(match self {
            Self::Bits { chance, always } => number & chance | always,
            Self::UpTo(last) => number % (last + 1),
        })
    }
}

impl Recipe {
    pub(crate) const fn kind(&self) -> &'static str {
        self.kind
    }

    /// In MHz, as people say it. None when it does not tell this one from the others.
    pub(crate) const fn band(&self) -> Option<u32> {
        if self.says_band { Some(self.frequency / 1_000_000) } else { None }
    }

    pub fn radio(&self) -> Radio {
        let preset: Preset = self.modulation.preset();
        Radio { frequency: self.frequency, preset, position: None }
    }

    /// Its maker, when the remotes of this maker encrypt nothing and so need no key.
    pub fn open_owner(&self) -> Option<Owner> {
        [Owner::AN_MOTORS, Owner::HCS101].into_iter().find(|owner| Some(owner.name().as_str()) == self.key)
    }

    /// Whether a receiver has to be taught each new one, because its code changes.
    pub const fn is_rolling(&self) -> bool {
        matches!(self.begins, Begins::Remote { .. })
    }

    /// Numbers that no other remote has, as far as chance goes.
    pub fn roll(&self, codes: &dyn Codes, random: &dyn Random) -> Result<Numbers, NoneLeft> {
        Ok(match self.begins {
            Begins::Code(dice, _) => {
                let key = dice.roll(random)?;
                Numbers { first: self.whole(codes, key).map_or(key, |code| code.key()), ..Numbers::default() }
            }
            Begins::Remote { serial, button, counter, seed } => {
                let seed = match seed {
                    Some(bits) => Dice::Bits { chance: bits.into(), always: 0 }.roll(random)? as u32,
                    None => 0,
                };
                Numbers { first: serial.roll(random)?, button, counter, seed }
            }
        })
    }

    /// The numbers that a person can type, with how many hexadecimal digits each has.
    pub const fn parts(&self) -> &'static [(Part, usize)] {
        /// A code by how many digits it has.
        static CODES: [[(Part, usize); 1]; 17] = {
            let mut codes = [[(Part::Code, 0)]; 17];
            let mut count = 1;
            while count < codes.len() {
                codes[count] = [(Part::Code, count)];
                count += 1;
            }
            codes
        };
        const SEEDED: &[(Part, usize)] = &[(Part::Serial, 7), (Part::Button, 1), (Part::Counter, 4), (Part::Seed, 8)];
        const SLH: &[(Part, usize)] = &[(Part::Serial, 7), (Part::Button, 1), (Part::Counter, 5), (Part::Seed, 8)];
        const ALUTECH: &[(Part, usize)] = &[(Part::Serial, 8), (Part::Button, 2), (Part::Counter, 4)];
        const SOMFY: &[(Part, usize)] = &[(Part::Serial, 6), (Part::Button, 1), (Part::Counter, 4)];
        const SECURITY_2: &[(Part, usize)] = &[(Part::Serial, 8), (Part::Button, 2), (Part::Counter, 7)];
        match self.begins {
            Begins::Code(..) if self.bits > 64 => &CODES[16],
            Begins::Code(..) => &CODES[self.bits.div_ceil(4) as usize],
            Begins::Remote { seed, .. } => match self.protocol {
                Protocol::FaacSlh => SLH,
                Protocol::AlutechAt4n => ALUTECH,
                Protocol::SomfyTelis => SOMFY,
                Protocol::CameAtomo | Protocol::PhoenixV2 => &[(Part::Serial, 8), (Part::Counter, 4)],
                Protocol::SecurityPlus2 => SECURITY_2,
                Protocol::SecurityPlus1 => &[(Part::Serial, 7)],
                _ if seed.is_some() => SEEDED,
                _ => SEEDED.split_at(3).0,
            },
        }
    }

    /// The same with the numbers that a program chose. None when this kind does not have one of them, or cannot have that.
    pub fn given(&self, mut numbers: Numbers, given: &Given) -> Option<Numbers> {
        let parts = self.parts();
        for part in [Part::Code, Part::Serial, Part::Button, Part::Counter, Part::Seed] {
            let Some(value) = given.of(part) else { continue };
            let (_, digits) = parts.iter().find(|(has, _)| *has == part)?;
            // A shift by all of the bits is none.
            if value.checked_shr(4 * *digits as u32).unwrap_or(0) != 0 {
                return None;
            }
            numbers = self.with(numbers, part, value)?;
        }
        Some(numbers)
    }

    /// As a program gets it.
    const fn told(&self) -> SubghzKind<'static> {
        SubghzKind {
            kind: self.kind,
            frequency: self.frequency,
            modulation: match Modulation::KEYS.get(self.modulation as usize) {
                Some(key) => key,
                None => "",
            },
            bits: self.bits as u32,
            is_rolling: self.is_rolling(),
            code_digits: self.digits(Part::Code),
            serial_digits: self.digits(Part::Serial),
            button_digits: self.digits(Part::Button),
            counter_digits: self.digits(Part::Counter),
            seed_digits: self.digits(Part::Seed),
        }
    }

    /// How many digits this number has. Zero when this kind does not have it.
    const fn digits(&self, part: Part) -> u32 {
        let parts = self.parts();
        let mut at = 0;
        while at < parts.len() {
            if parts[at].0 as u8 == part as u8 {
                return parts[at].1 as u32;
            }
            at += 1;
        }
        0
    }

    /// The same numbers with this one in them. None when no remote of this kind can have it. What follows from the others,
    /// such as a checksum, is for
    /// [`Recipe::checked`].
    pub fn with(&self, numbers: Numbers, part: Part, value: u64) -> Option<Numbers> {
        let small = || u32::try_from(value).ok();
        Some(match part {
            // Its receiver knows a code by these bits, as nothing else says where one starts.
            Part::Code
                if self.protocol == Protocol::ReversRb2 && value & 0x80FF_0000_0000_03FF != 0x80FF << 48 | 0x200 =>
            {
                return None;
            }
            Part::Code if value.checked_shr(self.bits.into()).unwrap_or(0) != 0 => return None,
            Part::Code => Numbers { first: value, ..numbers },
            Part::Serial => {
                let first = match self.protocol {
                    Protocol::PhoenixV2 => value & !0xF,
                    Protocol::SecurityPlus1 if value > SECURITY_1 => return None,
                    _ => value,
                };
                Numbers { first, ..numbers }
            }
            // With all of its buttons down such a remote only says its seed, and nobody could tell its counter from the file.
            Part::Button if value == 0xF && matches!(self.key, Some("Aprimatic" | "BFT" | "Dea_Mio")) => return None,
            Part::Button => Numbers { button: u8::try_from(value).ok()?, ..numbers },
            Part::Counter => {
                let counter = small()?;
                // It has one byte, and sends it twice.
                let counter = if self.key == Some("AN-Motors") { (counter & 0xFF) * 0x0101 } else { counter };
                Numbers { counter, ..numbers }
            }
            Part::Seed => Numbers { seed: small()?, ..numbers },
        })
    }

    /// The same with what follows from the others, such as a checksum. None when no remote of this kind has such numbers.
    pub fn checked(&self, codes: &dyn Codes, numbers: Numbers) -> Option<Numbers> {
        Some(match self.begins {
            Begins::Code(..) => Numbers { first: self.whole(codes, numbers.first)?.key(), ..numbers },
            Begins::Remote { .. } => numbers,
        })
    }

    /// The code that never changes, with the checksum that some of them have.
    fn whole(&self, codes: &dyn Codes, key: u64) -> Option<Code> {
        let code = Code::new(self.protocol, self.bits, key)?;
        codes.with_remote(&code, &codes.remote(&code, &Secret::None)?, &Secret::None).ok()
    }

    /// The remote with these numbers. The secret is the one of its maker.
    pub fn code(&self, codes: &dyn Codes, numbers: &Numbers, secret: &Secret) -> Result<Code, Refused> {
        match self.begins {
            Begins::Code(_, pace) => {
                let code = self.whole(codes, numbers.first).ok_or(Refused::CannotBeSent)?;
                Ok(pace.map_or(code, |pace| code.with(Extra::Pace(pace))))
            }
            Begins::Remote { seed, .. } => {
                let Numbers { first: serial, button, counter, .. } = *numbers;
                let remote = Remote { serial, button, counter: Some(counter) };
                let seed = seed.map(|_| numbers.seed);
                codes.create(&New { protocol: self.protocol, bits: self.bits, remote, seed }, secret)
            }
        }
    }
}
