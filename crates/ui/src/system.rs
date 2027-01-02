// SPDX-License-Identifier: GPL-3.0-only

//! The areas that are open, one over the other, and the way between them. Which areas there are is in a registry, which
//! [`areas!`](crate::areas) makes from one line for each.

use oxiflipper_design::{Key, Line, Touch};
use oxiflipper_protocol::{
    Written,
    oxi::{JobFound, Operation, ProblemCode, Reply, Request},
};
use oxiflipper_stays::Stays;

use crate::{
    app::{App, Change, Device, MemoryIs, Nature},
    area::{Answer, Area, Around, At, Backdrop, Card, Returned, Route, Spot, Step, To, has},
    arrows::AtHome,
    beside::{Beside, Lasted, Lasting},
    cases::{Cases, OfAll, Shapes, sort},
    favorites::Favorites,
    gate::{About, Gate, Happens, Of},
    guests::{Arrival, Guest, Posed},
    leads::{Leads, Resident},
    loading::{Came, Lead, Loading, What, without_code},
    memory::{Found, Memory, NotHere, PartId, Typed, Wanted},
    options::{self, Groups, Listed, Words},
    sdcard::{CardProblem, CardTrouble, Next, SdCard, Stand},
    seat::{Away, Lack, Seat, Whose},
    settings::Settings,
    shell::LentPicture,
    shown::Shown,
    ticket::{Lasts, Ticket},
    words::Both,
    work::{Ending, Order, Place, Told, Work, needs_permit},
};

/// How many areas have room at once, over the first screen.
pub const OPEN: usize = 3;
/// How many more can be under them, of which only a [`Spot`] is left, or which are on the card.
const FOLDED: usize = 2;
/// How many can be over the first screen.
pub(crate) const DEEPEST_CHAIN: usize = OPEN + FOLDED;
/// The area where parts of the device that are on the card are put back.
const REPAIRS: &str = "parts";
const _: () = assert!(OPEN < Place::MOST, "the shell does not know whose each of them is");

