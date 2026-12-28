// SPDX-License-Identifier: GPL-3.0-only

//! All 18 holes, in the order of the case, and what each does right now. In debug mode the speaker and the infrared light
//! come after them, and the pins that the device uses itself can be controlled, each time after a warning.

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Icon, List, Name, Picture, Row, Scroll, Signal, Touch, View, leap,
};
use oxiflipper_protocol::oxi::{PinsLookResultHole, ProblemCode};
use oxiflipper_ui::{Both, CardTrouble, Change, Ending, Nature, Says, Shown, Sight, Stays, Told, words::common};

use crate::{
    header::{FREE, HOLES, ON_THE_CASE, label, words_of},
    options::Options,
    tool::{Near, Place, Tool, Went, is_back, is_move, message},
    words,
    work::{Does, Found, Look, Pin, Supply, Use},
};

const WHAT_IT_IS: Both = Both("What it is", "O que é");
const ON_THE_CHIP: Both = Both("On the chip", "No chip");
const CAN_DO: Both = Both("Can do", "Serve para");
const ASKS_FOR_DEBUG: Both = Both("Turn on debug mode to control it", "Ligue o modo de depuração para controlar");
const CONTROL: Both = Both("Control", "Controlar");
const BREAKS: Both = Both("It can break the Flipper", "Pode estragar o Flipper");
const USES_IT: Both = Both("The Flipper uses this pin itself", "O próprio Flipper usa este pino");
const CARD_TOO: Both = Both("The SD card turns off too", "O cartão SD desliga junto");
const UNTIL_ON: Both = Both("Until 3.3 V is on again", "Até os 3,3 V voltarem");
const STAYS_ON: Both = Both("3.3 V stays on", "Os 3,3 V ficam ligados");
const MODULE_USES_IT: Both = Both("Something on the pins uses it. Unplug it first", "Algo nos pinos usa. Tire antes");
const COMES: Both = Both("Turning on", "Ligando");

/// The number of the 3.3 V.
const LOW_RAIL: u8 = 9;

#[derive(Stays)]
pub(crate) struct Header {
    /// From 0.
    selected: usize,
    pub look: Look,
    page: Page,
    /// What is to become of 3.3 V, until it is so.
    rail: Option<bool>,
    is_blind: bool,
    /// The same as a program gets it.
    pub holes: [PinsLookResultHole; Pin::PLACES],
}

#[derive(Stays)]
enum Page {
    List,
    About(Scroll),
    /// What can go wrong with this one, each time before it is controlled.
    Warning,
    /// 3.3 V did not go off.
    StaysOn,
}

/// How many places there are to see.
pub(crate) const fn places(is_debug: bool) -> usize {
    if is_debug { HOLES.len() } else { ON_THE_CASE }
}

impl Header {
    pub fn new(selected: usize) -> Self {
        Self {
            selected: selected.min(HOLES.len() - 1),
            look: Look::default(),
            page: Page::List,
            rail: None,
            is_blind: false,
            holes: Default::default(),
        }
    }

    /// The first pin that a person can control.
    pub fn first() -> Self {
        Self::at(Pin::A7.number())
    }

    pub fn at(number: u8) -> Self {
        Self::new(usize::from(number).saturating_sub(1))
    }

    /// 3.3 V, as a program asked for it.
    pub fn turning(is_on: bool) -> Self {
        Self { rail: Some(is_on), ..Self::at(LOW_RAIL) }
    }

    /// When it is a list that a person can come back to.
    pub fn row(&self) -> Option<usize> {
        matches!(self.page, Page::List).then_some(self.selected)
    }

    fn number(&self) -> u8 {
        self.selected as u8 + 1
    }

    fn pin(&self) -> Option<Pin> {
        Pin::numbered(self.number().into())
    }

    pub fn has_low_rail(&self) -> bool {
        self.look.uses.get(usize::from(LOW_RAIL) - 1) != Some(&Use::Off)
    }

