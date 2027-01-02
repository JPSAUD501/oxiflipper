// SPDX-License-Identifier: GPL-3.0-only

//! The [`Door`] of a part for whoever does not know its area. The shell is there once, and has the code of whichever part
//! is open behind the same [`Gate`]. What only the area knows how to compare, to copy and to make is done in here, and all
//! that is the same for every area is done in the [`Seat`](crate::Seat).

use core::marker::PhantomData;

use oxiflipper_app::Needs;
use oxiflipper_design::{Text, Touch};
use oxiflipper_protocol::{
    Broken, Knows, Operations, Written,
    oxi::{Effect, JobFound, Operation, Problem, ProblemCode, Reply, Request},
};
use oxiflipper_stays::Stays;

use crate::{
    app::{Change, Device, Nature},
    area::{Area, Around, Backdrop, Card, Returned, Sight, Spot, Step, To},
    beside::Beside,
    cases::{Cases, sort},
    door::Door,
    favorites::Favorites,
    leads::led_to,
    sdcard::SdCard,
    settings::Settings,
    shown::{Known, Shown},
    work::{Told, Work},
};

/// One of the works of an open area that somebody has a [`Ticket`](crate::Ticket) of. They are with its room, whatever
/// code comes and goes, and so are their numbers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    /// What its screen wants.
    Now,
    /// What a key began, and nobody took yet.
    Asked,
    /// What was given last to whoever does it.
    Begun,
    /// The same of the one beside the screen that every area may want: [`Beside::Listening`], or [`Beside::Lock`] for the
    /// first screen, which listens to nothing.
    Beside,
    /// And of the one for [`Beside::Gps`].
    Gps,
}

impl Slot {
    pub(crate) const COUNT: u8 = Self::Gps as u8 + 1;

    /// How many an area uses that wants these beside its screen.
    pub(crate) const fn count(beside: &[Beside]) -> u8 {
        let (mut last, mut at) = (Self::Begun, 0);
        while at < beside.len() {
            if let Some(slot) = Self::beside(beside[at])
                && slot as u8 > last as u8
            {
                last = slot;
            }
            at += 1;
        }
        last as u8 + 1
    }

    /// Where what goes on beside the screen is. The others are of no room.
    pub(crate) const fn beside(beside: Beside) -> Option<Self> {
        match beside {
            Beside::Listening | Beside::Lock => Some(Self::Beside),
            Beside::Gps => Some(Self::Gps),
            Beside::FiveVolts | Beside::Disk | Beside::Beacon | Beside::Asked => None,
        }
    }
}

/// How a work is to the one that is wanted now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Like {
    Same,
    /// It [becomes](Work::becomes) that one.
    Becomes,
    /// It is another one, or there is none.
    Other,
}

impl Like {
    pub(crate) fn of<W: Work>(before: &W, now: &W) -> Self {
        match before {
            before if before == now => Self::Same,
            before if before.becomes(now) => Self::Becomes,
            _ => Self::Other,
        }
    }
}

/// What the shell knows of a work, whatever area it is of.
#[derive(Clone, PartialEq, Eq, Debug, Stays)]
pub struct About {
    pub(crate) effect: Effect,
    pub(crate) name: Text<32>,
    pub(crate) needs: Needs,
    pub(crate) has_one_yes: bool,
}

impl About {
    pub(crate) fn of(work: &impl Work) -> Self {
        Self {
            effect: work.effect(),
            name: Text::of(work.name()),
            needs: work.needs(),
            has_one_yes: work.has_one_yes(),
        }
    }
}

/// What is at hand when something is done in an area: an [`Around`] whose options are only lent.
pub struct Within<'a, 'b, C: Cases> {
    pub(crate) options: C::Lent<'a>,
    pub(crate) device: &'a mut Device<'b>,
    pub(crate) cards: &'static [&'static Card],
}

/// What is at hand when an area is shown: a [`Sight`] whose options are only lent.
pub struct Looks<'a, C: Cases> {
    pub(crate) options: C::Seen<'a>,
    pub(crate) settings: &'a Settings,
    pub(crate) favorites: &'a Favorites,
    pub(crate) known: Known<'a>,
    pub(crate) cards: &'static [&'static Card],
}

