// SPDX-License-Identifier: GPL-3.0-only

//! One area that is open: the room with all that it knows, and the door to its code.

use core::mem::needs_drop;

use oxiflipper_app::Needs;
use oxiflipper_design::Touch;
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Reply, Request};
use oxiflipper_stays::Stays;

use crate::{
    app::{Change, Nature},
    area::{Area, Around, Backdrop, Card, Returned, Sight, Spot, Step, To},
    beside::Beside,
    door::Door,
    favorites::Favorites,
    memory::{First, Memory, NotHere, PartId, Perhaps},
    sdcard::{SdCard, Stand},
    settings::Settings,
    shown::Shown,
    system::{Registry, Stood, With},
    ticket::{Kept, Ticket, Works},
    work::Told,
};

/// The area on one line of the registry, which has the options, the works and the finds of all of them.
pub trait OnLine<const LINE: usize>: Registry {
    type Area: Area;

    fn options(all: &Self::Options) -> &<Self::Area as Area>::Options;
    fn options_mut(all: &mut Self::Options) -> &mut <Self::Area as Area>::Options;
    fn work(work: <Self::Area as Area>::Work) -> Self::Work;
    fn own_work(work: &Self::Work) -> Option<&<Self::Area as Area>::Work>;
    fn own_found(found: Self::Found) -> Option<<Self::Area as Area>::Found>;
}

type AreaOf<R, const LINE: usize> = <R as OnLine<LINE>>::Area;
type HeldOf<R, const LINE: usize> = <AreaOf<R, LINE> as Area>::Held;
type WorkOf<R, const LINE: usize> = <AreaOf<R, LINE> as Area>::Work;
type RoomOf<R, const LINE: usize, M> = Room<AreaOf<R, LINE>, <M as Memory>::Extra<Extra<WorkOf<R, LINE>>>>;
type OptionsOf<R, const LINE: usize> = <AreaOf<R, LINE> as Area>::Options;

/// Where the person is in an area, and what it wants done. It is in one place for as long as the area is open, whatever
/// code comes and goes, and all of it [stays](Stays).
#[derive(Stays)]
pub struct Room<A: Area, E> {
    area: A,
    works: Works<<A as Area>::Work>,
    /// What is on the display in its place, while the card is in the way.
    stood: Option<Stood>,
    extra: E,
}

impl<A: Area, E: Default> Default for Room<A, E> {
    fn default() -> Self {
        Self { area: A::default(), works: Works::default(), stood: None, extra: E::default() }
    }
}

/// See [`Memory::Extra`].
#[derive(Stays)]
pub struct Extra<W> {
    /// Its work for [`Beside::Gps`], as [`Works`] has the others.
    gps: Option<Kept<W>>,
    rests: Option<Rests>,
}

impl<W> Default for Extra<W> {
    fn default() -> Self {
        Self { gps: None, rests: None }
    }
}

/// What its code said last before it went, for whoever has to know while it is not there.
#[derive(Stays)]
struct Rests {
    /// None as well on the way to another part, which said nothing yet.
    spot: Option<Spot>,
    is_unsaved: bool,
    /// The card went in or out since then.
    has_card_news: bool,
}

/// Why there is no seat, or no code for one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lack {
    /// Of memory for the room.
    Room,
    /// Of memory for the code.
    Code,
    /// The code or the room is on its way.
    Waits,
    /// It does not come from the card.
    Missing(ProblemCode),
    /// It is there, and does not open this.
    Not(ProblemCode),
}

impl Lack {
    /// `of` is what there is too little of.
    const fn new(why: NotHere, of: Self) -> Self {
        match why {
            NotHere::Waits => Self::Waits,
            NotHere::NoRoom => of,
            NotHere::Not(code) => Self::Missing(code),
        }
    }
}

