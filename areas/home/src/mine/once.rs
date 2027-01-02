// SPDX-License-Identifier: GPL-3.0-only

//! What is told once, and not looked for: what comes the first time that the device is on, what an update brought, and the
//! record of a problem. It is a part of its own, so that the menu comes without it.

use oxiflipper_design::{Content, Details, Key, Scroll, Touch, View};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Around, At, Change, Door, Nature, NoOptions, Returned, Route, SdCard, Shown, Sight, Stays, Step, To, Told,
};

use crate::memory::{Memory, Shared};

use super::{
    IS_FIRST, Mine, Screen,
    fresh::{self, Fresh},
    notes,
    record::Record,
    start::{self, Start},
    words::*,
    work::{Found, Work},
};

/// The number of this part.
pub const PART: u8 = 1;

#[derive(Stays)]
pub enum Once {
    Start(Start),
    Fresh(Fresh),
    /// What is known of the problem that made the device start again.
    Record {
        is_read: bool,
        scroll: Scroll,
    },
}

/// The door of this part. All of it is for its own scenes, so it does nothing on those of the menu.
pub struct Tells;

/// The scene that is on, when it is one of these.
fn on(area: &mut Mine) -> Option<(&mut Once, &mut Memory)> {
    if let Screen::Once(once) = &mut area.screen { Some((once, &mut area.memory)) } else { None }
}