/// Whoever is given a value, for as long as the call takes.
pub type Give<'o, C> = &'o mut dyn FnMut(<C as Cases>::Lent<'_>);

/// What an area is asked and answers at once, each with a place for what it says. Whoever asks puts there what counts when
/// it says nothing.
pub enum Asks<'a, 'o, C: Cases> {
    /// The part that has the screen that is on.
    Part(&'o mut u8),
    IsMeant(&'o Request<'o>, &'o mut bool),
    Nature(&'o mut Nature),
    Show(&'o mut Shown<'o>, Looks<'o, C>),
    Fold(&'o mut Option<Spot>),
    IsUnsaved(&'o mut bool),
    Found(&'o mut Written<JobFound<'a>>),
    Answer {
        request: &'o Request<'o>,
        now: u32,
        give: &'o mut dyn FnMut(Written<Reply<'_>>),
        knows: &'o mut bool,
    },
    Backdrop(&'o mut Option<&'a dyn Backdrop>),
    /// What its screen wants now. It is given to nobody when that is nothing.
    Work(Give<'o, C>),
    /// The same of what it wants beside its screen.
    Beside(Beside, Give<'o, C>),
}

/// What happens in an area. Something can come of most of it.
pub enum Happens<'o, 'f, C: Cases> {
    Opens(To<'o>, &'o mut bool),
    /// A program asks for this.
    Asked(&'o Request<'o>, &'o mut Result<(), ProblemCode>),
    /// See [`Door::retreat`].
    Retreats(&'o mut bool),
    /// The flag is whether it does what the picture says OK does.
    Touch(Touch, bool),
    End,
    Stop,
    Again,
    Returned(Returned<'o>),
    SdCard(SdCard),
    ListsChanged,
    /// This work says that.
    Heard(C::Seen<'o>, Told<C::Lent<'f>>),
    /// Nobody wants it any more and it is over, after it was done this often.
    Stopped(C::Seen<'o>, u32),
}

/// What an area hears that nothing comes of, so nothing else is at hand.
pub enum Hears<'o, C: Cases> {
    /// This work of its begins.
    Begins(C::Seen<'o>),
    /// See [`Door::takes`].
    Takes(&'o Request<'o>, &'o mut Option<Result<(), ProblemCode>>),
}

/// The code of one part, as [`Door`] is, with every value behind a [case](Cases). A value that is not of this area does
/// nothing and says nothing.
///
/// Each part has one of its own in memory, so there are few ways in, and the values are compared once in each.
pub trait Gate<C: Cases> {
    /// Fills the places that an area gets as it opens.
    fn fill(&self, room: C::Lent<'_>, held: Option<C::Lent<'_>>);
    fn asks<'a>(&self, room: C::Seen<'a>, what: Asks<'a, '_, C>);
    fn does(&self, room: C::Lent<'_>, what: Happens<'_, '_, C>, with: Within<'_, '_, C>) -> Step;
    fn hears(&self, room: C::Lent<'_>, what: Hears<'_, C>);

    /// What this work of the area is to the one that is wanted now.
    fn like(&self, before: C::Seen<'_>, now: C::Seen<'_>) -> Like;
    fn about(&self, work: C::Seen<'_>) -> Option<About>;
}

/// The [`Gate`] of a part that has no area.
pub struct NoScreens;

impl<C: Cases> Gate<C> for NoScreens {
    fn fill(&self, _: C::Lent<'_>, _: Option<C::Lent<'_>>) {}

    fn asks<'a>(&self, _: C::Seen<'a>, _: Asks<'a, '_, C>) {}

    fn does(&self, _: C::Lent<'_>, _: Happens<'_, '_, C>, _: Within<'_, '_, C>) -> Step {
        Change::Stay.into()
    }

    fn hears(&self, _: C::Lent<'_>, _: Hears<'_, C>) {}

    fn like(&self, _: C::Seen<'_>, _: C::Seen<'_>) -> Like {
        Like::Other
    }

    fn about(&self, _: C::Seen<'_>) -> Option<About> {
        None
    }
}

/// What a screen may still want, the one that goes on first.
pub(crate) const KNOWN: [Slot; 3] = [Slot::Begun, Slot::Asked, Slot::Now];

/// Which door of its area a gate is for.
pub trait Which<A: Area>: 'static {
    /// The part, when it is always the same one.
    const PART: Option<u8>;

    fn door(&self) -> &'static dyn Door<A>;

    /// Whether this one alone would know it, which a program with all parts has to ask to be as strict as they are.
    fn would_know(&self, _: Operation) -> bool {
        true
    }
}

/// This part, and nothing of the others gets into the program with it.
#[derive(Default)]
pub struct Part<const NUMBER: u8>;

impl<A: Area, const NUMBER: u8> Which<A> for Part<NUMBER> {
    const PART: Option<u8> = Some(NUMBER);

    #[inline(always)]
    fn door(&self) -> &'static dyn Door<A> {
        A::code(NUMBER)
    }
}

/// The part that [stays in the program](Area::RESIDENT) where the others come from the card.
#[derive(Default)]
struct Resident;

impl<A: Area> Which<A> for Resident {
    const PART: Option<u8> = A::RESIDENT;

    #[inline(always)]
    fn door(&self) -> &'static dyn Door<A> {
        // Nobody asks an area that has none.
        A::code(const { if let Some(part) = A::RESIDENT { part } else { 0 } })
    }
}

/// Whichever part has this number, for a program that has the area. With `AS_ONE` it has [all of it once](Area::whole_code)
/// and not each part by itself.
pub struct Any<const AS_ONE: bool>(u8);

impl<A: Area, const AS_ONE: bool> Which<A> for Any<AS_ONE> {
    const PART: Option<u8> = None;

    fn door(&self) -> &'static dyn Door<A> {
        let whole = if AS_ONE { A::whole_code() } else { None };
        whole.unwrap_or_else(|| A::code(self.0))
    }

    fn would_know(&self, operation: Operation) -> bool {
        AS_ONE || led_to(self.0, &A::CARD, A::LEADS).has(operation)
    }
}

/// How many parts an area can have.
const MOST: usize = 64;

/// What an area knows of all that a program can ask for: what its card says. Only its own code reads those requests and
/// writes their answers, and the program that carries them knows none. Each part has this code for itself, so it has no
/// more of it than what can come to it.
pub struct Of<A>(PhantomData<A>);

impl<A: Area> Knows for Of<A> {
    const KNOWN: Operations = Operations::of(A::CARD.operations);
}

/// Of these, the ones that lead to what a gate is for.
struct Led<A, W>(PhantomData<(A, W)>);

impl<A: Area, W: Which<A>> Knows for Led<A, W> {
    const KNOWN: Operations = match W::PART {
        Some(part) => led_to(part, &A::CARD, A::LEADS),
        None => Of::<A>::KNOWN,
    };
}

/// The ones that it can have found something for.
struct Finds<A, W>(PhantomData<(A, W)>);

impl<A: Area, W: Which<A>> Knows for Finds<A, W> {
    const KNOWN: Operations = Led::<A, W>::KNOWN.and_all(A::ENDS_ELSEWHERE);
}

/// The ones that can mean what is in hand.
struct InHand<A>(PhantomData<A>);

impl<A: Area> Knows for InHand<A> {
    const KNOWN: Operations = Operations::of(A::IN_HAND);
}

/// The ones that are answered from what is open.
struct Answers<A>(PhantomData<A>);

impl<A: Area> Knows for Answers<A> {
    const KNOWN: Operations = Operations::of(A::ANSWERS);
}

/// The [`Gate`] of a [`Door`].
pub struct Gated<A, W> {
    which: W,
    _area: PhantomData<fn() -> A>,
}

impl<A: Area, const NUMBER: u8> Gated<A, Part<NUMBER>> {
    pub const PART: &'static Self = &Self { which: Part, _area: PhantomData };
}

impl<A: Area, const AS_ONE: bool> Gated<A, Any<AS_ONE>> {
    const ALL: &'static [Self; MOST] = &{
        assert!(A::PARTS as usize <= MOST);
        let mut all = [const { Self { which: Any(0), _area: PhantomData } }; MOST];
        let mut number = 0;
        while number < MOST {
            all[number].which.0 = number as u8;
            number += 1;
        }
        all
    };

    /// There is none for a part that the area does not have.
    pub fn of(part: u8) -> Option<&'static Self> {
        Self::ALL.get(usize::from(part)).filter(|_| part < A::PARTS)
    }
}

/// The code of a part that is in the program.
#[doc(hidden)]
pub fn gate_of<A: Area, C: Cases, const AS_ONE: bool>(part: u8) -> Option<&'static dyn Gate<C>> {
    Gated::<A, Any<AS_ONE>>::of(part).map(|gate| gate as &dyn Gate<C>)
}

/// The code of this part, when it is the one that is always in the program.
#[doc(hidden)]
pub fn resident_gate_of<A: Area, C: Cases>(part: u8) -> Option<&'static dyn Gate<C>> {
    let gate: &'static Gated<A, Resident> = &Gated { which: Resident, _area: PhantomData };
    (A::RESIDENT == Some(part)).then_some(gate as &dyn Gate<C>)
}

impl<A: Area, W: Which<A>> Gated<A, W> {
    /// A request that leads to this part. The part has no use for another one, and does not read it.
    fn read<'r>(&self, request: &Request<'r>) -> Result<Request<'r>, Broken> {
        if cfg!(debug_assertions) && !request.operation().is_some_and(|operation| self.which.would_know(operation)) {
            return Ok(Request::Unknown);
        }
        request.read_for::<Led<A, W>>()
    }

    fn is_meant(&self, area: &A, request: &Request<'_>) -> bool {
        let door = self.which.door();
        debug_assert!(
            request.operation().is_some_and(|one| A::IN_HAND.contains(&one))
                || !request.read_for::<Of<A>>().is_ok_and(|request| door.is_meant(area, &request)),
            "{}: `IN_HAND` does not have {:?}",
            A::CARD.name,
            request.operation()
        );
        !A::IN_HAND.is_empty() && request.read_for::<InHand<A>>().is_ok_and(|request| door.is_meant(area, &request))
    }

    fn answer(&self, area: &A, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Written<Reply<'_>>)) -> bool {
        let door = self.which.door();
        debug_assert!(
            request.operation().is_some_and(|one| A::ANSWERS.contains(&one))
                || !request.read_for::<Of<A>>().is_ok_and(|request| door.answer(area, &request, now, &mut |_| {})),
            "{}: `ANSWERS` does not have {:?}",
            A::CARD.name,
            request.operation()
        );
        if A::ANSWERS.is_empty() {
            return false;
        }
        match request.read_for::<Answers<A>>() {
            Ok(request) => door.answer(area, &request, now, &mut |reply| give(reply.by::<Answers<A>>())),
            // No other area has a use for it either.
            Err(_) => {
                let problem = Problem { code: ProblemCode::Invalid, ..Problem::default() };
                give(Reply::Problem(problem).by::<Answers<A>>());
                true
            }
        }
    }

    fn found<'a>(&self, area: &'a A) -> Written<JobFound<'a>> {
        let found = self.which.door().found(area);
        debug_assert!(
            found.operation().is_none_or(|one| self.which.would_know(one) || A::ENDS_ELSEWHERE.contains(&one)),
            "{}: a part found {:?}, which does not lead to it",
            A::CARD.name,
            found.operation()
        );
        found.by::<Finds<A, W>>()
    }
}

impl<'a, 'b, C: Cases> Within<'a, 'b, C> {
    #[inline(always)]
    fn around<A: Area>(self) -> Option<Around<'a, 'b, A::Options>> {
        Some(Around::new(C::open::<A, sort::Options>(self.options)?, self.device, self.cards))
    }
}

impl<A: Area, W: Which<A>, C: Cases> Gate<C> for Gated<A, W> {
    fn fill(&self, room: C::Lent<'_>, held: Option<C::Lent<'_>>) {
        C::begin::<A, sort::Room>(room);
        if let Some(held) = held {
            C::begin::<A, sort::Held>(held);
        }
    }

    fn asks<'a>(&self, room: C::Seen<'a>, what: Asks<'a, '_, C>) {
        let Some(area) = C::look::<A, sort::Room>(room) else { return debug_assert!(false, "{ANOTHER}") };
        let door = self.which.door();
        match what {
            Asks::Part(part) => *part = door.part(area),
            Asks::IsMeant(request, is_meant) => *is_meant = self.is_meant(area, request),
            Asks::Nature(nature) => *nature = door.nature(area),
            Asks::Show(to, Looks { options, settings, favorites, known, cards }) => {
                if let Some(options) = C::look::<A, sort::Options>(options) {
                    door.show(area, to, &Sight::new(options, settings, favorites, known, cards));
                }
            }
            Asks::Fold(spot) => *spot = door.fold(area),
            Asks::IsUnsaved(is_unsaved) => *is_unsaved = door.is_unsaved(area),
            Asks::Found(found) => *found = self.found(area),
            Asks::Answer { request, now, give, knows } => *knows = self.answer(area, request, now, give),
            Asks::Backdrop(backdrop) => *backdrop = door.backdrop(area),
            Asks::Work(give) => {
                if let Some(work) = door.work(area) {
                    C::give::<A, sort::Work>(work, give);
                }
            }
            Asks::Beside(beside, give) => {
                if let Some(work) = door.beside(area, beside) {
                    C::give::<A, sort::Work>(work, give);
                }
            }
        }
    }

    fn does(&self, room: C::Lent<'_>, what: Happens<'_, '_, C>, with: Within<'_, '_, C>) -> Step {
        let (Some(area), Some(mut around)) = (C::open::<A, sort::Room>(room), with.around::<A>()) else {
            debug_assert!(false, "{ANOTHER}");
            return Change::Stay.into();
        };
        let (door, around) = (self.which.door(), &mut around);
        match what {
            Happens::Opens(to, is_open) => *is_open = door.open(area, to, around).is_some(),
            Happens::Asked(request, answer) => {
                *answer = match self.read(request) {
                    Ok(request) => door.ask(area, &request, around),
                    Err(_) => Err(ProblemCode::Invalid),
                };
            }
            Happens::Retreats(has_way) => *has_way = door.retreat(area, around),
            Happens::Touch(touch, is_ok) => return door.touch(area, touch, is_ok, around),
            Happens::End => return door.end(area, around),
            Happens::Stop => return door.stop(area, around),
            Happens::Again => return door.again(area, around),
            Happens::Returned(with) => return door.returned(area, with, around),
            Happens::SdCard(card) => return door.sd_card(area, card, around),
            Happens::ListsChanged => return door.lists_changed(area, around),
            Happens::Heard(work, told) => return hears::<A, C>(door, area, (work, told), around),
            Happens::Stopped(work, done) => {
                if let Some(work) = C::look::<A, sort::Work>(work) {
                    return door.stopped(area, work, done, around);
                }
            }
        }
        Change::Stay.into()
    }

    fn hears(&self, room: C::Lent<'_>, what: Hears<'_, C>) {
        let Some(area) = C::open::<A, sort::Room>(room) else { return debug_assert!(false, "{ANOTHER}") };
        match what {
            Hears::Begins(work) => {
                if let Some(work) = C::look::<A, sort::Work>(work) {
                    self.which.door().begins(area, work);
                }
            }
            Hears::Takes(request, answer) => {
                *answer = match self.read(request) {
                    Ok(request) => self.which.door().takes(area, &request),
                    Err(_) => Some(Err(ProblemCode::Invalid)),
                };
            }
        }
    }

    fn like(&self, before: C::Seen<'_>, now: C::Seen<'_>) -> Like {
        match (C::look::<A, sort::Work>(before), C::look::<A, sort::Work>(now)) {
            (Some(before), Some(now)) => Like::of(before, now),
            _ => Like::Other,
        }
    }

    fn about(&self, work: C::Seen<'_>) -> Option<About> {
        C::look::<A, sort::Work>(work).map(About::of)
    }
}

const ANOTHER: &str = "it is the code of another area";

/// Apart, because what was found can be a kilobyte, and a key or a question should not have it on the stack.
#[inline(never)]
fn hears<A: Area, C: Cases>(
    door: &dyn Door<A>,
    area: &mut A,
    (work, told): (C::Seen<'_>, Told<C::Lent<'_>>),
    around: &mut Around<'_, '_, A::Options>,
) -> Step {
    let told = told.of(|found| C::take::<A, sort::Found>(found));
    match (C::look::<A, sort::Work>(work), told) {
        (Some(work), Some(told)) => door.heard(area, work, told, around),
        _ => Change::Stay.into(),
    }
}
