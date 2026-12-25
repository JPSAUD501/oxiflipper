// SPDX-License-Identifier: GPL-3.0-only

//! Suica, PASMO, ICOCA and the other cards for trains and shops in Japan, which all have the same history.
//!
//! Torron read it for Metroflip's `suica.c`, and the names of its codes are from there. What the lines are called is in
//! [`Railway`], and the stations are [on the card](crate::lists).

use oxiflipper_felica::Card;

use crate::{Currency, Date, Money, Time};

mod file;

pub use super::railways::{Company, Railway};
pub use file::{Loading, Log};

pub const SYSTEM: u16 = 0x0003;
/// The last 20 times that the balance changed. This is all that is shown.
pub const HISTORY: u16 = 0x090F;
/// The last times that the card was held up to a gate. Metroflip only gives it a name.
pub const TAPS: u16 = 0x108F;

#[derive(Clone, Copy, Debug)]
pub struct JapanTransit<'a> {
    card: &'a Card,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub kind: Kind,
    pub machine: Machine,
    pub process: Process,
    pub date: Option<Date>,
    pub balance: Money,
    /// Against the entry before. The oldest one that the card still has does not say it.
    pub change: Option<Money>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// The first of all.
    Issued,
    /// Where it was, if a machine at a station did it.
    TopUp(Option<Station>),
    /// It has no end when only one end counts, as for a ticket from a machine.
    Train {
        from: Station,
        to: Option<Station>,
    },
    Bus {
        line: u16,
        stop: u16,
    },
    /// Somewhere that sells things, or a taxi.
    Shop {
        is_vending_machine: bool,
        time: Option<Time>,
        shop: u16,
    },
    /// Nothing is known but the codes.
    Other,
}

/// A station by its numbers. [`Lookup::station_of_japan`](crate::lists::Lookup::station_of_japan) finds its name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Station {
    /// 0 is around Tokyo and for all of JR, and 2 is around Osaka.
    pub area: u8,
    pub line: u8,
    pub station: u8,
}

codes! {
    /// What the card was held up to.
    Machine: u8 {
        FareAdjustment = 0x03,
        Portable = 0x04,
        Bus = 0x05,
        CardVendingMachine = 0x07,
        TicketVendingMachine = 0x08,
        QuickTopUp = 0x09,
        SecondCardVendingMachine = 0x12,
        TicketMachine = 0x13,
        PasmoIssuing = 0x14,
        CommuterPassVendingMachine = 0x15,
        Gate = 0x16,
        SimpleGate = 0x17,
        StationEquipment = 0x18,
        /// The travel office of JR.
        GreenWindow = 0x19,
        TicketOffice = 0x1A,
        MobilePhone = 0x1B,
        ConnectionAdjustment = 0x1C,
        TransferAdjustment = 0x1D,
        KansaiDeposit = 0x1F,
        MeitetsuWindow = 0x20,
        Checkout = 0x21,
        KotodenGate = 0x22,
        InCarSupplement = 0x24,
        SetamaruVendingMachine = 0x34,
        SetamaruInCar = 0x35,
        InCar = 0x36,
        ViewAltteBank = 0x46,
        SecondViewAltteBank = 0x48,
        PointOfSale = 0xC7,
        VendingMachine = 0xC8,
    }
}

codes! {
    /// What was done with the money.
    Process: u8 {
        Gate = 0x01,
        TopUp = 0x02,
        TicketPurchase = 0x03,
        TicketSettlement = 0x04,
        FareAdjustment = 0x05,
        ExitAtWindow = 0x06,
        Issue = 0x07,
        DeductionAtWindow = 0x08,
        /// A bus of PiTaPa with one price for all.
        FlatBus = 0x0D,
        /// A bus of IruCa.
        Bus = 0x0F,
        Reissue = 0x11,
        ExitPayment = 0x13,
        AutomaticTopUp = 0x14,
        TopUpOnBus = 0x1F,
        SpecialBusTicket = 0x23,
        Purchase = 0x46,
        BonusTopUp = 0x48,
        TopUpAtRegister = 0x49,
        CanceledPurchase = 0x4A,
        EntryAndPurchase = 0x4B,
        PaymentToOthers = 0x84,
        AdmissionByOthers = 0x85,
        PurchaseWithSomeCash = 0xC6,
        EntryAndPurchaseWithSomeCash = 0xCB,
    }
}

impl<'a> JapanTransit<'a> {
    pub fn new(card: &'a Card) -> Option<Self> {
        card.systems().any(|system| system.code == SYSTEM).then_some(Self { card })
    }

    /// With the last one first.
    pub fn history(&self) -> impl Iterator<Item = Entry> + use<'a> {
        let systems = self.card.systems().filter(|system| system.code == SYSTEM);
        entries(
            systems.flat_map(|system| system.blocks()).filter(|block| block.service == HISTORY).map(|block| block.data),
        )
    }
}

/// Each block with the one after it, which is the entry before.
fn entries<'a>(blocks: impl Iterator<Item = &'a [u8; 16]>) -> impl Iterator<Item = Entry> {
    let mut blocks = blocks.peekable();
    core::iter::from_fn(move || blocks.next().map(|block| Entry::new(block, blocks.peek().copied())))
}

impl Entry {
    fn new(bytes: &[u8; 16], before: Option<&[u8; 16]>) -> Self {
        let balance = |bytes: &[u8; 16]| i32::from(u16::from_le_bytes([bytes[10], bytes[11]]));
        let date = u16::from_be_bytes([bytes[4], bytes[5]]);
        Self {
            kind: Kind::of(bytes),
            machine: Machine::of(bytes[0]),
            process: Process::of(bytes[1]),
            date: Date::new(2000 + (date >> 9), (date >> 5) as u8 & 0x0F, date as u8 & 0x1F),
            balance: Currency::Yen.of(balance(bytes)),
            change: before.map(|before| Currency::Yen.of(balance(bytes) - balance(before))),
        }
    }
}

/// The byte that says that a train ride has no end.
const NO_EXIT: u8 = 0x01;

impl Kind {
    fn of(bytes: &[u8; 16]) -> Self {
        let first = u16::from_be_bytes([bytes[6], bytes[7]]);
        let second = u16::from_be_bytes([bytes[8], bytes[9]]);
        let areas = bytes[15];
        let from = Station { area: areas >> 6, line: bytes[6], station: bytes[7] };
        let to = Station { area: areas >> 4 & 3, line: bytes[8], station: bytes[9] };
        let is_at_station = (0x03..=0x36).contains(&bytes[0]);
        match (Process::of(bytes[1]), Machine::of(bytes[0])) {
            (Process::Issue, _) => Self::Issued,
            (Process::TopUp, _) => Self::TopUp(is_at_station.then_some(from)),
            (_, Machine::Bus) => Self::Bus { line: first, stop: second },
            (_, machine @ (Machine::PointOfSale | Machine::VendingMachine)) => Self::Shop {
                is_vending_machine: machine == Machine::VendingMachine,
                time: Time::new((first >> 11) as u8, (first >> 5) as u8 & 0x3F, 0),
                shop: second,
            },
            _ if is_at_station => Self::Train { from, to: (bytes[14] != NO_EXIT).then_some(to) },
            _ => Self::Other,
        }
    }
}
