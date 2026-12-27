// SPDX-License-Identifier: GPL-3.0-only

//! What the memory of a card says to a person: the money on it and its last trips, the link of a tag, or the dates of a
//! bank card. This is the one place for such facts. Whoever learns to read another card adds it to [`each`], and every
//! screen and every program has it then.
//!
//! The facts come one after the other and nobody keeps them all, because a card can have more than there is room for. The
//! name of a station or of a bank is in a list on the SD card, so such a fact comes with what has to be looked up.

use core::fmt;

use oxiflipper_design::{Line, Text};
use oxiflipper_felica::{Kind, LiteBlock};
use oxiflipper_known_cards::{
    Date, Known as Card, Moment, Time,
    calypso::{Calypso, Network, navigo, opus, ravkav},
    desfire::{clipper, opal, systems::systems},
    felica::japan,
    lists::{List, Lookup},
    st25tb::{intertic, mykey::MyKey},
    ultralight::{all_in_one, sonicare, ventra},
};
use oxiflipper_ndef::{Area, Field, LinkKind, Meaning, Record};
use oxiflipper_type4::Tag;
use oxiflipper_ui::{Both, Language, Stays};

use crate::{
    card::Lacks,
    facts::{Fact, Style, Value, What, Word},
    held::Dump,
    part::{Cards, Family, takes},
    said::lacks,
};

/// The part of a card that a fact is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum About {
    Card,
    /// A ticket or a pass, by its place, and so is the other one.
    Ticket(u8),
    /// A trip, a payment, or whatever else changed the card.
    Use(u8),
}

/// One fact, as the memory has it.
pub(crate) struct Said {
    pub about: About,
    /// Whether it is one of those that a person sees before asking for all.
    pub is_first: bool,
    pub fact: Fact,
    /// What the value is called, when a list has it. Until then the value is a number.
    pub find: Option<Lookup>,
}

/// What people call a card.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub enum Called {
    /// By its own name, which is the same in every language.
    Own(Text<48>),
    /// Of one that never says of which network it is.
    JapanTransit,
    TransitTicket,
    TransitCard,
}

impl Called {
    pub fn of(&self, language: Language) -> &str {
        let words = match self {
            Self::Own(name) => return name.as_str(),
            Self::JapanTransit => Both("Japan transit", "Transporte Japão"),
            Self::TransitTicket => Both("Transit ticket", "Bilhete"),
            Self::TransitCard => Both("Transit card", "Cartão transporte"),
        };
        words.of(language)
    }
}

/// The name of a card and its first facts. The rest is in its memory.
#[derive(Clone, PartialEq, Eq, Default, Debug, Stays)]
pub struct Known {
    /// None for a card that is only its kind and its number.
    pub name: Option<Called>,
    /// What a person looks for, as it is written: "Clipper USD 12.50". None as well when it has no name.
    title: Option<Line>,
    facts: [Option<Fact>; Self::MOST],
    /// Who made the chip, when that is somebody whom only the list knows.
    pub maker: Option<Text<48>>,
    /// The lists that the SD card should have and has not.
    pub missing: Missing,
    /// Whether it says more than its first facts.
    pub has_more: bool,
    pub has_tickets: bool,
    pub has_uses: bool,
}

/// No card needs more of them than these.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Missing([Option<List>; 3]);

impl Missing {
    pub fn add(&mut self, list: List) {
        if !self.has(list)
            && let Some(place) = self.0.iter_mut().find(|place| place.is_none())
        {
            *place = Some(list);
        }
    }

    pub fn has(&self, list: List) -> bool {
        self.0.contains(&Some(list))
    }

    pub fn is_empty(&self) -> bool {
        self.0[0].is_none()
    }

    pub fn paths(&self) -> impl Iterator<Item = &'static str> {
        self.0.into_iter().flatten().map(List::path)
    }
}

/// The names of the files: "aid.nfc, country_code.nfc".
impl fmt::Display for Missing {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, path) in self.paths().enumerate() {
            let name = path.rsplit_once('/').map_or(path, |(_, name)| name);
            write!(out, "{}{name}", if at > 0 { ", " } else { "" })?;
        }
        Ok(())
    }
}

impl Known {
    /// As many as a page about the card has room for, next to what every card says.
    pub const MOST: usize = 6;

    pub fn of(name: Option<Called>) -> Self {
        Self { name, ..Self::default() }
    }

    /// Takes one more, or says that there is more.
    pub fn push(&mut self, fact: Fact) {
        match self.facts.iter_mut().find(|place| place.is_none()) {
            Some(place) => *place = Some(fact),
            None => self.has_more = true,
        }
    }

    pub fn facts(&self) -> impl Iterator<Item = &Fact> {
        self.facts.iter().flatten()
    }

    pub fn title(&self) -> Option<&Line> {
        self.title.as_ref()
    }

    /// Writes the title when the facts are there. What writes a fact is then only in the parts that know cards.
    pub fn write_title(&mut self, style: Style) {
        self.title = self.name.as_ref().map(|name| {
            let name = name.of(style.language);
            match self.left(style) {
                Some(left) => Line::from_format(format_args!("{name} {}", left.as_str())),
                None => Line::of(name),
            }
        });
    }

