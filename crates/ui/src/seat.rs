// SPDX-License-Identifier: GPL-3.0-only

//! One area that is open: the room with all that it knows, and the way to its code. Nothing in here knows which area it is,
//! so this is there once for all of them.

use core::marker::PhantomData;

use oxiflipper_app::Needs;
use oxiflipper_protocol::{
    Written,
    oxi::{JobFound, ProblemCode, Reply, Request},
};
use oxiflipper_stays::Stays;

use crate::{
    app::{Change, Nature},
    area::{Area, Backdrop, Card, Spot, Step, To},
    beside::Beside,
    cases::{Block, Cases, Opened, Row, sort},
    favorites::Favorites,
    gate::{Asks, Gate, Happens, Hears, KNOWN, Like, Looks, Slot, Within},
    memory::{Found, Memory, NotHere, PartId},
    sdcard::{SdCard, Stand},
    settings::Settings,
    shown::Shown,
    system::{Registry, Stood, With},
    ticket::{FIRST, Mark, Marks, Ticket, mark_beside},
    work::Told,
};

/// What is known of an open area without its code. It is in front of what that knows, and goes on the
/// card with it.
#[derive(Default, Stays)]
pub struct Front {
    marks: Marks,
    /// What is on the display in its place, while the card is in the way.
    stood: Option<Stood>,
    rests: Option<Rests>,
    /// The part that has the screen that is on, as the code that was there last said.
    screen: u8,
    /// The part that led to that screen, when it is another one.
    from: Option<u8>,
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

    const fn room(why: NotHere) -> Self {
        Self::new(why, Self::Room)
    }
}

