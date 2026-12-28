// SPDX-License-Identifier: GPL-3.0-only

use core::future::poll_fn;
use core::task::{Context, Poll};
use oxiflipper_stays::Stays;

use oxiflipper_design::Text;
use oxiflipper_storage::Stamp;

use crate::Permit;

/// The device as a whole, and the card as a whole: what they are, and what can be done to all of them at once. A file is
/// for [`Card`](crate::Card).
///
/// It does one thing at a time. A work uses it through [`Whole`].
pub trait Machine {
    fn chip(&self) -> Chip;

    /// Asks, and gives the answer when it is there. Until then it is called again with the same question, and says how
    /// far it is: what is done, and of how much.
    fn poll_do(
        &self,
        cx: &mut Context<'_>,
        what: &Deed,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Poll<Result<Told, Trouble>>;

    /// Nobody waits for the answer any more. What it was at ends where it leaves nothing by halves, and a file that it
    /// made for itself is gone. A [`Deed::Erase`] goes on to its end.
    fn give_up(&self);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deed {
    /// [`Told::Facts`].
    Facts,
    /// [`Told::Power`].
    Power,
    /// [`Told::Card`].
    Card,
    /// The time goes on from this one.
    SetDate(Stamp),
    /// Closes what is open on the card and lets go of it, so that the person can take it out: [`Told::Card`].
    Release,
    /// The same card again: [`Told::Card`].
    TakeBack,
    /// Writes a file of its own on the card and reads it, block by block: [`Told::Speeds`].
    Measure,
    /// The device is gone before there is an answer. What cannot stop halfway ends first.
    Restart(Start),
    /// Restarts into the updater, with the package that the file `.fupdate` on the card names.
    Install,
    Erase(Erase),
}

/// What cannot be taken back.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Erase {
    /// Formats this card and no other. One that cannot be read has no serial number. [`Told::Card`] is what it is after
    /// that.
    Card { serial: Option<u32> },
    /// The settings, the passcode, the pairings, the record and what is kept with the date. The keys of the factory, the
    /// one-time memory and the option bytes stay. The device restarts.
    Settings,
    /// The same, and all that is on the card. The device restarts, and says then how it went.
    Everything,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Start {
    Again,
    /// ST's bootloader, where a computer can put another firmware on it.
    Recovery,
    /// Our recovery, which can install what is on the card too.
    OwnRecovery,
}

/// What the chip under the firmware says about itself, only to compare a package with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Chip {
    /// The model that is in its one-time memory, or 0 for a device without one.
    pub target: u32,
    /// The number after the last page of the flash that is ours.
    pub end: u8,
    pub options: [u8; 128],
    /// Which radio stack the second core says that it has: major, minor, sub, branch, release, and which of the stacks
    /// it is. None while it did not say.
    pub radio: Option<[u8; 6]>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the facts in")]
pub enum Told {
    Done,
    Facts(Facts),
    /// None while the gauge does not answer.
    Power(Option<Power>),
    Card(CardIs),
    Speeds(Speeds),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Trouble {
    NoCard,
    /// The card is another one than was meant.
    OtherCard,
    /// Something else writes to the card.
    InUse,
    /// The card has no room.
    Full,
    /// The card only lets itself be read.
    Locked,
    Failed,
}

/// What does not change while the device is on, but for the memory.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct Facts {
    /// The one it was made with.
    pub name: Text<8>,
    /// When this firmware was made.
    pub made: Stamp,
    /// "8188af5 main".
    pub commit: Text<32>,
    pub api: Text<8>,
    pub radio: Text<16>,
    pub hardware: Text<16>,
    pub region: Text<4>,
    pub case: Case,
    pub serial: Text<16>,
    /// Free in the memory where the settings are. None when it cannot be read.
    pub own_free_kilobytes: Option<u32>,
    pub apps_free_kilobytes: u32,
}

/// The color that it was made with.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Case {
    Unknown,
    Black,
    White,
    Clear,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Power {
    pub percent: u8,
    pub state: Charging,
    /// What goes in, or out when it is under zero.
    pub milliamps: i16,
    pub millivolts: u16,
    /// What the cable gives, while one is in.
    pub charger: Option<Charger>,
    /// Tenths of a degree Celsius.
    pub temperature: i16,
    /// How much it can still hold of what it held when it was new, in percent.
    pub health: u8,
    /// Seconds since the device started.
    pub on_for: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Charging {
    InUse,
    Charging,
    Full,
    /// The person wants no more in it than this.
    Held,
    /// It is too low to be measured, and rests until it is not.
    Resting,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Charger {
    pub millivolts: u16,
    /// 0 when it does not charge.
    pub milliamps: u16,
}

#[derive(Clone, PartialEq, Eq, Debug, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put what the card says in")]
pub enum CardIs {
    None,
    /// It just came.
    Starting,
    /// It is there, and nothing here can read it.
    NotRead,
    /// The person may take it out. The card has no power but that of pin 9, so to take it back turns the pin off for a
    /// moment, unless something there [needs](crate::Power::needs_low_rail) it.
    Released {
        is_power_needed: bool,
    },
    InUse(CardFacts),
}

/// What a card says that it is.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct CardFacts {
    pub name: Text<32>,
    /// "FAT32".
    pub format: Text<8>,
    pub kilobytes: u64,
    pub free_kilobytes: u64,
    pub maker: Text<16>,
    pub product: Text<8>,
    pub revision: (u8, u8),
    pub serial: u32,
    pub month: u8,
    pub year: u16,
    /// Its register says that nothing may be written on it.
    pub is_locked: bool,
}

/// What [`Deed::Measure`] counts, for each size of a block.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Speeds(pub [Speed; Speeds::BLOCKS.len()]);

impl Speeds {
    /// In bytes. As in Momentum.
    pub const BLOCKS: [u16; 6] = [1, 8, 32, 256, 512, 1024];
}

/// In bytes each second.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Speed {
    pub written: u32,
    pub read: u32,
}

/// The side of [`Machine`] that a work sees.
pub struct Whole<'a>(&'a dyn Machine);

impl<'a> Whole<'a> {
    pub const fn new(machine: &'a dyn Machine) -> Self {
        Self(machine)
    }