    /// The money and the trips that are left: "USD 12.50". Nothing else is ever here, because this is also on the screens
    /// that others see.
    pub fn left(&self, style: Style) -> Option<Text<24>> {
        self.facts().find_map(|Fact { what, value }| match (what, value, style.language) {
            (What::Balance, value, _) => Some(Text::from_format(format_args!("{}", value.say(style)))),
            (What::TripsLeft, Value::Count(1), Language::English) => Some(Text::of("1 trip")),
            (What::TripsLeft, Value::Count(1), Language::Portuguese) => Some(Text::of("1 viagem")),
            (What::TripsLeft, value, Language::English) => {
                Some(Text::from_format(format_args!("{} trips", value.say(style))))
            }
            (What::TripsLeft, value, Language::Portuguese) => {
                Some(Text::from_format(format_args!("{} viagens", value.say(style))))
            }
            _ => None,
        })
    }
}

fn name_of(card: &Card<'_>) -> Called {
    match (card.name(), card) {
        (Some(name), _) => Called::Own(Text::of(name)),
        (None, Card::Japan(_)) => Called::JapanTransit,
        (None, Card::Intertic(_)) => Called::TransitTicket,
        (None, _) => Called::TransitCard,
    }
}

/// Does something with the card, when somebody knows it.
fn look<C: Cards, T>(dump: &mut Dump, then: impl FnOnce(&Card<'_>) -> T) -> Option<T> {
    let card = match dump {
        Dump::Ultralight(card) if const { takes::<C>(Family::Ultralight) } => Card::of_ultralight(card),
        Dump::Desfire { used, memory, .. } if const { takes::<C>(Family::Desfire) } => {
            let memory = oxiflipper_desfire::Memory::kept(memory, *used);
            return Card::of_desfire(&memory).map(|card| then(&card));
        }
        Dump::Felica(card) if const { takes::<C>(Family::Felica) } => Card::of_felica(card),
        Dump::St25tb(card) if const { takes::<C>(Family::St25tb) } => Card::of_st25tb(card),
        Dump::Calypso { memory, .. } if const { takes::<C>(Family::Blocks) } => Card::of_calypso(memory),
        Dump::Blocks(card) if const { takes::<C>(Family::Blocks) } => Card::of_type_4(&card.ats),
        Dump::TMoney { .. } if const { takes::<C>(Family::Blocks) } => Some(Card::TMoney),
        _ => None,
    };
    card.map(|card| then(&card))
}

/// What people call the card in hand, and None when nobody knows it.
pub(crate) fn name<C: Cards>(dump: &mut Dump) -> Option<Called> {
    look::<C, _>(dump, name_of)
}

/// Every fact, with those of one ticket or one use next to each other. The first fact of such a one is what it is called.
pub(crate) fn each<C: Cards>(dump: &mut Dump, now: Moment, give: &mut dyn FnMut(Said)) {
    let mut teller = Teller { about: About::Card, give };
    match lacks::<C>(dump) {
        Lacks::Nothing => {}
        Lacks::Room => teller.first(What::Rest, Some(Word::NoRoom)),
        Lacks::Rest => teller.first(What::Rest, Some(Word::NotRead)),
    }
    let is_known = look::<C, _>(dump, |card| teller.card::<C>(card, now)).is_some();
    match dump {
        // More than one can have the number of the application, and only the person knows which one theirs is.
        Dump::Desfire { used, memory, .. } if const { takes::<C>(Family::Desfire) } => {
            let memory = oxiflipper_desfire::Memory::kept(memory, *used);
            if let Some(Card::System(system)) = Card::of_desfire(&memory) {
                for other in systems(&memory).filter(|other| *other != system) {
                    teller.more(What::OrElse, Some(other.name));
                }
            }
        }
        Dump::TMoney { balance, .. } if const { takes::<C>(Family::Blocks) } => {
            teller.first(What::Balance, Some(*balance))
        }
        Dump::Bank { data, .. } if const { takes::<C>(Family::Bank) } => teller.bank(data),
        Dump::Ultralight(card) if const { takes::<C>(Family::Ultralight) } => {
            let pages = |at: usize| card.page((at / 4) as u16).map(|page| page[at % 4]);
            teller.records(Area::type_2(&pages), !is_known);
        }
        Dump::Type4 { rest, memory } if const { takes::<C>(Family::Type4) } => {
            let tag = Tag::with(memory, rest.clone());
            let message = tag.message();
            let bytes = |at: usize| message.get(at).copied();
            teller.records(Some(Area::type_4(&bytes, message.len())), !is_known);
        }
        Dump::V { card, .. } if const { takes::<C>(Family::V) } => {
            let size = usize::from(card.size()).max(1);
            let blocks = |at: usize| {
                let block = card.block((at / size) as u16).filter(|block| block.is_read)?;
                block.data.get(at % size).copied()
            };
            teller.records(Area::type_5(&blocks), !is_known);
        }
        Dump::Felica(card) if const { takes::<C>(Family::Felica) } && card.kind() == Kind::Lite => {
            let blocks = |at: usize| {
                let block = LiteBlock::at(at / 16).filter(|block| matches!(block, LiteBlock::Pad(_)))?;
                card.block(block)?.data.get(at % 16).copied()
            };
            teller.records(Area::type_3(&blocks), !is_known);
        }
        _ => {}
    }
}

struct Teller<'a> {
    about: About,
    give: &'a mut dyn FnMut(Said),
}