/// Whose work something is about.
pub enum Whose<'a, C: Cases> {
    /// The one in front, for its screen.
    Front(&'a Ticket),
    Beside(Beside),
    /// It is of no room, and this is it: see [`Area::lasting`].
    Nobody(C::Seen<'a>),
}

/// What there is to hear of a work.
enum Said<F> {
    Told(Told<F>),
    Stopped(u32),
}

pub struct Seat<R: Registry, M: Memory> {
    room: M::Block<Front>,
    /// There is none while whoever does a work has it.
    held: Option<M::Block<()>>,
    code: Option<M::Code>,
    /// Which one that is, or was.
    part: PartId,
    _all: PhantomData<fn() -> R>,
}

/// An area that is on the card with all that it knows.
pub struct Away<M: Memory> {
    away: M::Away,
    part: PartId,
}

impl<M: Memory> Away<M> {
    /// The one that had its code last.
    pub const fn part(&self) -> PartId {
        self.part
    }
}

impl<R: Registry, M: Memory> Seat<R, M> {
    /// Nothing is open in it yet: see [`Seat::open`].
    ///
    /// Its room comes first. Nobody waits for code then that has no room to work with.
    pub(crate) fn make(part: PartId, memory: &mut M) -> Result<Self, Lack> {
        let shapes = R::SHAPES.get(usize::from(part.area)).ok_or(Lack::Not(ProblemCode::NotFound))?;
        let mut room: M::Block<Front> = memory.block(&shapes.room).map_err(Lack::room)?;
        let mut held: M::Block<()> = memory.block(&shapes.held).map_err(Lack::room)?;
        let code = Self::load(part, memory)?;
        let Opened { front, first, .. } = room.open();
        code.fill(first, Some(held.open().first));
        front.screen = part.part;
        Ok(Self { room, held: Some(held), code: Some(code), part, _all: PhantomData })
    }

    /// The first screen of the device, whose code is always in the program and whose works keep nothing. Without that code
    /// it shows nothing.
    pub(crate) fn first(memory: &mut M) -> Self {
        let part = PartId { area: 0, part: 0 };
        let mut room: M::Block<Front> = memory.first_block(&R::SHAPES[0].room);
        let code = R::gate::<M>(part).map(M::always);
        if let Some(code) = &code {
            code.fill(room.open().first, None);
        }
        Self { room, held: None, code, part, _all: PhantomData }
    }

    /// With one of the [scenes](Area::scenes) of the area on this line of the registry, or none where there is no memory for
    /// it.
    #[doc(hidden)]
    pub fn of_scene<A: Area>(line: u8, area: A, memory: &mut M) -> Option<Self> {
        let mut seat = Self::make(PartId { area: line, part: area.part() }, memory).ok()?;
        seat.show_scene(area).then_some(seat)
    }

    /// It says whether it is of that area.
    pub(crate) fn show_scene<A: Area>(&mut self, area: A) -> bool {
        let room = M::Cases::open::<A, sort::Room>(self.room.open().first);
        room.map(|room| *room = area).is_some()
    }

    fn load(part: PartId, memory: &mut M) -> Result<M::Code, Lack> {
        let gate = R::gate::<M>(part);
        if let Some(gate) = gate.filter(|_| Self::is_in_program(part)) {
            return Ok(M::always(gate));
        }
        memory.code(R::AREAS[usize::from(part.area)].card.name, part, gate).map_err(|why| Lack::new(why, Lack::Code))
    }

    fn is_in_program(part: PartId) -> bool {
        R::AREAS[usize::from(part.area)].stays == Some(part.part)
    }

    /// Whether its code is that of the part that [stays](Area::RESIDENT).
    pub(crate) fn stays(&self) -> bool {
        Self::is_in_program(self.part)
    }

    /// Brings the code of the screen that is on, when it is not there, and says whether it did. The code of another part goes
    /// first, because there may be no room for both.
    pub(crate) fn wake(&mut self, memory: &mut M) -> Result<bool, Lack> {
        if self.code.is_some() {
            let screen = self.screen();
            if screen == self.part.part {
                let front = self.front();
                (front.screen, front.from) = (screen, None);
                return Ok(false);
            }
            let (part, is_unsaved) = (self.part.part, self.is_unsaved());
            let front = self.front();
            front.rests = Some(Rests { spot: None, is_unsaved, has_card_news: false });
            // The code that was there may only have been asked for something, with the same screen as before.
            front.from = (screen != front.screen).then_some(part);
            front.screen = screen;
        }
        self.bring(self.room.front().screen, memory).map(|()| true)
    }

    /// The same for the code of this part, whatever screen is on, for somebody who is about to ask it for something.
    pub(crate) fn turn_to(&mut self, part: u8, memory: &mut M) -> Result<bool, Lack> {
        if self.code.is_some() && self.part.part == part {
            return Ok(false);
        }
        self.rest();
        self.bring(part, memory).map(|()| true)
    }

    fn bring(&mut self, part: u8, memory: &mut M) -> Result<(), Lack> {
        self.code = None;
        self.part.part = part;
        self.code = Some(Self::load(self.part, memory)?);
        Ok(())
    }

    /// Gives up the code, and says whether there was any.
    pub(crate) fn rest(&mut self) -> bool {
        if self.code.is_none() {
            return false;
        }
        let mut spot = None;
        self.asks(Asks::Fold(&mut spot));
        let (is_unsaved, screen) = (self.is_unsaved(), self.screen());
        let front = self.front();
        front.rests = Some(Rests { spot, is_unsaved, has_card_news: false });
        front.screen = screen;
        self.code = None;
        true
    }

    /// Whether the card went in or out while the code was not there. It says so once.
    pub(crate) fn had_card_news(&mut self) -> bool {
        self.front().rests.take().is_some_and(|rests| rests.has_card_news)
    }

    /// The part that led to the screen that is on, while the code of that one is not there. Only it knows the way back.
    pub(crate) fn from(&self) -> Option<u8> {
        self.room.front().from
    }

    /// There is no way back there.
    pub(crate) fn forget_from(&mut self) {
        self.front().from = None;
    }

    /// Puts all of it on the card. Nothing may go on in it.
    pub(crate) fn put_away(self, memory: &mut M) -> Result<Away<M>, Self> {
        let Self { room, held, code, part, _all } = self;
        let Some(held) = held else { return Err(Self { room, held: None, code, part, _all }) };
        match memory.put_away(room, held) {
            Ok(away) => Ok(Away { away, part }),
            Err((room, held)) => Err(Self { room, held: Some(held), code, part, _all }),
        }
    }

    pub(crate) fn bring_back(away: Away<M>, memory: &mut M) -> Result<Self, (Away<M>, Lack)> {
        let Away { away, part } = away;
        match memory.bring_back(away) {
            Ok((room, held)) => Ok(Self { room, held: Some(held), code: None, part, _all: PhantomData }),
            Err((away, why)) => Err((Away { away, part }, Lack::room(why))),
        }
    }

    /// Whether what its works keep is with whoever does one of them. It cannot go away then.
    pub(crate) const fn is_lent(&self) -> bool {
        self.held.is_none()
    }

    /// As [`Memory::rises`], for all that it has.
    pub(crate) fn rises(&mut self, memory: &mut M) -> bool {
        memory.rises(&mut self.room) | self.held.as_mut().is_some_and(|held| memory.rises(held))
    }

    /// Whether it wants something while another of its screens is on.
    pub(crate) fn goes_on_beside(&self) -> bool {
        [Beside::Listening, Beside::Gps].into_iter().any(|one| self.beside(one).is_some())
    }

    pub(crate) const fn held(&mut self) -> &mut Option<M::Block<()>> {
        &mut self.held
    }

    fn front(&mut self) -> &mut Front {
        self.room.open().front
    }

    /// While its code is not there, nobody answers, nothing happens, and nothing is wanted.
    fn asks<'a>(&'a self, what: Asks<'a, '_, M::Cases>) {
        if let Some(code) = &self.code {
            code.asks(self.room.first(), what);
        }
    }

    /// Which part has the screen that is on, as the code that is there says.
    fn screen(&self) -> u8 {
        let mut part = self.part.part;
        self.asks(Asks::Part(&mut part));
        part
    }

    pub(crate) fn has_code(&self) -> bool {
        self.code.is_some()
    }

    pub(crate) fn card(&self) -> &'static Card {
        R::CARDS[usize::from(self.part.area)]
    }

    /// The one that has the screen that is on.
    pub(crate) const fn part(&self) -> PartId {
        self.part
    }

    fn within<'a, 'b>(area: u8, with: &'a mut With<'_, 'b, R>) -> Within<'a, 'b, M::Cases> {
        Within { options: R::lend_options::<M::Cases>(with.options, area), device: with.device, cards: R::CARDS }
    }

    pub(crate) fn open(&mut self, to: To<'_>, with: &mut With<'_, '_, R>) -> Option<()> {
        let mut is_open = false;
        self.does(Happens::Opens(to, &mut is_open), with);
        is_open.then_some(())
    }

    pub(crate) fn ask(&mut self, request: &Request<'_>, with: &mut With<'_, '_, R>) -> Result<(), ProblemCode> {
        let mut answer = Err(ProblemCode::Unsupported);
        self.does(Happens::Asked(request, &mut answer), with);
        answer
    }

    pub(crate) fn takes(&mut self, request: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        let mut answer = None;
        if let Some(code) = &self.code {
            code.hears(self.room.open().first, Hears::Takes(request, &mut answer));
        }
        answer
    }

    /// See [`Area::is_meant`]. Its code has to be there.
    pub(crate) fn is_meant(&self, request: &Request<'_>) -> bool {
        let mut is_meant = false;
        self.asks(Asks::IsMeant(request, &mut is_meant));
        is_meant
    }

    pub(crate) fn nature(&self) -> Nature {
        let mut nature = Nature::STILL;
        self.asks(Asks::Nature(&mut nature));
        nature
    }

    pub(crate) fn show(&self, to: &mut Shown<'_>, options: &R::Options, settings: &Settings, favorites: &Favorites) {
        let options = R::see_options::<M::Cases>(options, self.part.area);
        let looks = Looks { options, settings, favorites, known: to.known(), cards: R::CARDS };
        self.asks(Asks::Show(&mut to.of(self.card().name), looks));
    }

    pub(crate) fn does(&mut self, what: Happens<'_, '_, M::Cases>, with: &mut With<'_, '_, R>) -> Step {
        let Some(code) = &self.code else { return Change::Stay.into() };
        code.does(self.room.open().first, what, Self::within(self.part.area, with))
    }

    pub(crate) fn sd_card(&mut self, card: SdCard, with: &mut With<'_, '_, R>) -> Step {
        if let Some(rests) = &mut self.front().rests {
            rests.has_card_news = true;
        }
        self.does(Happens::SdCard(card), with)
    }

    /// See [`Area::retreat`].
    pub(crate) fn retreat(&mut self, with: &mut With<'_, '_, R>) -> bool {
        let mut has_way = false;
        self.does(Happens::Retreats(&mut has_way), with);
        has_way
    }

    /// Where to begin it again when it makes room, or nothing when that would lose something.
    pub(crate) fn spot(&self) -> Option<Spot> {
        if self.is_unsaved() {
            return None;
        }
        if self.code.is_none() {
            return self.room.front().rests.as_ref()?.spot.clone();
        }
        let mut spot = None;
        self.asks(Asks::Fold(&mut spot));
        spot
    }

    pub(crate) fn is_unsaved(&self) -> bool {
        let mut is_unsaved = self.room.front().rests.as_ref().is_some_and(|rests| rests.is_unsaved);
        self.asks(Asks::IsUnsaved(&mut is_unsaved));
        is_unsaved
    }

    pub(crate) fn found(&self) -> Written<JobFound<'_>> {
        let mut found = Written::default();
        self.asks(Asks::Found(&mut found));
        found
    }

    pub(crate) fn answer(&self, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Written<Reply<'_>>)) -> bool {
        let mut knows = false;
        self.asks(Asks::Answer { request, now, give, knows: &mut knows });
        knows
    }

    /// Its screen may want something else by now. `last` is the last number that a work got.
    pub(crate) fn renew(&mut self, last: &mut u32) {
        let Some(code) = &self.code else { return };
        let Opened { front, first, mut row } = self.room.open();
        let mut likes = None;
        code.asks(
            M::Cases::peek(&first),
            Asks::Work(&mut |work| {
                let like = |slot: Slot| {
                    row.one(slot as usize).map_or(Like::Other, |before| code.like(before, M::Cases::peek(&work)))
                };
                likes = Some(KNOWN.map(like));
                row.keep(Slot::Now as usize, work);
            }),
        );
        if likes.is_none() {
            row.empty(Slot::Now as usize);
        }
        front.marks.renew(likes, last);
    }

    /// What its screen wanted then.
    pub(crate) fn work(&self) -> Option<Ticket> {
        let (code, mark) = (self.code.as_ref()?, self.room.front().marks.of(Slot::Now)?);
        Some(Ticket::new(self.part, mark, code.about(self.room.one(Slot::Now as usize)?)?))
    }

    /// What its screen wants now needs this.
    pub(crate) fn needs(&self) -> Needs {
        debug_assert!(self.screen() == self.part.part, "no lead of this area is to the part that does it");
        let (Some(code), mut needs) = (&self.code, Needs::NOTHING) else { return Needs::NOTHING };
        self.asks(Asks::Work(&mut |work| {
            if let Some(about) = code.about(M::Cases::peek(&work)) {
                needs = about.needs;
            }
        }));
        needs
    }

    fn keep(&mut self, from: Slot, to: Slot) {
        let Opened { front, mut row, .. } = self.room.open();
        row.copy(from as usize, to as usize);
        front.marks.set(to, front.marks.of(from));
    }

    /// Somebody keeps the ticket of what its screen wants now, until that begins.
    pub(crate) fn keeps(&mut self) {
        self.keep(Slot::Now, Slot::Asked);
    }

    /// This one is given to whoever does it. `is_new` is whether it begins, or goes on with another value.
    pub(crate) fn begins(&mut self, ticket: &Ticket, is_new: bool) {
        let slot = self.room.front().marks.gives(ticket);
        debug_assert!(slot.is_some(), "{ticket:?} is of no screen");
        let Some(slot) = slot else { return };
        self.keep(slot, Slot::Begun);
        if is_new {
            self.starts(Slot::Begun);
        }
    }

    /// Its area hears that the work in this slot begins.
    fn starts(&mut self, slot: Slot) {
        let Opened { first, row, .. } = self.room.open();
        if let (Some(code), Some(work)) = (&self.code, row.one(slot as usize)) {
            code.hears(first, Hears::Begins(work));
        }
    }

    /// The work in this slot says this.
    fn says(&mut self, slot: Slot, said: Said<<M::Cases as Cases>::Lent<'_>>, with: &mut With<'_, '_, R>) -> Step {
        let within = Self::within(self.part.area, with);
        let Opened { first, row, .. } = self.room.open();
        let (Some(code), Some(work)) = (&self.code, row.one(slot as usize)) else { return Change::Stay.into() };
        let what = match said {
            Said::Told(told) => Happens::Heard(work, told),
            Said::Stopped(done) => Happens::Stopped(work, done),
        };
        code.does(first, what, within)
    }

    /// Where the work is that this is about. There is none when it is not the last one that began.
    fn slot_of(&self, whose: &Whose<'_, M::Cases>) -> Option<Slot> {
        match whose {
            Whose::Front(ticket) => self.room.front().marks.has_begun(ticket).then_some(Slot::Begun),
            Whose::Beside(beside) => Slot::beside(*beside),
            Whose::Nobody(_) => None,
        }
    }

    pub(crate) fn heard(
        &mut self,
        whose: &Whose<'_, M::Cases>,
        told: Told<M::Found<R>>,
        with: &mut With<'_, '_, R>,
    ) -> Step {
        let found = match told {
            Told::Found(found) => found,
            Told::Progress { done, total } => return self.told(whose, Told::Progress { done, total }, with),
            Told::Over(ending) => return self.told(whose, Told::Over(ending), with),
        };
        let (area, mut step) = (self.part.area, Change::Stay.into());
        let mut hear = |found: <M::Cases as Cases>::Lent<'_>| step = self.told(whose, Told::Found(found), with);
        match M::see::<R>(&found) {
            Found::Lasts(lasted) => R::found_of::<M::Cases>(area, lasted.clone(), &mut hear),
            Found::Of(_) => M::open::<R>(found, &mut hear),
        }
        step
    }

    fn told(
        &mut self,
        whose: &Whose<'_, M::Cases>,
        told: Told<<M::Cases as Cases>::Lent<'_>>,
        with: &mut With<'_, '_, R>,
    ) -> Step {
        match (whose, self.slot_of(whose)) {
            (Whose::Nobody(work), _) => self.does(Happens::Heard(*work, told), with),
            (_, Some(slot)) => self.says(slot, Said::Told(told), with),
            _ => Change::Stay.into(),
        }
    }

    pub(crate) fn stopped(&mut self, ticket: &Ticket, done: u32, with: &mut With<'_, '_, R>) -> Step {
        if self.room.front().marks.has_begun(ticket) {
            self.says(Slot::Begun, Said::Stopped(done), with)
        } else {
            Change::Stay.into()
        }
    }

    pub(crate) fn beside(&self, beside: Beside) -> Option<Ticket> {
        let (code, slot) = (self.code.as_ref()?, Slot::beside(beside)?);
        let begun = self.room.front().marks.of(slot).zip(self.room.one(slot as usize));
        let mut ticket = None;
        self.asks(Asks::Beside(beside, &mut |work| {
            let work = M::Cases::peek(&work);
            let mark = mark_of(&**code, begun, work);
            ticket = code.about(work).map(|about| Ticket::new(self.part, mark, about));
        }));
        ticket
    }

    pub(crate) fn begins_beside(&mut self, beside: Beside, is_new: bool) {
        let (Some(code), Some(slot)) = (&self.code, Slot::beside(beside)) else { return };
        let mut is_wanted = false;
        {
            let Opened { front, first, mut row } = self.room.open();
            code.asks(
                M::Cases::peek(&first),
                Asks::Beside(beside, &mut |work| {
                    let begun = front.marks.of(slot).zip(row.one(slot as usize));
                    let mark = mark_of(&**code, begun, M::Cases::peek(&work));
                    front.marks.set(slot, Some(mark));
                    row.keep(slot as usize, work);
                    debug_assert!(
                        row.one(slot as usize).is_some(),
                        "an area says all that it wants beside its screens"
                    );
                    is_wanted = true;
                }),
            );
        }
        if is_new && is_wanted {
            self.starts(slot);
        }
    }

    pub(crate) fn backdrop(&self) -> Option<&dyn Backdrop> {
        let mut backdrop = None;
        self.asks(Asks::Backdrop(&mut backdrop));
        backdrop
    }

    /// What stands in for its screen, while the card is in the way.
    pub(crate) fn stood(&mut self) -> &mut Option<Stood> {
        &mut self.front().stood
    }

    pub(crate) fn stand(&self) -> Option<&Stand> {
        self.room.front().stood.as_ref().map(|stood| &stood.stand)
    }

    /// The work that was given, for whoever does it.
    pub(crate) fn given<'a>(&'a self, whose: &Whose<'a, M::Cases>) -> Option<<M::Cases as Cases>::Seen<'a>> {
        self.room.one(self.slot_of(whose)? as usize)
    }
}

/// What this work beside the screen is to the one that began last there.
fn mark_of<C: Cases>(code: &dyn Gate<C>, begun: Option<(Mark, C::Seen<'_>)>, work: C::Seen<'_>) -> Mark {
    let Some((mark, before)) = begun else { return FIRST };
    mark_beside(mark, code.like(before, work))
}
