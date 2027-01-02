// SPDX-License-Identifier: GPL-3.0-only

//! The code of an area, apart from what the area knows. So the code of one part can go and another one can come, while
//! what the person did stays where it is.

use oxiflipper_design::Touch;
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Reply, Request};

use crate::{
    app::{Change, Nature},
    area::{Area, Around, Backdrop, Returned, Sight, Spot, Step, To},
    beside::Beside,
    gate::Like,
    sdcard::SdCard,
    shown::Shown,
    work::Told,
};

/// The code of one part of an area, wherever it is: in flash, or loaded from the card. It has no state. What it works on
/// is the area, which the platform keeps, so another part goes on with the same value.
///
/// Each method is for what the one of the same name in [`Area`] is for. An area that is not cut writes none of this:
/// [`Whole`] is its door. One that is cut writes a type for each part, whose methods lead only to the scenes of that part.
/// Whatever two parts both lead to is in both. Only [`is_unsaved`](Door::is_unsaved) is asked about a scene of another
/// part, too: the one that this part led to.
///
/// What does the works is not in here. A job borrows what it holds while it waits, and a safe crate cannot keep such a
/// job in the room that it borrows from.
pub trait Door<A: Area> {
    /// The part that has the screen that is on. Every part says it of every screen, because the screen that a part led to is
    /// in another one.
    fn part(&self, area: &A) -> u8 {
        area.part()
    }

    /// Only the part that led to the screen that is on is asked.
    fn retreat(&self, area: &mut A, around: &mut Around<'_, '_, A::Options>) -> bool {
        area.retreat(around)
    }

    fn is_meant(&self, area: &A, request: &Request<'_>) -> bool {
        area.is_meant(request)
    }

    fn open(&self, area: &mut A, to: To<'_>, around: &mut Around<'_, '_, A::Options>) -> Option<()>;

    fn ask(&self, _: &mut A, _: &Request<'_>, _: &mut Around<'_, '_, A::Options>) -> Result<(), ProblemCode> {
        Err(ProblemCode::Unsupported)
    }

    fn nature(&self, _: &A) -> Nature {
        Nature::STILL
    }

    fn show(&self, area: &A, to: &mut Shown<'_>, sight: &Sight<'_, A::Options>);

    fn touch(&self, area: &mut A, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, A::Options>) -> Step;

    fn end(&self, _: &mut A, _: &mut Around<'_, '_, A::Options>) -> Step {
        Change::Stay.into()
    }

    fn stop(&self, _: &mut A, _: &mut Around<'_, '_, A::Options>) -> Step {
        Change::Stay.into()
    }

    fn work(&self, _: &A) -> Option<A::Work> {
        None
    }

    /// How a work is to the one that [`work`](Door::work) or [`beside`](Door::beside) of this part wants now. A part that
    /// comes from the card can leave out the works that are never its own.
    fn like(&self, before: &A::Work, now: &A::Work) -> Like {
        Like::of(before, now)
    }

    fn begins(&self, _: &mut A, _: &A::Work) {}

    fn heard(&self, _: &mut A, _: &A::Work, _: Told<A::Found>, _: &mut Around<'_, '_, A::Options>) -> Step {
        Change::Stay.into()
    }

    fn stopped(&self, _: &mut A, _: &A::Work, _done: u32, _: &mut Around<'_, '_, A::Options>) -> Step {
        Change::Stay.into()
    }

    fn backdrop<'a>(&self, _: &'a A) -> Option<&'a dyn Backdrop> {
        None
    }

    fn beside(&self, _: &A, _: Beside) -> Option<A::Work> {
        None
    }

    fn sd_card(&self, _: &mut A, _: SdCard, _: &mut Around<'_, '_, A::Options>) -> Step {
        Change::Stay.into()
    }

    fn lists_changed(&self, _: &mut A, _: &mut Around<'_, '_, A::Options>) -> Step {
        Change::Stay.into()
    }

    fn again(&self, _: &mut A, _: &mut Around<'_, '_, A::Options>) -> Step {
        Change::Returned.into()
    }

    fn returned(&self, _: &mut A, _: Returned<'_>, _: &mut Around<'_, '_, A::Options>) -> Step {
        Change::Returned.into()
    }

    fn takes(&self, _: &mut A, _: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        None
    }

    fn fold(&self, _: &A) -> Option<Spot> {
        None
    }

    fn is_unsaved(&self, area: &A) -> bool;

    fn found<'a>(&self, _: &'a A) -> JobFound<'a> {
        JobFound::Unknown
    }

    fn answer(&self, _: &A, _: &Request<'_>, _now: u32, _: &mut dyn FnMut(Reply<'_>)) -> bool {
        false
    }
}

