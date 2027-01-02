// SPDX-License-Identifier: GPL-3.0-only

//! The part of this area that is always there: what puts the others back, and what there is to say when not even the
//! screens of this area are on the card.

use oxiflipper_design::{Key, Signal, Touch, step};
use oxiflipper_protocol::oxi::{JobFound, Operation, PartsRepairResult, ProblemCode, Request};
use oxiflipper_shortcuts as shortcuts;
use oxiflipper_ui::{
    Area as _, Around, At, Change, Door, Nature, NoOptions, Returned, Route, Says, SdCard, Shown, Sight, Step, To,
    Told, words::common,
};
use oxiflipper_updating::Reader;

use crate::{Found, Page, Parts, Why, Work};

/// The number of this part, which is the last one.
pub(crate) const BARE: u8 = 1;

/// The code of these screens.
pub(crate) struct Bare;

impl Bare {
    fn ok(area: &mut Parts, around: &Around<'_, '_, NoOptions>) -> Step {
        match &area.page {
            Page::Lacks => area.goes_on(),
            Page::Ask { selected: 0 } => Self::back(area),
            Page::Ask { .. } | Page::Battery => {
                let place = area.offer.place().cloned();
                let reader = Reader::of(around.settings());
                area.to(Page::PutBack { place, may_be_unsigned: true, reader, restarts: false })
            }
            Page::AllHere { .. } => {
                // A screen that nobody here has a name for is not lost: its area opens.
                let wants = area.wants.as_str();
                let screen = shortcuts::find(wants).map(|place| place.screen);
                let screen = screen.or_else(|| around.area_of(wants).map(|card| card.name()));
                screen.map_or(Step::Leave, |screen| Step::Go(Route::to(screen)))
            }
            Page::Seek { .. } | Page::PutBack { .. } => Change::Stay.into(),
            _ => area.look(),
        }
    }

    fn back(area: &mut Parts) -> Step {
        match area.page {
            Page::How { .. } | Page::Ask { .. } | Page::Battery | Page::NotRestarted => {
                area.page = area.says();
                Change::Returned.into()
            }
            _ => Step::Leave,
        }
    }
}

impl Door<Parts> for Bare {
    fn open(&self, area: &mut Parts, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, about, .. }) = to else { return None };
        area.is_bare = true;
        matches!(entry, "" | "done").then(|| area.begin(Page::Seek { is_after: !entry.is_empty() }, about))
    }

    fn ask(
        &self,
        area: &mut Parts,
        request: &Request<'_>,
        around: &mut Around<'_, '_, NoOptions>,
    ) -> Result<(), ProblemCode> {
        let Request::PartsRepair(asked) = request else { return Err(ProblemCode::Unsupported) };
        let (may_be_unsigned, reader) = (asked.may_be_unsigned, Reader::of(around.settings()));
        area.is_bare = true;
        area.begin(Page::PutBack { place: None, may_be_unsigned, reader, restarts: false }, "");
        area.asked = request.operation();
        Ok(())
    }

    fn nature(&self, area: &Parts) -> Nature {
        let (says, is_awaited) = match &area.page {
            Page::Seek { .. } | Page::PutBack { restarts: false, .. } => (Says::Signal(Signal::Working), true),
            Page::PutBack { .. } => (Says::Critical, true),
            Page::AllHere { .. } => (Says::Signal(Signal::Done), false),
            Page::Battery | Page::InUse | Page::NotBack(_) | Page::NotRestarted => {
                (Says::Signal(Signal::Failed), false)
            }
            _ => (Says::Nothing, false),
        };
        Nature { says, is_awaited, ..Nature::STILL }
    }

    fn show(&self, area: &Parts, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        area.draw_bare(to, sight);
    }

    fn touch(&self, area: &mut Parts, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        if touch == Touch::Press(Key::Back) {
            return Self::back(area);
        }
        if is_ok {
            return Self::ok(area, around);
        }
        match &mut area.page {
            Page::Ask { selected } => {
                *selected = step(*selected, 2, touch);
                return Change::Moved.into();
            }
            Page::How { scroll } => scroll.touch(touch),
            _ => {}
        }
        Change::Stay.into()
    }

    fn stop(&self, area: &mut Parts, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match area.page {
            Page::PutBack { restarts: true, .. } => area.to(Page::NotRestarted),
            Page::PutBack { .. } => area.to(area.says()),
            _ => Step::Leave,
        }
    }

    fn work(&self, area: &Parts) -> Option<Work> {
        match &area.page {
            Page::Seek { is_after } => Some(Work::Seek { is_after: *is_after }),
            Page::PutBack { place, may_be_unsigned, reader, .. } => Some(Work::PutBack {
                place: place.clone(),
                wants: area.wants.clone(),
                may_be_unsigned: *may_be_unsigned,
                reader: *reader,
            }),
            _ => None,
        }
    }

    fn begins(&self, area: &mut Parts, _: &Work) {
        area.forgets();
    }

    fn heard(&self, area: &mut Parts, _: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match told {
            Told::Found(Found::Part(part)) => {
                if let Some(why) = Why::not_here(part.state, area.here.as_str()) {
                    (area.is_whole, area.why) = (false, why);
                }
            }
            // It is the same work, and nothing stops it from here on.
            Told::Found(Found::Restarting) => {
                if let Page::PutBack { restarts, .. } = &mut area.page {
                    *restarts = true;
                }
                return Change::Opened.into();
            }
            Told::Found(found) => area.knows(found),
            Told::Over(ending) => return area.ended(&ending, around),
            Told::Progress { .. } => {}
        }
        Change::Stay.into()
    }

    /// What is known is of the card that is out now. The steps stay to be read while it is in the computer, and once it is
    /// back this goes on by itself.
    fn sd_card(&self, area: &mut Parts, card: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        let is_over = match area.page {
            Page::Seek { .. } | Page::PutBack { .. } => false,
            Page::How { .. } => matches!(card, SdCard::Ready { .. }),
            _ => card == SdCard::Missing,
        };
        if is_over { area.look() } else { Change::Stay.into() }
    }

    fn again(&self, area: &mut Parts, _: &mut Around<'_, '_, NoOptions>) -> Step {
        area.look()
    }

    fn returned(&self, area: &mut Parts, with: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match with {
            // They were where they wanted to go, and this is not on the way back from there.
            Returned::Left | Returned::Answer(_) if matches!(area.page, Page::AllHere { .. }) => Step::Leave,
            Returned::NotOpened(code) => {
                let is_full = code == ProblemCode::TooManyOpen;
                area.to(Page::AllHere { refused: Some(if is_full { common::TOO_MANY } else { common::FAILED }.into()) })
            }
            _ => Change::Returned.into(),
        }
    }

    fn is_unsaved(&self, area: &Parts) -> bool {
        area.is_unsaved()
    }

    fn found<'a>(&self, area: &'a Parts) -> JobFound<'a> {
        if area.asked != Some(Operation::PartsRepair) {
            return JobFound::Unknown;
        }
        JobFound::PartsRepair(PartsRepairResult {
            is_all_here: area.is_whole,
            is_battery_low: area.is_low,
            problem: area.problem(),
        })
    }
}