/// Whose work something is about.
pub enum Whose<'a, W> {
    /// The one in front, for its screen.
    Front(&'a Ticket),
    Beside(Beside),
    /// It is of no room: see [`Area::lasting`] and [`Area::does`].
    Nobody(&'a W),
}

pub struct Seat<R: OnLine<LINE>, const LINE: usize, M: Memory> {
    room: M::Place<RoomOf<R, LINE, M>>,
    /// There is none while whoever does a work has it.
    held: Option<M::Place<HeldOf<R, LINE>>>,
    code: Option<M::Code<AreaOf<R, LINE>>>,
    /// Which one that is, or was.
    part: u8,
}

/// An area that is on the card with all that it knows.
pub struct Away<R: OnLine<LINE>, const LINE: usize, M: Memory> {
    room: M::Away<RoomOf<R, LINE, M>>,
    held: M::Away<HeldOf<R, LINE>>,
    part: u8,
}

impl<R: OnLine<LINE>, const LINE: usize, M: Memory> Away<R, LINE, M> {
    /// The one that had its code last.
    pub const fn part(&self) -> PartId {
        PartId { area: LINE as u8, part: self.part }
    }
}

impl<R: OnLine<LINE>, const LINE: usize, M: Memory> Seat<R, LINE, M> {
    /// Nothing is open in it yet: see [`Screens::open`].
    pub fn make(part: u8, memory: &mut M) -> Result<Self, Lack> {
        const {
            assert!(!needs_drop::<RoomOf<R, LINE, M>>() && !needs_drop::<HeldOf<R, LINE>>());
        }
        // Its room comes first. Nobody waits for code then that has no room to work with, and what is left for the room is
        // still there when the code came.
        let no_room = |why| Lack::new(why, Lack::Room);
        let room = memory.place().map_err(no_room)?;
        let held = Some(memory.place().map_err(no_room)?);
        let code = Some(load(LINE as u8, part, memory)?);
        Ok(Self { room, held, code, part })
    }

    /// With one of the [scenes](Area::scenes) of the area, or none where there is no memory for it.
    pub fn of_scene(area: AreaOf<R, LINE>, memory: &mut M) -> Option<Self> {
        let mut seat = Self::make(area.part(), memory).ok()?;
        seat.room.area = area;
        Some(seat)
    }

    /// Whether the code that is there is that of the screen that is on.
    fn is_awake(&self) -> bool {
        self.code.is_some() && self.room.area.part() == self.part
    }

    /// Brings the code of the screen that is on, when it is not there. The code of another part goes first, because there
    /// may be no room for both.
    pub fn wake(&mut self, memory: &mut M) -> Result<(), Lack> {
        if self.is_awake() {
            return Ok(());
        }
        if let Some(code) = &self.code {
            let is_unsaved = code.is_unsaved(&self.room.area);
            if let Some(extra) = self.room.extra.get_mut() {
                extra.rests = Some(Rests { spot: None, is_unsaved, has_card_news: false });
            }
        }
        self.code = None;
        self.part = self.room.area.part();
        self.code = Some(load(LINE as u8, self.part, memory)?);
        Ok(())
    }

    /// Brings the code of this part, whatever screen is on, for somebody who is about to ask it for something.
    pub fn turn_to(&mut self, part: u8, memory: &mut M) -> Result<(), Lack> {
        if self.code.is_some() && self.part == part {
            return Ok(());
        }
        self.rest();
        self.part = part;
        self.code = Some(load(LINE as u8, part, memory)?);
        Ok(())
    }

    /// Gives up the code, and says whether there was any.
    pub fn rest(&mut self) -> bool {
        let Some(code) = &self.code else { return false };
        let room = &mut *self.room;
        let (spot, is_unsaved) = (code.fold(&room.area), code.is_unsaved(&room.area));
        if let Some(extra) = room.extra.get_mut() {
            extra.rests = Some(Rests { spot, is_unsaved, has_card_news: false });
        }
        self.code = None;
        true
    }

    /// Whether the card went in or out while the code was not there. It says so once.
    pub fn had_card_news(&mut self) -> bool {
        self.room.extra.get_mut().and_then(|extra| extra.rests.take()).is_some_and(|rests| rests.has_card_news)
    }

    /// Puts all of it on the card. Nothing may go on in it.
    pub fn put_away(self, memory: &mut M) -> Result<Away<R, LINE, M>, Self> {
        let Self { room, held, code, part } = self;
        let Some(held) = held else { return Err(Self { room, held: None, code, part }) };
        match memory.put_away(room, held) {
            Ok((room, held)) => Ok(Away { room, held, part }),
            Err((room, held)) => Err(Self { room, held: Some(held), code, part }),
        }
    }

    pub fn bring_back(away: Away<R, LINE, M>, memory: &mut M) -> Result<Self, (Away<R, LINE, M>, Lack)> {
        let Away { room, held, part } = away;
        match memory.bring_back(room, held) {
            Ok((room, held)) => Ok(Self { room, held: Some(held), code: None, part }),
            Err(((room, held), why)) => Err((Away { room, held, part }, Lack::new(why, Lack::Room))),
        }
    }

    /// Whether what its works keep is with whoever does one of them. It cannot go away then.
    pub const fn is_lent(&self) -> bool {
        self.held.is_none()
    }

    pub const fn held(&mut self) -> &mut Option<M::Place<HeldOf<R, LINE>>> {
        &mut self.held
    }

    fn rests(&self) -> Option<&Rests> {
        self.room.extra.get()?.rests.as_ref()
    }

    fn ticket(&self, kept: &Kept<WorkOf<R, LINE>>) -> Ticket {
        Ticket::new(PartId { area: LINE as u8, part: self.part }, kept.mark, &kept.work)
    }

    /// What there is to do a thing in the area with, or nothing while its code is not there.
    fn at_work(&mut self) -> Option<AtWork<'_, AreaOf<R, LINE>>> {
        let Room { area, works, .. } = &mut *self.room;
        Some((self.code.as_deref()?, area, works))
    }

    fn does(
        &mut self,
        with: &mut With<'_, '_, R>,
        what: impl FnOnce(&dyn Door<AreaOf<R, LINE>>, &mut AreaOf<R, LINE>, &mut Around<'_, '_, OptionsOf<R, LINE>>) -> Step,
    ) -> Step {
        let Some((code, area, _)) = self.at_work() else { return Change::Stay.into() };
        what(code, area, &mut with.around(<R as OnLine<LINE>>::options_mut))
    }

    fn there(&self) -> Option<(&dyn Door<AreaOf<R, LINE>>, &AreaOf<R, LINE>)> {
        Some((self.code.as_deref()?, &self.room.area))
    }
}

