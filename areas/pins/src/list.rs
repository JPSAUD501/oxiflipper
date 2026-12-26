// SPDX-License-Identifier: GPL-3.0-only

//! All 18 holes, in the order of the case, and what each does right now.

use oxiflipper_ui::Stays;
use oxiflipper_design::{Action, Content, Detail, Details, Fact, List, Row, Scroll, Touch, View, leap};
use oxiflipper_ui::{Both, Change, Ending, Nature, Shown, Sight, Told, words::common};

use crate::{
    header::{HOLES, label, words_of},
    options::Options,
    tool::{Near, Place, Tool, Went, is_back, is_move},
    words,
    work::{Does, Found, Look, Pin, Supply, Use},
};

const WHAT_IT_IS: Both = Both("What it is", "O que é");
const ON_THE_CHIP: Both = Both("On the chip", "No chip");

#[derive(Stays)]
pub(crate) struct Header {
    /// From 0.
    selected: usize,
    pub look: Look,
    about: Option<Scroll>,
    is_blind: bool,
}

impl Header {
    pub fn new(selected: usize) -> Self {
        let look = Look::default();
        Self { selected: selected.min(HOLES.len() - 1), look, about: None, is_blind: false }
    }

    /// The first pin that a person can control.
    pub fn first() -> Self {
        Self::at(Pin::A7.number())
    }

    pub fn at(number: u8) -> Self {
        Self::new(usize::from(number).saturating_sub(1))
    }

    /// When it is a list that a person can come back to.
    pub fn row(&self) -> Option<usize> {
        self.about.is_none().then_some(self.selected)
    }

    fn number(&self) -> u8 {
        self.selected as u8 + 1
    }

    fn see(&mut self, look: Look) {
        self.look = look;
        let is_on = if look.supply == Supply::On { Use::On } else { Use::Off };
        if let Some(first) = self.look.uses.first_mut() {
            *first = is_on;
        }
    }
}

impl Tool for Header {
    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        if let (Some(scroll), Some(hole)) = (&self.about, HOLES.get(self.selected)) {
            let title = label(self.number());
            let facts =
                [Fact::new(sight.say(WHAT_IT_IS), sight.say(hole.what)), Fact::new(sight.say(ON_THE_CHIP), hole.chip)];
            let facts = if hole.chip.is_empty() { facts.get(..1).unwrap_or_default() } else { &facts };
            let details = Details { facts, scroll };
            return to.view("header.about", &View::new(title.as_str(), Content::Details(details)));
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let name = label(at as u8 + 1);
            let words = sight.say(words_of(self.look.uses.get(at).copied().unwrap_or_default()));
            let open = Action::press(sight.say(common::OPEN));
            show(Row::new(name.as_str(), open).detail(Detail::News(words.into())));
        };
        let list = List { count: HOLES.len(), selected: self.selected, row: &row, empty: None };
        to.view("header", &View::new(sight.say(words::ALL_PINS), Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Near<'_, '_>) -> Went {
        if is_back(touch) {
            return if self.about.take().is_some() { Change::Returned.into() } else { Went::Back };
        }
        if let Some(scroll) = &self.about {
            scroll.touch(touch);
            return Change::Stay.into();
        }
        if is_ok {
            if let Some(pin) = Pin::numbered(self.number().into()) {
                return Went::Open(Place::Pin(pin));
            }
            self.about = Some(Scroll::default());
            return Change::Opened.into();
        }
        if !is_move(touch) {
            return Change::Stay.into();
        }
        self.selected = leap(self.selected, HOLES.len(), touch);
        Change::Moved.into()
    }

    fn stop(&mut self) -> Went {
        self.is_blind = true;
        Change::Returned.into()
    }

    fn does(&self) -> Option<Does> {
        (!self.is_blind).then_some(Does::Look)
    }

    fn heard(&mut self, _: &Does, told: Told<Found>, _: &mut Near<'_, '_>) -> Went {
        match told {
            Told::Found(Found::Header(look)) => self.see(look),
            // One look was all that a program asked for, and the person who sees the list has more.
            Told::Over(ending) => self.is_blind = ending != Ending::Done,
            _ => {}
        }
        Change::Stay.into()
    }
}

impl Header {
    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let mut uses = [Use::Free; 18];
        for (number, now) in [(3, Use::High), (4, Use::Wave), (5, Use::Low), (13, Use::InUse), (14, Use::InUse)] {
            uses[number - 1] = now;
        }
        for (at, now) in [(8, Use::Ground), (9, Use::On), (11, Use::Ground), (18, Use::Ground)] {
            uses[at - 1] = now;
        }
        let mut header = Self::first();
        header.see(Look { supply: Supply::On, uses });
        give("", header);
        give("", Self { about: Some(Scroll::default()), ..Self::at(9) });
        give("chip", Self { about: Some(Scroll::default()), ..Self::at(10) });
        give("ground", Self { about: Some(Scroll::default()), ..Self::at(8) });
    }
}