impl Door<Mine> for Tells {
    fn open(&self, area: &mut Mine, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, about, .. }) = to else { return None };
        area.screen = Screen::Once(match entry {
            "start.greeting" if about == IS_FIRST => Once::Start(Start::go_on(around)),
            // From the settings, for who wants to see it once more.
            "start.greeting" => Once::Start(Start::again(around)),
            "news.opening" => Once::Fresh(Fresh::new(around.settings().language, about == IS_FIRST)),
            "record" => Once::Record { is_read: false, scroll: Scroll::default() },
            _ => return None,
        });
        Some(())
    }

    fn nature(&self, area: &Mine) -> Nature {
        match &area.screen {
            Screen::Once(Once::Start(start)) => start.nature(),
            Screen::Once(Once::Fresh(fresh)) => fresh.nature(),
            _ => Nature::STILL,
        }
    }

    fn show(&self, area: &Mine, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match &area.screen {
            Screen::Once(Once::Start(start)) => start.show(to, sight),
            Screen::Once(Once::Fresh(fresh)) => {
                let read = if let Shared::Fresh(read) = &area.memory.shared { Some(read) } else { None };
                fresh.show(read, to, sight);
            }
            Screen::Once(Once::Record { is_read, scroll }) => {
                let record = if let Shared::Record(record) = &area.memory.shared { Some(record) } else { None };
                let read = record.map(|record| record.facts(sight.language()));
                let content = match (is_read, &read) {
                    (false, _) => Content::Loading(sight.say(OPENING)),
                    (true, Some((facts, count))) if *count > 0 => {
                        Content::Details(Details { facts: &facts[..*count], scroll })
                    }
                    (true, _) => Content::Message(notes::NO_RECORD.message(sight.language())),
                };
                to.view("record", &View::new(sight.say(DETAILS), content));
            }
            _ => {}
        }
    }

    fn touch(&self, area: &mut Mine, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match on(area) {
            Some((Once::Start(start), _)) => match start.touch(touch, is_ok, around) {
                start::Next::Stays(change) => change.into(),
                start::Next::Goes(screen) => Step::Go(Route::to(screen)),
                start::Next::IsOver { reads: false } if start.is_again() => Step::Leave,
                start::Next::IsOver { reads } => Step::Go(start.leads(reads, around)),
            },
            Some((Once::Fresh(fresh), _)) => follow(fresh.touch(touch, is_ok, around)),
            Some((Once::Record { .. }, _)) if touch == Touch::Press(Key::Back) => Step::Leave,
            Some((Once::Record { scroll, .. }, _)) => {
                scroll.touch(touch);
                Change::Stay.into()
            }
            None => Change::Stay.into(),
        }
    }

    fn end(&self, area: &mut Mine, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match on(area) {
            Some((Once::Start(start), _)) => {
                start.goes_by_itself(around);
                return Change::Opened.into();
            }
            Some((Once::Fresh(fresh), _)) => fresh.end(),
            _ => {}
        }
        Change::Stay.into()
    }

    /// The work ended and nothing else says why, so it is tried again later.
    fn stop(&self, area: &mut Mine, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match on(area) {
            Some((Once::Start(start), _)) => start.knows_nothing(true),
            Some((Once::Fresh(_), _)) => return follow(fresh::Next::IsNotRead),
            Some((Once::Record { is_read, .. }, _)) => *is_read = true,
            None => {}
        }
        Change::Moved.into()
    }

    fn work(&self, area: &Mine) -> Option<Work> {
        match &area.screen {
            Screen::Once(Once::Start(start)) => start.wants_things().then_some(Work::Things),
            Screen::Once(Once::Fresh(fresh)) => fresh.work(),
            Screen::Once(Once::Record { is_read, .. }) => (!is_read).then_some(Work::Record),
            _ => None,
        }
    }

    fn begins(&self, area: &mut Mine, work: &Work) {
        match work {
            Work::Record => area.memory = Memory::of(Shared::Record(Record::default())),
            Work::Fresh(_) | Work::Slide(_) if !matches!(area.memory.shared, Shared::Fresh(_)) => {
                area.memory = Memory::of(Shared::Fresh(fresh::Read::default()));
            }
            _ => {}
        }
    }

    fn heard(&self, area: &mut Mine, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some((once, memory)) = on(area) else { return Change::Stay.into() };
        match (once, told) {
            (Once::Start(start), Told::Found(Found::Things(has_some))) => start.knows(has_some, around),
            (Once::Start(start), Told::Over(ending)) => start.has_looked(ending),
            (Once::Fresh(fresh), Told::Over(ending)) => return follow(fresh.is_over(work, ending)),
            (Once::Fresh(fresh), Told::Found(found)) => {
                let Shared::Fresh(read) = &mut memory.shared else { return Change::Stay.into() };
                return fresh.finds(&found, read).into();
            }
            (Once::Record { .. }, Told::Found(Found::Fact(fact, value))) => {
                if let Shared::Record(record) = &mut memory.shared {
                    record.put(fact, value);
                }
                return Change::Stay.into();
            }
            (Once::Record { is_read, .. }, Told::Over(_)) => *is_read = true,
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn sd_card(&self, area: &mut Mine, _: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        if let Some((Once::Start(start), _)) = on(area) {
            start.looks_again();
        }
        Change::Moved.into()
    }

    fn returned(&self, area: &mut Mine, with: Returned<'_>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match (on(area), with) {
            // The page of the clock is not what it is about.
            (Some((Once::Start(start), _)), _) => start.goes_on(around),
            (_, Returned::NotOpened(code)) => return area.did_not_open(None, code),
            _ => {}
        }
        Change::Returned.into()
    }

    fn is_unsaved(&self, _: &Mine) -> bool {
        false
    }
}

fn follow(next: fresh::Next) -> Step {
    match next {
        fresh::Next::Stays(change) => change.into(),
        fresh::Next::Goes(screen) => Step::Go(Route::to(screen)),
        fresh::Next::IsOver => Step::Leave,
        fresh::Next::IsNotRead => Step::NotOpened(ProblemCode::CardUnreadable),
    }
}

impl Once {
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self, Memory)) {
        Start::scenes(&mut |start| give("", Self::Start(start), Memory::default()));
        Fresh::scenes(&mut |fresh, read| give("", Self::Fresh(fresh), Memory::of(Shared::Fresh(read))));
        let read = || Self::Record { is_read: true, scroll: Scroll::default() };
        give("", read(), Memory::of(Shared::Record(Record::made_up())));
        give("nothing-kept", read(), Memory::default());
    }
}