impl<R: OnLine<LINE>, const LINE: usize, M: Memory> Seat<R, LINE, First<M>> {
    /// The first screen of the device, which is one part.
    pub fn first(memory: &mut M) -> Self {
        const { assert!(<AreaOf<R, LINE> as Area>::PARTS == 1) }
        Self { room: memory.first(), held: None, code: Some(<AreaOf<R, LINE> as Area>::code(0)), part: 0 }
    }

    /// With one of the [scenes](Area::scenes) of the area.
    pub fn show_scene(&mut self, area: AreaOf<R, LINE>) {
        self.room.area = area;
    }
}

type AtWork<'a, A> = (&'a dyn Door<A>, &'a mut A, &'a mut Works<<A as Area>::Work>);

fn load<A: Area, M: Memory>(area: u8, part: u8, memory: &mut M) -> Result<M::Code<A>, Lack> {
    memory.code(PartId { area, part }).map_err(|why| Lack::new(why, Lack::Code))
}

/// What began last beside the screen. The others are of no room.
fn begun_beside<'a, W>(beside: Beside, works: &'a Works<W>, extra: Option<&'a Extra<W>>) -> Option<&'a Kept<W>> {
    match beside {
        Beside::Listening | Beside::Lock => works.beside.as_ref(),
        Beside::Gps => extra?.gps.as_ref(),
        Beside::FiveVolts | Beside::Disk | Beside::Beacon | Beside::Asked => None,
    }
}

