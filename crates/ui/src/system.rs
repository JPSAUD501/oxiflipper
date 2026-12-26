// SPDX-License-Identifier: GPL-3.0-only

//! The areas that are open, one over the other, and the way between them. Which areas there are is in a registry, which
//! [`areas!`](crate::areas) makes from one line for each.

use oxiflipper_design::{Key, Touch};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Reply, Request};
use oxiflipper_stays::Stays;

use crate::{
    app::{App, Change, Device, Nature},
    area::{Answer, Area, Around, At, Card, Returned, Route, Spot, Step, To, has},
    beside::Beside,
    favorites::Favorites,
    guests::Guest,
    leads::{Leads, Resident},
    loading::{Came, Loading, What},
    memory::{Inline, Memory, PartId},
    options::Groups,
    sdcard::{CardProblem, CardTrouble, Next, SdCard, Stand},
    seat::{Lack, OnLine, Screens, Seat, Whose},
    settings::Settings,
    shown::Shown,
    ticket::{Kept, Ticket},
    work::{Order, Place, Told, Work, needs_permit},
};

/// How many areas have room at once, over the first screen.
pub const OPEN: usize = 3;
/// How many more can be under them, of which only a [`Spot`] is left, or which are on the card.
const FOLDED: usize = 2;
/// How many can be over the first screen.
pub(crate) const DEEPEST_CHAIN: usize = OPEN + FOLDED;
/// How many scenes of one part Back goes by to come out of it. None of them leads that deep.
const FURTHEST_BACK: usize = 16;
const _: () = assert!(OPEN < Place::MOST, "the shell does not know whose each of them is");

/// One of each thing, made from all areas.
pub trait Registry: Sized + 'static {
    /// One of the areas over the first screen, as the person left it.
    type Here<M: Memory>: Seats<Self, M>;
    type Work: Work + Stays;
    type Found: Stays;
    /// The settings of all areas.
    type Options: Groups + Default + Stays;
    const CARDS: &'static [&'static Card];
    /// What is always there of each, in the same order.
    const AREAS: &'static [Resident];

    /// The first screen of the device, which is always open, with its code in the program.
    fn first() -> Seat<Self, 0, Inline>
    where
        Self: OnLine<0>;
    fn lasting(beside: Beside, options: &Self::Options) -> Option<Self::Work>;
    fn does(area: u8, request: &Request<'_>, with: &mut With<'_, '_, Self>) -> Option<Result<Self::Work, ProblemCode>>;
    fn gave(found: &Self::Found) -> JobFound<'_>;
    /// The line of the one that has this work.
    fn area_of(work: &Self::Work) -> u8;
}

/// One of the areas in a [`Seat`] of its own size.
pub trait Seats<R: Registry, M: Memory>: Sized + 'static {
    type Away: 'static;
    /// What the works of the area keep.
    type Held: 'static;

    fn make(part: PartId, memory: &mut M) -> Result<Self, Lack>;
    /// Gives each scene of each area, which is made in the memory that it is then given.
    fn scenes(give: &mut dyn FnMut(&'static str, &mut Make<'_, M, Self>));
    fn screens(&self) -> &dyn Screens<R>;
    fn screens_mut(&mut self) -> &mut dyn Screens<R>;
    fn wake(&mut self, memory: &mut M) -> Result<(), Lack>;
    fn wake_before(&mut self, memory: &mut M) -> Option<Result<(), Lack>>;
    fn rest(&mut self) -> bool;
    fn had_card_news(&mut self) -> bool;
    fn put_away(self, memory: &mut M) -> Result<Self::Away, Self>;
    fn bring_back(away: Self::Away, memory: &mut M) -> Option<Self>;
    fn lend(&mut self) -> Option<Self::Held>;
    fn give_back(&mut self, held: Self::Held);
}

/// Makes something in this memory, when there is room for it.
#[doc(hidden)]
pub type Make<'a, M, T> = dyn FnMut(&mut M) -> Option<T> + 'a;

/// What is at hand when something is done in an area.
pub struct With<'a, 'b, R: Registry> {
    pub options: &'a mut R::Options,
    pub device: &'a mut Device<'b>,
}

impl<'b, R: Registry> With<'_, 'b, R> {
    /// For one of them, which sees its own options and no others.
    pub fn around<O>(&mut self, options: impl FnOnce(&mut R::Options) -> &mut O) -> Around<'_, 'b, O> {
        Around::new(options(self.options), self.device, R::CARDS)
    }
}

/// One of those that are open, from the first screen up.
#[derive(Clone, Copy)]
enum Link {
    /// In this room.
    Open(usize),
    /// Without a room, and this is left of it.
    Folded(usize),
}

/// What is left of an area that made room for others.
#[allow(clippy::large_enum_variant, reason = "there are two, and there is no heap to put the spot in")]
enum Left<R: Registry, M: Memory> {
    /// It opens there again.
    Spot(Spot),
    /// Something would be lost with it, so it is on the card as it was.
    Away(<R::Here<M> as Seats<R, M>>::Away),
}

/// Where the person is in the areas of the device.
///
/// An area that opens comes over the one before, which is still there on the way back. The device makes room for it by
/// itself, and never asks the person what to close: first the code of what is under others goes, then the lowest area
/// folds, and one that would lose something with that is put on the card and comes back as it was.
pub struct System<R: Registry + OnLine<0>, M: Memory> {
    first: Seat<R, 0, Inline>,
    /// Each has the number of its opening.
    rooms: [Option<(u32, R::Here<M>)>; OPEN],
    folded: [Option<Left<R, M>>; FOLDED],
    /// The last one is on, and always has a room.
    chain: [Option<Link>; DEEPEST_CHAIN],
    /// How many have opened so far.
    openings: u32,
    /// A program opened the last one, and nobody did anything on it since. The next one that a program opens takes its
    /// place, unless something would be lost with it.
    is_asked: bool,
    /// Something waits for its code.
    loading: Option<Loading>,
    /// Nobody said anything about it yet.
    card: Option<SdCard>,
    /// The card that was in as the last work of a screen began.
    began_with: Option<u32>,
    /// What the card is in the way of, and the area whose screen that is.
    stand: Option<(Place, Stand)>,
    lacks: Option<u64>,
    /// The last number that a work of a screen got.
    last: u32,
    /// The works that are of no room, for as long as they go on: see [`apart`].
    apart: [Option<Kept<R::Work>>; 3],
    memory: M,
    pub options: R::Options,
}

/// Only these go on whether an area is open or not.
const fn apart(beside: Beside) -> Option<usize> {
    match beside {
        Beside::FiveVolts => Some(0),
        Beside::Beacon => Some(1),
        Beside::Asked => Some(2),
        Beside::Listening | Beside::Gps => None,
    }
}

impl<R: Registry + OnLine<0>, M: Memory + Default> Default for System<R, M> {
    fn default() -> Self {
        Self::new(M::default())
    }
}