    fn see_low_rail(&mut self, is_on: bool) {
        if let Some(rail) = self.look.uses.get_mut(usize::from(LOW_RAIL) - 1) {
            *rail = if is_on { Use::On } else { Use::Off };
        }
    }

    fn see(&mut self, look: Look) {
        let is_on = if look.supply == Supply::On { Use::On } else { Use::Off };
        self.look = look;
        if let Some(first) = self.look.uses.first_mut() {
            *first = is_on;
        }
    }

    fn show_about(&self, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let Some(hole) = HOLES.get(self.selected) else { return };
        let is_debug = sight.settings.system.debug;
        let title = label(self.number(), sight);
        let can_do = match self.pin() {
            Some(_) if is_debug => sight.say(FREE),
            Some(_) => sight.say(ASKS_FOR_DEBUG),
            None => "",
        };
        let facts = [
            Fact::new(sight.say(WHAT_IT_IS), sight.say(hole.what)),
            Fact::new(sight.say(CAN_DO), can_do),
            Fact::new(sight.say(ON_THE_CHIP), hole.chip),
        ];
        let count = facts.iter().take_while(|fact| !fact.value.is_empty()).count();
        let details = Details { facts: facts.get(..count).unwrap_or(&facts), scroll };
        let pins = [self.number()];
        let action = match self.pin() {
            _ if !is_debug => None,
            Some(_) => Some(Action::press(sight.say(CONTROL))),
            None if self.number() != LOW_RAIL => None,
            None if self.has_low_rail() => Some(Action::press(sight.say(words::TURN_OFF))),
            None => Some(Action::press(sight.say(words::TURN_ON)).sends()),
        };
        let view = View::new(Name(title.as_str()), Content::Details(details));
        to.view("header.about", &View { action, pins: &pins, ..view });
    }

    fn show_warning(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = label(self.number(), sight);
        let (heading, body, action) = if self.pin().is_some() {
            (BREAKS, USES_IT, Action::press(sight.say(CONTROL)).commits())
        } else {
            (CARD_TOO, UNTIL_ON, Action::press(sight.say(words::TURN_OFF)).commits().sends())
        };
        let content = message(Picture::Icon(Icon::Warning), sight.say(heading), sight.say(body));
        let view = View::new(Name(title.as_str()), content);
        to.view("header.warning", &View { action: Some(action), ..view });
    }

    fn show_stays_on(to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = label(LOW_RAIL, sight);
        let content = message(Picture::Icon(Icon::Pins), sight.say(STAYS_ON), sight.say(MODULE_USES_IT));
        to.view("header.stays-on", &View::new(Name(title.as_str()), content));
    }

    /// What OK does on the page about one of them.
    fn control(&mut self, is_debug: bool) -> Went {
        match self.pin() {
            _ if !is_debug => return Change::Stay.into(),
            None if self.number() != LOW_RAIL => return Change::Stay.into(),
            None if !self.has_low_rail() => (self.page, self.rail) = (Page::List, Some(true)),
            _ => self.page = Page::Warning,
        }
        Change::Opened.into()
    }
}

