// SPDX-License-Identifier: GPL-3.0-only

//! Who may use the device from outside, and what they did: phones and computers by Bluetooth, programs, and whatever is on
//! the cable. A pairing always begins on the other side, so what asks comes by itself: see [`Coming`] and [`Acting`].
//!
//! The screens are values, and [`work`] is the part that asks the port for what they want. It is begun and not finished:
//! nothing on the device has that port yet, so the device does not show it.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Key, Line, Text, Touch};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request};
use oxiflipper_ui::{
    Answer, Area, Around, At, Card, Change, Entry, Errand, Nature, NoOptions, Returned, Shown, Sight, Spot, Step, To,
    Told,
};

mod asked;
mod book;
mod guests;
pub mod kept;
mod links;
mod program;
mod radio;
mod record;
mod when;
mod words;
mod work;
mod worker;

use asked::{Forget, InUse};
pub use book::Book;
pub use guests::{Acting, Coming};
use links::{Goal, Links, Origin};
pub use program::{list, question};
use radio::Radio;
use record::Record;
pub use when::When;
pub use work::{Did, Found, Thing, Work};
pub use worker::work;

const NAME: &str = "connection";

pub struct Connection(Screen);

#[allow(clippy::large_enum_variant, reason = "there is no heap, and an area has the room of its largest screen")]
enum Screen {
    Links(Links),
    Record(Record),
    Radio(Radio),
    InUse(InUse),
    Forget(Forget),
}

/// What a touch or a work did to the screen that it was for.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the screen in")]
enum Next {
    Here(Change),
    Opens(Screen),
    /// To the one that it came from.
    Returns(Screen),
    Leaves,
    Gives(Answer),
}

impl From<Links> for Screen {
    fn from(links: Links) -> Self {
        Self::Links(links)
    }
}

impl From<Record> for Screen {
    fn from(record: Record) -> Self {
        Self::Record(record)
    }
}

impl From<Radio> for Screen {
    fn from(radio: Radio) -> Self {
        Self::Radio(radio)
    }
}

impl Connection {
    fn follow(&mut self, next: Next) -> Step {
        let (screen, change) = match next {
            Next::Here(change) => return change.into(),
            Next::Leaves => return Step::Leave,
            Next::Gives(answer) => return Step::Give(answer),
            Next::Opens(screen) => (screen, Change::Opened),
            Next::Returns(screen) => (screen, Change::Returned),
        };
        self.0 = screen;
        change.into()
    }
}