/// The work that this is about, when it is one of this area.
fn own<'a, R: OnLine<LINE>, const LINE: usize>(
    whose: &Whose<'a, R::Work>,
    works: &'a Works<WorkOf<R, LINE>>,
    extra: Option<&'a Extra<WorkOf<R, LINE>>>,
) -> Option<&'a WorkOf<R, LINE>> {
    match whose {
        Whose::Front(ticket) => works.begun(ticket),
        Whose::Beside(beside) => begun_beside(*beside, works, extra).map(|kept| &kept.work),
        Whose::Nobody(work) => <R as OnLine<LINE>>::own_work(work),
    }
}

/// An area that is open, as the [`System`](crate::System) uses it, whichever it is. While its code is not there it says
/// nothing, does nothing and wants nothing.
pub trait Screens<R: Registry> {
    fn open(&mut self, to: To<'_>, with: &mut With<'_, '_, R>) -> Option<()>;
    fn ask(&mut self, request: &Request<'_>, with: &mut With<'_, '_, R>) -> Result<(), ProblemCode>;
    fn takes(&mut self, request: &Request<'_>) -> Option<Result<(), ProblemCode>>;
    /// See [`Area::is_meant`].
    fn is_meant(&self, request: &Request<'_>) -> bool;
    fn card(&self) -> &'static Card;
    /// The one that has the screen that is on.
    fn part(&self) -> PartId;
    fn nature(&self) -> Nature;
    fn show(&self, to: &mut Shown<'_>, options: &R::Options, settings: &Settings, favorites: &Favorites);
    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_, '_, R>) -> Step;
    fn end(&mut self, with: &mut With<'_, '_, R>) -> Step;
    fn stop(&mut self, with: &mut With<'_, '_, R>) -> Step;
    fn returned(&mut self, returned: Returned<'_>, with: &mut With<'_, '_, R>) -> Step;
    fn sd_card(&mut self, card: SdCard, with: &mut With<'_, '_, R>) -> Step;
    fn lists_changed(&mut self, with: &mut With<'_, '_, R>) -> Step;
    fn again(&mut self, with: &mut With<'_, '_, R>) -> Step;
    /// See [`Area::retreat`].
    fn retreat(&mut self, with: &mut With<'_, '_, R>) -> bool;
    /// Where to begin it again when it makes room, or nothing when that would lose something.
    fn spot(&self) -> Option<Spot>;
    fn is_unsaved(&self) -> bool;
    fn found(&self) -> JobFound<'_>;
    fn answer(&self, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool;
    /// Its screen may want something else by now. `last` is the last number that a work got.
    fn renew(&mut self, last: &mut u32);
    /// What its screen wanted then.
    fn work(&self) -> Option<Ticket>;
    /// What its screen wants now needs this.
    fn needs(&self) -> Needs;
    /// Somebody keeps the ticket of what its screen wants now, until that begins.
    fn keeps(&mut self);
    /// This one is given to whoever does it. `is_new` is whether it begins, or goes on with another value.
    fn begins(&mut self, ticket: &Ticket, is_new: bool);
    fn heard(&mut self, whose: &Whose<'_, R::Work>, told: Told<R::Found>, with: &mut With<'_, '_, R>) -> Step;
    fn stopped(&mut self, ticket: &Ticket, done: u32, with: &mut With<'_, '_, R>) -> Step;
    fn beside(&self, beside: Beside) -> Option<Ticket>;
    fn begins_beside(&mut self, beside: Beside, is_new: bool);
    fn backdrop(&self) -> Option<&dyn Backdrop>;
    /// What stands in for its screen, while the card is in the way.
    fn stood(&mut self) -> &mut Option<Stood>;
    fn stand(&self) -> Option<&Stand>;
    /// The work that was given, for whoever does it.
    fn given(&self, whose: &Whose<'_, R::Work>) -> Option<R::Work>;
}

impl<R: OnLine<LINE>, const LINE: usize, M: Memory> Screens<R> for Seat<R, LINE, M> {
    fn open(&mut self, to: To<'_>, with: &mut With<'_, '_, R>) -> Option<()> {
        self.code.as_ref()?.open(&mut self.room.area, to, &mut with.around(<R as OnLine<LINE>>::options_mut))
    }

    fn ask(&mut self, request: &Request<'_>, with: &mut With<'_, '_, R>) -> Result<(), ProblemCode> {
        let code = self.code.as_ref().ok_or(ProblemCode::Unsupported)?;
        code.ask(&mut self.room.area, request, &mut with.around(<R as OnLine<LINE>>::options_mut))
    }

    fn takes(&mut self, request: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        self.at_work().and_then(|(code, area, _)| code.takes(area, request))
    }

    fn is_meant(&self, request: &Request<'_>) -> bool {
        self.room.area.is_meant(request)
    }

    fn card(&self) -> &'static Card {
        &<AreaOf<R, LINE> as Area>::CARD
    }

    fn part(&self) -> PartId {
        PartId { area: LINE as u8, part: self.part }
    }

    fn nature(&self) -> Nature {
        self.there().map_or(Nature::STILL, |(code, area)| code.nature(area))
    }

    fn show(&self, to: &mut Shown<'_>, options: &R::Options, settings: &Settings, favorites: &Favorites) {
        let Some((code, area)) = self.there() else { return };
        let known = to.known();
        let sight = Sight::new(<R as OnLine<LINE>>::options(options), settings, favorites, known, R::CARDS);
        code.show(area, &mut to.of(<AreaOf<R, LINE> as Area>::CARD.name), &sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_, '_, R>) -> Step {
        self.does(with, |code, area, around| code.touch(area, touch, is_ok, around))
    }

    fn end(&mut self, with: &mut With<'_, '_, R>) -> Step {
        self.does(with, |code, area, around| code.end(area, around))
    }

    fn stop(&mut self, with: &mut With<'_, '_, R>) -> Step {
        self.does(with, |code, area, around| code.stop(area, around))
    }

    fn returned(&mut self, returned: Returned<'_>, with: &mut With<'_, '_, R>) -> Step {
        self.does(with, |code, area, around| code.returned(area, returned, around))
    }

    fn sd_card(&mut self, card: SdCard, with: &mut With<'_, '_, R>) -> Step {
        if let Some(Extra { rests: Some(rests), .. }) = self.room.extra.get_mut() {
            rests.has_card_news = true;
        }
        self.does(with, |code, area, around| code.sd_card(area, card, around))
    }

    fn lists_changed(&mut self, with: &mut With<'_, '_, R>) -> Step {
        self.does(with, |code, area, around| code.lists_changed(area, around))
    }

    fn again(&mut self, with: &mut With<'_, '_, R>) -> Step {
        self.does(with, |code, area, around| code.again(area, around))
    }

    fn retreat(&mut self, with: &mut With<'_, '_, R>) -> bool {
        self.room.area.retreat(&mut with.around(<R as OnLine<LINE>>::options_mut))
    }

    fn spot(&self) -> Option<Spot> {
        if self.is_unsaved() {
            return None;
        }
        match self.there() {
            Some((code, area)) => code.fold(area),
            None => self.rests()?.spot.clone(),
        }
    }

    fn is_unsaved(&self) -> bool {
        match self.there() {
            Some((code, area)) => code.is_unsaved(area),
            None => self.rests().is_some_and(|rests| rests.is_unsaved),
        }
    }

    fn found(&self) -> JobFound<'_> {
        self.there().map_or(JobFound::Unknown, |(code, area)| code.found(area))
    }

    fn answer(&self, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool {
        self.there().is_some_and(|(code, area)| code.answer(area, request, now, give))
    }

    fn renew(&mut self, last: &mut u32) {
        if let Some((code, area, works)) = self.at_work() {
            works.renew(code.work(area), last);
        }
    }

    fn work(&self) -> Option<Ticket> {
        self.there()?;
        self.room.works.now().map(|kept| self.ticket(kept))
    }

    fn needs(&self) -> Needs {
        debug_assert!(self.is_awake(), "no lead of this area is to the part that does what was asked for");
        self.there().and_then(|(code, area)| code.work(area)).map_or(Needs::NOTHING, |work| crate::Work::needs(&work))
    }

    fn keeps(&mut self) {
        self.room.works.keeps();
    }

    fn begins(&mut self, ticket: &Ticket, is_new: bool) {
        if let Some((code, area, works)) = self.at_work()
            && let Some(work) = works.begins(ticket)
            && is_new
        {
            code.begins(area, work);
        }
    }

    fn heard(&mut self, whose: &Whose<'_, R::Work>, told: Told<R::Found>, with: &mut With<'_, '_, R>) -> Step {
        let Some(told) = told.of(<R as OnLine<LINE>>::own_found) else { return Change::Stay.into() };
        let Room { area, works, extra, .. } = &mut *self.room;
        let Some(code) = self.code.as_deref() else { return Change::Stay.into() };
        match own::<R, LINE>(whose, works, extra.get()) {
            Some(work) => code.heard(area, work, told, &mut with.around(<R as OnLine<LINE>>::options_mut)),
            None => Change::Stay.into(),
        }
    }

    fn stopped(&mut self, ticket: &Ticket, done: u32, with: &mut With<'_, '_, R>) -> Step {
        let Some((code, area, works)) = self.at_work() else { return Change::Stay.into() };
        match works.begun(ticket) {
            Some(work) => code.stopped(area, work, done, &mut with.around(<R as OnLine<LINE>>::options_mut)),
            None => Change::Stay.into(),
        }
    }

    fn backdrop(&self) -> Option<&dyn Backdrop> {
        let (code, area) = self.there()?;
        code.backdrop(area)
    }

    fn beside(&self, beside: Beside) -> Option<Ticket> {
        let (code, area) = self.there()?;
        let work = code.beside(area, beside)?;
        let begun = begun_beside(beside, &self.room.works, self.room.extra.get());
        Some(self.ticket(&Kept { mark: Kept::beside(begun, &work), work }))
    }

    fn begins_beside(&mut self, beside: Beside, is_new: bool) {
        let Room { area, works, extra, .. } = &mut *self.room;
        let Some(code) = self.code.as_deref() else { return };
        let Some(work) = code.beside(area, beside) else { return };
        let mark = Kept::beside(begun_beside(beside, works, extra.get()), &work);
        let place = match beside {
            Beside::Listening | Beside::Lock => &mut works.beside,
            Beside::Gps => {
                let Some(extra) = extra.get_mut() else { return };
                &mut extra.gps
            }
            Beside::FiveVolts | Beside::Disk | Beside::Beacon | Beside::Asked => return,
        };
        let begun = place.insert(Kept { mark, work });
        if is_new {
            code.begins(area, &begun.work);
        }
    }

    fn stood(&mut self) -> &mut Option<Stood> {
        &mut self.room.stood
    }

    fn stand(&self) -> Option<&Stand> {
        self.room.stood.as_ref().map(|stood| &stood.stand)
    }

    fn given(&self, whose: &Whose<'_, R::Work>) -> Option<R::Work> {
        own::<R, LINE>(whose, &self.room.works, self.room.extra.get()).cloned().map(<R as OnLine<LINE>>::work)
    }
}