/// The door of an area that is not cut: all of its code is one part.
pub struct Whole;

impl<A: Area> Door<A> for Whole {
    fn open(&self, area: &mut A, to: To<'_>, around: &mut Around<'_, '_, A::Options>) -> Option<()> {
        area.open(to, around)
    }

    fn ask(
        &self,
        area: &mut A,
        request: &Request<'_>,
        around: &mut Around<'_, '_, A::Options>,
    ) -> Result<(), ProblemCode> {
        area.ask(request, around)
    }

    fn nature(&self, area: &A) -> Nature {
        area.nature()
    }

    fn show(&self, area: &A, to: &mut Shown<'_>, sight: &Sight<'_, A::Options>) {
        area.show(to, sight);
    }

    fn touch(&self, area: &mut A, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, A::Options>) -> Step {
        area.touch(touch, is_ok, around)
    }

    fn end(&self, area: &mut A, around: &mut Around<'_, '_, A::Options>) -> Step {
        area.end(around)
    }

    fn stop(&self, area: &mut A, around: &mut Around<'_, '_, A::Options>) -> Step {
        area.stop(around)
    }

    fn work(&self, area: &A) -> Option<A::Work> {
        area.work()
    }

    fn begins(&self, area: &mut A, work: &A::Work) {
        area.begins(work);
    }

    fn heard(
        &self,
        area: &mut A,
        work: &A::Work,
        told: Told<A::Found>,
        around: &mut Around<'_, '_, A::Options>,
    ) -> Step {
        area.heard(work, told, around)
    }

    fn stopped(&self, area: &mut A, work: &A::Work, done: u32, around: &mut Around<'_, '_, A::Options>) -> Step {
        area.stopped(work, done, around)
    }

    fn backdrop<'a>(&self, area: &'a A) -> Option<&'a dyn Backdrop> {
        area.backdrop()
    }

    fn beside(&self, area: &A, beside: Beside) -> Option<A::Work> {
        area.beside(beside)
    }

    fn sd_card(&self, area: &mut A, card: SdCard, around: &mut Around<'_, '_, A::Options>) -> Step {
        area.sd_card(card, around)
    }

    fn lists_changed(&self, area: &mut A, around: &mut Around<'_, '_, A::Options>) -> Step {
        area.lists_changed(around)
    }

    fn again(&self, area: &mut A, around: &mut Around<'_, '_, A::Options>) -> Step {
        area.again(around)
    }

    fn returned(&self, area: &mut A, with: Returned<'_>, around: &mut Around<'_, '_, A::Options>) -> Step {
        area.returned(with, around)
    }

    fn takes(&self, area: &mut A, request: &Request<'_>) -> Option<Result<(), ProblemCode>> {
        area.takes(request)
    }

    fn fold(&self, area: &A) -> Option<Spot> {
        area.fold()
    }

    fn is_unsaved(&self, area: &A) -> bool {
        area.is_unsaved()
    }

    fn found<'a>(&self, area: &'a A) -> JobFound<'a> {
        area.found()
    }

    fn answer(&self, area: &A, request: &Request<'_>, now: u32, give: &mut dyn FnMut(Reply<'_>)) -> bool {
        area.answer(request, now, give)
    }
}