impl Area for Connection {
    const CARD: Card = Card {
        name: NAME,
        title: words::CONNECTION,
        icon: Icon::Devices,
        is_in_menu: false,
        entries: &[Entry { name: "record", words: words::THEY_DID }],
        files: &[],
        operations: &[Operation::ConnectionForget],
        guests: guests::VISITS,
    };
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    /// "connection.thing" is about the one with this name, and without a name about the computer on the cable.
    fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
        let list = |goal, is_alone| Links::at(Origin { goal, is_alone }).into();
        let thing = |name| Some(Goal::Thing { name: Text::whole(name)?, selected: 0 });
        Some(Self(match to {
            To::Screen(At { entry: "", about: "", row }) => list(Goal::Row(row.unwrap_or(0)), false),
            To::Screen(At { entry: "", about, .. }) => list(thing(about)?, false),
            To::Screen(At { entry: "thing", about, .. }) => list(thing(about)?, true),
            To::Screen(At { entry: "record", about, .. }) => Record::new(Text::whole(about)?, None).into(),
            To::Screen(At { entry: "radio", .. }) => Radio::new().into(),
            To::Errand(Errand::TakeOver(who)) => Screen::InUse(InUse::new(who.clone())),
            To::Screen(_) | To::File(_) | To::Use(_) | To::Errand(_) => return None,
        }))
    }

    fn nature(&self) -> Nature {
        match &self.0 {
            Screen::Links(links) => links.nature(),
            Screen::Record(_) => Nature::STILL,
            Screen::Radio(radio) => radio.nature(),
            Screen::InUse(in_use) => in_use.nature(),
            Screen::Forget(forget) => forget.nature(),
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match &self.0 {
            Screen::Links(links) => links.show(to, sight.settings),
            Screen::Record(record) => record.show(to, sight.language()),
            Screen::Radio(radio) => radio.show(to, sight.language()),
            Screen::InUse(in_use) => in_use.show(to, sight.language()),
            Screen::Forget(forget) => forget.show(to, sight.language()),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        // What came up with a key goes with it.
        if !is_ok && !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) {
            return Change::Stay.into();
        }
        let next = match &mut self.0 {
            Screen::Links(links) => links.touch(touch, is_ok, is_back, around.change_device()),
            Screen::Record(record) => record.touch(touch, is_ok, is_back),
            Screen::Radio(radio) => radio.touch(touch, is_back),
            Screen::InUse(in_use) => in_use.touch(touch, is_ok, is_back),
            Screen::Forget(_) if is_back => Next::Leaves,
            Screen::Forget(_) => Next::Here(Change::Stay),
        };
        self.follow(next)
    }

    fn end(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        if matches!(self.0, Screen::Forget(_)) { Step::Leave } else { Change::Stay.into() }
    }

    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match &mut self.0 {
            Screen::Links(links) => {
                let next = links.stop();
                self.follow(next)
            }
            Screen::InUse(_) | Screen::Forget(_) | Screen::Radio(_) => Step::Leave,
            // Whoever looks for the rows gave up before all of them were there.
            Screen::Record(record) => {
                let next = record.leave();
                self.follow(next)
            }
        }
    }

    fn work(&self) -> Option<Work> {
        match &self.0 {
            Screen::Links(links) => links.work(),
            Screen::Record(record) => record.work(),
            Screen::Radio(radio) => radio.work(),
            Screen::InUse(in_use) => in_use.work(),
            Screen::Forget(forget) => forget.work(),
        }
    }

    fn begins(&mut self, work: &Work) {
        match (&mut self.0, work) {
            (Screen::Links(links), work) => links.begins(work),
            (Screen::Record(record), Work::Record { first, .. }) => record.begins(*first),
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        let next = match (&mut self.0, work, told) {
            (Screen::Links(links), _, Told::Found(found)) => {
                links.heard(found);
                Next::Here(Change::Stay)
            }
            (Screen::Links(links), _, Told::Over(ending)) => Next::Here(links.over(ending)),
            (Screen::Record(record), _, Told::Found(found)) => Next::Here(record.heard(found)),
            (Screen::Radio(radio), _, Told::Found(Found::Stack(stack))) => Next::Here(radio.heard(stack)),
            (Screen::InUse(in_use), _, Told::Over(ending)) => in_use.over(ending),
            (Screen::Forget(forget), _, Told::Over(ending)) => forget.over(ending),
            _ => Next::Here(Change::Stay),
        };
        self.follow(next)
    }

    fn returned(&mut self, _: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        Change::Returned.into()
    }

    fn fold(&self) -> Option<Spot> {
        match &self.0 {
            Screen::Links(links) => links.fold(),
            Screen::Record(record) => {
                record.of().map(|name| Spot::new("connection.record").about(Line::of(name.as_str())))
            }
            Screen::Radio(_) => Some(Spot::new("connection.radio")),
            Screen::InUse(_) | Screen::Forget(_) => None,
        }
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn ask(request: &Request<'_>, _: &mut Around<'_, '_, NoOptions>) -> Result<Self, ProblemCode> {
        match request {
            Request::ConnectionForget(request) => Ok(Self(Screen::Forget(Forget::new(request)?))),
            _ => Err(ProblemCode::Unsupported),
        }
    }

    fn found(&self) -> JobFound<'_> {
        if let Screen::Forget(forget) = &self.0 { forget.found() } else { JobFound::Unknown }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        Links::scenes(&mut |words, links| give(words, Self(Screen::Links(links))));
        Record::scenes(&mut |words, record| give(words, Self(Screen::Record(record))));
        Radio::scenes(&mut |words, radio| give(words, Self(Screen::Radio(radio))));
        InUse::scenes(&mut |words, in_use| give(words, Self(Screen::InUse(in_use))));
        Forget::scenes(&mut |words, forget| give(words, Self(Screen::Forget(forget))));
    }
}

/// When the made-up things of the pictures were: this one, counted from the last one.
fn scene_time(at: u16) -> When {
    use oxiflipper_storage::Stamp;
    let now = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 32, second: 0 };
    let seen = match at {
        0 => now,
        1 => Stamp { hour: 9, minute: 5, ..now },
        2 => Stamp { day: 24, ..now },
        3 => Stamp { day: 3, ..now },
        _ => Stamp { year: 2025, month: 2, ..now },
    };
    When::new(seen, now)
}
