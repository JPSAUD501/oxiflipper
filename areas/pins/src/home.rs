// SPDX-License-Identifier: GPL-3.0-only

//! The first list: what a person does with the header, in the order of how many do it.

use oxiflipper_design::{Action, Content, Detail, List, Name, Row, Signal, Touch, View, step};
use oxiflipper_ui::{Beside, Change, Nature, Says, Shown, Sight, Stays, Told, words::common};

use crate::{
    options::Options,
    tool::{Near, Place, Tool, Went, is_back, is_move, turn},
    words,
    work::{Does, Found, Supply},
};

/// Where 5 V is in the list. It opens nothing.
const POWER: usize = 3;

const PLACES: [(oxiflipper_ui::Both, Option<Place>); 9] = [
    (words::SERIAL, Some(Place::Serial)),
    (words::CONTROL, Some(Place::Control)),
    (words::ALL_PINS, Some(Place::Header)),
    (words::POWER, None),
    (words::CHIPS, Some(Place::Chips)),
    (words::MONITOR, Some(Place::Monitor)),
    (words::DOOR, Some(Place::Door)),
    (words::SFP, Some(Place::Sfp)),
    (words::MODULES, Some(Place::Modules)),
];

#[derive(Stays)]
pub(crate) struct Home {
    pub selected: usize,
    /// Nobody looked yet when there is none.
    supply: Option<Supply>,
    /// What a program asked of 5 V, or the person of what a module turned on, until it is so.
    asks: Option<bool>,
    /// What was on pin 1 after that.
    pub volts: Option<u16>,
    /// Nobody can say what 5 V does.
    is_blind: bool,
}

impl Home {
    pub fn new(selected: usize) -> Self {
        Self { selected: selected.min(PLACES.len() - 1), supply: None, asks: None, volts: None, is_blind: false }
    }

    /// The list where a person came from.
    pub fn at(place: Place) -> Self {
        Self::new(PLACES.iter().position(|(_, other)| *other == Some(place)).unwrap_or(0))
    }

    /// As a program asked for it.
    pub fn turning(is_on: bool) -> Self {
        Self { asks: Some(is_on), ..Self::new(POWER) }
    }

    pub fn supply(&self) -> Supply {
        self.supply.unwrap_or_default()
    }

    /// Whether a program waits for 5 V here, and hears itself when they do not come.
    pub fn is_asking(&self) -> bool {
        self.asks.is_some()
    }

    /// `is_switched` is whether the switch of the device is on, until somebody looked at the pin.
    fn is_on(&self, is_switched: bool) -> bool {
        self.supply.map_or(is_switched, |supply| matches!(supply, Supply::On | Supply::Comes))
    }
}

impl Tool for Home {
    fn nature(&self) -> Nature {
        let says = if self.asks.is_some() { Says::Signal(Signal::Sending) } else { Says::Nothing };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let is_on = self.is_on(sight.is_on(Beside::FiveVolts));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some((words, place)) = PLACES.get(at) else { return };
            let name = sight.say(*words);
            show(match place {
                Some(Place::Serial) => Row::new(Name(name), Action::press(sight.say(common::USE)).sends()),
                Some(_) => Row::new(name, Action::press(sight.say(common::OPEN))),
                None => {
                    let turn = if is_on { words::TURN_OFF } else { words::TURN_ON };
                    let action = Action::press(sight.say(turn)).sends();
                    // What is on its way is no switch that is on.
                    if self.supply == Some(Supply::Comes) {
                        Row::new(Name(sight.say(words::POWER_COMES)), action)
                    } else {
                        Row::new(Name(name), action).detail(Detail::Switch(is_on))
                    }
                }
            });
        };
        let list = List { count: PLACES.len(), selected: self.selected, row: &row, empty: None };
        to.view("", &View::new(sight.say(words::PINS), Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Near<'_, '_>) -> Went {
        if is_back(touch) {
            return Went::Back;
        }
        if self.selected == POWER && turn(touch, is_ok).is_some() {
            if matches!(touch, Touch::Repeat(_)) {
                return Change::Stay.into();
            }
            let is_switched = around.is_on(Beside::FiveVolts);
            let is_on = self.is_on(is_switched);
            around.turns(Beside::FiveVolts, !is_on);
            self.supply = Some(if is_on { Supply::Off } else { Supply::On });
            // What a module turned on is not the switch, and goes off all the same.
            self.asks = (is_on && !is_switched).then_some(false);
            return Change::Moved.into();
        }
        if is_ok {
            let place = PLACES.get(self.selected).and_then(|(_, place)| *place);
            return place.map_or(Change::Stay.into(), Went::Open);
        }
        if !is_move(touch) {
            return Change::Stay.into();
        }
        self.selected = step(self.selected, PLACES.len(), touch);
        Change::Moved.into()
    }

    fn stop(&mut self) -> Went {
        if self.asks.take().is_none() {
            self.is_blind = true;
        }
        Change::Returned.into()
    }

    fn does(&self) -> Option<Does> {
        match self.asks {
            Some(is_on) => Some(Does::Power { is_on }),
            None => (!self.is_blind).then_some(Does::Look),
        }
    }

    fn heard(&mut self, does: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        match (does, told) {
            (_, Told::Found(Found::Header(look))) => {
                self.supply = Some(look.supply);
                Change::Stay.into()
            }
            (_, Told::Found(Found::Volts(volts))) => {
                self.volts = Some(volts);
                Change::Stay.into()
            }
            (Does::Power { .. }, Told::Found(Found::Supply(supply))) => {
                self.supply = Some(supply);
                Change::Stay.into()
            }
            (Does::Power { .. }, Told::Over(_)) => {
                self.asks = None;
                match self.supply {
                    Some(Supply::Failed(fault)) => Went::NoPower(fault),
                    _ => Change::Moved.into(),
                }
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
        home("power-comes", POWER, Supply::Comes);
        home("power-on", POWER, Supply::On);
    }
}
