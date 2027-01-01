// SPDX-License-Identifier: GPL-3.0-only

//! The part with one card: it is opened, used in the place of the real one and shown in full.

use oxiflipper_design::{Key, Line, Touch, step};
use oxiflipper_protocol::oxi::{JobFound, Request};
use oxiflipper_tags::{Chosen, Menu, Menus, Reader};
use oxiflipper_ui::{Around, Change, Ending, Shown, Sight, Step, To, Told, Wrong};

use crate::{
    Done, Found, InHand, Options, Rfid, What, Work,
    card::Does as Row,
    rest::Does,
    screen::{Hand, Place, Screen, Then},
};

mod asked;
mod view;

pub(crate) struct Keeping;

impl Does for Keeping {
    const HAS_DRAFT: bool = true;

    fn open(&self, area: &mut Rfid, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        match to {
            To::File(path) => {
                area.begin_file(Line::whole(path)?, Screen::Opening { then: Then::Open });
            }
            To::Use(path) => {
                let path = Line::whole(path)?;
                let ends_after = around.settings().files.closes_after.get().unsigned_abs() * 1000;
                let what = What::File(path.clone());
                area.begin_file(path, Screen::Use { what, reader: Reader::Unknown, ends_after });
            }
            _ => return None,
        }
        Some(())
    }

    fn asked(&self, area: &mut Rfid, request: &Request<'_>) -> Result<(), Wrong> {
        area.ask_keeping(request)
    }

    fn show(&self, area: &Rfid, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        view::show(area, to, sight);
    }

    fn touch(&self, area: &mut Rfid, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        area.touch_keeping(touch, is_ok, around)
    }

    fn is_typing(&self, _: &Rfid) -> bool {
        false
    }

    fn work(&self, area: &Rfid) -> Option<Work> {
        area.work_keeping()
    }

    fn heard(&self, area: &mut Rfid, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        if area.is_measured() { area.measured(work, told) } else { area.heard_keeping(work, told) }
    }

    fn gives<'a>(&self, area: &'a Rfid) -> JobFound<'a> {
        area.gives_keeping()
    }
}

impl Rfid {
    fn touch_keeping(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        self.is_touched(touch, around);
        if let Some(step) = self.touch_any(touch, is_ok) {
            return step;
        }
        if is_ok {
            return match &self.screen {
                Screen::At(Place::Ready) => self.use_card(),
                Screen::At(Place::Edit(row)) => {
                    let chosen = self.hand.card().and_then(|hand| Menus::of(hand, Menu::Saved).at(*row));
                    match chosen {
                        Some(Chosen::Area(Row::Numbers)) => {
                            let card = self.hand.card().map(|hand| hand.card);
                            card.map_or(Change::Stay.into(), |card| self.change_numbers(card))
                        }
                        Some(chosen @ (Chosen::Area(_) | Chosen::ReadAgain | Chosen::Details)) => {
                            self.touch_menu(chosen)
                        }
                        Some(chosen) => self.touch_file(chosen, around),
                        None => Change::Stay.into(),
                    }
                }
                Screen::Details { .. } if self.is_saved() => self.go(Place::Edit(0)),
                Screen::Details { .. } => self.go(Place::Naming),
                _ => Change::Stay.into(),
            };
        }
        // Down says more of it.
        if touch == Touch::Press(Key::Down)
            && let Screen::At(Place::Ready) = &self.screen
        {
            return self.go(Place::Details);
        }
        if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        match &mut self.screen {
            Screen::At(Place::Edit(row)) => {
                let count = self.hand.card().map_or(0, |hand| Menus::of(hand, Menu::Saved).count());
                *row = step(*row, count, touch);
            }
            Screen::Details { scroll, .. } => {
                scroll.touch(touch);
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn work_keeping(&self) -> Option<Work> {
        let hand = self.hand.card();
        Some(match &self.screen {
            Screen::Opening { .. } => {
                let Hand::File(path) = &self.hand else { return None };
                Work::Open { path: path.clone() }
            }
            Screen::Use { what, .. } => Work::Use { what: what.clone(), seconds: 0 },
            Screen::Details { is_asking: true, .. } => {
                let hand = hand.filter(|hand| hand.country.as_str().is_empty())?;
                Work::Country { code: hand.country_code()? }
            }
            Screen::Running { work, done: false, .. } => work.clone(),
            _ => return None,
        })
    }

    fn measured(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, &told) {
            (Work::Use { .. }, Told::Found(Found::Reader(true))) => {
                let felt = if let Done::Used { felt } = self.done { felt } else { 0 };
                self.done = Done::Used { felt: felt + 1 };
            }
            (Work::Tell, Told::Over(_)) => return self.turn(Place::Details),
            _ => {}
        }
        self.goes_on(told)
    }

    fn heard_keeping(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (
                Work::Open { path } | Work::Use { what: What::File(path), .. },
                Told::Found(Found::Card { card, password }),
            ) => {
                self.hand = Hand::Card(InHand::saved(card, password, path.clone()));
                match self.screen {
                    Screen::Opening { .. } => self.turn(Place::Ready),
                    _ => Change::Stay.into(),
                }
            }
            (Work::Open { .. } | Work::Use { .. }, Told::Over(Ending::Failed(code))) => self.did_not(code),
            (Work::Use { .. }, Told::Found(Found::Reader(is_near))) => {
                if let Screen::Use { reader, .. } = &mut self.screen {
                    *reader = if is_near { Reader::Near } else { Reader::Unknown };
                }
                Change::Progress.into()
            }
            (Work::Country { .. }, Told::Found(Found::Country(name))) => {
                if let Hand::Card(hand) = &mut self.hand {
                    hand.country = name;
                }
                Change::Stay.into()
            }
            _ => Change::Stay.into(),
        }
    }
}