impl<R: Registry + OnLine<0>, M: Memory + Default> System<R, M> {
    /// Gives each screen of each area with made-up things in it, and with a word for what is special about it. The
    /// pictures of the documentation come from here, and so do the checks that go over all screens.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        <<R as OnLine<0>>::Area as Area>::scenes(&mut |words, first| {
            give(words, Self { first: Seat::inline(first), ..Self::default() }.ready());
        });
        R::Here::<M>::scenes(&mut |words, make| {
            let mut system = Self::default();
            if let Some(here) = make(&mut system.memory) {
                system.put((0, true), here, false);
                give(words, system.ready());
            }
        });
        Stand::scenes(&mut |words, card, stand| {
            let stand = Some((Place::default(), stand));
            give(words, Self { card: Some(card), stand, ..Self::default() }.ready());
        });
    }

    fn ready(mut self) -> Self {
        self.renew();
        self
    }
}

impl<R: Registry + OnLine<0>, M: Memory> System<R, M> {
    const LEADS: Leads = Leads(R::AREAS);

    pub fn new(memory: M) -> Self {
        let mut system = Self {
            first: R::first(),
            rooms: [const { None }; OPEN],
            folded: [const { None }; FOLDED],
            chain: [None; DEEPEST_CHAIN],
            openings: 0,
            is_asked: false,
            loading: None,
            card: None,
            began_with: None,
            stand: None,
            lacks: None,
            last: 0,
            apart: [const { None }; 3],
            memory,
            options: R::Options::default(),
        };
        system.renew();
        system
    }

