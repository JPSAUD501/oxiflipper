// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_nfc::blocks::Ats;

use crate::calypso::{self, Calypso, Network};
use crate::desfire::clipper::Clipper;
use crate::desfire::itso::Itso;
use crate::desfire::myki::Myki;
use crate::desfire::nol::Nol;
use crate::desfire::opal::Opal;
use crate::desfire::systems::{System, systems};
use crate::felica::arcade::Arcade;
use crate::felica::japan::JapanTransit;
use crate::felica::octopus::Octopus;
use crate::st25tb::intertic::Intertic;
use crate::st25tb::mykey::MyKey;
use crate::type4::tmobilitat::TMobilitat;
use crate::type4::tmoney;
use crate::ultralight::all_in_one::AllInOne;
use crate::ultralight::sonicare::Sonicare;
use crate::ultralight::trt::Trt;
use crate::ultralight::ventra::Ventra;

/// What was read of a card, by its family.
#[derive(Clone, Copy, Debug)]
pub enum Memory<'a> {
    Ultralight(&'a oxiflipper_ultralight::Card),
    Desfire(&'a oxiflipper_desfire::Memory<'a>),
    Felica(&'a oxiflipper_felica::Card),
    St25tb(&'a oxiflipper_st25tb::Memory),
    Calypso(&'a calypso::Memory),
    /// Any other card of ISO14443-4, by how it introduces itself.
    Type4(&'a Ats),
}

/// A card that somebody knows, with what it says.
#[derive(Clone, Copy, Debug)]
pub enum Known<'a> {
    AllInOne(AllInOne),
    Sonicare(Sonicare),
    Trt(Trt),
    Ventra(Ventra),
    Clipper(Clipper<'a>),
    Itso(Itso),
    Myki(Myki),
    Nol(Nol),
    Opal(Opal),
    /// A DESFire of which only the system is known, because it wants a key for the rest.
    System(&'static System),
    Arcade(Arcade),
    Japan(JapanTransit<'a>),
    Octopus(Octopus),
    Intertic(Intertic),
    MyKey(MyKey<'a>),
    Calypso(Calypso<'a>),
    TMobilitat(TMobilitat),
    /// It says its balance to a [`Reading`](tmoney::Reading).
    TMoney,
}

impl<'a> Known<'a> {
    /// None is a card that nobody here knows. What a bank card says is in `oxiflipper-emv`. Whoever only has cards of one
    /// kind asks for that one, and gets nothing of the others.
    pub fn new(memory: Memory<'a>) -> Option<Self> {
        match memory {
            Memory::Ultralight(card) => Self::of_ultralight(card),
            Memory::Desfire(memory) => Self::of_desfire(memory),
            Memory::Felica(card) => Self::of_felica(card),
            Memory::St25tb(memory) => Self::of_st25tb(memory),
            Memory::Calypso(memory) => Self::of_calypso(memory),
            Memory::Type4(ats) => Self::of_type_4(ats),
        }
    }

    pub fn of_ultralight(card: &'a oxiflipper_ultralight::Card) -> Option<Self> {
        None.or_else(|| Ventra::new(card).map(Self::Ventra))
            .or_else(|| AllInOne::new(card).map(Self::AllInOne))
            .or_else(|| Sonicare::new(card).map(Self::Sonicare))
            .or_else(|| Trt::new(card).map(Self::Trt))
    }

    pub fn of_desfire(memory: &'a oxiflipper_desfire::Memory<'a>) -> Option<Self> {
        None.or_else(|| Clipper::new(memory).map(Self::Clipper))
            .or_else(|| Itso::new(memory).map(Self::Itso))
            .or_else(|| Myki::new(memory).map(Self::Myki))
            .or_else(|| Nol::new(memory).map(Self::Nol))
            .or_else(|| Opal::new(memory).map(Self::Opal))
            .or_else(|| systems(memory).next().map(Self::System))
    }

    pub fn of_felica(card: &'a oxiflipper_felica::Card) -> Option<Self> {
        None.or_else(|| Arcade::new(card).map(Self::Arcade))
            .or_else(|| JapanTransit::new(card).map(Self::Japan))
            .or_else(|| Octopus::new(card).map(Self::Octopus))
    }

    pub fn of_st25tb(memory: &'a oxiflipper_st25tb::Memory) -> Option<Self> {
        None.or_else(|| MyKey::new(memory).map(Self::MyKey)).or_else(|| Intertic::new(memory).map(Self::Intertic))
    }

    pub fn of_calypso(memory: &'a calypso::Memory) -> Option<Self> {
        Calypso::new(memory).map(Self::Calypso)
    }

    pub fn of_type_4(ats: &'a Ats) -> Option<Self> {
        None.or_else(|| TMobilitat::new(ats).map(Self::TMobilitat))
            .or_else(|| tmoney::is_likely(ats).then_some(Self::TMoney))
    }

    /// What people call it. Some have no such name: the cards that are the same for many cities, and the unknown networks
    /// of Calypso.
    pub fn name(&self) -> Option<&'static str> {
        Some(match self {
            Self::AllInOne(_) => "All-In-One",
            Self::Sonicare(_) => "Philips Sonicare",
            Self::Trt(_) => "TRT",
            Self::Ventra(_) => "Ventra",
            Self::Clipper(_) => "Clipper",
            Self::Itso(_) => "ITSO",
            Self::Myki(_) => "myki",
            Self::Nol(_) => "nol",
            Self::Opal(_) => "Opal",
            Self::System(system) => system.name,
            Self::Arcade(arcade) => arcade.maker.name(),
            Self::Japan(_) => return None,
            Self::Octopus(_) => "Octopus",
            Self::Intertic(ticket) => ticket.city?.network,
            Self::MyKey(_) => "MyKey",
            Self::Calypso(card) => return card.network().name(),
            Self::TMobilitat(_) => "T-mobilitat",
            Self::TMoney => "T-money",
        })
    }
}

impl Calypso<'_> {
    pub fn network(&self) -> Network {
        match self {
            Self::Navigo(_) => Network::Navigo,
            Self::Opus(_) => Network::Opus,
            Self::RavKav(_) => Network::RavKav,
            Self::Other(network) => *network,
        }
    }
}