impl Tool for Header {
    fn nature(&self) -> Nature {
        let says = if self.rail.is_some() { Says::Signal(Signal::Sending) } else { Says::Nothing };
        Nature { says, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match &self.page {
            Page::List => {}
            Page::About(scroll) => return self.show_about(scroll, to, sight),
            Page::Warning => return self.show_warning(to, sight),
            Page::StaysOn => return Self::show_stays_on(to, sight),
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let name = label(at as u8 + 1, sight);
            let words = match self.look.uses.get(at) {
                Some(_) if at == 0 && self.look.supply == Supply::Comes => COMES,
                now => words_of(now.copied().unwrap_or_default()),
            };
            let words = sight.say(words);
            let open = Action::press(sight.say(common::OPEN));
            show(Row::new(name.as_str(), open).detail(Detail::News(words.into())));
        };
        let count = places(sight.settings.system.debug);
        let selected = self.selected.min(count - 1);
        let pins = [selected as u8 + 1];
        let list = List { count, selected, row: &row, empty: None };
        to.view("header", &View { pins: &pins, ..View::new(sight.say(words::ALL_PINS), Content::List(list)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Near<'_, '_>) -> Went {
        if is_back(touch) {
            self.page = match self.page {
                Page::List => return Went::Back,
                Page::About(_) | Page::StaysOn => Page::List,
                Page::Warning => Page::About(Scroll::default()),
            };
            return Change::Returned.into();
        }
        self.is_blind = false;
        let is_debug = around.settings().system.debug;
        match &self.page {
            Page::About(_) if is_ok => return self.control(is_debug),
            Page::About(scroll) => {
                scroll.touch(touch);
                return Change::Stay.into();
            }
            Page::Warning if is_ok => {
                if let Some(pin) = self.pin() {
                    return Went::Open(Place::Pin(pin));
                }
                (self.page, self.rail) = (Page::List, Some(false));
                return Change::Opened.into();
            }
            Page::Warning | Page::StaysOn => return Change::Stay.into(),
            Page::List => {}
        }
        let count = places(is_debug);
        self.selected = self.selected.min(count - 1);
        if is_ok {
            if let Some(pin) = self.pin().filter(|pin| !pin.is_reserved()) {
                return Went::Open(Place::Pin(pin));
            }
            self.page = Page::About(Scroll::default());
            return Change::Opened.into();
        }
        if !is_move(touch) {
            return Change::Stay.into();
        }
        self.selected = leap(self.selected, count, touch);
        Change::Moved.into()
    }

    fn stop(&mut self) -> Went {
        if self.rail.take().is_none() {
            // What it saw is not so for long, and nobody looks again until the person does something here.
            (self.is_blind, self.look) = (true, Look::default());
        }
        Change::Returned.into()
    }

    fn does(&self) -> Option<Does> {
        match self.rail {
            Some(is_on) => Some(Does::LowRail { is_on }),
            None => (!self.is_blind).then_some(Does::Look),
        }
    }

    fn heard(&mut self, does: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        match told {
            Told::Found(Found::Header(look)) => self.see(look),
            Told::Found(Found::LowRail(is_on)) => self.see_low_rail(is_on),
            Told::Over(ending) if matches!(does, Does::LowRail { .. }) => {
                self.rail = None;
                if ending == Ending::Failed(ProblemCode::Busy) {
                    self.page = Page::StaysOn;
                    return Change::Opened.into();
                }
                if let Ending::Failed(code) = ending
                    && let Some(trouble) = CardTrouble::of(code)
                {
                    return Went::Card(trouble);
                }
                return Change::Moved.into();
            }
            // One look was all that a program asked for, and the person who sees the list has more.
            Told::Over(ending) => self.is_blind = ending != Ending::Done,
            _ => {}
        }
        Change::Stay.into()
    }
}

impl Header {
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let mut uses = [Use::Free; Pin::PLACES];
        for (number, now) in [(3, Use::High), (4, Use::Wave), (5, Use::Low), (13, Use::InUse), (14, Use::InUse)] {
            uses[number - 1] = now;
        }
        for (at, now) in [(8, Use::Ground), (9, Use::On), (11, Use::Ground), (18, Use::Ground)] {
            uses[at - 1] = now;
        }
        let about = |number| Self { page: Page::About(Scroll::default()), ..Self::at(number) };
        let warning = |number| Self { page: Page::Warning, ..Self::at(number) };
        let mut header = Self::first();
        header.see(Look { supply: Supply::On, uses, user: None });
        give("", header);
        give("", about(LOW_RAIL));
        give("chip", about(10));
        give("ground", about(8));
        give("", warning(Pin::B7.number()));
        give("speaker", warning(Pin::B8.number()));
        give("power", warning(LOW_RAIL));
        give("", Self { page: Page::StaysOn, ..Self::at(LOW_RAIL) });
    }
}