    /// What there is on this device, for a list of it. One that is not begun has no name.
    pub fn cards() -> impl Iterator<Item = &'static Card> {
        R::CARDS.iter().copied().filter(|card| !card.name.is_empty())
    }

    /// Whether this device has a screen, for whoever looks for things to show: "infrared.learn".
    pub fn has_screen(screen: &str) -> bool {
        has(R::CARDS, screen)
    }

    /// What can come by itself, of all areas.
    pub fn guests() -> impl Iterator<Item = &'static dyn Guest> {
        Self::cards().flat_map(|card| card.guests).copied()
    }

    /// The work of a job, by what it was given with. It is there until the next one of its kind begins there.
    pub fn work_of(&self, order: &Order<Ticket>) -> Option<R::Work> {
        match order.beside {
            None => self.at(order.place)?.given(&Whose::Front(&order.work)),
            Some(beside) => match apart(beside) {
                Some(at) => self.apart[at].as_ref().map(|kept| kept.work.clone()),
                None => self.at(order.place)?.given(&Whose::Beside(beside)),
            },
        }
    }

    /// What the works of this area keep, for whoever does them. It is lent until [`System::give_back`], and nobody else has
    /// it meanwhile. There is none in the first screen.
    pub fn lend(&mut self, place: Place) -> Option<<R::Here<M> as Seats<R, M>>::Held> {
        self.seat_mut(place)?.lend()
    }

    /// It is gone when the area closed meanwhile.
    pub fn give_back(&mut self, place: Place, held: <R::Here<M> as Seats<R, M>>::Held) {
        if let Some(seat) = self.seat_mut(place) {
            seat.give_back(held);
        }
    }

    fn links(&self) -> impl DoubleEndedIterator<Item = Link> {
        self.chain.iter().flatten().copied()
    }

    fn top(&self) -> &dyn Screens<R> {
        self.at(self.place()).unwrap_or(&self.first)
    }

    fn at(&self, place: Place) -> Option<&dyn Screens<R>> {
        if place.opening == 0 {
            return Some(&self.first);
        }
        let (opening, here) = self.rooms.get(place.at)?.as_ref()?;
        (*opening == place.opening).then(|| here.screens())
    }

    /// The areas that are open, from the one that is on down to the first screen.
    fn all(&self) -> impl Iterator<Item = (Place, &dyn Screens<R>)> {
        let open = self.links().rev().filter_map(|link| {
            let Link::Open(at) = link else { return None };
            let (opening, here) = self.rooms[at].as_ref()?;
            Some((Place { at, opening: *opening }, here.screens()))
        });
        open.chain([(Place::default(), &self.first as &dyn Screens<R>)])
    }

    fn seat_mut(&mut self, place: Place) -> Option<&mut R::Here<M>> {
        let (opening, here) = self.rooms.get_mut(place.at)?.as_mut()?;
        (*opening == place.opening).then_some(here)
    }

    fn at_mut(&mut self, place: Place) -> Option<(&mut dyn Screens<R>, &mut R::Options)> {
        let here: &mut dyn Screens<R> = if place.opening == 0 {
            &mut self.first
        } else {
            let (opening, here) = self.rooms.get_mut(place.at)?.as_mut()?;
            if *opening != place.opening {
                return None;
            }
            here.screens_mut()
        };
        Some((here, &mut self.options))
    }

    fn top_mut(&mut self) -> (&mut dyn Screens<R>, &mut R::Options) {
        let top: &mut dyn Screens<R> = match self.chain.iter().flatten().last() {
            Some(Link::Open(at)) if let Some((_, here)) = &mut self.rooms[*at] => here.screens_mut(),
            _ => &mut self.first,
        };
        (top, &mut self.options)
    }

    /// Does this in the area that is on.
    fn on_top(
        &mut self,
        device: &mut Device<'_>,
        what: impl FnOnce(&mut dyn Screens<R>, &mut With<'_, '_, R>) -> Step,
    ) -> Step {
        let (top, options) = self.top_mut();
        what(top, &mut With { options, device })
    }

    /// What stands in for the screen that is on.
    fn stand(&self) -> Option<&Stand> {
        self.stand.as_ref().filter(|(place, _)| *place == self.place()).map(|(_, stand)| stand)
    }

    fn stand_mut(&mut self) -> Option<&mut Stand> {
        let here = self.place();
        self.stand.as_mut().filter(|(place, _)| *place == here).map(|(_, stand)| stand)
    }

    /// The screen that is on may want another work now, and whoever asks after this hears of it.
    fn renew(&mut self) {
        let last = &mut self.last;
        match self.chain.iter().flatten().last() {
            Some(Link::Open(at)) if let Some((_, here)) = &mut self.rooms[*at] => here.screens_mut().renew(last),
            _ => self.first.renew(last),
        }
    }

    /// Everything that may have changed the screen that is on ends with this. Its next scene may be in another part.
    fn done(&mut self, change: Change, device: &mut Device<'_>) -> Change {
        if self.loading.is_none() {
            self.has_code(|| None, device);
        }
        self.renew();
        change
    }

    /// Whether the code of the screen that is on is there. It is brought when it is not, and then what `came` meanwhile
    /// waits for it.
    fn has_code(&mut self, came: impl FnOnce() -> Option<Came>, device: &mut Device<'_>) -> bool {
        let failed = match self.wake(device) {
            Ok(()) => return true,
            Err(Lack::Waits) => None,
            Err(lack) => Some(lack.code()),
        };
        let part = self.top_part();
        let what = What::GoesOn { came: came(), is_back: false };
        self.loading = Some(Loading { failed, ..Loading::new(part, what) });
        false
    }

    fn wake(&mut self, device: &mut Device<'_>) -> Result<(), Lack> {
        let place = self.place();
        loop {
            let Some((_, here)) = self.rooms[place.at].as_mut().filter(|(opening, _)| *opening == place.opening) else {
                return Ok(());
            };
            match here.wake(&mut self.memory) {
                Ok(()) => break,
                Err(Lack::Code) if self.rest() || self.make_room(false) => {}
                Err(lack) => return Err(lack),
            }
        }
        if let Some(card) = self.card
            && self.seat_mut(place).is_some_and(Seats::had_card_news)
        {
            // Its screen comes right after this, so there is nothing to say of the change.
            self.on_top(device, |top, with| top.sd_card(card, with));
        }
        Ok(())
    }

    /// To the last scene before the one whose code did not come that has other code. The part that led there knows the way,
    /// so it is loaded again. Where there is no such scene the area closes, but never with something that nobody saved:
    /// that waits here for its code, and what `came` waits with it.
    fn turn_back(&mut self, came: Option<Came>, why: ProblemCode, device: &mut Device<'_>) -> Change {
        let (place, missing) = (self.place(), self.top_part());
        let led = loop {
            let led = self.rooms.get_mut(place.at).and_then(|room| room.as_mut()?.1.wake_before(&mut self.memory));
            match led {
                Some(Err(Lack::Code)) if self.rest() || self.make_room(false) => {}
                led => break led,
            }
        };
        let (what, failed) = match led {
            Some(Ok(())) => {
                for _ in 0..FURTHEST_BACK {
                    let step = self.on_top(device, |top, with| top.turn_back(with));
                    if matches!(step, Step::Leave) && self.top().is_unsaved() {
                        break;
                    }
                    let change = self.follow_here(step, device);
                    if self.place() != place || self.top_part() != missing {
                        return change;
                    }
                }
                (What::GoesOn { came, is_back: false }, Some(why))
            }
            Some(Err(Lack::Waits)) => (What::TurnsBack, None),
            Some(Err(lack)) => (What::TurnsBack, Some(lack.code())),
            None if self.top().is_unsaved() => (What::GoesOn { came, is_back: false }, Some(why)),
            None => return self.leave(None, device),
        };
        self.loading = Some(Loading { failed, ..Loading::new(self.top_part(), what) });
        Change::Opened
    }

    /// Lets go of the code of the lowest area that has any, whose room stays.
    fn rest(&mut self) -> bool {
        let chain = self.chain;
        chain.into_iter().flatten().any(|link| match link {
            Link::Open(at) => self.rooms[at].as_mut().is_some_and(|(_, here)| here.rest()),
            Link::Folded(_) => false,
        })
    }

    /// The area is on again after something that was over it. While the card is in its way it does not hear of that: only
    /// what stands in for it asked for anything.
    fn returned(&mut self, with: Returned<'_>, device: &mut Device<'_>) -> Change {
        if !self.has_code(|| Some(Came::of(with)), device) {
            return Change::Returned;
        }
        let Some(stand) = self.stand_mut() else {
            let step = self.on_top(device, |top, around| top.returned(with, around));
            return self.follow_here(step, device);
        };
        match with {
            Returned::NotOpened(code) => {
                stand.refuse(code);
                Change::Moved
            }
            // What was in the way is gone.
            Returned::Answer(Answer::Deleted | Answer::Trashed(_)) => self.go_on(device),
            Returned::Left | Returned::Answer(_) => Change::Returned,
        }
    }

    /// The card is not in the way any more. What reads begins again by itself, and what writes waits for a key.
    fn go_on(&mut self, device: &mut Device<'_>) -> Change {
        self.stand = None;
        self.renew();
        let is_let = self.top().work().is_none_or(|work| !needs_permit(&work));
        if is_let { Change::Returned } else { self.stop_under(device) }
    }

    /// Stops what the area still wants under what was over it.
    fn stop_under(&mut self, device: &mut Device<'_>) -> Change {
        let step = self.on_top(device, |top, with| top.stop(with));
        match self.follow_here(step, device) {
            Change::Stay => Change::Returned,
            change => change,
        }
    }

    /// Nothing that the area showed is on this card, so it begins again, unless something would be lost with it.
    fn begin_on_another(&mut self, device: &mut Device<'_>) -> Change {
        let place = self.place();
        if place.opening == 0 || self.top().is_unsaved() {
            return self.go_on(device);
        }
        let part = PartId { part: 0, ..self.top_part() };
        let Ok(mut here) = self.make(part, true) else { return self.go_on(device) };
        let with = &mut With { options: &mut self.options, device };
        if here.screens_mut().open(To::Screen(At::START), with).is_none() {
            return self.go_on(device);
        }
        self.stand = None;
        self.put((place.at, false), here, self.is_asked)
    }

    /// The one that has the screen that is on.
    fn top_part(&self) -> PartId {
        self.top().part()
    }

    /// Whether one more can open. It is asked before anything is made for it, so that nothing changes when it cannot.
    fn has_room(&self, is_asking: bool) -> bool {
        self.last_of_program(is_asking).is_some()
            || self.rooms.iter().any(Option::is_none)
            || self.folded.iter().any(Option::is_none)
            || !is_asking && matches!(self.lowest_folded(), Some((_, _, Left::Spot(_))))
    }

    /// The room of the last one, when a program opened it and may put another one in its place.
    fn last_of_program(&self, is_asking: bool) -> Option<usize> {
        if !is_asking || !self.is_asked || self.top().is_unsaved() {
            return None;
        }
        self.links().last().and_then(|link| if let Link::Open(at) = link { Some(at) } else { None })
    }

    /// The end of the way back: its link, its place and what it is.
    fn lowest_folded(&self) -> Option<(usize, usize, &Left<R, M>)> {
        let mut links = self.links().enumerate();
        links.find_map(|(link, one)| match one {
            Link::Folded(place) => Some((link, place, self.folded[place].as_ref()?)),
            Link::Open(_) => None,
        })
    }

    /// Memory for one more area, and its code. Whatever is in the way of that and not on the display makes room.
    fn make(&mut self, part: PartId, is_asking: bool) -> Result<R::Here<M>, Lack> {
        loop {
            match R::Here::make(part, &mut self.memory) {
                Err(Lack::Code) if self.rest() || self.make_room(is_asking) => {}
                Err(Lack::Room) if self.make_room(is_asking) => {}
                made => return made,
            }
        }
    }

    /// The lowest area that can gives up its room. Whoever opens the next one waits there for what comes of it, so the one
    /// that is on never does.
    fn make_room(&mut self, is_asking: bool) -> bool {
        let below = self.links().count().saturating_sub(1);
        (0..below).any(|link| self.fold(link, is_asking))
    }

    /// Where the next one goes, and whether it is over the one that is on.
    fn room(&mut self, is_asking: bool) -> Option<(usize, bool)> {
        if let Some(at) = self.last_of_program(is_asking) {
            return Some((at, false));
        }
        if self.rooms.iter().all(Option::is_some) {
            self.make_room(is_asking);
        }
        self.rooms.iter().position(Option::is_none).map(|at| (at, true))
    }

    /// `room` is from [`System::room`].
    fn put(&mut self, (at, is_over): (usize, bool), here: R::Here<M>, is_asking: bool) -> Change {
        // 0 is for no area.
        self.openings = self.openings.wrapping_add(1).max(1);
        self.rooms[at] = Some((self.openings, here));
        if is_over && let Some(end) = self.chain.iter_mut().find(|link| link.is_none()) {
            *end = Some(Link::Open(at));
        }
        self.is_asked = is_asking;
        Change::Opened
    }

    /// Frees the room of this link, and says whether it could. When there are too many, the way back gets shorter by its
    /// lowest one, which had nothing to lose either. A program does not take that from the person.
    fn fold(&mut self, link: usize, is_asking: bool) -> bool {
        let Some(Link::Open(room)) = self.chain[link] else { return false };
        let free = self.folded.iter().position(Option::is_none);
        let lowest = match self.lowest_folded() {
            _ if free.is_some() => None,
            Some((lowest, place, Left::Spot(_))) if !is_asking => Some((lowest, place)),
            _ => return false,
        };
        let Some(place) = free.or(lowest.map(|(_, place)| place)) else { return false };
        let Some((opening, here)) = self.rooms[room].take() else { return false };
        let left = match here.screens().spot() {
            Some(spot) => Left::Spot(spot),
            None => match here.put_away(&mut self.memory) {
                Ok(away) => Left::Away(away),
                Err(here) => {
                    self.rooms[room] = Some((opening, here));
                    return false;
                }
            },
        };
        (self.folded[place], self.chain[link]) = (Some(left), Some(Link::Folded(place)));
        if let Some((lowest, _)) = lowest {
            self.chain[lowest..].rotate_left(1);
            self.chain[DEEPEST_CHAIN - 1] = None;
        }
        true
    }

    fn part_for(area: &str, to: &To<'_>) -> Option<PartId> {
        match to {
            To::Screen(at) => Self::LEADS.screen(area, at.entry),
            To::File(path) | To::Use(path) => Self::LEADS.file(area, path),
            To::Errand(errand) => Self::LEADS.errand(errand.kind()),
        }
    }

    /// `area` is empty for whoever opens this. When its code is on its way, that is an error like any other here, and
    /// whoever asked keeps what it wanted.
    fn open_in(&mut self, area: &str, to: To<'_>, is_asking: bool, device: &mut Device<'_>) -> Result<Change, Lack> {
        let part = Self::part_for(area, &to).ok_or(Lack::Not(ProblemCode::NotFound))?;
        if part.area == 0 {
            // The first screen is there already, under what is open. So to go there closes all of that. The person sees
            // what they throw away with it, and a program that says a name does not.
            if is_asking && self.rooms.iter().flatten().any(|(_, here)| here.screens().is_unsaved()) {
                return Err(Lack::Not(ProblemCode::Busy));
            }
            if to == To::Screen(At::START) {
                return Ok(self.close(device));
            }
            let with = &mut With { options: &mut self.options, device };
            self.first.open(to, with).ok_or(Lack::Not(ProblemCode::NotFound))?;
            self.clear();
            return Ok(Change::Opened);
        }
        self.open_with(part, is_asking, |here, with| here.open(to, with).ok_or(ProblemCode::NotFound), device)
    }

    fn open_with(
        &mut self,
        part: PartId,
        is_asking: bool,
        open: impl FnOnce(&mut dyn Screens<R>, &mut With<'_, '_, R>) -> Result<(), ProblemCode>,
        device: &mut Device<'_>,
    ) -> Result<Change, Lack> {
        let too_many = || Lack::Not(ProblemCode::TooManyOpen);
        if !self.has_room(is_asking) {
            return Err(too_many());
        }
        let mut here = self.make(part, is_asking)?;
        let with = &mut With { options: &mut self.options, device };
        open(here.screens_mut(), with).map_err(Lack::Not)?;
        let room = self.room(is_asking).ok_or_else(too_many)?;
        Ok(self.put(room, here, is_asking))
    }

    fn follow(&mut self, step: Step, device: &mut Device<'_>) -> Change {
        let Step::Go(route) = step else { return self.follow_here(step, device) };
        match self.go_to(&route, device) {
            Ok(change) => change,
            Err(Lack::Waits) => self.wait_for(route, None),
            Err(lack) => self.returned(Returned::NotOpened(lack.code()), device),
        }
    }

    fn go_to(&mut self, route: &Route, device: &mut Device<'_>) -> Result<Change, Lack> {
        match route {
            Route::Spot(Spot { screen, about, row }) => {
                let (area, entry) = parts(screen.as_str());
                self.open_in(area, To::Screen(At { entry, about: about.as_str(), row: *row }), false, device)
            }
            Route::File(path) => self.open_in("", To::File(path.as_str()), false, device),
            Route::Use(path) => self.open_in("", To::Use(path.as_str()), false, device),
            Route::Errand(errand) => self.open_in("", To::Errand(errand), false, device),
        }
    }

    /// Nothing is another on the display until the code is there.
    fn wait_for(&mut self, route: Route, came: Option<Came>) -> Change {
        let part = match &route {
            Route::Spot(spot) => {
                let (area, entry) = parts(spot.screen.as_str());
                Self::LEADS.screen(area, entry)
            }
            Route::File(path) | Route::Use(path) => Self::LEADS.file("", path.as_str()),
            Route::Errand(errand) => Self::LEADS.errand(errand.kind()),
        };
        self.loading = part.map(|part| Loading::new(part, What::Opens { route, came }));
        Change::Stay
    }

    /// For what comes by itself, which never opens another area over what the person sees.
    fn follow_here(&mut self, step: Step, device: &mut Device<'_>) -> Change {
        match step {
            Step::Here(change) => change,
            Step::Leave => self.leave(None, device),
            Step::Give(answer) => self.leave(Some(answer), device),
            Step::Card(mut trouble) => {
                if let CardTrouble { problem: CardProblem::Full(bytes), .. } = &mut trouble {
                    *bytes = bytes.or(self.lacks);
                }
                self.lacks = None;
                self.stand = Some((self.place(), Stand::new(trouble, self.began_with.is_some())));
                Change::Opened
            }
            Step::Go(_) => {
                debug_assert!(false, "it goes to another area, and no key said so");
                Change::Stay
            }
        }
    }

    fn leave(&mut self, answer: Option<Answer>, device: &mut Device<'_>) -> Change {
        // There is nowhere to go from the first screen.
        let Some(last) = self.links().count().checked_sub(1) else { return Change::Stay };
        if let Some(Link::Open(at)) = self.chain[last].take() {
            self.rooms[at] = None;
        }
        self.is_asked = false;
        self.unfold(answer.as_ref().map_or(Returned::Left, Returned::Answer), device)
    }

    /// The one that is on now may have no room any more. The file that a spot is about may be gone, and then the one before
    /// is on.
    fn unfold(&mut self, mut with: Returned<'_>, device: &mut Device<'_>) -> Change {
        while let Some(link) = self.links().count().checked_sub(1)
            && let Some(Link::Folded(place)) = self.chain[link]
        {
            self.chain[link] = None;
            match self.folded[place].take() {
                Some(Left::Spot(spot)) => {
                    let route = Route::Spot(spot);
                    match self.go_to(&route, device) {
                        Ok(_) => break,
                        Err(Lack::Waits) => {
                            self.wait_for(route, Some(Came::of(with)));
                            return Change::Returned;
                        }
                        Err(_) => {}
                    }
                }
                Some(Left::Away(away)) => {
                    if let Some(here) = R::Here::bring_back(away, &mut self.memory)
                        && let Some(room) = self.room(false)
                    {
                        self.put(room, here, false);
                        break;
                    }
                }
                None => {}
            }
            // Whoever wanted the answer is not there any more.
            with = Returned::Left;
        }
        self.returned(with, device)
    }

    /// Closes all that is over the first screen, which is as it was.
    fn close(&mut self, device: &mut Device<'_>) -> Change {
        self.clear();
        match self.first.returned(Returned::Left, &mut With { options: &mut self.options, device }) {
            Step::Here(change) => change,
            _ => Change::Returned,
        }
    }

    fn clear(&mut self) {
        self.rooms.fill_with(|| None);
        self.folded.fill_with(|| None);
        self.chain = [None; DEEPEST_CHAIN];
        self.is_asked = false;
        (self.stand, self.loading) = (None, None);
    }

    /// The code is there, or is asked for once more.
    fn go_on_loading(&mut self, what: What, device: &mut Device<'_>) -> Change {
        match what {
            What::Asked => Change::Stay,
            What::Opens { route, came } => match (self.go_to(&route, device), came) {
                (Ok(change), None) => change,
                (Ok(_), Some(came)) => self.returned(came.returned(), device),
                (Err(Lack::Waits), came) => self.wait_for(route, came),
                (Err(lack), None) => self.returned(Returned::NotOpened(lack.code()), device),
                (Err(_), Some(_)) => self.unfold(Returned::Left, device),
            },
            What::GoesOn { came, is_back } => {
                let mut came = came;
                if !self.has_code(|| came.take(), device) {
                    if let Some(Loading { what: What::GoesOn { is_back: was_back, .. }, .. }) = &mut self.loading {
                        *was_back = is_back;
                    }
                    return Change::Stay;
                }
                let change = came.map_or(Change::Opened, |came| self.returned(came.returned(), device));
                if !is_back {
                    return change;
                }
                let step = self.on_top(device, |top, with| top.touch(Touch::Press(Key::Back), false, with));
                self.follow(step, device)
            }
            What::TurnsBack => self.turn_back(None, ProblemCode::Busy, device),
        }
    }

    fn touch_loading(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        let is_back = touch == Touch::Press(Key::Back);
        let Some(mut loading) = self.loading.take() else { return Change::Stay };
        match (&mut loading.what, loading.failed) {
            // Nobody waits for it any more, and whoever asked is on already.
            (What::Opens { came: Some(_), .. }, _) if is_back => return self.unfold(Returned::Left, device),
            (What::Opens { .. } | What::Asked, _) if is_back => return self.returned(Returned::Left, device),
            (What::GoesOn { came, .. }, Some(why)) if is_back => {
                let came = came.take();
                return self.turn_back(came, why, device);
            }
            // Not even what was before comes.
            (What::TurnsBack, Some(_)) if is_back && !self.top().is_unsaved() => return self.leave(None, device),
            (What::GoesOn { .. } | What::TurnsBack, Some(_)) if is_ok => {
                return self.go_on_loading(loading.what, device);
            }
            (What::GoesOn { is_back: was_back, .. }, None) => *was_back |= is_back,
            _ => {}
        }
        self.loading = Some(loading);
        Change::Stay
    }
}