impl Teller<'_> {
    fn tell(&mut self, is_first: bool, what: What, value: Option<impl Into<Value>>, find: Option<Lookup>) {
        if let Some(value) = value {
            (self.give)(Said { about: self.about, is_first, fact: Fact { what, value: value.into() }, find });
        }
    }

    fn first(&mut self, what: What, value: Option<impl Into<Value>>) {
        self.tell(true, what, value, None);
    }

    fn more(&mut self, what: What, value: Option<impl Into<Value>>) {
        self.tell(false, what, value, None);
    }

    /// Only when it is so. That it is not says nothing to anybody.
    fn mark(&mut self, is_first: bool, what: What, is_so: bool) {
        self.tell(is_first, what, is_so.then_some(Word::Yes), None);
    }

    /// The name of a code, and the code itself when nobody has a name for it.
    fn named(&mut self, what: What, name: Option<&str>, code: Option<impl Into<Value>>) {
        match name {
            Some(name) => self.more(what, Some(name)),
            None => self.more(what, code),
        }
    }

    fn card<C: Cards>(&mut self, card: &Card<'_>, now: Moment) {
        match card {
            Card::AllInOne(ticket) if const { takes::<C>(Family::Ultralight) } => {
                self.first(What::TripsLeft, ticket.rides_left);
                self.first(What::Number, Some(ticket.number));
                self.more(
                    What::Layout,
                    Some(match ticket.layout {
                        all_in_one::Layout::A => Value::from("A"),
                        all_in_one::Layout::D => Value::from("D"),
                        all_in_one::Layout::Two => Value::from("2"),
                        all_in_one::Layout::Other(code) => Value::from(code),
                    }),
                );
            }
            Card::Sonicare(head) if const { takes::<C>(Family::Ultralight) } => {
                self.first(What::TimeUsed, Some(Value::Seconds(head.seconds.into())));
                self.first(
                    What::Color,
                    Some(match head.color {
                        sonicare::Color::White => Word::White.into(),
                        sonicare::Color::Other(code) => Value::from(code),
                    }),
                );
            }
            Card::Trt(ticket) if const { takes::<C>(Family::Ultralight) } => {
                self.first(What::Balance, Some(ticket.balance));
                self.first(What::Sold, Some(ticket.sold));
            }
            Card::Ventra(ticket) if const { takes::<C>(Family::Ultralight) } => self.ventra(ticket, now),
            Card::Clipper(card) if const { takes::<C>(Family::Desfire) } => self.clipper(card),
            Card::Itso(card) if const { takes::<C>(Family::Desfire) } => {
                self.first(What::Number, Some(card.number));
                self.first(What::ValidUntil, Some(card.expires));
            }
            Card::Myki(card) if const { takes::<C>(Family::Desfire) } => self.first(What::Number, Some(card.number)),
            Card::Nol(card) if const { takes::<C>(Family::Desfire) } => self.first(What::Number, Some(card.number)),
            Card::TMobilitat(card) if const { takes::<C>(Family::Blocks) } => {
                self.first(What::Number, Some(card.number))
            }
            Card::Opal(card) if const { takes::<C>(Family::Desfire) } => self.opal(card),
            Card::System(system) if const { takes::<C>(Family::Desfire) } => {
                self.first(What::Operator, Some(system.company).filter(|company| !company.is_empty()));
                self.first(What::Rest, system.is_locked.then_some(Word::NeedsKey));
            }
            Card::Arcade(card) if const { takes::<C>(Family::Felica) } => {
                let serial = card.access_code.and_then(|code| code.serial);
                self.first(What::AccessCode, card.access_code.map(|code| code.number));
                self.mark(true, What::LooksWrong, serial.is_some_and(|serial| !serial.is_right));
                self.more(What::Serial, serial.map(|serial| serial.number));
            }
            Card::Japan(card) if const { takes::<C>(Family::Felica) } => {
                let mut history = card.history();
                let last = history.next();
                self.first(What::Balance, last.map(|last| last.balance));
                self.first(What::LastUse, last.and_then(|last| last.date));
                for (at, entry) in (0..).zip(card.history()) {
                    self.about = About::Use(at);
                    self.in_japan(&entry);
                }
            }
            Card::Octopus(card) if const { takes::<C>(Family::Felica) } => {
                self.first(What::BalanceOfNew, Some(card.balance_since_2017));
                self.first(What::BalanceOfOld, Some(card.balance_before_2017));
            }
            Card::Intertic(ticket) if const { takes::<C>(Family::St25tb) } => self.intertic(ticket),
            Card::MyKey(MyKey::Broken) if const { takes::<C>(Family::St25tb) } => self.mark(true, What::Damaged, true),
            Card::MyKey(MyKey::Works(key)) if const { takes::<C>(Family::St25tb) } => {
                self.first(What::Balance, key.credit());
                self.mark(true, What::Blank, key.is_blank);
                self.first(What::Locked, key.may_be_locked.then_some(Word::Maybe));
                self.first(What::Serial, Some(Value::from(format_args!("{:08X}", key.serial))));
                self.more(What::Made, Some(key.made));
                self.more(What::Count, key.count());
                for (at, entry) in (0..).zip(key.history()) {
                    self.about = About::Use(at);
                    self.more(What::Balance, Some(entry.credit));
                    self.more(What::At, entry.date);
                }
            }
            Card::Calypso(Calypso::Navigo(card)) if const { takes::<C>(Family::Blocks) } => self.navigo(card),
            Card::Calypso(Calypso::Opus(card)) if const { takes::<C>(Family::Blocks) } => self.opus(card),
            Card::Calypso(Calypso::RavKav(card)) if const { takes::<C>(Family::Blocks) } => self.ravkav(card),
            Card::Calypso(Calypso::Other(Network::Other { country, network })) if const { takes::<C>(Family::Blocks) } =>
            {
                self.tell(true, What::Country, Some(*country), Some(Lookup::country(decimal(*country))));
                self.first(What::Network, Some(*network));
            }
            // The balance of a T-money is not in the memory that the parser gets, and a card of another family is not here.
            _ => {}
        }
    }

    fn ventra(&mut self, ticket: &ventra::Ventra, now: Moment) {
        self.first(
            What::Ticket,
            Some(match ticket.product {
                ventra::Product::Single => Word::Single.into(),
                ventra::Product::OneDay => Word::OneDay.into(),
                ventra::Product::ThreeDays => Word::ThreeDays.into(),
                ventra::Product::Other(code) => Value::from(code),
            }),
        );
        let state = ticket.state(now);
        self.first(
            What::State,
            Some(match state {
                ventra::State::New => Word::New,
                ventra::State::Active => Word::Active,
                ventra::State::Used => Word::Used,
                ventra::State::Expired => Word::Expired,
                ventra::State::Unknown => Word::Unknown,
            }),
        );
        self.first(What::TripsLeft, ticket.rides_left(now));
        // For one that nobody used, this day is the last one, and nothing more.
        self.first(What::ValidUntil, (state != ventra::State::New).then_some(ticket.valid_until));
        self.first(What::Latest, Some(ticket.expires));
        self.more(What::Machine, Some(code(ticket.machine)));
        self.more(What::Count, Some(ticket.count));
        for (at, used) in (0..).zip(ticket.uses.iter().flatten()) {
            self.about = About::Use(at);
            self.more(
                What::Type,
                Some(match used.kind {
                    ventra::UseKind::Purchase => Word::Purchase.into(),
                    ventra::UseKind::Train => Word::Train.into(),
                    ventra::UseKind::Bus => Word::Bus.into(),
                    ventra::UseKind::Other(code) => Value::from(code),
                }),
            );
            self.more(What::At, used.at);
            self.more(What::Place, Some(code(used.place)));
        }
    }

    fn clipper(&mut self, card: &clipper::Clipper<'_>) {
        self.first(What::Balance, Some(card.balance));
        self.first(What::LastUse, card.journeys().next().map(|journey| journey.on_at));
        self.first(What::Serial, Some(card.serial));
        self.more(What::Updated, card.updated);
        self.more(What::Terminal, Some(code(card.terminal)));
        self.more(What::Sequence, Some(card.transaction));
        self.more(What::Count, Some(card.counter));
        self.mark(false, What::InPhone, card.is_phone);
        let stop = |stop| match stop {
            clipper::Stop::Station(name) => Value::from(name),
            clipper::Stop::Street => Word::Street.into(),
            clipper::Stop::Zone(zone) => Value::Zone(zone),
            clipper::Stop::Unknown(number) => code(number),
        };
        for (at, journey) in (0..).zip(card.journeys()) {
            self.about = About::Use(at);
            let code = if let clipper::Agency::Other(code) = journey.agency { Some(code) } else { None };
            self.named(What::Operator, journey.agency.name(), code);
            self.more(What::At, Some(journey.on_at));
            self.more(What::Fare, Some(journey.fare));
            self.more(What::On, Some(stop(journey.on)));
            self.more(What::Off, journey.off.map(|(off, _)| stop(off)));
            self.more(What::OffAt, journey.off.map(|(_, at)| at));
            self.more(What::Vehicle, journey.vehicle);
        }
    }

    fn opal(&mut self, card: &opal::Opal) {
        use opal::{Mode, Off, On, Usage};
        self.first(What::Balance, Some(card.balance));
        self.mark(true, What::Blocked, card.is_blocked);
        self.first(What::LastUse, card.last_use);
        self.first(
            What::Transport,
            Some(match card.mode {
                Mode::Rail => Word::Train.into(),
                Mode::FerryOrLightRail => Word::FerryOrTram.into(),
                Mode::Bus => Word::Bus.into(),
                Mode::ManlyFerry => Word::Ferry.into(),
                Mode::Other(code) => Value::from(code),
            }),
        );
        self.first(What::ThisWeek, Some(card.weekly_journeys));
        self.first(What::Number, Some(card.number));
        self.more(
            What::State,
            Some(match card.usage {
                Usage::New => Word::New.into(),
                Usage::On(On::NewJourney) => Word::NewJourney.into(),
                Usage::On(On::TransferFromSameMode) => Word::FromSame.into(),
                Usage::On(On::TransferFromOtherMode) => Word::FromOther.into(),
                Usage::Off(Off::DistanceFare) => Word::DistanceFare.into(),
                Usage::Off(Off::FlatFare) => Word::FlatFare.into(),
                Usage::Off(Off::Automatic) => Word::OffByItself.into(),
                Usage::Off(Off::WithoutStart) => Word::NoStart.into(),
                Usage::Off(Off::Reversal) => Word::Reversal.into(),
                Usage::Rejected => Word::Rejected.into(),
                Usage::Other(code) => Value::from(code),
            }),
        );
        self.more(What::TopsUpItself, Some(card.tops_up_itself));
        self.more(What::Count, Some(card.transaction));
    }

    fn in_japan(&mut self, entry: &japan::Entry) {
        use japan::{Kind, Machine, Process};
        let kind = match (entry.kind, entry.process) {
            (Kind::Issued, _) => Word::Issued,
            (Kind::TopUp(_), _) | (_, Process::TopUpOnBus | Process::TopUpAtRegister) => Word::TopUp,
            (_, Process::AutomaticTopUp) => Word::AutomaticTopUp,
            (_, Process::BonusTopUp) => Word::Bonus,
            (_, Process::CanceledPurchase) => Word::Canceled,
            (_, Process::TicketPurchase | Process::TicketSettlement) => Word::Ticket,
            (_, Process::FareAdjustment) => Word::FareAdjustment,
            (_, Process::SpecialBusTicket) => Word::BusTicket,
            (Kind::Train { .. }, _) => Word::Train,
            (Kind::Bus { .. }, _) => Word::Bus,
            (Kind::Shop { .. }, _) => Word::Purchase,
            (Kind::Other, _) => Word::Unknown,
        };
        self.more(What::Type, Some(kind));
        let time = if let Kind::Shop { time, .. } = entry.kind { time } else { None };
        self.more(What::At, entry.date.map(|date| with_time(date, time)));
        self.more(What::Amount, entry.change);
        self.more(What::Balance, Some(entry.balance));
        let mut station = |what, station: Option<japan::Station>| {
            let find = station.map(Lookup::station_of_japan);
            let code = station.map(|japan::Station { area, line, station }| {
                Value::from(format_args!("{area}-{line:02X}-{station:02X}"))
            });
            self.tell(false, what, code, find);
        };
        match entry.kind {
            Kind::TopUp(place) => station(What::Station, place),
            Kind::Train { from, to } => {
                station(What::On, Some(from));
                station(What::Off, to);
            }
            Kind::Bus { line, stop } => {
                self.more(What::Line, Some(line));
                self.more(What::Stop, Some(stop));
            }
            Kind::Shop { shop, .. } => self.more(What::Shop, Some(code(shop))),
            Kind::Issued | Kind::Other => {}
        }
        let machine = match entry.machine {
            Machine::Bus => Word::Bus.into(),
            Machine::Gate | Machine::SimpleGate | Machine::KotodenGate => Word::Gate.into(),
            Machine::GreenWindow | Machine::TicketOffice | Machine::MeitetsuWindow => Word::Office.into(),
            Machine::MobilePhone => Word::Phone.into(),
            Machine::InCarSupplement | Machine::SetamaruInCar | Machine::InCar => Word::OnBoard.into(),
            Machine::ViewAltteBank | Machine::SecondViewAltteBank => Word::BankMachine.into(),
            Machine::Checkout | Machine::PointOfSale => Word::Checkout.into(),
            Machine::VendingMachine => Word::VendingMachine.into(),
            Machine::FareAdjustment | Machine::ConnectionAdjustment | Machine::TransferAdjustment => {
                Word::FareAdjustment.into()
            }
            Machine::Other(code) => Value::from(code),
            _ => Word::TicketMachine.into(),
        };
        self.more(What::MachineKind, Some(machine));
        self.more(What::Process, if let Process::Other(code) = entry.process { Some(code) } else { None });
    }

    fn intertic(&mut self, ticket: &intertic::Intertic) {
        self.first(What::TripsLeft, Some(ticket.trips_left));
        self.first(What::ValidUntil, Some(ticket.ends));
        self.first(What::City, ticket.city.map(|city| city.name));
        self.first(What::Operator, ticket.city.and_then(|city| city.operator));
        self.more(What::Authority, Some(Value::from(format_args!("{:03X}", ticket.authority))));
        self.more(What::Provider, Some(ticket.provider));
        self.more(What::Version, Some(ticket.version));
        for (at, used) in (0..).zip(ticket.uses.iter().filter(|used| used.at.is_some())) {
            self.about = About::Use(at);
            self.more(
                What::Transport,
                Some(match used.nature {
                    Some(intertic::Nature::UrbanBus) => Word::Bus.into(),
                    Some(intertic::Nature::Tram) => Word::Tram.into(),
                    Some(intertic::Nature::Other(code)) => Value::from(code),
                    None => Word::Trip.into(),
                }),
            );
            self.more(What::At, used.at);
            self.more(What::TripBegan, used.first);
            self.more(What::Line, used.line);
            self.more(What::Direction, used.direction);
            self.more(What::Vehicle, used.vehicle);
            self.more(What::Passengers, used.passengers);
            self.more(What::Count, used.count);
            self.more(What::Type, used.kind);
        }
    }

    fn navigo(&mut self, card: &navigo::Navigo<'_>) {
        use navigo::HolderKind;
        let environment = card.environment();
        let holder = environment.and_then(|environment| environment.holder);
        self.first(What::ValidUntil, environment.and_then(|environment| environment.ends));
        self.first(What::LastUse, card.events().next().and_then(|event| event.at));
        self.first(
            What::Buyer,
            holder.map(|holder| match holder.kind {
                HolderKind::Anonymous => Word::Anonymous,
                HolderKind::Identified => Word::Identified,
                HolderKind::Personalized => Word::Personalized,
                HolderKind::OfNetwork => Word::OfNetwork,
            }),
        );
        self.mark(false, What::Linked, holder.is_some_and(|holder| holder.is_linked));
        self.more(What::Product, environment.and_then(|environment| environment.product));
        let version = environment.map(|environment| environment.version);
        self.more(What::Version, version.map(|(major, minor)| Value::from(format_args!("{major}.{minor}"))));
        for (at, (_, ticket)) in (0..).zip(card.contracts()) {
            self.about = About::Ticket(at);
            self.ticket_of_paris(&ticket);
        }
        for (at, event) in (0..).zip(card.events().chain(card.special_events())) {
            self.about = About::Use(at);
            self.event_of_paris(&event);
        }
    }

    fn ticket_of_paris(&mut self, ticket: &navigo::Contract) {
        use navigo::{Payment, Status};
        match ticket.tariff {
            Some(code) => self.named(What::Ticket, navigo::tariff(code), Some(code)),
            None => self.more(What::Ticket, Some(Word::Ticket)),
        }
        self.more(What::ValidUntil, ticket.ends);
        self.more(What::ValidFrom, ticket.starts);
        self.more(What::TripsLeft, ticket.trips.map(|trips| trips.left));
        self.more(What::TripsBought, ticket.trips.map(|trips| trips.loaded));
        self.more(
            What::Zones,
            ticket.zones.map(|zones| {
                let mut text = Text::<48>::default();
                for zone in zones.all() {
                    if !text.as_str().is_empty() {
                        text.push(' ');
                    }
                    text.push(char::from(b'0' + zone % 10));
                }
                Value::Text(text)
            }),
        );
        self.more(What::Price, ticket.price);
        self.more(
            What::PaidWith,
            ticket.payment.map(|payment| match payment {
                Payment::Phone => Word::Phone.into(),
                Payment::Debit | Payment::Card => Word::Card.into(),
                Payment::Cash => Word::Cash.into(),
                Payment::Check | Payment::MobilityCheck | Payment::VacationCheck => Word::Check.into(),
                Payment::Telepayment | Payment::Remote => Word::Remote.into(),
                Payment::Voucher | Payment::DiscountVoucher => Word::Voucher.into(),
                Payment::Other(code) => Value::from(code),
            }),
        );
        self.more(
            What::State,
            ticket.status.map(|status| match status {
                Status::NeverUsed => Word::New.into(),
                Status::Used => Word::Used.into(),
                Status::ToBeRenewed => Word::ToBeRenewed.into(),
                Status::NotValidable => Word::NotValidable.into(),
                Status::Blocked => Word::Blocked.into(),
                Status::Suspended => Word::Suspended.into(),
                Status::Invalid => Word::Invalid.into(),
                Status::Refunded => Word::Refunded.into(),
                Status::Erasable => Word::Erasable.into(),
                Status::Other(code) => Value::from(code),
            }),
        );
        self.more(What::Sold, ticket.sold);
        self.named(What::Seller, ticket.seller.and_then(navigo::provider), ticket.seller);
        self.more(What::Machine, ticket.device);
        self.more(What::Serial, ticket.serial);
        self.more(What::Authenticator, ticket.authenticator);
    }

    fn event_of_paris(&mut self, event: &navigo::Event) {
        use navigo::{Action, Line, Outcome, Transport};
        self.more(
            What::Transport,
            Some(match event.transport {
                None => Word::Trip.into(),
                Some(Transport::UrbanBus | Transport::InterurbanBus | Transport::RuralBus | Transport::ParaTransit) => {
                    Word::Bus.into()
                }
                Some(Transport::Metro) => Word::Metro.into(),
                Some(Transport::Tram) => Word::Tram.into(),
                Some(Transport::CommuterTrain | Transport::HighSpeedTrain | Transport::ExpressCommuterTrain) => {
                    Word::Train.into()
                }
                Some(Transport::Ship) => Word::Ferry.into(),
                Some(Transport::Toll) => Word::Toll.into(),
                Some(Transport::Parking) => Word::Parking.into(),
                Some(Transport::Taxi) => Word::Taxi.into(),
                Some(Transport::SelfDriveVehicle) => Word::SelfDrive.into(),
                Some(Transport::Coach) => Word::Coach.into(),
                Some(Transport::Other(code)) => Value::from(code),
            }),
        );
        self.more(What::At, event.at);
        self.more(
            What::Action,
            event.action.map(|action| match action {
                Action::Entry => Word::Entry.into(),
                Action::Exit => Word::Exit.into(),
                Action::Validation => Word::Validation.into(),
                Action::Inspection => Word::Inspection.into(),
                Action::Test => Word::Test.into(),
                Action::EntryAtChange => Word::ChangeIn.into(),
                Action::ExitAtChange => Word::ChangeOut.into(),
                Action::Canceled => Word::Canceled.into(),
                Action::EntryFromStreet => Word::FromStreet.into(),
                Action::ExitToStreet => Word::ToStreet.into(),
                Action::Sale => Word::Sale.into(),
                Action::Invalidation => Word::Invalidation.into(),
                Action::Other(code) => Value::from(code),
            }),
        );
        self.more(
            What::Line,
            event.line().map(|line| match line {
                Line::ThreeBis => Value::from("3bis"),
                Line::Rer(letter) => Value::from(format_args!("RER {letter}")),
                Line::Tram(name) => Value::from(name),
                Line::Number(number) => Value::from(number),
            }),
        );
        let place = event.place.map(|place| Value::from(format_args!("{}-{}", place.group, place.station)));
        self.tell(false, What::Station, place, Lookup::station_of_paris(event));
        match event.sector() {
            Some(sector) => self.more(What::Sector, Some(sector)),
            None => {
                let find = Lookup::sector_of_paris(event);
                let group = event.place.filter(|_| find.is_some()).map(|place| place.group);
                self.tell(false, What::Sector, group, find);
            }
        }
        self.more(
            What::Result,
            event.result.map(|result| match result {
                Outcome::Good => Word::Good.into(),
                Outcome::TransferOrDysfunction => Word::TransferOrFault.into(),
                Outcome::DisabledForFraud | Outcome::DisabledForMoneyFraud => Word::Fraud.into(),
                Outcome::CannotInvalidate => Word::CannotInvalidate.into(),
                Outcome::SecondEntry => Word::SecondEntry.into(),
                Outcome::WrongZone => Word::WrongZone.into(),
                Outcome::Expired => Word::Expired.into(),
                Outcome::SecondExit => Word::SecondExit.into(),
                Outcome::Other(code) => Value::from(code),
            }),
        );
        self.named(What::Provider, event.provider.and_then(navigo::provider), event.provider);
        self.more(What::Ticket, event.contract);
        self.more(What::Gate, event.gate);
        self.more(What::Machine, event.device());
        self.more(What::Door, event.door().map(|door| door.number));
        self.more(What::Mission, event.mission);
        self.more(What::Vehicle, event.vehicle);
    }

    fn opus(&mut self, card: &opus::Opus<'_>) {
        let environment = card.environment();
        self.first(What::ValidUntil, environment.and_then(|environment| environment.ends));
        self.first(What::LastUse, card.events().next().and_then(|event| event.at));
        self.more(What::Birthday, environment.and_then(|environment| environment.birthday));
        self.more(What::Issuer, environment.and_then(|environment| environment.issuer));
        self.more(What::Version, environment.map(|environment| environment.version));
        for (at, (_, ticket)) in (0..).zip(card.contracts()) {
            self.about = About::Ticket(at);
            self.more(
                What::Ticket,
                Some(match ticket.tariff {
                    Some(opus::Tariff::Month) => Word::Month.into(),
                    Some(opus::Tariff::Week | opus::Tariff::SecondWeek | opus::Tariff::ThirdWeek) => Word::Week.into(),
                    Some(opus::Tariff::Trips) => Word::Trips.into(),
                    Some(opus::Tariff::StudentMonth) => Word::StudentMonth.into(),
                    Some(opus::Tariff::Other(code)) => Value::from(code),
                    None => Word::Ticket.into(),
                }),
            );
            self.more(What::ValidUntil, ticket.ends);
            self.more(What::ValidFrom, ticket.starts);
            self.mark(false, What::Blocked, ticket.is_inhibited);
            self.mark(false, What::Used, ticket.is_used);
            self.named(What::Provider, ticket.provider.and_then(opus::provider), ticket.provider);
            self.more(What::Sold, ticket.sold);
            self.more(What::Seller, ticket.seller);
        }
        for (at, event) in (0..).zip(card.events()) {
            self.about = About::Use(at);
            self.more(
                What::Transport,
                Some(match event.transport {
                    Some(opus::Transport::Bus) => Word::Bus.into(),
                    Some(opus::Transport::Metro) => Word::Metro.into(),
                    Some(opus::Transport::Other(code)) => Value::from(code),
                    None => Word::Trip.into(),
                }),
            );
            self.more(What::At, event.at);
            self.named(What::Line, event.line.and_then(opus::line), event.line);
            self.more(What::Direction, event.direction);
            self.named(What::Provider, event.provider.and_then(opus::provider), event.provider);
            self.more(What::TripBegan, event.first);
            self.more(What::Ticket, event.contract);
            self.more(What::Result, event.result);
            self.mark(false, What::Test, event.is_simulation);
        }
    }

    fn ravkav(&mut self, card: &ravkav::RavKav<'_>) {
        let environment = card.environment();
        self.first(What::Balance, card.balance());
        self.first(What::LastUse, card.events().next().map(|event| event.at));
        self.first(What::ValidUntil, environment.map(|environment| environment.ends));
        self.first(What::Number, environment.map(|environment| environment.number));
        let issuer = environment.map(|environment| environment.issuer);
        self.named(What::Issuer, issuer.and_then(ravkav::issuer), issuer);
        self.more(What::Issued, environment.map(|environment| environment.issued));
        self.more(What::Birthday, environment.and_then(|environment| environment.birthday));
        self.more(What::Version, environment.map(|environment| environment.version));
        for (at, (_, ticket)) in (0..).zip(card.contracts()) {
            self.about = About::Ticket(at);
            self.named(What::Ticket, ravkav::issuer(ticket.issuer), Some(ticket.issuer));
            self.more(What::Type, Some(ticket.tariff));
            self.more(What::ValidUntil, ticket.ends);
            self.more(What::ValidFrom, Some(ticket.starts));
            self.mark(false, What::CanChange, ticket.has_changes);
            self.more(What::TripTime, ticket.minutes.map(|minutes| Value::Seconds(u32::from(minutes) * 60)));
            self.more(What::Restriction, ticket.restriction);
            self.more(What::Sold, Some(ticket.sold));
            self.more(What::Machine, Some(ticket.device));
            self.more(What::Sale, Some(ticket.sale));
        }
        for (at, event) in (0..).zip(card.events()) {
            self.about = About::Use(at);
            self.named(What::Provider, ravkav::issuer(event.issuer), Some(event.issuer));
            self.more(What::At, Some(event.at));
            self.more(What::Amount, event.paid);
            self.more(What::Line, event.line);
            self.more(What::Stop, event.stop);
            self.more(What::Place, event.place);
            self.more(What::Vehicle, event.vehicle);
            self.mark(false, What::Change, event.is_change);
            self.more(What::TripBegan, Some(event.first));
            self.more(What::Fare, event.fare);
            self.more(What::Ticket, Some(event.contract));
            self.more(What::Type, Some(event.kind));
        }
    }

    fn bank(&mut self, card: &oxiflipper_emv::Card) {
        let month = |date: oxiflipper_emv::Date| Value::Month(date.year, date.month);
        self.first(
            What::Number,
            card.number().map(|number| {
                let mut text = Text::<48>::default();
                for (at, digit) in number.digits().enumerate() {
                    if at > 0 && at % 4 == 0 {
                        text.push(' ');
                    }
                    text.push(char::from(b'0' + digit % 10));
                }
                Value::Text(text)
            }),
        );
        self.first(What::Expires, card.expires().map(month));
        self.first(What::Holder, Some(card.holder().as_str()).filter(|name| !name.is_empty()));
        match (card.name().as_str(), card.application()) {
            ("", Some(application)) => {
                let id = Value::from(format_args!("{}", crate::card::Hex(&application.id)));
                self.tell(true, What::App, Some(id), Some(Lookup::application(&application.id)));
            }
            ("", None) => {}
            (name, _) => self.first(What::App, Some(name)),
        }
        self.more(What::ValidFrom, card.effective().map(month));
        self.country(card.country());
        self.currency(card.currency());
        self.more(What::PinTries, card.pin_tries());
        self.mark(false, What::InPhone, card.is_mobile());
        self.more(What::Payments, card.counter());
        self.more(What::LastOnline, card.last_online());
        self.more(What::History, card.payments().is_empty().then_some(Word::Empty));
        for (at, payment) in (0..).zip(card.payments()) {
            self.about = About::Use(at);
            let currency = payment.currency().or(card.currency());
            let decimals = currency.map_or(2, decimals_of);
            self.more(What::Amount, payment.amount().map(|amount| Value::Amount { amount, decimals }));
            let time = payment.time().and_then(|time| Time::new(time.hour, time.minute, 0));
            match payment.date() {
                Some(date) => {
                    let day = date.day.and_then(|day| Date::new(date.year, date.month, day));
                    self.more(What::At, Some(day.map_or_else(|| month(date), |day| with_time(day, time))));
                }
                None => self.more(What::At, time),
            }
            self.currency(payment.currency());
            self.country(payment.country());
            self.more(What::Count, payment.counter());
        }
    }

    fn country(&mut self, code: Option<u16>) {
        self.tell(false, What::Country, code, code.map(|code| Lookup::country(decimal(code))));
    }

    fn currency(&mut self, code: Option<u16>) {
        self.tell(false, What::Currency, code, code.map(|code| Lookup::currency(decimal(code))));
    }

    fn records(&mut self, area: Option<Area<'_>>, is_first: bool) {
        for record in area.iter().flat_map(Area::messages).flat_map(|message| message.records()) {
            match record.meaning() {
                Meaning::Poster => record.inside().for_each(|record| self.record(&record, is_first)),
                _ => self.record(&record, is_first),
            }
        }
    }

    fn record(&mut self, record: &Record<'_>, is_first: bool) {
        let mut text = |what, text: oxiflipper_ndef::Text<'_>| {
            let mut value = Text::<48>::default();
            text.letters().all(|letter| value.push(letter));
            self.tell(is_first, what, Some(Value::Text(value)), None);
        };
        match record.meaning() {
            Meaning::Nothing | Meaning::Poster => {}
            Meaning::Link(link) => {
                let what = match link.link_kind() {
                    LinkKind::Web | LinkKind::Other => What::Link,
                    LinkKind::Call => What::Phone,
                    LinkKind::Mail => What::Mail,
                    LinkKind::ShortMessage => What::Message,
                    LinkKind::Place => What::Place,
                };
                text(what, link);
            }
            Meaning::Text { text: words, .. } => text(What::Text, words),
            Meaning::Contact(contact) => {
                for (field, words) in contact.fields() {
                    match field {
                        Field::Name => text(What::Contact, words),
                        Field::Phone => text(What::Phone, words),
                        Field::Email => text(What::Mail, words),
                        _ => {}
                    }
                }
            }
            Meaning::Wifi(wifi) => text(What::Wifi, wifi.name),
            Meaning::Bluetooth(device) => match device.name {
                Some(name) => text(What::Bluetooth, name),
                None => {
                    let address = Value::from(format_args!("{}", crate::card::Hex(&device.address)));
                    self.tell(is_first, What::Bluetooth, Some(address), None);
                }
            },
            Meaning::AndroidApp(name) => text(What::App, name),
            Meaning::Media(name) | Meaning::External(name) => text(What::Other, name),
            Meaning::Unknown | Meaning::Broken => {
                let size = Value::from(format_args!("{} bytes", record.payload.length()));
                self.tell(is_first, What::Other, Some(size), None);
            }
        }
    }
}

/// The number of a place or of a machine, as the other firmware writes it.
fn code(number: u16) -> Value {
    Value::from(format_args!("{number:04X}"))
}

fn with_time(date: Date, time: Option<Time>) -> Value {
    time.map_or(Value::Day(date), |time| Value::Moment(Moment { date, time }))
}

/// The lists have the numbers of countries and currencies as bank cards do, with two decimal digits in each byte.
const fn decimal(code: u16) -> u16 {
    (code / 1000 % 10) << 12 | (code / 100 % 10) << 8 | (code / 10 % 10) << 4 | (code % 10)
}

/// How many digits come after the point, by the number of a currency. ISO 4217 has two for all but these.
const fn decimals_of(currency: u16) -> u8 {
    match currency {
        // BIF, CLP, DJF, GNF, ISK, JPY, KMF, KRW, PYG, RWF, UGX, VND, VUV, XAF, XOF and XPF.
        108 | 152 | 262 | 324 | 352 | 392 | 174 | 410 | 600 | 646 | 800 | 704 | 548 | 950 | 952 | 953 => 0,
        // BHD, IQD, JOD, KWD, LYD, OMR and TND.
        48 | 368 | 400 | 414 | 434 | 512 | 788 => 3,
        _ => 2,
    }
}