/// One of each thing, made from all areas.
pub trait Registry: Sized + 'static {
    type Work: Work + Stays;
    type Found: OfAll + Stays;
    /// The settings of all areas.
    type Options: Groups + Listed + Default + Stays;
    /// What the works of one of the areas keep, for whoever does them.
    type Held<M: Memory>: 'static;
    const CARDS: &'static [&'static Card];
    /// [`Area::GUESTS`] of each, in the same order.
    const GUESTS: &'static [&'static [&'static dyn Posed]];
    /// What is always there of each, in the same order.
    const AREAS: &'static [Resident];
    /// What is made for each, in the same order.
    const SHAPES: &'static [Shapes];

    /// The code of this part, when it is [in the program](Memory::LIBRARY).
    fn gate<M: Memory>(part: PartId) -> Option<&'static dyn Gate<M::Cases>>;
    /// Gives each scene of each area, which is made in the memory that it is then given.
    fn scenes<M: Memory>(give: &mut Scenes<'_, Self, M>);

    /// Of the area on this line.
    fn see_options<C: Cases>(options: &Self::Options, area: u8) -> C::Seen<'_>;
    fn lend_options<C: Cases>(options: &mut Self::Options, area: u8) -> C::Lent<'_>;

    /// For a computer, which knows all of the types.
    fn work_of<C: Cases>(work: C::Seen<'_>, area: u8) -> Option<Self::Work>;
    fn see_found<C: Cases>(found: &Self::Found) -> C::Seen<'_>;
    fn held<M: Typed>(held: M::Block<()>, area: u8) -> Result<Self::Held<M>, M::Block<()>>;
    fn block_of<M: Typed>(held: Self::Held<M>) -> M::Block<()>;

    /// With the line of the area that has it.
    fn lasting(beside: Beside, options: &Self::Options) -> Option<(u8, Lasting, About)>;
    /// It as a work of this area, and then what that found.
    fn work_that_lasts<C: Cases>(area: u8, what: &Lasting, give: &mut dyn FnMut(C::Lent<'_>));
    fn found_of<C: Cases>(area: u8, lasted: Lasted, give: &mut dyn FnMut(C::Lent<'_>));
    fn lasted<C: Cases>(
        area: u8,
        what: &Lasting,
        told: Told<C::Seen<'_>>,
        options: &mut Self::Options,
        now: u32,
    ) -> Option<Arrival>;
    /// Gives the work itself to whoever keeps it.
    fn does<C: Cases>(
        area: u8,
        request: &Request<'_>,
        with: &mut With<'_, '_, Self>,
        give: &mut dyn FnMut(C::Lent<'_>),
    ) -> Option<Result<About, ProblemCode>>;
    fn gave<C: Cases>(found: C::Seen<'_>) -> Option<Written<JobFound<'_>>>;
}

/// Makes the scene in this place, when there is room for it, and sets the options that go with it.
#[doc(hidden)]
pub type Make<'a, R, M> = dyn FnMut(Scene<'_, R, M>) -> Option<()> + 'a;

/// Takes each scene, with the word for what is special about it.
#[doc(hidden)]
pub type Scenes<'a, R, M> = dyn FnMut(&'static str, &mut Make<'_, R, M>) + 'a;

/// Where a scene goes.
#[doc(hidden)]
pub struct Scene<'a, R: Registry, M: Memory> {
    first: &'a mut Seat<R, M>,
    over: &'a mut Option<Seat<R, M>>,
    memory: &'a mut M,
    pub options: &'a mut R::Options,
}

impl<R: Registry, M: Memory> Scene<'_, R, M> {
    /// The area on this line, as it is in the scene.
    pub fn shows<A: Area>(self, line: u8, area: A) -> Option<()> {
        if line == 0 {
            return self.first.show_scene(area).then_some(());
        }
        *self.over = Some(Seat::of_scene(line, area, self.memory)?);
        Some(())
    }
}

/// What is at hand when something is done in an area.
pub struct With<'a, 'b, R: Registry> {
    pub options: &'a mut R::Options,
    pub device: &'a mut Device<'b>,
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
enum Left<M: Memory> {
    /// It opens there again.
    Spot(Spot),
    /// Something would be lost with it, so it is on the card as it was.
    Away(Away<M>),
}

/// What stands in for the screen of an area while the card is in its way.
#[derive(Stays)]
pub struct Stood {
    pub(crate) stand: Stand,
    /// The card that was in as the last work of its screen began.
    began_with: Option<u32>,
    /// The card that can be read since then, while something else was over the area.
    is_back: Option<u32>,
}

/// What a [`Loading`] is made for, before it is kept.
#[derive(Clone, Copy)]
enum Awaited<'a> {
    Opens(&'a Route),
    ComesBack(Returned<'a>),
    GoesOn(Option<Returned<'a>>),
    GoesBack { has_failed: bool },
    Asked,
}

/// What opens an area.
enum Opens<'a> {
    To(To<'a>),
    /// A program wants this done there.
    Asked(&'a Request<'a>),
}

/// How an area comes to be open.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    /// The person goes there.
    Over,
    /// A program does, which takes no room from the person.
    ForProgram,
    /// It was open, and made room.
    Back,
}

/// Which place of the way back an area gets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Seating {
    /// One more.
    Over,
    /// That of the last one, which closes.
    Instead,
    /// Its own.
    Back,
}

/// A mod has the memory that the code of the areas was in, and is over the screen that opened it.
struct Aside {
    place: Place,
    /// What that screen wants. It cannot say so without its code, and it goes on until the screen heard how it ended.
    work: Option<Ticket>,
    is: MemoryIs,
    /// Back was pressed meanwhile. It goes to the screen once that can say what is before it.
    goes_back: bool,
}

/// Where the person is in the areas of the device.
///
/// An area that opens comes over the one before, which is still there on the way back. The device makes room for it by
/// itself, and never asks the person what to close: first the code of what is under others goes, then the lowest area
/// folds, and one that would lose something with that is put on the card and comes back as it was.
// In this order, the small ones first: the chip reaches what is near the start with half the code.
#[repr(C)]
pub struct System<R: Registry, M: Memory> {
    /// A program opened the last one, and nobody did anything on it since. The next one that a program opens takes its
    /// place, unless something would be lost with it.
    is_asked: bool,
    /// Something could not make room because a work still ends that has memory.
    is_in_use: bool,
    /// How many works have what an area holds, also of one that closed since.
    lent: u8,
    /// Nobody said anything about it yet.
    card: Option<SdCard>,
    /// How many have opened so far.
    openings: u32,
    /// The last number that a work of a screen got.
    last: u32,
    /// The card that was in as the last work of a screen began.
    began_with: Option<u32>,
    lacks: Option<u64>,
    aside: Option<Aside>,
    /// The last one is on, and has a room unless something waits: see [`System::last_folded`].
    chain: [Option<Link>; DEEPEST_CHAIN],
    memory: M,
    asked: Option<M::Work<R>>,
    first: Seat<R, M>,
    /// Each has the number of its opening.
    rooms: [Option<(u32, Seat<R, M>)>; OPEN],
    /// Something waits for its code, or did not get it.
    loading: Option<Loading>,
    /// The works that are of no room, for as long as they go on: those that [last](Beside::lasts), and the one that a
    /// program asked for.
    lasting: Lasts,
    folded: [Option<Left<M>>; FOLDED],
    pub options: R::Options,
}

impl<R: Registry, M: Memory + Default> Default for System<R, M> {
    fn default() -> Self {
        Self::new(M::default())
    }
}

impl<R: Registry, M: Memory + Default> System<R, M> {
    /// Gives each screen of each area with made-up things in it, and with a word for what is special about it. The
    /// pictures of the documentation come from here, and so do the checks that go over all screens.
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        R::scenes::<M>(&mut |words, make| {
            let (mut system, mut over) = (Self::default(), None);
            let Self { first, memory, options, .. } = &mut system;
            if make(Scene { first, over: &mut over, memory, options }).is_some() {
                if let Some(here) = over {
                    system.put((0, Seating::Over), here, false);
                }
                give(words, system.ready());
            }
        });
        Stand::scenes(&mut |words, card, stand| {
            let mut system = Self { card: Some(card), ..Self::default() };
            system.stands(stand);
            give(words, system.ready());
        });
        // Whichever is the first in the menu says it as all others do.
        if let Some((area, card)) = (0..).zip(R::CARDS).find(|(_, card)| card.is_in_menu) {
            Loading::scenes(PartId { area, part: 0 }, card.name, &mut |card, loading| {
                give("", Self { card: Some(card), loading: Some(loading), ..Self::default() }.ready());
            });
        }
    }

    fn ready(mut self) -> Self {
        self.renew();
        self
    }
}

/// The first screen, in the memory where the others come to be.
pub struct Begun<R: Registry, M: Memory> {
    first: Seat<R, M>,
    memory: M,
}

impl<R: Registry, M: Memory> System<R, M> {
    const LEADS: Leads = Leads(R::AREAS);

    pub fn new(memory: M) -> Self {
        Self::with(Self::begin(memory))
    }

    /// The first screen is by far the largest of what is made as the device starts. So a device makes it before all else,
    /// while there is little on the stack, and gives it to [`System::with`].
    #[inline(never)]
    pub fn begin(mut memory: M) -> Begun<R, M> {
        Begun { first: Seat::first(&mut memory), memory }
    }

    /// Apart, or whoever gives it to the shell would have it on the stack twice.
    #[inline(never)]
    pub fn with(Begun { first, memory }: Begun<R, M>) -> Self {
        let mut system = Self {
            first,
            rooms: [const { None }; OPEN],
            folded: [const { None }; FOLDED],
            chain: [None; DEEPEST_CHAIN],
            openings: 0,
            is_asked: false,
            loading: None,
            aside: None,
            is_in_use: false,
            lent: 0,
            card: None,
            began_with: None,
            lacks: None,
            last: 0,
            lasting: Lasts::default(),
            asked: None,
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
    pub fn guests() -> impl Iterator<Item = &'static dyn Posed> {
        R::GUESTS.iter().copied().flatten().copied()
    }

    /// The work of a job, by what it was given with, for whoever does it. When there is none, this is how the job ended.
    pub fn work_of(&mut self, order: &Order<Ticket>) -> Result<M::Work<R>, Ending> {
        let what;
        let wanted = match order.beside {
            Some(Beside::Asked) => return self.asked.clone().ok_or(Ending::Stopped),
            Some(beside) if beside.lasts() => {
                what = self.lasting.of(beside).ok_or(Ending::Stopped)?.1;
                Wanted::Lasts(&what)
            }
            beside => {
                let whose = beside.map_or(Whose::Front(&order.work), Whose::Beside);
                let here = match self.rooms.get(order.place.at) {
                    _ if order.place.opening == 0 => Some(&self.first),
                    Some(Some((opening, here))) if *opening == order.place.opening => Some(here),
                    _ => None,
                };
                Wanted::Work(here.and_then(|here| here.given(&whose)).ok_or(Ending::Stopped)?)
            }
        };
        self.memory.work(order.work.part, wanted).ok_or(Ending::Failed(ProblemCode::TooManyOpen))
    }

    /// What the works of this area keep, for whoever does them. It is lent until [`System::give_back`], and nobody else has
    /// it meanwhile. There is none in the first screen.
    pub fn lend(&mut self, place: Place) -> Option<M::Held<R>> {
        let seat = self.seat_mut(place)?;
        let area = seat.part().area;
        let held = M::lend(seat.held().take()?, area).ok()?;
        self.lent += 1;
        Some(held)
    }

    /// It is gone when the area closed meanwhile.
    pub fn give_back(&mut self, place: Place, held: M::Held<R>) {
        self.lent = self.lent.saturating_sub(1);
        if let Some(seat) = self.seat_mut(place) {
            *seat.held() = Some(M::take_back(held));
        }
    }

    /// Whether what opens waits for a work to give back what it has, and not for the card.
    pub(crate) fn waits_for_held(&self) -> bool {
        self.is_in_use && self.loading.as_ref().is_some_and(Loading::waits)
    }

    pub const fn memory(&self) -> &M {
        &self.memory
    }

    fn links(&self) -> impl DoubleEndedIterator<Item = Link> {
        self.chain.iter().flatten().copied()
    }

    /// The last link, and which one it is.
    fn last_link(&self) -> Option<(usize, Link)> {
        self.links().enumerate().last()
    }

    fn top(&self) -> &Seat<R, M> {
        self.at(self.place()).unwrap_or(&self.first)
    }

    fn at(&self, place: Place) -> Option<&Seat<R, M>> {
        if place.opening == 0 {
            return Some(&self.first);
        }
        let (opening, here) = self.rooms.get(place.at)?.as_ref()?;
        (*opening == place.opening).then_some(here)
    }

    /// The area that is so many over the first screen, when it has a room.
    fn open_at(&self, height: usize) -> Option<(Place, &Seat<R, M>)> {
        let Some(link) = height.checked_sub(1) else { return Some((Place::default(), &self.first)) };
        let Some(Some(Link::Open(at))) = self.chain.get(link) else { return None };
        let (opening, here) = self.rooms.get(*at)?.as_ref()?;
        Some((Place { at: *at, opening: *opening }, here))
    }

    /// The areas that are open, from the one that is on down to the first screen.
    fn all(&self) -> impl Iterator<Item = (Place, &Seat<R, M>)> {
        (0..=DEEPEST_CHAIN).rev().filter_map(|height| self.open_at(height))
    }

    fn seat_mut(&mut self, place: Place) -> Option<&mut Seat<R, M>> {
        let (opening, here) = self.rooms.get_mut(place.at)?.as_mut()?;
        (*opening == place.opening).then_some(here)
    }

    fn at_mut(&mut self, place: Place) -> Option<(&mut Seat<R, M>, &mut R::Options)> {
        let here = if place.opening == 0 {
            &mut self.first
        } else {
            self.rooms
                .get_mut(place.at)?
                .as_mut()
                .filter(|(opening, _)| *opening == place.opening)
                .map(|(_, here)| here)?
        };
        Some((here, &mut self.options))
    }

    fn top_mut(&mut self) -> (&mut Seat<R, M>, &mut R::Options) {
        let place = self.place();
        let top = match self.rooms.get_mut(place.at) {
            Some(Some((_, here))) if place.opening != 0 => here,
            _ => &mut self.first,
        };
        (top, &mut self.options)
    }

    /// This happens in the area that is on.
    fn top_does(&mut self, what: Happens<'_, '_, M::Cases>, device: &mut Device<'_>) -> Step {
        let (top, options) = self.top_mut();
        top.does(what, &mut With { options, device })
    }

    /// What stands in for the screen that is on.
    fn stand(&self) -> Option<&Stand> {
        self.top().stand()
    }

    fn stood_mut(&mut self) -> Option<&mut Stood> {
        self.top_mut().0.stood().as_mut()
    }

    /// Every area that is open hears how the card is, or that a list changed when there is no card in this. What the one that
    /// is on wants after it comes back, and whether it stands in front of another problem now. It is apart as
    /// [`System::waits_to_open`] is.
    #[inline(never)]
    fn all_hear_of(&mut self, card: Option<SdCard>, device: &mut Device<'_>) -> (Step, bool) {
        let before = self.card;
        self.card = card.or(before);
        let on = self.place();
        let (mut step, mut is_other) = (Step::Here(Change::Stay), false);
        for height in (0..=DEEPEST_CHAIN).rev() {
            let Some((place, _)) = self.open_at(height) else { continue };
            let Some((here, options)) = self.at_mut(place) else { continue };
            let with = &mut With { options, device };
            let own = match card {
                Some(card) => here.sd_card(card, with),
                None => here.does(Happens::ListsChanged, with),
            };
            if place == on {
                step = own;
            }
            let (Some(card), Some(stood)) = (card, here.stood()) else { continue };
            is_other |= stood.stand.hear(before, card) && place == on;
            stood.is_back = match card {
                SdCard::Ready { serial, .. } if stood.stand.trouble.problem == CardProblem::Unusable => Some(serial),
                _ => None,
            };
        }
        (step, is_other)
    }

    /// This comes over the screen that is on.
    fn stands(&mut self, stand: Stand) {
        let stood = Stood { stand, began_with: self.began_with, is_back: None };
        *self.top_mut().0.stood() = Some(stood);
    }

    /// And goes again.
    fn stands_no_more(&mut self) {
        *self.top_mut().0.stood() = None;
    }

    /// The screen that is on may want another work now, and whoever asks after this hears of it.
    fn renew(&mut self) {
        if self.last_folded().is_some() {
            return;
        }
        let mut last = self.last;
        self.top_mut().0.renew(&mut last);
        self.last = last;
    }

    /// Everything that may have changed the screen that is on ends with this. Its next scene may be in another part.
    fn done(&mut self, change: Change, device: &mut Device<'_>) -> Change {
        if self.loading.is_none() {
            self.has_code(None, device);
        }
        self.renew();
        change
    }

    /// Whether the code of the screen that is on is there. It is brought when it is not, and then what `came` meanwhile
    /// waits for it.
    fn has_code(&mut self, came: Option<Returned<'_>>, device: &mut Device<'_>) -> bool {
        // Nobody sees it under the mod.
        if self.is_under_mod() {
            return false;
        }
        let Err(lack) = self.wake(device) else {
            let place = self.place();
            self.aside.take_if(|aside| aside.place == place);
            return true;
        };
        self.waits_for(self.top_part(), Awaited::GoesOn(came), lack, device.now);
        false
    }

    fn wake(&mut self, device: &mut Device<'_>) -> Result<(), Lack> {
        let place = self.place();
        self.is_in_use = false;
        loop {
            let Some((_, here)) = self.rooms[place.at].as_mut().filter(|(opening, _)| *opening == place.opening) else {
                return Ok(());
            };
            match here.wake(&mut self.memory) {
                Ok(false) => break,
                woke => {
                    if !self.clears_for(place, woke.map(|_| ()), Way::Back)? {
                        break;
                    }
                }
            }
        }
        if let Some(card) = self.card
            && self.seat_mut(place).is_some_and(Seat::had_card_news)
        {
            self.catches_up(card, device);
        }
        Ok(())
    }

    /// Its screen comes right after this, so there is nothing to say of the change. Apart, because that is a kilobyte.
    #[inline(never)]
    fn catches_up(&mut self, card: SdCard, device: &mut Device<'_>) {
        let (top, options) = self.top_mut();
        top.sd_card(card, &mut With { options, device });
    }

    fn is_under_mod(&self) -> bool {
        self.waiting().is_some_and(|aside| aside.is != MemoryIs::OnItsWay)
    }

    /// For as long as a mod has the memory for the code of the screen that is on, or that is still on its way back.
    fn waiting(&self) -> Option<&Aside> {
        self.aside.as_ref().filter(|aside| aside.place == self.place())
    }

    /// Whether a mod goes for this. What the person opens always gets its room, and a program only takes the place of what
    /// one opened.
    fn closes_mod(&mut self, way: Way) -> bool {
        let is_let = way != Way::ForProgram || self.is_asked && !self.top().is_unsaved();
        let Some(aside) = self.aside.as_mut().filter(|aside| is_let && aside.is != MemoryIs::OnItsWay) else {
            return false;
        };
        aside.is = MemoryIs::Wanted;
        true
    }

    /// Back, or a program that stops what goes on, while the screen cannot hear of it.
    fn leaves_mod(&mut self) -> Change {
        if let Some(aside) = &mut self.aside {
            (aside.work, aside.goes_back) = (None, true);
        }
        Change::Stay
    }

    /// Lets go of the code of the lowest of the first areas that has any, whose room stays.
    fn rest(&mut self, count: usize) -> bool {
        let chain = self.chain;
        chain.into_iter().flatten().take(count).any(|link| match link {
            Link::Open(at) => self.rooms[at].as_mut().is_some_and(|(_, here)| here.rest()),
            Link::Folded(_) => false,
        })
    }

    /// Whether to try once more when something has no memory, or when its works would have none. Whatever is in the way of
    /// that and not on the display makes room. Then a work that still ends is waited for.
    ///
    /// It opens all the same when its works have no room with nothing else there. Whoever does one of them says so. For a
    /// part that [stays](crate::Area::RESIDENT) everything makes room, because its works take all that there is.
    fn clears(&mut self, came: Result<(), Lack>, stays: bool, way: Way, seating: Seating) -> Result<bool, Lack> {
        match came {
            Ok(()) if stays => {}
            Ok(()) => match self.memory.has_room_for_works() {
                Ok(()) => return Ok(false),
                Err(NotHere::Waits) => return Err(Lack::Waits),
                Err(_) => {}
            },
            Err(Lack::Code | Lack::Room) => {}
            Err(lack) => return Err(lack),
        }
        // One that is open already is the last of them.
        let is_open = seating == Seating::Instead;
        if self.rest(self.links().count() - usize::from(is_open)) || self.make_room(way) {
            return Ok(true);
        }
        // What an open area does may go on with another of its screens.
        if came.is_err() || !is_open {
            self.is_in_use |= self.is_any_ending();
            if self.is_in_use {
                return Err(Lack::Waits);
            }
        }
        if came.is_err() && self.closes_mod(way) {
            return Err(Lack::Waits);
        }
        came.map(|()| false)
    }

    /// The same for an open area that got other code. One that waits has none, and asks for all of it again.
    fn clears_for(&mut self, place: Place, came: Result<(), Lack>, way: Way) -> Result<bool, Lack> {
        let stays = self.seat_mut(place).is_some_and(|here| here.stays());
        let clears = self.clears(came, stays, way, Seating::Instead);
        if clears.is_err()
            && let Some(here) = self.seat_mut(place)
        {
            here.rest();
        }
        clears
    }

    /// Whether a work has memory that nobody wants any more. What only an open area wants has no end, so nobody waits for
    /// that.
    fn is_any_ending(&self) -> bool {
        let goes_on = self.rooms.iter().flatten().filter(|(_, here)| here.is_lent() && here.goes_on_beside());
        usize::from(self.lent) > goes_on.count()
    }

    /// The area is on again after something that was over it. While the card is in its way it does not hear of that: only
    /// what stands in for it asked for anything.
    ///
    /// Apart, because something opens before this and not while it runs, and that is the deepest way of all.
    #[inline(never)]
    fn returned(&mut self, with: Returned<'_>, device: &mut Device<'_>) -> Change {
        if !self.has_code(Some(with), device) {
            return if self.waited() == Change::Opened { Change::Opened } else { Change::Returned };
        }
        let Some(stood) = self.stood_mut() else {
            let step = self.top_does(Happens::Returned(with), device);
            // What the person did for it is over, and may lead on: from what was deleted to the list that it was in.
            return if let Returned::Answer(_) = with {
                self.follow(&step, device)
            } else {
                self.follow_here(&step, device)
            };
        };
        match with {
            Returned::NotOpened(code) => {
                stood.stand.refuse(code);
                Change::Moved
            }
            // What was in the way is gone.
            Returned::Answer(Answer::Deleted | Answer::Trashed(_)) => self.go_on(device),
            Returned::Left | Returned::Answer(_) => match stood.is_back.take() {
                Some(serial) => self.can_read(serial, device),
                None => Change::Returned,
            },
        }
    }

    /// The card that the area waited for is there.
    fn can_read(&mut self, serial: u32, device: &mut Device<'_>) -> Change {
        let began_with = self.stood_mut().and_then(|stood| stood.began_with);
        if began_with.is_some_and(|before| before != serial) {
            self.begin_on_another(device)
        } else {
            self.go_on(device)
        }
    }

    /// The card is not in the way any more. What reads begins again by itself, and what writes waits for a key.
    fn go_on(&mut self, device: &mut Device<'_>) -> Change {
        self.stands_no_more();
        self.renew();
        let is_let = self.top().work().is_none_or(|work| !needs_permit(&work));
        if is_let { Change::Returned } else { self.stop_under(device) }
    }

    /// Stops what the area still wants under what was over it.
    fn stop_under(&mut self, device: &mut Device<'_>) -> Change {
        match self.stop_top(device) {
            Change::Stay => Change::Returned,
            change => change,
        }
    }

    #[inline(never)]
    fn again_on_top(&mut self, device: &mut Device<'_>) -> Change {
        let step = self.top_does(Happens::Again, device);
        self.follow_here(&step, device)
    }

    /// Apart, as those before: a [`Step`] is a kilobyte, and whoever stops something else does not need one on the stack.
    #[inline(never)]
    fn stop_top(&mut self, device: &mut Device<'_>) -> Change {
        let step = self.top_does(Happens::Stop, device);
        self.follow_here(&step, device)
    }

    /// Nothing that the area showed is on this card, so it begins again, unless something would be lost with it.
    fn begin_on_another(&mut self, device: &mut Device<'_>) -> Change {
        let place = self.place();
        if place.opening == 0 || self.top().is_unsaved() {
            return self.go_on(device);
        }
        let part = PartId { part: 0, ..self.top_part() };
        let Ok(mut here) = self.make(part, Way::ForProgram) else { return self.go_on(device) };
        let with = &mut With { options: &mut self.options, device };
        if here.open(To::Screen(At::START), with).is_none() {
            return self.go_on(device);
        }
        self.stands_no_more();
        self.put((place.at, Seating::Instead), here, self.is_asked)
    }

    /// The one that has the screen that is on.
    fn top_part(&self) -> PartId {
        self.top().part()
    }

    /// Whether one more can open. It is asked before anything is made for it, so that nothing changes when it cannot.
    fn has_room(&self, way: Way) -> bool {
        way == Way::Back
            || self.last_of_program(way).is_some()
            || self.rooms.iter().any(Option::is_none)
            || self.folded.iter().any(Option::is_none)
            || way == Way::Over && matches!(self.lowest_folded(), Some((_, _, Left::Spot(_))))
    }

    /// The room of the last one, when a program opened it and may put another one in its place.
    fn last_of_program(&self, way: Way) -> Option<usize> {
        if way != Way::ForProgram || !self.is_asked || self.top().is_unsaved() {
            return None;
        }
        if let (_, Link::Open(at)) = self.last_link()? { Some(at) } else { None }
    }

    /// The end of the way back: its link, its place and what it is.
    fn lowest_folded(&self) -> Option<(usize, usize, &Left<M>)> {
        let mut links = self.links().enumerate();
        links.find_map(|(link, one)| match one {
            Link::Folded(place) => Some((link, place, self.folded[place].as_ref()?)),
            Link::Open(_) => None,
        })
    }

    /// The last link and its place, when it has no room. Something waits then, either for that area or for one to open over
    /// it, and nothing is on.
    fn last_folded(&self) -> Option<(usize, usize)> {
        if let (link, Link::Folded(place)) = self.last_link()? { Some((link, place)) } else { None }
    }

    /// Memory for one more area, and its code. Whatever is in the way of that and not on the display makes room.
    fn make(&mut self, part: PartId, way: Way) -> Result<Seat<R, M>, Lack> {
        self.is_in_use = false;
        loop {
            let made = Seat::make(part, &mut self.memory);
            let stays = made.as_ref().is_ok_and(Seat::stays);
            match self.clears(made.as_ref().map(|_| ()).map_err(|lack| *lack), stays, way, Seating::Over) {
                Ok(true) => {}
                Ok(false) => return made,
                // To go back frees nothing, so nobody is told to.
                Err(Lack::Code | Lack::Room) if self.rooms.iter().all(Option::is_none) => {
                    return Err(Lack::Not(ProblemCode::Full));
                }
                Err(lack) => return Err(lack),
            }
        }
    }

    /// The lowest area that can gives up its room. What the person opens always gets it, so the one that is on goes too when
    /// that is not enough, and what comes of the new one waits until it is back.
    fn make_room(&mut self, way: Way) -> bool {
        let all = self.links().count();
        let count = if way == Way::Over && self.stand().is_none() { all } else { all.saturating_sub(1) };
        (0..count).any(|link| self.fold(link, way))
    }

    /// Where the next one goes.
    fn room(&mut self, way: Way) -> Option<(usize, Seating)> {
        if let Some(at) = self.last_of_program(way) {
            return Some((at, Seating::Instead));
        }
        if self.rooms.iter().all(Option::is_some) {
            self.make_room(way);
        }
        let seating = if way == Way::Back { Seating::Back } else { Seating::Over };
        self.rooms.iter().position(Option::is_none).map(|at| (at, seating))
    }

    /// The first is from [`System::room`].
    fn put(&mut self, (at, seating): (usize, Seating), here: Seat<R, M>, is_asked: bool) -> Change {
        // Its work ends with this, whatever comes back to it.
        if let Some(aside) = &mut self.aside {
            aside.work = None;
        }
        // 0 is for no area.
        self.openings = self.openings.wrapping_add(1).max(1);
        self.rooms[at] = Some((self.openings, here));
        let link = match seating {
            Seating::Instead => None,
            Seating::Over => self.chain.iter().position(Option::is_none),
            Seating::Back => self.last_folded().map(|(link, place)| {
                self.folded[place] = None;
                link
            }),
        };
        if let Some(link) = link {
            self.chain[link] = Some(Link::Open(at));
        }
        self.is_asked = is_asked;
        Change::Opened
    }

    /// Frees the room of this link, and says whether it could. When there are too many, the way back gets shorter by its
    /// lowest one, which had nothing to lose either. A program does not take that from the person.
    fn fold(&mut self, link: usize, way: Way) -> bool {
        let Some(Link::Open(room)) = self.chain[link] else { return false };
        let free = self.folded.iter().position(Option::is_none);
        let lowest = match self.lowest_folded() {
            _ if free.is_some() => None,
            Some((lowest, place, Left::Spot(_))) if way != Way::ForProgram => Some((lowest, place)),
            _ => return false,
        };
        let Some(place) = free.or(lowest.map(|(_, place)| place)) else { return false };
        let Some((opening, here)) = self.rooms[room].take() else { return false };
        let left = match here.spot() {
            Some(spot) => Left::Spot(spot),
            None => match here.put_away(&mut self.memory) {
                Ok(away) => Left::Away(away),
                Err(here) => {
                    self.is_in_use |= here.is_lent() && !here.goes_on_beside();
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

    fn part_for((area, to): (&str, To<'_>)) -> Option<PartId> {
        match to {
            To::Screen(at) => Self::LEADS.screen(area, at.entry),
            To::File(path) | To::Use(path) => Self::LEADS.file(area, path),
            To::Errand(errand) => Self::LEADS.errand(errand.kind()),
        }
    }

    /// `area` is empty for whoever opens this. When its code is on its way, that is an error like any other here, and
    /// whoever asked keeps what it wanted.
    fn open_in(&mut self, whose: (&str, To<'_>), way: Way, device: &mut Device<'_>) -> Result<Change, Lack> {
        let (_, to) = whose;
        let part = Self::part_for(whose).ok_or(Lack::Not(ProblemCode::NotFound))?;
        if part.area == 0 {
            // The first screen is there already, under what is open. So to go there closes all of that. The person sees
            // what they throw away with it, and a program that says a name does not.
            if way == Way::ForProgram && self.is_unsaved() {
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
        self.open_with(part, way, &Opens::To(to), device)
    }

    fn open_with(&mut self, part: PartId, way: Way, what: &Opens<'_>, device: &mut Device<'_>) -> Result<Change, Lack> {
        const TOO_MANY: Lack = Lack::Not(ProblemCode::TooManyOpen);
        if !self.has_room(way) {
            return Err(TOO_MANY);
        }
        let mut here = self.make(part, way)?;
        let with = &mut With { options: &mut self.options, device };
        match *what {
            Opens::To(to) => here.open(to, with).ok_or(Lack::Not(ProblemCode::NotFound))?,
            Opens::Asked(request) => {
                here.ask(request, with).map_err(Lack::Not)?;
                // Nobody saw it yet, so there is nothing to undo.
                here.needs().and(with.device.taken).ok_or(Lack::Not(ProblemCode::Busy))?;
            }
        }
        let room = self.room(way).ok_or(if self.is_in_use { Lack::Waits } else { TOO_MANY })?;
        Ok(self.put(room, here, way == Way::ForProgram))
    }

    /// What is a kilobyte goes along by its address here and below, because the way from here to an area that opens is the
    /// deepest that there is on the stack.
    fn follow(&mut self, step: &Step, device: &mut Device<'_>) -> Change {
        if let Step::Go(route) = step { self.goes(route, device) } else { self.follow_here(step, device) }
    }

    /// The person goes there, now or as soon as its code is there. Whoever asked hears why it did not open, and when that is
    /// about its code a screen says so first.
    fn goes(&mut self, route: &Route, device: &mut Device<'_>) -> Change {
        let lack = match self.go_to(route, Way::Over, device) {
            Ok(change) => return change,
            Err(lack) => lack,
        };
        match (lack, Self::part_of(route)) {
            (Lack::Waits | Lack::Missing(_), Some(part)) => self.does_not_open(part, route, lack, device),
            _ => self.unfold(Returned::NotOpened(lack.code()), device),
        }
    }

    /// The code of this part is on its way, or does not come. Then the area may have something in the part that
    /// [stays](crate::Area::RESIDENT) for who wanted this, such as the settings that need no card.
    fn does_not_open(&mut self, part: PartId, route: &Route, lack: Lack, device: &mut Device<'_>) -> Change {
        if let (Lack::Missing(_), Route::Spot(spot)) = (&lack, route)
            && let Some(change) = self.open_what_stays(part, spot, device)
        {
            return change;
        }
        self.waits_to_open(part, route, lack, device.now)
    }

    #[inline(never)]
    fn open_what_stays(&mut self, part: PartId, spot: &Spot, device: &mut Device<'_>) -> Option<Change> {
        let stays = R::AREAS.get(usize::from(part.area))?.stays.filter(|stays| *stays != part.part)?;
        let (_, entry) = parts(spot.screen.as_str());
        let to = To::Screen(At { entry, about: spot.about.as_str(), row: None });
        self.open_with(PartId { part: stays, ..part }, Way::Over, &Opens::To(to), device).ok()
    }

    fn waits_to_open(&mut self, part: PartId, route: &Route, lack: Lack, now: u32) -> Change {
        self.waits_for(part, Awaited::Opens(route), lack, now)
    }

    /// Apart, because what opens is on the stack in here, and when it does not open the wait for it goes deep by itself.
    #[inline(never)]
    fn go_to(&mut self, route: &Route, way: Way, device: &mut Device<'_>) -> Result<Change, Lack> {
        self.open_in(towards(route), way, device)
    }

    fn part_of(route: &Route) -> Option<PartId> {
        Self::part_for(towards(route))
    }

    /// Nothing is another on the display until the code is there, or a moment is over, unless it does not come at all.
    ///
    /// Apart, because what it waits for can be a kilobyte, and only in here is it on the stack.
    #[inline(never)]
    fn waits_for(&mut self, part: PartId, what: Awaited<'_>, lack: Lack, now: u32) -> Change {
        let what = match what {
            Awaited::Opens(route) => What::Opens { route: route.clone() },
            Awaited::ComesBack(with) => What::ComesBack { came: Came::of(with) },
            Awaited::GoesOn(with) => What::GoesOn { came: with.map(Came::of), is_back: false },
            Awaited::GoesBack { has_failed } => What::GoesBack { has_failed },
            Awaited::Asked => What::Asked,
        };
        let failed = (lack != Lack::Waits).then(|| lack.code());
        self.loading = Some(Loading { part, failed, what, since: now });
        self.waited()
    }

    /// What [`System::waits_for`] is for the shell.
    fn waited(&self) -> Change {
        if self.loading.as_ref().is_some_and(|loading| !loading.waits()) { Change::Opened } else { Change::Stay }
    }

    /// For what comes by itself, which never opens another area over what the person sees.
    fn follow_here(&mut self, step: &Step, device: &mut Device<'_>) -> Change {
        match step {
            Step::Here(change) => *change,
            Step::Leave => self.leave(Returned::Left, device),
            Step::Give(answer) => self.leave(Returned::Answer(answer), device),
            // What is under it did not ask for what a program opened.
            Step::NotOpened(_) if self.is_asked => self.leave(Returned::Left, device),
            Step::NotOpened(code) => self.leave(Returned::NotOpened(*code), device),
            Step::Led(route) => self.goes(route, device),
            Step::Card(trouble) => self.lacks_card(trouble),
            Step::Instead(route) => self.leads_on(route, device),
            Step::Go(_) => {
                debug_assert!(false, "it goes to another area, and no key said so");
                Change::Stay
            }
        }
    }

    #[inline(never)]
    fn lacks_card(&mut self, trouble: &CardTrouble) -> Change {
        let mut stand = Stand::new(trouble.clone(), self.began_with.is_some());
        if let CardProblem::Full(bytes) = &mut stand.trouble.problem {
            *bytes = bytes.or(self.lacks);
        }
        self.lacks = None;
        self.stands(stand);
        Change::Opened
    }

    /// The last area is over, and this opens in its place. The first screen is under all others, so to go there would close
    /// what the person came from too. Then they go back to that.
    fn leads_on(&mut self, route: &Route, device: &mut Device<'_>) -> Change {
        let part = Self::part_of(route);
        if self.links().count() > 1 && part.is_none_or(|part| part.area == 0) {
            return self.leave(Returned::Left, device);
        }
        if !self.close_last() {
            return Change::Stay;
        }
        match (self.go_to(route, Way::Over, device), part) {
            (Ok(change), _) => change,
            (Err(lack @ (Lack::Waits | Lack::Missing(_))), Some(part)) => self.does_not_open(part, route, lack, device),
            // Nobody there asked for it.
            (Err(_), _) => self.unfold(Returned::Left, device),
        }
    }

    /// It says whether there was one. There is nowhere to go from the first screen.
    fn close_last(&mut self) -> bool {
        let Some(last) = self.links().count().checked_sub(1) else { return false };
        if let Some(Link::Open(at)) = self.chain[last].take() {
            self.rooms[at] = None;
        }
        self.is_asked = false;
        true
    }

    fn leave(&mut self, with: Returned<'_>, device: &mut Device<'_>) -> Change {
        if !self.close_last() {
            return Change::Stay;
        }
        self.unfold(with, device)
    }

    /// The one that is on now may have no room any more. The file that a spot is about may be gone, and then the one before
    /// is on. What was put on the card is never lost by itself: it waits there for the person.
    fn unfold(&mut self, mut with: Returned<'_>, device: &mut Device<'_>) -> Change {
        while let Some((_, place)) = self.last_folded() {
            let (part, opened) = self.open_folded(place, device);
            let is_kept = matches!(self.folded[place], Some(Left::Away(_)));
            match (opened, part) {
                (Ok(()), _) => break,
                (Err(lack), Some(part)) if is_kept || matches!(lack, Lack::Waits | Lack::Missing(_)) => {
                    return self.waits_to_come_back(part, with, lack, device.now);
                }
                _ => self.forget_last(),
            }
            // Whoever wanted the answer is not there any more.
            with = Returned::Left;
        }
        self.returned(with, device)
    }

    /// Apart from the wait for its code, so that only one of them is on the stack.
    #[inline(never)]
    fn open_folded(&mut self, place: usize, device: &mut Device<'_>) -> (Option<PartId>, Result<(), Lack>) {
        match &self.folded[place] {
            Some(Left::Spot(spot)) => {
                let spot = spot.clone();
                (Self::part_for(to_spot(&spot)), self.open_in(to_spot(&spot), Way::Back, device).map(|_| ()))
            }
            Some(Left::Away(away)) => (Some(away.part()), self.bring_back(place)),
            None => (None, Err(Lack::Not(ProblemCode::NotFound))),
        }
    }

    #[inline(never)]
    fn waits_to_come_back(&mut self, part: PartId, with: Returned<'_>, lack: Lack, now: u32) -> Change {
        match self.waits_for(part, Awaited::ComesBack(with), lack, now) {
            Change::Stay => Change::Returned,
            change => change,
        }
    }

    #[inline(never)]
    fn bring_back(&mut self, place: usize) -> Result<(), Lack> {
        let room = self.room(Way::Back).ok_or(Lack::Room)?;
        loop {
            let Some(Left::Away(away)) = self.folded[place].take() else {
                return Err(Lack::Not(ProblemCode::NotFound));
            };
            match Seat::bring_back(away, &mut self.memory) {
                Ok(here) => {
                    self.put(room, here, false);
                    return Ok(());
                }
                Err((away, lack)) => {
                    self.folded[place] = Some(Left::Away(away));
                    if lack != Lack::Room || !self.make_room(Way::Back) {
                        let waits = lack == Lack::Room && self.closes_mod(Way::Back);
                        return Err(if waits { Lack::Waits } else { lack });
                    }
                }
            }
        }
    }

    /// The last one does not come back.
    fn forget_last(&mut self) {
        if let Some((link, place)) = self.last_folded() {
            (self.chain[link], self.folded[place]) = (None, None);
        }
    }

    /// Something did not open that whoever asked says themselves. What made room for it is on again.
    fn stays(&mut self, device: &mut Device<'_>) {
        let change = if self.last_folded().is_some() { self.unfold(Returned::Left, device) } else { Change::Stay };
        self.done(change, device);
    }

    /// Closes all that is over the first screen, which is as it was.
    fn close(&mut self, device: &mut Device<'_>) -> Change {
        self.clear();
        match self.first.does(Happens::Returned(Returned::Left), &mut With { options: &mut self.options, device }) {
            Step::Here(change) => change,
            _ => Change::Returned,
        }
    }

    fn clear(&mut self) {
        self.rooms.fill_with(|| None);
        self.folded.fill_with(|| None);
        self.chain = [None; DEEPEST_CHAIN];
        self.is_asked = false;
        *self.first.stood() = None;
        self.loading = None;
    }

    /// The code is there, or is asked for once more.
    fn go_on_loading(&mut self, part: PartId, what: &What, device: &mut Device<'_>) -> Change {
        match what {
            What::Asked => {
                self.loading = Some(Loading { part, failed: None, what: What::Asked, since: device.now });
                Change::Stay
            }
            What::Opens { route } => self.goes(route, device),
            What::ComesBack { came } => self.unfold(came.returned(), device),
            What::GoesBack { has_failed } => self.go_back(*has_failed, device),
            What::GoesOn { came, is_back } => self.goes_on(came.as_ref().map(Came::returned), *is_back, device),
        }
    }

    fn goes_on(&mut self, came: Option<Returned<'_>>, is_back: bool, device: &mut Device<'_>) -> Change {
        if !self.has_code(came, device) {
            if let Some(Loading { what: What::GoesOn { is_back: was_back, .. }, .. }) = &mut self.loading {
                *was_back = is_back;
            }
            return self.waited();
        }
        let change = came.map_or(Change::Opened, |came| self.returned(came, device));
        if is_back && self.loading.is_none() { self.touch_top(Touch::Press(Key::Back), false, device) } else { change }
    }

    /// Whether parts are repaired on this device, and it is not that area itself that does not come. What comes back has to
    /// be there first.
    fn can_repair(&self, loading: &Loading) -> bool {
        let repairs = Self::LEADS.screen(REPAIRS, "");
        repairs.is_some_and(|part| part.area != loading.part.area) && !matches!(loading.what, What::ComesBack { .. })
    }

    /// The person wants it once more. It may have been to use something, and this key did not say so.
    fn load_again(&mut self, device: &mut Device<'_>) -> Change {
        let Some(Loading { part, mut what, .. }) = self.loading.take() else { return Change::Stay };
        what.waits_for_a_key();
        self.go_on_loading(part, &what, device)
    }

    fn repair(&mut self, device: &mut Device<'_>) -> Change {
        let Some(Loading { part, what, .. }) = self.loading.take() else { return Change::Stay };
        let wanted = match &what {
            What::Opens { route: Route::Spot(spot) } => spot.screen.as_str(),
            _ => R::CARDS.get(usize::from(part.area)).map_or("", |card| card.name),
        };
        let spot = Spot::new(REPAIRS).about(Line::of(wanted));
        self.goes(&Route::Spot(spot), device)
    }

    /// Back, while something waits: nobody wants it any more.
    fn give_up(&mut self, device: &mut Device<'_>) -> Change {
        enum Does {
            Unfolds,
            Forgets,
            GoesBack,
            Leaves,
        }
        let Some(loading) = &self.loading else { return Change::Stay };
        let has_failed = !loading.waits();
        let does = match loading.what {
            What::Opens { .. } | What::Asked => Does::Unfolds,
            // What is on the card would be lost, and the person only wanted to go back to it.
            What::ComesBack { .. } if !has_failed && matches!(self.last_left(), Some(Left::Away(_))) => {
                return Change::Stay;
            }
            What::ComesBack { .. } => Does::Forgets,
            // Only the part that led there knows the way back, and it is gone.
            What::GoesOn { came: None, .. } if self.top().from().is_some() => Does::GoesBack,
            What::GoesOn { .. } | What::GoesBack { .. } if has_failed && !self.top().is_unsaved() => Does::Leaves,
            What::GoesOn { .. } | What::GoesBack { .. } => {
                if let Some(Loading { what: What::GoesOn { is_back, .. }, .. }) = &mut self.loading {
                    *is_back |= !has_failed;
                }
                return self.leaves_mod();
            }
        };
        self.loading = None;
        let change = match does {
            Does::Unfolds => self.unfold(Returned::Left, device),
            Does::Forgets => {
                self.forget_last();
                self.unfold(Returned::Left, device)
            }
            Does::GoesBack => self.go_back(has_failed, device),
            Does::Leaves => self.leave(Returned::Left, device),
        };
        // Where Back led to is not there either, which would look as if it did nothing. So it goes on from there.
        let is_no_better = self.loading.as_ref().is_some_and(|loading| !loading.waits() && self.can_leave(loading));
        if is_no_better { self.give_up(device) } else { change }
    }

    /// To the screen before the one whose code is not there. The part that led from one to the other is asked, so it comes
    /// first. `has_failed` is whether the code of the screen does not come at all.
    fn go_back(&mut self, has_failed: bool, device: &mut Device<'_>) -> Change {
        let place = self.place();
        let Some(from) = self.top().from() else { return Change::Stay };
        if let Err(lack) = self.turn_to(place, from, Way::Back) {
            let part = PartId { part: from, ..self.top_part() };
            return if lack == Lack::Waits || self.top().is_unsaved() {
                self.waits_for(part, Awaited::GoesBack { has_failed }, lack, device.now)
            } else {
                self.leave(Returned::Left, device)
            };
        }
        if self.retreats(device) {
            // The person saw that one before, so it is as if it came from under another. Back does not lead further than
            // that, because nobody saw what is there now.
            self.returned(Returned::Left, device)
        } else if has_failed && !self.top().is_unsaved() {
            self.leave(Returned::Left, device)
        } else {
            self.goes_on(None, !has_failed, device)
        }
    }

    /// Apart, because what the area does for it is a kilobyte on the stack, and what comes after goes deep by itself.
    #[inline(never)]
    fn retreats(&mut self, device: &mut Device<'_>) -> bool {
        let (top, options) = self.top_mut();
        let has_way = top.retreat(&mut With { options, device });
        top.forget_from();
        has_way
    }

    /// Brings the code of this part of an open area.
    fn turn_to(&mut self, place: Place, part: u8, way: Way) -> Result<(), Lack> {
        self.is_in_use = false;
        loop {
            let Some((_, here)) = self.rooms.get_mut(place.at).and_then(Option::as_mut) else {
                return Err(Lack::Not(ProblemCode::NotFound));
            };
            debug_assert!(here.part().area != 0, "the first screen is one part");
            match here.turn_to(part, &mut self.memory) {
                Ok(false) => return Ok(()),
                turned => {
                    if !self.clears_for(place, turned.map(|_| ()), way)? {
                        return Ok(());
                    }
                }
            }
        }
    }

    /// Whether Back leaves the area that waits, and does without what was there. It does not when something in there is
    /// nowhere else.
    fn can_leave(&self, loading: &Loading) -> bool {
        match loading.what {
            What::ComesBack { .. } => true,
            What::GoesOn { came: Some(_), .. } | What::GoesBack { .. } => !self.top().is_unsaved(),
            What::GoesOn { came: None, .. } | What::Opens { .. } | What::Asked => false,
        }
    }

    fn last_left(&self) -> Option<&Left<M>> {
        self.last_folded().and_then(|(_, place)| self.folded[place].as_ref())
    }

    #[inline(never)]
    fn touch_top(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        let step = self.top_does(Happens::Touch(touch, is_ok), device);
        self.follow(&step, device)
    }

    #[inline(never)]
    fn touch_stand(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        let card = self.card;
        let Some(stood) = self.stood_mut() else { return Change::Stay };
        // By its address, as with the steps: where it goes is a kilobyte.
        match &stood.stand.touch(touch, is_ok, card, R::CARDS) {
            Next::Here(change) => *change,
            Next::Leaves => self.leave_stand(device),
            Next::Goes(route) => self.goes(route, device),
            Next::Again => {
                self.stands_no_more();
                self.again_on_top(device)
            }
        }
    }

    fn leave_stand(&mut self, device: &mut Device<'_>) -> Change {
        self.stands_no_more();
        if self.top().work().is_some() { self.stop_under(device) } else { Change::Returned }
    }

    #[inline(never)]
    fn touch_loading(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        if touch == Touch::Press(Key::Back) {
            return self.give_up(device);
        }
        let lead = self.loading.as_ref().and_then(|loading| loading.lead(self.card, self.can_repair(loading)));
        match lead.filter(|_| is_ok) {
            Some(Lead::Again) => self.load_again(device),
            Some(Lead::Repair) => self.repair(device),
            None => Change::Stay,
        }
    }

    /// Whether this is about what the area in this room has in hand, and then which part does it. Only its code knows, so
    /// one that is not there comes first.
    fn is_meant(&mut self, at: usize, request: &Request<'_>) -> Option<(PartId, Result<(), Lack>)> {
        let (opening, here) = self.rooms[at].as_ref()?;
        let place = Place { at, opening: *opening };
        let part = Self::LEADS.operation_in(here.part().area, request)?;
        if !here.has_code() {
            match self.turn_to(place, part.part, Way::ForProgram) {
                Err(Lack::Waits) => return Some((part, Err(Lack::Waits))),
                turned => turned.ok()?,
            }
        }
        self.at(place)?.is_meant(request).then_some((part, Ok(())))
    }

    /// Goes on with what the area that is on has in hand, when that is what is meant. When a program opened that one, and
    /// nobody did anything on it since, the one under it may have it, and comes on again.
    fn go_on_with(&mut self, request: &Request<'_>, device: &mut Device<'_>) -> Option<(PartId, Result<Change, Lack>)> {
        let top = self.links().count().checked_sub(1)?;
        let Some(Link::Open(at)) = self.chain[top] else { return None };
        let part = match self.is_meant(at, request) {
            Some((part, Ok(()))) => part,
            Some((part, Err(lack))) => return Some((part, Err(lack))),
            None => {
                let under = top.checked_sub(1).filter(|_| self.is_asked)?;
                let Some(Link::Open(below)) = self.chain[under] else { return None };
                let (part, there) = self.is_meant(below, request)?;
                if let Err(lack) = there {
                    return Some((part, Err(lack)));
                }
                // Nothing of the person is over the other one: a program put it there. It goes, unless it has something
                // that it read.
                self.chain.swap(under, top);
                if self.rooms[at].as_ref().is_some_and(|(_, here)| !here.is_unsaved()) {
                    self.rooms[at] = None;
                    self.chain[under] = self.chain[top].take();
                }
                part
            }
        };
        self.is_asked = false;
        self.stands_no_more();
        let place = self.place();
        let asked = self.turn_to(place, part.part, Way::ForProgram).and_then(|()| {
            let (top, options) = self.top_mut();
            top.ask(request, &mut With { options, device }).map_err(Lack::Not)
        });
        if let Err(Lack::Not(_)) = asked
            && let Some((_, here)) = self.rooms[place.at].as_mut()
        {
            // The screen is the one that it was. Without its code now, that comes as after any other pause.
            let _ = here.wake(&mut self.memory);
        }
        Some((part, asked.map(|()| Change::Opened)))
    }

    /// Whether a program may open something now. What the person waits for comes first, and so does what comes back.
    fn admit_program(&mut self) -> Result<(), ProblemCode> {
        let is_free = self.loading.as_ref().is_none_or(|loading| match loading.what {
            What::Asked => true,
            What::Opens { .. } | What::GoesOn { .. } | What::GoesBack { .. } => {
                !loading.waits() && self.last_folded().is_none()
            }
            What::ComesBack { .. } => false,
        });
        if !is_free {
            return Err(ProblemCode::Busy);
        }
        self.loading = None;
        Ok(())
    }

    fn opened_for_program(
        &mut self,
        opened: Result<Change, Lack>,
        part: PartId,
        device: &mut Device<'_>,
    ) -> Result<Change, ProblemCode> {
        let lack = match opened {
            Ok(change) => return Ok(self.done(change, device)),
            Err(lack) => lack,
        };
        if lack == Lack::Waits {
            self.waits_for(part, Awaited::Asked, lack, device.now);
        } else {
            self.stays(device);
        }
        Err(match lack {
            Lack::Missing(why) => without_code(why),
            lack => lack.code(),
        })
    }
}

impl Lack {
    fn code(&self) -> ProblemCode {
        match self {
            Self::Room | Self::Code => ProblemCode::TooManyOpen,
            // Whoever asked is told so, and asks again.
            Self::Waits => ProblemCode::Busy,
            Self::Missing(code) | Self::Not(code) => *code,
        }
    }
}

/// The area and the entry of "infrared.learn".
fn parts(screen: &str) -> (&str, &str) {
    screen.split_once('.').unwrap_or((screen, ""))
}

/// The area that this is in, or "" when only what it is says that, and what there is to do there.
fn towards(route: &Route) -> (&str, To<'_>) {
    match route {
        Route::Spot(spot) => to_spot(spot),
        Route::File(path) => ("", To::File(path.as_str())),
        Route::Use(path) => ("", To::Use(path.as_str())),
        Route::Errand(errand) => ("", To::Errand(errand)),
    }
}

fn to_spot(Spot { screen, about, row }: &Spot) -> (&str, To<'_>) {
    let (area, entry) = parts(screen.as_str());
    (area, To::Screen(At { entry, about: about.as_str(), row: *row }))
}

impl<R: Registry, M: Memory> App for System<R, M> {
    type Work = Ticket;
    type Found = M::Found<R>;
    type Picture = M::Place<LentPicture>;
    type Home = M::Place<AtHome>;

    fn at_home(&mut self) -> Self::Home {
        self.memory.first()
    }

    fn has_unsaved(&self, area: &str) -> bool {
        let is_it = |part: PartId| R::CARDS.get(usize::from(part.area)).is_some_and(|card| card.name == area);
        self.rooms.iter().flatten().any(|(_, here)| is_it(here.part()) && here.is_unsaved())
            || self.folded.iter().flatten().any(|left| match left {
                Left::Away(away) => is_it(away.part()),
                Left::Spot(_) => false,
            })
    }

    fn nature(&self) -> Nature {
        if let Some(loading) = &self.loading {
            return loading.nature(self.card);
        }
        if self.waiting().is_some() {
            return Nature::STILL;
        }
        self.stand().map_or_else(|| self.top().nature(), |stand| stand.nature(self.card))
    }

    fn show(&self, to: &mut Shown<'_>, settings: &Settings, favorites: &Favorites) {
        if let Some(loading) = &self.loading {
            let title = R::CARDS.get(usize::from(loading.part.area)).map_or(Both("", ""), |card| card.title);
            let (can_repair, can_leave) = (self.can_repair(loading), self.can_leave(loading));
            return loading.show(to, title, self.card, can_repair, can_leave, settings.language);
        }
        if self.waiting().is_some() {
            return Loading::show_opening(to, self.top().card().title, settings.language);
        }
        match self.stand() {
            Some(stand) => stand.show(to, self.top().card(), self.card, R::CARDS, settings.language),
            None => self.top().show(to, &self.options, settings, favorites),
        }
    }

    #[inline(never)]
    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Change {
        self.is_asked = false;
        if self.loading.is_some() {
            let change = self.touch_loading(touch, is_ok, device);
            return self.done(change, device);
        }
        let change = if self.waiting().is_some() {
            if touch == Touch::Press(Key::Back) { self.leaves_mod() } else { Change::Stay }
        } else if self.stand().is_some() {
            self.touch_stand(touch, is_ok, device)
        } else {
            self.touch_top(touch, is_ok, device)
        };
        self.done(change, device)
    }

    fn end(&mut self, device: &mut Device<'_>) -> Change {
        if self.stand().is_some() || self.loading.is_some() {
            return Change::Stay;
        }
        let step = self.top_does(Happens::End, device);
        let change = self.follow_here(&step, device);
        self.done(change, device)
    }

    fn stop(&mut self, device: &mut Device<'_>) -> Change {
        let change = if self.loading.is_some() {
            self.give_up(device)
        } else if self.waiting().is_some() {
            self.leaves_mod()
        } else if self.stand().is_some() {
            self.leave_stand(device)
        } else {
            self.stop_top(device)
        };
        self.done(change, device)
    }

    fn home(&mut self, device: &mut Device<'_>) {
        self.close(device);
        self.renew();
    }

    fn work(&self) -> Option<Ticket> {
        if let Some(aside) = self.waiting() {
            return aside.work.clone();
        }
        self.top().work().filter(|_| self.stand().is_none() && self.loading.is_none())
    }

    fn place(&self) -> Place {
        // The first screen is only on when nothing is open over it, so it has the room of what would be there.
        let height = self.last_link().map_or(0, |(link, _)| link + 1);
        self.open_at(height).map_or(Place::default(), |(place, _)| place)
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
        let (top, options) = self.top_mut();
        let step = top.stopped(work, done, &mut With { options, device });
        let change = self.follow_here(&step, device);
        self.done(change, device)
    }

    fn beside(&self, beside: Beside) -> Option<(Ticket, Place)> {
        self.all().find_map(|(place, here)| Some((here.beside(beside)?, place)))
    }

    fn backdrop(&self) -> Option<&dyn Backdrop> {
        self.first.backdrop()
    }

    fn lasted(&mut self, beside: Beside, told: &Told<M::Found<R>>, device: &mut Device<'_>) -> Option<Arrival> {
        let (area, what) = self.lasting.of(beside)?;
        let options = &mut self.options;
        let mut hear =
            |told: Told<<M::Cases as Cases>::Seen<'_>>| R::lasted::<M::Cases>(area, &what, told, options, device.now);
        match told {
            Told::Found(found) => match M::see::<R>(found) {
                Found::Of(found) => hear(Told::Found(found)),
                Found::Lasts(lasted) => {
                    let mut news = None;
                    let mut hear =
                        |found: <M::Cases as Cases>::Lent<'_>| news = hear(Told::Found(M::Cases::peek(&found)));
                    R::found_of::<M::Cases>(area, lasted.clone(), &mut hear);
                    news
                }
            },
            Told::Progress { done, total } => hear(Told::Progress { done: *done, total: *total }),
            Told::Over(ending) => hear(Told::Over(*ending)),
        }
    }

    fn lasting(&self, beside: Beside) -> Option<Ticket> {
        let (area, what, about) = R::lasting(beside, &self.options)?;
        let mark = self.lasting.mark_of(beside, &what);
        Some(Ticket::new(PartId { area, part: 0 }, mark, about))
    }

    fn begins_beside(&mut self, beside: Beside, place: Place, is_new: bool) {
        if beside.lasts() {
            if let Some((area, what, _)) = R::lasting(beside, &self.options) {
                self.lasting.begins(beside, area, what);
            }
            return;
        }
        // What a program asked for was kept then.
        let here = if beside == Beside::Asked { None } else { self.at_mut(place) };
        if let Some((here, _)) = here {
            here.begins_beside(beside, is_new);
        }
    }

    fn heard_beside(
        &mut self,
        beside: Beside,
        work: &Ticket,
        place: Option<Place>,
        told: Told<M::Found<R>>,
        device: &mut Device<'_>,
    ) -> Change {
        let of_its_kind = || self.all().find(|(_, here)| here.part().area == work.part.area).map(|(place, _)| place);
        let Some(place) = place.or_else(of_its_kind) else { return Change::Stay };
        let is_on = place == self.place() && self.stand().is_none() && self.loading.is_none();
        // One that lasts is of no room.
        let kept = self.lasting.of(beside);
        let Some((here, options)) = self.at_mut(place) else { return Change::Stay };
        let with = &mut With { options, device };
        let mut step = Change::Stay.into();
        if let Some((area, what)) = &kept {
            let mut told = Some(told);
            R::work_that_lasts::<M::Cases>(*area, what, &mut |work| {
                if let Some(told) = told.take() {
                    step = here.heard(&Whose::Nobody(M::Cases::peek(&work)), told, with);
                }
            });
        } else {
            step = here.heard(&Whose::Beside(beside), told, with);
        }
        if is_on {
            let change = self.follow_here(&step, device);
            return self.done(change, device);
        }
        debug_assert!(matches!(step, Step::Here(_)), "it is under another screen, which does not close by itself");
        Change::Stay
    }

    fn sd_card(&mut self, card: SdCard, device: &mut Device<'_>) -> Change {
        let is_between = self.last_folded().is_some();
        let (step, is_other) = self.all_hear_of(Some(card), device);
        // The ones below hear of it when the person comes back to them.
        let change = match self.stood_mut().map(|stood| stood.is_back.take()) {
            None if is_between => Change::Stay,
            None => self.follow_here(&step, device),
            Some(Some(serial)) => self.can_read(serial, device),
            Some(None) if is_other => Change::Opened,
            Some(None) => Change::Stay,
        };
        // With a card that can be read it is tried again by itself.
        let is_usable = matches!(card, SdCard::Ready { .. });
        let change = match &self.loading {
            Some(loading) if loading.is_about_card() && is_usable => self.load_again(device),
            _ => change,
        };
        self.done(change, device)
    }

    fn lists_changed(&mut self, device: &mut Device<'_>) -> Change {
        let is_between = self.last_folded().is_some();
        let (step, _) = self.all_hear_of(None, device);
        let change = if is_between { Change::Stay } else { self.follow_here(&step, device) };
        self.done(change, device)
    }

    fn lacks(&mut self, bytes: u64) {
        self.lacks = Some(bytes);
    }

    fn does(&mut self, request: &Request<'_>, device: &mut Device<'_>) -> Option<Result<Ticket, ProblemCode>> {
        let part = Self::LEADS.operation(request).ok()?;
        // One goes on at a time, and whoever does it still asks for its work.
        let is_free = self.asked.is_none();
        let (memory, asked) = (&mut self.memory, &mut self.asked);
        let about =
            R::does::<M::Cases>(part.area, request, &mut With { options: &mut self.options, device }, &mut |work| {
                if is_free {
                    *asked = memory.work(part, Wanted::Work(M::Cases::peek(&work)));
                }
            })?;
        Some(about.and_then(|about| {
            if !is_free {
                return Err(ProblemCode::Busy);
            }
            if self.asked.is_none() {
                return Err(ProblemCode::TooManyOpen);
            }
            self.last += 1;
            Ok(Ticket::new(part, (self.last, 0), about))
        }))
    }

    fn is_done(&mut self) {
        self.asked = None;
    }

    fn gave<'a>(&self, found: &'a M::Found<R>) -> Written<JobFound<'a>> {
        match M::see::<R>(found) {
            Found::Of(found) => R::gave::<M::Cases>(found).unwrap_or_default(),
            Found::Lasts(_) => Written::default(),
        }
    }

    fn heard(&mut self, work: &Ticket, told: Told<M::Found<R>>, device: &mut Device<'_>) -> Change {
        let (top, options) = self.top_mut();
        let step = top.heard(&Whose::Front(work), told, &mut With { options, device });
        let change = self.follow_here(&step, device);
        self.done(change, device)
    }

    /// It gets the room of what is under the screen that is on, as an area that a program opens does.
    fn place_for_picture(&mut self) -> Option<M::Place<LentPicture>> {
        loop {
            match self.memory.place() {
                Err(NotHere::NoRoom) if self.make_room(Way::ForProgram) => {}
                place => return place.ok(),
            }
        }
    }

    fn ask(&mut self, request: &Request<'_>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let part = Self::LEADS.operation(request)?;
        self.admit_program()?;
        if part.area == 0 {
            self.first.ask(request, &mut With { options: &mut self.options, device })?;
            self.clear();
            return Ok(self.done(Change::Opened, device));
        }
        if let Some((part, opened)) = self.go_on_with(request, device) {
            return self.opened_for_program(opened, part, device);
        }
        let opened = self.open_with(part, Way::ForProgram, &Opens::Asked(request), device);
        self.opened_for_program(opened, part, device)
    }

    fn takes(&mut self, request: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        let taken = self.top_mut().0.takes(request);
        self.renew();
        taken
    }

    fn open(&mut self, name: &str, file: Option<&str>, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let (area, entry) = parts(name);
        let whose = (area, file.map_or(To::Screen(At::entry(entry)), To::File));
        let part = Self::part_for(whose).ok_or(ProblemCode::NotFound)?;
        self.admit_program()?;
        let opened = self.open_in(whose, Way::ForProgram, device);
        self.opened_for_program(opened, part, device)
    }

    fn open_spot(&mut self, spot: &Spot, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let part = Self::part_for(to_spot(spot)).ok_or(ProblemCode::NotFound)?;
        self.admit_program()?;
        let opened = self.open_in(to_spot(spot), Way::ForProgram, device);
        self.opened_for_program(opened, part, device)
    }

    fn keep(&mut self) {
        self.is_asked = false;
    }

    fn is_open(&self, place: Place) -> bool {
        self.all().any(|(open, _)| open == place)
    }

    fn close_for_program(&mut self, place: Place, device: &mut Device<'_>) -> Change {
        let mut change = Change::Stay;
        while place.opening != 0
            && self.is_open(place)
            && (self.place() == place || self.is_asked)
            && !self.top().is_unsaved()
        {
            change = self.leave(Returned::Left, device);
        }
        self.done(change, device)
    }

    fn go(&mut self, spot: &Spot, device: &mut Device<'_>) -> Result<Change, ProblemCode> {
        let change = match (self.open_in(to_spot(spot), Way::Over, device), Self::part_for(to_spot(spot))) {
            (Ok(change), _) => change,
            (Err(lack @ (Lack::Waits | Lack::Missing(_))), Some(part)) => {
                self.does_not_open(part, &Route::Spot(spot.clone()), lack, device)
            }
            (Err(lack), _) => {
                self.stays(device);
                return Err(lack.code());
            }
        };
        Ok(self.done(change, device))
    }

    fn loading(&self) -> Option<&Loading> {
        self.loading.as_ref()
    }

    fn is_clear(&mut self) -> bool {
        // What opened while something else still ended is under that, and would be between two gaps.
        let is_clear = !self.is_any_ending();
        while is_clear && self.rooms.iter_mut().flatten().any(|(_, here)| here.rises(&mut self.memory)) {}
        is_clear
    }

    fn gives_memory(&mut self) {
        let (place, work) = (self.place(), self.work());
        self.aside = Some(Aside { place, work, is: MemoryIs::Given, goes_back: false });
        while self.rest(DEEPEST_CHAIN) || self.make_room(Way::Back) {}
        self.memory.forgets();
    }

    fn gets_memory_back(&mut self, now: u32) {
        let (part, place) = (self.top_part(), self.place());
        let Some(aside) = self.aside.as_mut().filter(|aside| aside.place == place) else {
            self.aside = None;
            return;
        };
        aside.is = MemoryIs::OnItsWay;
        // Something else may wait for the memory already.
        if self.loading.is_none() {
            let what = What::GoesOn { came: None, is_back: aside.goes_back };
            self.loading = Some(Loading { part, failed: None, what, since: now });
        }
    }

    fn memory_is(&self) -> MemoryIs {
        match &self.aside {
            Some(aside) if aside.is != MemoryIs::OnItsWay || aside.place == self.place() => aside.is,
            _ => MemoryIs::Here,
        }
    }

    fn arrived(&mut self, how: Result<(), ProblemCode>, is_let: bool, device: &mut Device<'_>) -> Change {
        let Some(loading) = self.loading.take_if(|loading| loading.waits()) else { return Change::Stay };
        let Loading { part, mut what, since, .. } = loading;
        if !is_let {
            what.waits_for_a_key();
        }
        let change = match (what, how) {
            (what, Ok(())) => self.go_on_loading(part, &what, device),
            // Who asked hears it, and the person did not.
            (What::Asked, Err(_)) => self.unfold(Returned::Left, device),
            (What::GoesBack { .. }, Err(_)) if !self.top().is_unsaved() => self.leave(Returned::Left, device),
            (What::Opens { route }, Err(code)) => self.does_not_open(part, &route, Lack::Missing(code), device),
            (what, Err(code)) => {
                self.loading = Some(Loading { part, failed: Some(code), what, since: device.now });
                self.waited()
            }
        };
        // To wait for one more is still the same wait.
        if let Some(loading) = self.loading.as_mut().filter(|loading| loading.waits() && !loading.is_asked()) {
            loading.since = since;
        }
        self.done(change, device)
    }

    fn has(&self, area: &str) -> bool {
        Self::cards().any(|card| card.name == area)
    }

    fn question(&self, operation: Operation) -> Option<&'static dyn Guest> {
        Self::cards().flat_map(|card| card.guests).copied().find(|guest| guest.operation() == Some(operation))
    }

    fn options(&self) -> &dyn Groups {
        &self.options
    }

    fn words_of(name: &str) -> Option<&'static Words> {
        options::words::<R::Options>(name)
    }

    fn options_mut(&mut self) -> Option<&mut dyn Groups> {
        Some(&mut self.options)
    }

    fn is_unsaved(&self) -> bool {
        self.rooms.iter().flatten().any(|(_, here)| here.is_unsaved())
            || self.folded.iter().flatten().any(|left| matches!(left, Left::Away(_)))
    }

    fn found(&self) -> Written<JobFound<'_>> {
        self.top().found()
    }

    fn answer(&self, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Written<Reply<'_>>)) -> bool {
        self.all().any(|(_, here)| here.answer(request, now, give))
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

#[doc(hidden)]
pub fn lasting_in<A: Area>(area: u8, beside: Beside, options: &A::Options) -> Option<(u8, Lasting, About)> {
    let what = A::lasting(beside, options)?;
    let about = About::of(&A::work_of(&what)?);
    Some((area, what, about))
}

#[doc(hidden)]
pub fn does_in<A: Area, C: Cases>(
    request: &Request<'_>,
    around: &mut Around<'_, '_, A::Options>,
    give: &mut dyn FnMut(C::Lent<'_>),
) -> Option<Result<About, ProblemCode>> {
    /// Apart, because a work is large and most areas have none for this.
    #[inline(never)]
    fn gives<A: Area, C: Cases>(work: A::Work, give: &mut dyn FnMut(C::Lent<'_>)) -> About {
        let about = About::of(&work);
        C::give::<A, sort::Work>(work, give);
        about
    }
    let Ok(request) = request.read_for::<Of<A>>() else { return Some(Err(ProblemCode::Invalid)) };
    Some(A::does(&request, around)?.map(|work| gives::<A, C>(work, give)))
}

#[doc(hidden)]
pub fn gave_in<A: Area, C: Cases>(found: C::Seen<'_>) -> Option<Written<JobFound<'_>>> {
    Some(A::gave(C::look::<A, sort::Found>(found)?)?.by::<Of<A>>())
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
        $crate::areas! { @held $First $($Name)* }

        /// The areas of this device.
        pub enum Areas {}

        pub type System<M> = $crate::System<Areas, M>;

        impl $crate::Registry for Areas {
            type Work = Work;
            type Found = Found;
            type Options = Options;
            type Held<M: $crate::Memory> = Held<M>;
            const CARDS: &'static [&'static $crate::Card] = CARDS;
            const GUESTS: &'static [&'static [&'static dyn $crate::Posed]] = &[$(<$Name as $crate::Area>::GUESTS),*];
            const AREAS: &'static [$crate::Resident] = AREAS;
            const SHAPES: &'static [$crate::Shapes] = {
                // With a name, so that `cargo budget --arena` finds it in the program.
                static SHAPES: [$crate::Shapes; <Areas as $crate::Registry>::CARDS.len()] =
                    [$crate::Shapes::of::<$First>(), $($crate::Shapes::of::<$Name>(),)*];
                &SHAPES
            };

            fn gate<M: $crate::Memory>(part: $crate::PartId) -> Option<&'static dyn $crate::Gate<M::Cases>> {
                $crate::areas! { @gate M, part, $First $($Name)* }
                None
            }

            fn scenes<M: $crate::Memory>(give: &mut $crate::Scenes<'_, Self, M>) {
                $crate::areas! { @scenes M, give, $first: $First; $($field: $Name;)* }
            }

            fn see_options<C: $crate::Cases>(options: &Options, area: u8) -> C::Seen<'_> {
                $(if area == AreaLine::$Name as u8 {
                    return C::see::<$Name, $crate::sort::Options>(&options.$field);
                })*
                C::see::<$First, $crate::sort::Options>(&options.$first)
            }

            fn lend_options<C: $crate::Cases>(options: &mut Options, area: u8) -> C::Lent<'_> {
                $(if area == AreaLine::$Name as u8 {
                    return C::lend::<$Name, $crate::sort::Options>(&mut options.$field);
                })*
                C::lend::<$First, $crate::sort::Options>(&mut options.$first)
            }

            fn see_found<C: $crate::Cases>(found: &Found) -> C::Seen<'_> {
                match found {
                    Found::$First(found) => C::see::<$First, $crate::sort::Found>(found),
                    $(Found::$Name(found) => C::see::<$Name, $crate::sort::Found>(found),)*
                }
            }

            fn work_of<C: $crate::Cases>(work: C::Seen<'_>, area: u8) -> Option<Work> {
                if area == AreaLine::$First as u8 {
                    return C::look::<$First, $crate::sort::Work>(work).cloned().map(Work::$First);
                }
                $(if area == AreaLine::$Name as u8 {
                    return C::look::<$Name, $crate::sort::Work>(work).cloned().map(Work::$Name);
                })*
                None
            }

            fn held<M: $crate::Typed>(held: M::Block<()>, area: u8) -> Result<Held<M>, M::Block<()>> {
                if area == AreaLine::$First as u8 {
                    return M::held::<$First>(held).map(Held::$First);
                }
                $(if area == AreaLine::$Name as u8 {
                    return M::held::<$Name>(held).map(Held::$Name);
                })*
                Err(held)
            }

            fn block_of<M: $crate::Typed>(held: Held<M>) -> M::Block<()> {
                match held {
                    Held::$First(held) => M::block_of::<$First>(held),
                    $(Held::$Name(held) => M::block_of::<$Name>(held),)*
                }
            }

            fn lasting(
                beside: $crate::Beside,
                options: &Options,
            ) -> Option<(u8, $crate::Lasting, $crate::About)> {
                let first = $crate::lasting_in::<$First>(AreaLine::$First as u8, beside, &options.$first);
                first$(.or_else(|| {
                    $crate::lasting_in::<$Name>(AreaLine::$Name as u8, beside, &options.$field)
                }))*
            }

            fn work_that_lasts<C: $crate::Cases>(
                area: u8,
                what: &$crate::Lasting,
                give: &mut dyn FnMut(C::Lent<'_>),
            ) {
                $crate::areas! { @one area, $First $($Name)*, Area => {
                    if let Some(work) = <Area as $crate::Area>::work_of(what) {
                        C::give::<Area, $crate::sort::Work>(work, give);
                    }
                } }
            }

            fn found_of<C: $crate::Cases>(area: u8, lasted: $crate::Lasted, give: &mut dyn FnMut(C::Lent<'_>)) {
                $crate::areas! { @one area, $First $($Name)*, Area => {
                    if let Some(found) = <Area as $crate::Area>::found_of(lasted) {
                        C::give::<Area, $crate::sort::Found>(found, give);
                    }
                } }
            }

            fn lasted<C: $crate::Cases>(
                area: u8,
                what: &$crate::Lasting,
                told: $crate::Told<C::Seen<'_>>,
                options: &mut Options,
                now: u32,
            ) -> Option<$crate::Arrival> {
                if area == AreaLine::$First as u8 {
                    let told = told.of(C::look::<$First, $crate::sort::Found>)?;
                    return <$First as $crate::Area>::lasted(what, told, &mut options.$first, now);
                }
                $(if area == AreaLine::$Name as u8 {
                    let told = told.of(C::look::<$Name, $crate::sort::Found>)?;
                    return <$Name as $crate::Area>::lasted(what, told, &mut options.$field, now);
                })*
                None
            }

            fn does<C: $crate::Cases>(
                area: u8,
                request: &$crate::oxi::Request<'_>,
                with: &mut $crate::With<'_, '_, Self>,
                give: &mut dyn FnMut(C::Lent<'_>),
            ) -> Option<Result<$crate::About, $crate::oxi::ProblemCode>> {
                if area == AreaLine::$First as u8 {
                    let around = &mut $crate::Around::new(&mut with.options.$first, with.device, CARDS);
                    return $crate::does_in::<$First, C>(request, around, give);
                }
                $(if area == AreaLine::$Name as u8 {
                    let around = &mut $crate::Around::new(&mut with.options.$field, with.device, CARDS);
                    return $crate::does_in::<$Name, C>(request, around, give);
                })*
                None
            }

            fn gave<C: $crate::Cases>(found: C::Seen<'_>) -> Option<$crate::Written<$crate::oxi::JobFound<'_>>> {
                $crate::gave_in::<$First, C>(found)
                    $(.or_else(|| $crate::gave_in::<$Name, C>(found)))*
            }
        }
    };

    // The code of each area that is in the program.
    (@gate $M:ident, $part:ident, $($Name:ident)*) => {
        $(if const { $M::LIBRARY.has(<$Name as $crate::Area>::CARD.name) }
            && $part.area == AreaLine::$Name as u8
        {
            return if const { $M::LIBRARY.is_whole() } {
                $crate::gate_of::<$Name, $M::Cases, true>($part.part)
            } else {
                $crate::gate_of::<$Name, $M::Cases, false>($part.part)
            };
        })*
        $(if const { !$M::LIBRARY.has(<$Name as $crate::Area>::CARD.name) && <$Name as $crate::Area>::RESIDENT.is_some() }
            && $part.area == AreaLine::$Name as u8
        {
            return $crate::resident_gate_of::<$Name, $M::Cases>($part.part);
        })*
    };

    // Does this for the area on this line, which is called `Area` in there.
    (@one $line:ident, $($Name:ident)*, $Area:ident => $does:block) => {
        $(if $line == AreaLine::$Name as u8 {
            type $Area = $Name;
            return $does;
        })*
    };

    (@scenes $M:ident, $give:ident, $($field:ident: $Name:ident;)*) => {
        $(
            <$Name as $crate::Area>::scenes(&mut |words, area| {
                let mut area = Some(area);
                $give(words, &mut |scene| scene.shows(AreaLine::$Name as u8, area.take()?));
            });
            <$Name as $crate::Area>::scenes_with(&mut |words, area, own| {
                let mut both = Some((area, own));
                $give(words, &mut |scene| {
                    let (area, own) = both.take()?;
                    scene.options.$field = own;
                    scene.shows(AreaLine::$Name as u8, area)
                });
            });
        )*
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
            stays: <$Name as $crate::Area>::RESIDENT,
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
        };)*

        const _: () = assert!($crate::have_own_marks(CARDS), "two areas have the same mark, so give one another name");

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

            fn has_one_yes(&self) -> bool {
                match self {
                    $(Self::$Name(work) => $crate::Work::has_one_yes(work),)*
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

        impl $crate::OfAll for Found {
            fn pack<P: $crate::Packs>(self, packs: P) -> P::Packed {
                match self {
                    $(Self::$Name(found) => packs.pack::<$Name, $crate::sort::Found>(found),)*
                }
            }
        }

        /// The settings of all areas.
        #[derive(Default, $crate::Stays)]
        #[stays($crate::Stays)]
        pub struct Options {
            $(pub $field: <$Name as $crate::Area>::Options,)*
        }

        $crate::groups! { Options { $($field)* } }
    };

    // What the works of one of them keep, for whoever does them.
    (@held $($Name:ident)*) => {
        pub enum Held<M: $crate::Memory> {
            $($Name(M::Place<<$Name as $crate::Area>::Held>),)*
        }
    };
}