    /// What reads, and what can be done again.
    pub async fn ask(&self, what: Ask, progress: &mut dyn FnMut(u32, u32)) -> Result<Told, Trouble> {
        let what = match what {
            Ask::Facts => Deed::Facts,
            Ask::Power => Deed::Power,
            Ask::Card => Deed::Card,
            Ask::SetDate(stamp) => Deed::SetDate(stamp),
            Ask::Release => Deed::Release,
            Ask::TakeBack => Deed::TakeBack,
            Ask::Measure => Deed::Measure,
            Ask::Restart(start) => Deed::Restart(start),
        };
        self.wait_for(what, progress).await
    }

    /// Nothing is erased without the yes of the person.
    pub async fn erase(
        &self,
        _permit: &impl Permit,
        what: Erase,
        progress: &mut dyn FnMut(u32, u32),
    ) -> Result<Told, Trouble> {
        self.wait_for(Deed::Erase(what), progress).await
    }

    /// Nobody gets another firmware without having asked for it.
    pub async fn install(&self, _permit: &(impl Permit + ?Sized)) -> Result<Told, Trouble> {
        self.wait_for(Deed::Install, &mut |_, _| {}).await
    }

    async fn wait_for(&self, what: Deed, progress: &mut dyn FnMut(u32, u32)) -> Result<Told, Trouble> {
        let mut asked = Asked { machine: self.0, is_over: false };
        let told = poll_fn(|cx| self.0.poll_do(cx, &what, progress)).await;
        asked.is_over = true;
        told
    }
}

/// All of [`Deed`] that needs no yes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ask {
    Facts,
    Power,
    Card,
    SetDate(Stamp),
    Release,
    TakeBack,
    Measure,
    Restart(Start),
}

/// Whoever drops this halfway does not want the answer.
struct Asked<'a> {
    machine: &'a dyn Machine,
    is_over: bool,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        if !self.is_over {
            self.machine.give_up();
        }
    }
}
