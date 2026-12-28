// SPDX-License-Identifier: GPL-3.0-only

//! The first part: the first screen, the lists of tools, and a card that is read. What is done with a card that has a name is in
//! [`keeping`](crate::keeping).

use oxiflipper_design::{Key, Line, Touch, step};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, TagReadResult, TagReadTechnology, TagReadWay,
};
use oxiflipper_rfid::Demodulation;
use oxiflipper_tags::{Broken, Doors, Hearing, Menu, Menus};
use oxiflipper_ui::{Around, At, Change, Ending, Shown, Sight, Step, To, Told, Wrong};

use crate::{
    Draft, Found, Home, InHand, Listen, Options, Rfid, Work,
    card::wrong,
    kinds, pick_card,
    rest::Does,
    screen::{Hand, Place, Screen, Then},
};

mod lists;
mod view;

pub(crate) use view::WAYS;

pub(crate) struct Reading;

impl Does for Reading {
    const HAS_DRAFT: bool = true;

    fn open(&self, area: &mut Rfid, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        area.enter(match to {
            // What folded with a file in hand is there again as the one that it is.
            To::Screen(At { entry: "", about, .. }) if !about.is_empty() => {
                area.begin_file(Line::whole(about)?, Screen::Opening { then: Then::Open });
                return Some(());
            }
            To::Screen(At { entry: "", row, .. }) => Place::Home(Home::of(row.unwrap_or(0))),
            To::Screen(At { entry: "read", .. }) => Place::Read,
            To::Screen(At { entry: "tools", row, .. }) => Place::Doors(Doors::Tools, row.unwrap_or(0)),
            To::Screen(At { entry: "new", row, .. }) => Place::Doors(Doors::New, row.unwrap_or(0)),
            To::Screen(At { entry: "unlock.list", row, .. }) => Place::Doors(Doors::Unlock, row.unwrap_or(0)),
            To::Screen(At { entry: "add.type", .. }) => Place::types(around.options.kind),
            _ => return None,
        });
        Some(())
    }

    fn asked(&self, area: &mut Rfid, request: &Request<'_>) -> Result<(), Wrong> {
        match request {
            // Another technology, or whichever is there, is for another area to answer.
            Request::TagRead(read) if read.technology == TagReadTechnology::Rfid => {
                area.listen = match read.way {
                    TagReadWay::AnyWay => Listen::Turns,
                    TagReadWay::Most => Listen::Only(Demodulation::Ask),
                    TagReadWay::Indala => Listen::Only(Demodulation::Psk),
                };
                area.screen = Screen::Read { hearing: Hearing::Nothing };
                Ok(())
            }
            Request::RfidKinds(kinds) => {
                area.screen = Screen::Kinds { from: kinds.from, is_over: false };
                Ok(())
            }
            _ => Err(ProblemCode::Unsupported.into()),
        }
    }

    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        view::show(area, to, sight);
    }

    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        area.touch_reading(touch, is_ok, around)
    }

    fn is_typing(&self, _: &Rfid) -> bool {
        false
    }

    fn work(&self, area: &Rfid) -> Option<Work> {
        match area.screen {
            Screen::Read { .. } => Some(Work::Listen { way: area.listen }),
            Screen::Kinds { is_over: false, .. } => Some(Work::Kinds),
            _ => None,
        }
    }

    fn heard(&self, area: &mut Rfid, _: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        if area.is_measured() {
            return area.goes_on(told);
        }
        match told {
            Told::Found(Found::Hearing(new)) => {
                if let Screen::Read { hearing } = &mut area.screen {
                    *hearing = new;
                }
                Change::Progress.into()
            }
            Told::Found(Found::Card { card, .. }) => area.found(InHand::new(card)),
            Told::Over(Ending::Failed(code)) => area.fail(Broken::Elsewhere(code)),
            _ => Change::Stay.into(),
        }
    }

    fn gives<'a>(&self, area: &'a Rfid) -> JobFound<'a> {
        match (area.asked, &area.screen) {
            (Some(Operation::RfidKinds), Screen::Kinds { from, .. }) => JobFound::RfidKinds(kinds::page(*from)),
            (Some(Operation::TagRead), _) => area.read_result().map_or(JobFound::Unknown, JobFound::TagRead),
            _ => JobFound::Unknown,
        }
    }
}

impl Rfid {
    fn read_result(&self) -> Option<TagReadResult<'_>> {
        let card = &self.hand.card()?.card;
        Some(TagReadResult {
            technology: TagReadTechnology::Rfid,
            kind: card.protocol().name(),
            id: self.id.as_str(),
            read: 1,
            total: 1,
            missing: &[],
            is_wrong: wrong(card).is_some(),
            count: 1,
        })
    }

    fn touch_reading(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        self.is_touched(touch, around);
        if let Some(step) = self.touch_any(touch, is_ok) {
            return step;
        }
        if is_ok {
            return match &self.screen {
                Screen::At(place) => self.touch_row(*place, around),
                Screen::Ways { selected } => {
                    self.listen = WAYS.get(*selected).map_or(Listen::Turns, |(_, listen)| *listen);
                    self.back()
                }
                _ => Change::Stay.into(),
            };
        }
        // Down stops what goes on, and says more of it.
        if touch == Touch::Press(Key::Down)
            && let Screen::Read { .. } = &self.screen
        {
            let selected = WAYS.iter().position(|(_, way)| *way == self.listen).unwrap_or(0);
            return self.open_screen(Screen::Ways { selected });
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        match &mut self.screen {
            Screen::At(place) => {
                let place = *place;
                let Some(place) = self.select_row(place, touch, around) else { return Change::Stay.into() };
                self.screen = Screen::At(place);
            }
            Screen::Ways { selected } => *selected = step(*selected, WAYS.len(), touch),
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn touch_row(&mut self, place: Place, around: &mut Around<'_, '_, Options>) -> Step {
        match place {
            Place::Home(row) => match row {
                Home::Waiting => {
                    let Some(Draft { card, password }) = self.waiting.draft() else { return Change::Stay.into() };
                    self.hand = Hand::Card(InHand { password, ..InHand::new(card) });
                    self.go(Place::Found(0))
                }
                Home::Read => {
                    self.listen = Listen::Turns;
                    self.go(Place::Read)
                }
                Home::Saved => pick_card(),
                Home::New => self.go(Place::types(around.options.kind)),
                Home::Unlock => {
                    self.old = None;
                    self.go(Place::UnlockReady)
                }
                Home::Recordings => self.go(Place::Recordings(0)),
            },
            Place::Found(0) => self.go(Place::Naming),
            Place::Found(1) => self.use_card(),
            Place::Found(_) => self.go(Place::More(0)),
            Place::More(row) => {
                let chosen = self.hand.card().and_then(|hand| Menus::of(hand, Menu::Found).at(row));
                chosen.map_or(Change::Stay.into(), |chosen| self.touch_menu(chosen))
            }
            _ => self.touch_list(place, around),
        }
    }

    /// Another row of a place that has rows.
    fn select_row(&self, place: Place, touch: Touch, around: &Around<'_, '_, Options>) -> Option<Place> {
        Some(match place {
            Place::Home(row) => {
                let rows = Home::rows(self.waits());
                Place::Home(*rows.get(step(row.at(self.waits()), rows.len(), touch))?)
            }
            Place::Found(row) => Place::Found(step(row, 3, touch)),
            Place::More(row) => {
                let count = self.hand.card().map_or(0, |hand| Menus::of(hand, Menu::Found).count());
                Place::More(step(row, count, touch))
            }
            _ => return self.select_list(place, touch, around),
        })
    }
}