impl Lack {
    fn code(&self) -> ProblemCode {
        match self {
            Self::Room | Self::Code => ProblemCode::TooManyOpen,
            // Whoever asked is told so, and asks again.
            Self::Waits => ProblemCode::Busy,
            Self::Not(code) => *code,
        }
    }
}

/// The area and the entry of "infrared.learn".
fn parts(screen: &str) -> (&str, &str) {
    screen.split_once('.').unwrap_or((screen, ""))
}

impl<R: Registry + OnLine<0>, M: Memory> App for System<R, M> {
    type Work = Ticket;
    type Found = R::Found;

    fn nature(&self) -> Nature {
        if self.loading.is_some() {
            return Nature::STILL;
        }
        self.stand().map_or_else(|| self.top().nature(), |stand| stand.nature(self.card))
    }

    fn show(&self, to: &mut Shown<'_>, settings: &Settings, favorites: &Favorites) {
        match self.stand() {
            Some(stand) => stand.show(to, self.top().card(), self.card, R::CARDS, settings.language),
            None => self.top().show(to, &self.options, settings, favorites),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        self.is_asked = false;
        if self.loading.is_some() {
            let change = self.touch_loading(touch, is_ok, device);
            return self.done(change, device);
        }
        let card = self.card;
        let change = if let Some(stand) = self.stand_mut() {
            match stand.touch(touch, is_ok, card, R::CARDS) {
                Next::Here(change) => change,
                Next::Leaves => return self.stop(device),
                Next::Goes(route) => self.follow(Step::Go(route), device),
                Next::Again => {
                    self.stand = None;
                    let step = self.on_top(device, |top, with| top.again(with));
                    self.follow_here(step, device)
                }
            }
        } else {
            let step = self.on_top(device, |top, with| top.touch(touch, is_ok, with));
            self.follow(step, device)
        };
        self.done(change, device)
    }

    fn end(&mut self, device: &mut Device<'_>) -> Change {
        if self.stand().is_some() || self.loading.is_some() {
            return Change::Stay;
        }
        let step = self.on_top(device, |top, with| top.end(with));
        let change = self.follow_here(step, device);
        self.done(change, device)
    }

    fn stop(&mut self, device: &mut Device<'_>) -> Change {
        let change = if self.loading.is_some() {
            self.touch_loading(Touch::Press(Key::Back), false, device)
        } else if self.stand().is_some() {
            self.stand = None;
            if self.top().work().is_some() { self.stop_under(device) } else { Change::Returned }
        } else {
            let step = self.on_top(device, |top, with| top.stop(with));
            self.follow_here(step, device)
        };
        self.done(change, device)
    }

    fn home(&mut self, device: &mut Device<'_>) {
        self.close(device);
        self.renew();
    }

    fn work(&self) -> Option<Ticket> {
        self.top().work().filter(|_| self.stand().is_none() && self.loading.is_none())
    }

    fn place(&self) -> Place {
        // The first screen is only on when nothing is open over it, so it has the room of what would be there.
        let Some(Link::Open(at)) = self.links().last() else { return Place::default() };
        self.rooms[at].as_ref().map_or(Place::default(), |(opening, _)| Place { at, opening: *opening })
    }

    fn keeps(&mut self) {
        self.top_mut().0.keeps();
    }

    fn begins(&mut self, work: &Ticket) {
        self.began_with = if let Some(SdCard::Ready { serial, .. }) = self.card { Some(serial) } else { None };
        self.lacks = None;
        self.top_mut().0.begins(work, true);
        self.renew();
    }

    fn changes(&mut self, work: &Ticket) {
        self.top_mut().0.begins(work, false);
    }

    fn stopped(&mut self, work: &Ticket, done: u32, device: &mut Device<'_>) -> Change {
        let step = self.on_top(device, |top, with| top.stopped(work, done, with));
        let change = self.follow_here(step, device);
        self.done(change, device)
    }

    fn beside(&self, beside: Beside) -> Option<(Ticket, Place)> {
        self.all().find_map(|(place, here)| Some((here.beside(beside)?, place)))
    }

    fn lasting(&self, beside: Beside) -> Option<Ticket> {
        let work = R::lasting(beside, &self.options)?;
        let mark = Kept::beside(self.apart[apart(beside)?].as_ref(), &work);
        Some(Ticket::new(PartId { area: R::area_of(&work), part: 0 }, mark, &work))
    }

    fn begins_beside(&mut self, beside: Beside, place: Place, is_new: bool) {
        match apart(beside) {
            // It was kept as it was asked for.
            Some(_) if beside == Beside::Asked => {}
            Some(at) => {
                if let Some(work) = R::lasting(beside, &self.options) {
                    let mark = Kept::beside(self.apart[at].as_ref(), &work);
                    self.apart[at] = Some(Kept { mark, work });
                }
            }
            None => {
                if let Some((here, _)) = self.at_mut(place) {
                    here.begins_beside(beside, is_new);
                }
            }
        }
    }

    fn heard_beside(
        &mut self,
        beside: Beside,
        work: &Ticket,
        place: Option<Place>,
        told: Told<R::Found>,
        device: &mut Device<'_>,
    ) -> Change {
        let of_its_kind = || self.all().find(|(_, here)| here.part().area == work.part.area).map(|(place, _)| place);
        let Some(place) = place.or_else(of_its_kind) else { return Change::Stay };
        let is_on = place == self.place() && self.stand().is_none() && self.loading.is_none();
        // It is of no room, so it is with the system, which cannot lend both at once.
        let kept = apart(beside).and_then(|at| self.apart[at].take());
        let whose = kept.as_ref().map_or(Whose::Beside(beside), |kept| Whose::Nobody(&kept.work));
        let step = self.at_mut(place).map(|(here, options)| here.heard(&whose, told, &mut With { options, device }));
        if let Some(at) = apart(beside) {
            self.apart[at] = kept;
        }
        let Some(step) = step else { return Change::Stay };
        if is_on {
            let change = self.follow_here(step, device);
            return self.done(change, device);
        }
        debug_assert!(matches!(step, Step::Here(_)), "it is under another screen, which does not close by itself");
        Change::Stay
    }

    fn sd_card(&mut self, card: SdCard, device: &mut Device<'_>) -> Change {
        let before = self.card.replace(card);
        let on = self.place();
        let mut step = Step::Here(Change::Stay);
        let mut places = [None; OPEN + 1];
        places.iter_mut().zip(self.all()).for_each(|(slot, (place, _))| *slot = Some(place));
        for place in places.into_iter().flatten() {
            let Some((here, options)) = self.at_mut(place) else { continue };
            let own = here.sd_card(card, &mut With { options, device });
            if place == on {
                step = own;
            }
        }
        let began_with = self.began_with;
        let change = if let Some(stand) = self.stand_mut() {
            let is_other = stand.hear(before, card);
            match card {
                SdCard::Ready { serial, .. } if stand.trouble.problem == CardProblem::Unusable => {
                    if began_with.is_some_and(|before| before != serial) {
                        self.begin_on_another(device)
                    } else {
                        self.go_on(device)
                    }
                }
                _ if is_other => Change::Opened,
                _ => Change::Stay,
            }
        } else {
            self.follow_here(step, device)
        };
        self.done(change, device)
    }

    fn lacks(&mut self, bytes: u64) {
        self.lacks = Some(bytes);
    }

    fn does(&mut self, request: &Request<'_>, device: &mut Device<'_>) -> Option<Result<Ticket, ProblemCode>> {
        let part = Self::LEADS.operation(request).ok()?;
        let work = R::does(part.area, request, &mut With { options: &mut self.options, device })?;
        let at = apart(Beside::Asked)?;
        Some(work.and_then(|work| {
            // One goes on at a time, and whoever does it still asks for its work.
            if self.apart[at].is_some() {
                return Err(ProblemCode::Busy);
            }
            self.last += 1;
            let mark = (self.last, 0);
            let ticket = Ticket::new(part, mark, &work);
            self.apart[at] = Some(Kept { mark, work });
            Ok(ticket)
        }))
    }

    fn is_done(&mut self) {
        if let Some(at) = apart(Beside::Asked) {
            self.apart[at] = None;
        }
    }

    fn gave<'a>(&self, found: &'a R::Found) -> JobFound<'a> {
        R::gave(found)
    }

    fn heard(&mut self, work: &Ticket, told: Told<R::Found>, device: &mut Device<'_>) -> Change {
        let step = self.on_top(device, |top, with| top.heard(&Whose::Front(work), told, with));
        let change = self.follow_here(step, device);
        self.done(change, device)
    }

    fn ask(&mut self, request: &Request<'_>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let part = Self::LEADS.operation(request)?;
        if part.area == 0 {
            self.first.ask(request, &mut With { options: &mut self.options, device })?;
            self.clear();
            return Ok(self.done(Change::Opened, device));
        }
        let opened = self.open_with(part, true, |here, with| here.ask(request, with), device);
        self.opened_for_program(opened, part, device)
    }

    fn open(&mut self, name: &str, file: Option<&str>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let (area, entry) = parts(name);
        let to = file.map_or(To::Screen(At::entry(entry)), To::File);
        let part = Self::part_for(area, &to).ok_or(ProblemCode::NotFound)?;
        let opened = self.open_in(area, to, true, device);
        self.opened_for_program(opened, part, device)
    }

    fn go(&mut self, spot: &Spot, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let route = Route::Spot(spot.clone());
        let change = match self.go_to(&route, device) {
            Err(Lack::Waits) => self.wait_for(route, None),
            opened => opened.map_err(|lack| lack.code())?,
        };
        Ok(self.done(change, device))
    }

    fn loading(&self) -> Option<&Loading> {
        self.loading.as_ref()
    }

    fn arrived(&mut self, how: Result<(), ProblemCode>, device: &mut Device<'_>) -> Change {
        let Some(loading) = self.loading.take() else { return Change::Stay };
        let change = match (loading.what, how) {
            (what, Ok(())) => self.go_on_loading(what, device),
            (What::Asked, Err(_)) => Change::Stay,
            (What::Opens { came: None, .. }, Err(code)) => self.returned(Returned::NotOpened(code), device),
            (What::Opens { .. }, Err(_)) => self.unfold(Returned::Left, device),
            (What::GoesOn { came, is_back: true }, Err(code)) => self.turn_back(came, code, device),
            (what @ (What::GoesOn { .. } | What::TurnsBack), Err(code)) => {
                self.loading = Some(Loading { part: loading.part, failed: Some(code), what });
                Change::Opened
            }
        };
        self.done(change, device)
    }

    fn has(&self, area: &str) -> bool {
        Self::cards().any(|card| card.name == area)
    }

    fn question(&self, operation: Operation) -> Option<&'static dyn Guest> {
        Self::guests().find(|guest| guest.operation() == Some(operation))
    }

    fn options(&self) -> &dyn Groups {
        &self.options
    }

    fn options_mut(&mut self) -> Option<&mut dyn Groups> {
        Some(&mut self.options)
    }

    fn found(&self) -> JobFound<'_> {
        self.top().found()
    }

    fn answer(&self, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool {
        self.all().any(|(_, here)| here.answer(request, now, give))
    }
}

