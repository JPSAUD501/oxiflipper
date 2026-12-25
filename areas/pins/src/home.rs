// SPDX-License-Identifier: GPL-3.0-only

//! The first list: what a person does with the header, in the order of how many do it.

use oxiflipper_design::{Action, Content, Detail, List, Name, Row, Signal, Touch, View, step};
use oxiflipper_ui::{Change, Ending, Nature, Says, Shown, Sight, Told, words::common};

use crate::{
    options::Options,
    tool::{Near, Place, Tool, Went, is_back, is_move, turn},
    words,
    work::{Does, Found, Supply},
};

/// Where 5 V is in the list. It opens nothing.
const POWER: usize = 2;

const PLACES: [(oxiflipper_ui::Both, Option<Place>); 9] = [
    (words::SERIAL, Some(Place::Serial)),
    (words::CONTROL, Some(Place::Control)),
    (words::POWER, None),
    (words::CHIPS, Some(Place::Chips)),
    (words::ALL_PINS, Some(Place::Header)),
    (words::MONITOR, Some(Place::Monitor)),
    (words::DOOR, Some(Place::Door)),
    (words::SFP, Some(Place::Sfp)),
    (words::MODULES, Some(Place::Modules)),
];

pub(crate) struct Home {
    pub selected: usize,
    /// Nobody looked yet when there is none.
    supply: Option<Supply>,
    /// What the person asked of 5 V, until it is so.
    wants: Option<bool>,
    /// Nobody can say what 5 V does.
    is_blind: bool,
}

impl Home {
    pub fn new(selected: usize) -> Self {
        Self { selected: selected.min(PLACES.len() - 1), supply: None, wants: None, is_blind: false }
    }

    /// The list where a person came from.
    pub fn at(place: Place) -> Self {
        Self::new(PLACES.iter().position(|(_, other)| *other == Some(place)).unwrap_or(0))
    }

    fn is_on(&self) -> bool {
        self.supply == Some(Supply::On)
    }

    fn see(&mut self, supply: Supply) -> Went {
        let before = self.supply.replace(supply);
        match (supply, before) {
            (Supply::Failed(fault), Some(before)) if before != supply => Went::NoPower(fault),
            _ => Change::Stay.into(),
        }
    }
}

impl Tool for Home {
    fn nature(&self) -> Nature {
        let says = if self.wants.is_some() { Says::Signal(Signal::Sending) } else { Says::Nothing };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some((words, place)) = PLACES.get(at) else { return };
            let name = sight.say(*words);
            show(match place {
                Some(Place::Serial) => Row::new(Name(name), Action::press(sight.say(common::USE)).sends()),
                Some(_) => Row::new(name, Action::press(sight.say(common::OPEN))),
                None => {
                    let turn = if self.is_on() { words::TURN_OFF } else { words::TURN_ON };
                    Row::new(Name(name), Action::press(sight.say(turn)).sends()).detail(Detail::Switch(self.is_on()))
                }
            });
        };
        let list = List { count: PLACES.len(), selected: self.selected, row: &row, empty: None };
        to.view("", &View::new(sight.say(words::PINS), Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Near<'_, '_>) -> Went {
        if is_back(touch) {
            return Went::Back;
        }
        if self.selected == POWER && turn(touch, is_ok).is_some() {
            if matches!(touch, Touch::Repeat(_)) {
                return Change::Stay.into();
            }
            self.wants = Some(!self.is_on());
            return Change::Moved.into();
        }
        if is_ok {
            let place = PLACES.get(self.selected).and_then(|(_, place)| *place);
            return place.map_or(Change::Stay.into(), Went::Open);
        }
        if !is_move(touch) {
            return Change::Stay.into();
        }
        (self.selected, self.wants) = (step(self.selected, PLACES.len(), touch), None);
        Change::Moved.into()
    }

    fn stop(&mut self) -> Went {
        if self.wants.take().is_none() {
            self.is_blind = true;
        }
        Change::Returned.into()
    }

    fn again(&mut self) {
        self.wants = Some(true);
    }

    fn does(&self) -> Option<Does> {
        match self.wants {
            Some(is_on) => Some(Does::Power { is_on }),
            None => (!self.is_blind).then_some(Does::Look { once: false }),
        }
    }

    fn heard(&mut self, does: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        match (does, told) {
            (Does::Look { .. }, Told::Found(Found::Header(look))) => self.see(look.supply),
            (Does::Power { .. }, Told::Found(Found::Supply(supply))) => {
                self.supply = Some(supply);
                match supply {
                    Supply::Failed(fault) => {
                        self.wants = None;
                        Went::NoPower(fault)
                    }
                    _ => Change::Stay.into(),
                }
            }
            (Does::Power { is_on }, Told::Over(ending)) => {
                self.wants = None;
                if ending == Ending::Done {
                    self.supply = Some(if *is_on { Supply::On } else { Supply::Off });
                }
                Change::Moved.into()
            }
            _ => Change::Stay.into(),
        }
    }
}

impl Home {
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let mut home = |words, selected, supply| {
            let mut home = Self::new(selected);
            home.supply = Some(supply);
            give(words, home);
        };
        home("", 0, Supply::Off);
        home("power-on", POWER, Supply::On);
    }
}