impl<R: Registry + OnLine<0>, M: Memory> System<R, M> {
    fn opened_for_program(
        &mut self,
        opened: Result<Change, Lack>,
        part: PartId,
        device: &mut Device<'_>,
    ) -> Result<Change, ProblemCode> {
        match opened {
            Ok(change) => Ok(self.done(change, device)),
            Err(lack) => {
                if matches!(lack, Lack::Waits) {
                    self.loading = Some(Loading::new(part, What::Asked));
                }
                Err(lack.code())
            }
        }
    }
}

/// Whether an area has the name of its line. One that is not begun has none.
#[doc(hidden)]
pub const fn is_name(name: &str, line: &str) -> bool {
    let (name, line) = (name.as_bytes(), line.as_bytes());
    let mut at = 0;
    while at < name.len() {
        if at >= line.len() || name[at] != line[at] {
            return false;
        }
        at += 1;
    }
    name.is_empty() || name.len() == line.len()
}

/// The registry of the areas, one line for each: the first screen of the device, and then the others in the order of the
/// menu. It makes one of each thing from all of them, so that the rest of the device does not know them apart. A line
/// that says `begun` shows only where the feature of that name is on, which is never on the device.
///
/// It gives `System`, which the shell runs in the memory of the platform, and what goes with it: `Work`, `Found`, `Held`
/// and `Options`.
#[macro_export]
macro_rules! areas {
    (
        first $first:ident: $First:ident = $from:path $(, $is_begun:ident)?;
        $($field:ident: $Name:ident = $path:path $(, $begun:ident)?;)*
    ) => {
        $crate::areas! { @line $First = $from $(, $is_begun)? }
        $($crate::areas! { @line $Name = $path $(, $begun)? })*

        $crate::areas! { @all $first: $First; $($field: $Name;)* }
        $crate::areas! { @here $($Name)* }

        /// The areas of this device.
        pub enum Areas {}

        pub type System<M> = $crate::System<Areas, M>;

        impl $crate::Registry for Areas {
            type Here<M: $crate::Memory> = Here<M>;
            type Work = Work;
            type Found = Found;
            type Options = Options;
            const CARDS: &'static [&'static $crate::Card] = CARDS;
            const AREAS: &'static [$crate::Resident] = AREAS;

            fn first() -> $crate::Seat<Self, 0, $crate::Inline> {
                $crate::Seat::inline(::core::default::Default::default())
            }

            fn lasting(beside: $crate::Beside, options: &Options) -> Option<Work> {
                let first = <$First as $crate::Area>::lasting(beside, &options.$first).map(Work::$First);
                first$(.or_else(|| <$Name as $crate::Area>::lasting(beside, &options.$field).map(Work::$Name)))*
            }

            fn does(
                area: u8,
                request: &$crate::oxi::Request<'_>,
                with: &mut $crate::With<'_, '_, Self>,
            ) -> Option<Result<Work, $crate::oxi::ProblemCode>> {
                if area == AreaLine::$First as u8 {
                    let around = &mut with.around(|options| &mut options.$first);
                    return <$First as $crate::Area>::does(request, around).map(|work| work.map(Work::$First));
                }
                $(if area == AreaLine::$Name as u8 {
                    let around = &mut with.around(|options| &mut options.$field);
                    return <$Name as $crate::Area>::does(request, around).map(|work| work.map(Work::$Name));
                })*
                None
            }

            fn gave(found: &Found) -> $crate::oxi::JobFound<'_> {
                match found {
                    Found::$First(found) => <$First as $crate::Area>::gave(found),
                    $(Found::$Name(found) => <$Name as $crate::Area>::gave(found),)*
                }
            }

            fn area_of(work: &Work) -> u8 {
                match work {
                    Work::$First(_) => AreaLine::$First as u8,
                    $(Work::$Name(_) => AreaLine::$Name as u8,)*
                }
            }
        }
    };

    // The type of a line, or nothing to show where it is only begun.
    (@line $Name:ident = $path:path) => {
        type $Name = $path;
    };
    (@line $Name:ident = $path:path, begun) => {
        #[cfg(feature = "begun")]
        type $Name = $path;
        #[cfg(not(feature = "begun"))]
        type $Name = $crate::Planned;
        // It still has to compile, and nothing of it gets into the firmware.
        #[cfg(not(feature = "begun"))]
        const _: usize = size_of::<$path>();
    };

    // What there is one of for each area, whether it is open or not.
    (@all $($field:ident: $Name:ident;)*) => {
        /// The number of each area in this build.
        #[derive(Clone, Copy)]
        enum AreaLine {
            $($Name,)*
        }

        const CARDS: &[&$crate::Card] = &[$(&<$Name as $crate::Area>::CARD),*];

        const AREAS: &[$crate::Resident] = &[$($crate::Resident {
            card: &<$Name as $crate::Area>::CARD,
            leads: <$Name as $crate::Area>::LEADS,
        }),*];

        const _: () = assert!(
            $crate::are_apart(AREAS),
            "two areas do the same errand, read the same kind of tag or open the same files",
        );

        // The name of an area is said in one place, and the line has the same.
        $(const _: () = {
            assert!(
                $crate::is_name(<$Name as $crate::Area>::CARD.name, stringify!($field)),
                concat!("the card of ", stringify!($field), " has another name"),
            );
            assert!(
                $crate::leads_somewhere(&AREAS[AreaLine::$Name as usize], <$Name as $crate::Area>::PARTS),
                concat!("a lead of ", stringify!($field), " is to nothing"),
            );
        };

        impl $crate::OnLine<{ AreaLine::$Name as usize }> for Areas {
            type Area = $Name;

            fn options(all: &Options) -> &<$Name as $crate::Area>::Options {
                &all.$field
            }

            fn options_mut(all: &mut Options) -> &mut <$Name as $crate::Area>::Options {
                &mut all.$field
            }

            fn work(work: <$Name as $crate::Area>::Work) -> Work {
                Work::$Name(work)
            }

            fn own_work(work: &Work) -> Option<&<$Name as $crate::Area>::Work> {
                if let Work::$Name(work) = work { Some(work) } else { None }
            }

            fn own_found(found: Found) -> Option<<$Name as $crate::Area>::Found> {
                if let Found::$Name(found) = found { Some(found) } else { None }
            }
        })*

        /// What one of the areas wants done.
        #[derive(Clone, PartialEq, $crate::Stays)]
        #[stays($crate::Stays)]
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum Work {
            $($Name(<$Name as $crate::Area>::Work),)*
        }

        impl $crate::Work for Work {
            fn effect(&self) -> $crate::oxi::Effect {
                match self {
                    $(Self::$Name(work) => $crate::Work::effect(work),)*
                }
            }

            fn name(&self) -> &str {
                match self {
                    $(Self::$Name(work) => $crate::Work::name(work),)*
                }
            }

            fn needs(&self) -> $crate::Needs {
                match self {
                    $(Self::$Name(work) => $crate::Work::needs(work),)*
                }
            }

            fn becomes(&self, next: &Self) -> bool {
                match (self, next) {
                    $((Self::$Name(work), Self::$Name(next)) => $crate::Work::becomes(work, next),)*
                    _ => false,
                }
            }
        }

        /// What the work of one of the areas found.
        #[derive($crate::Stays)]
        #[stays($crate::Stays)]
        #[allow(clippy::large_enum_variant, reason = "there is no heap to put the largest one in")]
        pub enum Found {
            $($Name(<$Name as $crate::Area>::Found),)*
        }

        /// The settings of all areas.
        #[derive(Default, $crate::Stays)]
        #[stays($crate::Stays)]
        pub struct Options {
            $(pub $field: <$Name as $crate::Area>::Options,)*
        }

        $crate::groups! { Options { $($field)* } }
    };

    // One of the areas over the first screen, in the memory of the platform.
    (@here $($Name:ident)*) => {
        type SeatOf<const LINE: usize, M> = $crate::Seat<Areas, LINE, M>;
        type HeldOf<const LINE: usize> = <<Areas as $crate::OnLine<LINE>>::Area as $crate::Area>::Held;

        pub enum Here<M: $crate::Memory> {
            $($Name(SeatOf<{ AreaLine::$Name as usize }, M>),)*
        }

        /// One of them that is on the card for as long as others need its room.
        pub enum Away<M: $crate::Memory> {
            $($Name($crate::Away<Areas, { AreaLine::$Name as usize }, M>),)*
        }

        /// What the works of one of them keep, for whoever does them.
        pub enum Held<M: $crate::Memory> {
            $($Name(M::Place<HeldOf<{ AreaLine::$Name as usize }>>),)*
        }

        impl<M: $crate::Memory> $crate::Seats<Areas, M> for Here<M> {
            type Away = Away<M>;
            type Held = Held<M>;

            fn make(part: $crate::PartId, memory: &mut M) -> Result<Self, $crate::Lack> {
                $(if part.area == AreaLine::$Name as u8 {
                    return $crate::Seat::make(part.part, memory).map(Self::$Name);
                })*
                Err($crate::Lack::Not($crate::oxi::ProblemCode::NotFound))
            }

            fn scenes(give: &mut dyn FnMut(&'static str, &mut $crate::Make<'_, M, Self>)) {
                $(<$Name as $crate::Area>::scenes(&mut |words, area| {
                    let mut area = Some(area);
                    give(words, &mut |memory| $crate::Seat::of_scene(area.take()?, memory).map(Self::$Name));
                });)*
            }

            fn screens(&self) -> &dyn $crate::Screens<Areas> {
                match self {
                    $(Self::$Name(seat) => seat,)*
                }
            }

            fn screens_mut(&mut self) -> &mut dyn $crate::Screens<Areas> {
                match self {
                    $(Self::$Name(seat) => seat,)*
                }
            }

            fn wake(&mut self, memory: &mut M) -> Result<(), $crate::Lack> {
                match self {
                    $(Self::$Name(seat) => seat.wake(memory),)*
                }
            }

            fn wake_before(&mut self, memory: &mut M) -> Option<Result<(), $crate::Lack>> {
                match self {
                    $(Self::$Name(seat) => seat.wake_before(memory),)*
                }
            }

            fn rest(&mut self) -> bool {
                match self {
                    $(Self::$Name(seat) => seat.rest(),)*
                }
            }

            fn had_card_news(&mut self) -> bool {
                match self {
                    $(Self::$Name(seat) => seat.had_card_news(),)*
                }
            }

            fn put_away(self, memory: &mut M) -> Result<Away<M>, Self> {
                match self {
                    $(Self::$Name(seat) => seat.put_away(memory).map(Away::$Name).map_err(Self::$Name),)*
                }
            }

            fn bring_back(away: Away<M>, memory: &mut M) -> Option<Self> {
                match away {
                    $(Away::$Name(away) => $crate::Seat::bring_back(away, memory).map(Self::$Name),)*
                }
            }

            fn lend(&mut self) -> Option<Held<M>> {
                match self {
                    $(Self::$Name(seat) => seat.held().take().map(Held::$Name),)*
                }
            }

            fn give_back(&mut self, held: Held<M>) {
                match (self, held) {
                    $((Self::$Name(seat), Held::$Name(held)) => *seat.held() = Some(held),)*
                    _ => {}
                }
            }
        }
    };
}
