// SPDX-License-Identifier: GPL-3.0-only

//! The part that listens: from what a remote is for, through each of its buttons and their names, until the person has all
//! of them.

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, Message, Name, Picture, Row, Signal, Touch, View, leap, step, within,
};
use oxiflipper_protocol::oxi::{InfraredListenHearAs, Operation, ProblemCode, Request};
use oxiflipper_ui::{Around, At, Change, Choice as _, Language, Shown, Step, Words, Wrong, words::common};

use crate::{
    Found, HearAs, Infrared, Options,
    act::{Offer, beside},
    ask::Result,
    button::{Button, Kind},
    keys::{Called, Keys, Learned, Purpose, Slot},
    part::Scenes,
    screen::{Goal, Naming, Screen, Sent},
    show::{Give, See, choice, list, reader, see_typing},
    words,
    work::{How, What, Work},
};

pub(crate) struct Learning;

impl Scenes for Learning {
    const PART: u8 = 1;

    fn open(area: &mut Infrared, at: At<'_>, options: &Options) -> Option<()> {
        area.screen = match at.entry {
            "learn" => {
                area.keys = Keys::Learned(Learned::new(options.kind));
                Infrared::listen(0)
            }
            "learn.kind" => Infrared::kinds(options.kind),
            _ => return None,
        };
        Some(())
    }

    fn ask(area: &mut Infrared, request: &Request<'_>) -> Result<()> {
        let Request::InfraredListen(asked) = request else { return Err(ProblemCode::Unsupported.into()) };
        let hear_as = match asked.hear_as {
            InfraredListenHearAs::Chosen => area.hear_as,
            InfraredListenHearAs::Automatic => HearAs::Automatic,
            InfraredListenHearAs::Known => HearAs::Known,
            InfraredListenHearAs::Raw => HearAs::Raw,
        };
        let most = u8::try_from(asked.count.max(1)).ok().filter(|most| usize::from(*most) <= Learned::EXTRA);
        (area.hear_as, area.most) = (hear_as, Some(most.ok_or(Wrong::value("count"))?));
        area.is_asked("", Infrared::listen(0))
    }

    fn see(area: &Infrared, to: &mut Shown<'_>, sight: &See<'_>) {
        match &area.screen {
            Screen::Kinds { selected } => see_kinds(*selected, to, sight),
            Screen::SetIt => {
                // The one that most rooms are at, which is what the first signals that it asks for are called.
                let heading = words::with(words::SET_IT, reader(sight).degrees(23), sight.language());
                let invite = Message {
                    picture: Picture::Receiving(Icon::Air),
                    heading: heading.as_str(),
                    body: sight.say(words::ON_OTHER_REMOTE),
                    progress: None,
                };
                let action = Some(Action::press(sight.say(words::START)));
                let title = sight.say(Kind::Air.words());
                to.view("learn.air", &View { action, ..View::new(title, Content::Invite(invite)) });
            }
            Screen::Learn { selected, wrong, .. } => {
                if let Keys::Learned(learned) = &area.keys {
                    see_learn(learned, *selected, wrong.as_ref(), to, sight);
                }
            }
            Screen::Naming { what, selected, .. } => area.see_naming(*what, *selected, to, sight),
            Screen::Typing { what, keyboard } => see_typing(*what, keyboard, to, sight),
            Screen::Learned { selected } => area.see_learned(*selected, to, sight),
            _ => area.see_any(to, sight),
        }
    }

    fn arrow(area: &mut Infrared, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step {
        let sideways = match touch {
            Touch::Press(key @ (Key::Left | Key::Right)) => Some(key),
            _ => None,
        };
        let rows = match (&area.screen, &area.keys) {
            (Screen::Learn { .. }, Keys::Learned(learned)) => learned.rows() + 1,
            (Screen::Naming { what, .. }, _) => area.offer_count(*what),
            _ => 0,
        };
        match &mut area.screen {
            Screen::Kinds { selected } => *selected = step(*selected, Kind::ALL.len(), touch),
            Screen::Learn { selected, sent, wrong } => {
                if let (true, Some(key)) = (*selected + 1 == rows, sideways) {
                    around.options.hear_as = beside(around.options.hear_as, key);
                } else {
                    (*selected, *sent, *wrong) = (leap(*selected, rows, touch), Sent::Nothing, None);
                }
            }
            Screen::Naming { selected, .. } => *selected = leap(*selected, rows, touch),
            Screen::Learned { selected } => *selected = step(*selected, 3, touch),
            _ => return area.arrow_any(touch),
        }
        Change::Moved.into()
    }

    fn ok(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step {
        match &mut area.screen {
            Screen::Kinds { selected } => {
                let kind = Kind::ALL[within(*selected, Kind::ALL.len())];
                around.options.kind = kind;
                area.from = Goal::Kinds;
                area.learn(Learned::new(kind));
                area.opened(if kind == Kind::Air { Screen::SetIt } else { Infrared::listen(0) })
            }
            Screen::SetIt => area.opened(Infrared::listen(0)),
            Screen::Learn { selected, sent, .. } => {
                let Keys::Learned(learned) = &area.keys else { return Change::Stay.into() };
                if *selected == learned.rows() {
                    around.options.hear_as = beside(around.options.hear_as, Key::Right);
                } else {
                    *sent = Sent::Now;
                }
                Change::Moved.into()
            }
            Screen::Naming { what: Naming::New(at), selected, .. } => {
                let (at, selected) = (*at, *selected);
                area.call(at, selected, around.settings().language)
            }
            Screen::Learned { .. } => area.ok_learned(),
            _ => area.ok_any(),
        }
    }

    fn types(area: &mut Infrared, touch: Touch, is_ok: bool, around: &Around<'_, '_, Options>) -> Option<Step> {
        area.type_in(touch, is_ok, around, Infrared::typed)
    }

    fn wants(area: &Infrared) -> Option<Work> {
        let Keys::Learned(learned) = &area.keys else { return None };
        match &area.screen {
            Screen::Learn { selected, sent: Sent::Now, .. } => {
                Some(area.sends(What::Learned(learned.heard(learned.slot(*selected))?), How::Held))
            }
            Screen::Learn { .. } => {
                let (hear_as, session, most) = (area.hear_as, area.session, area.most);
                // Of what a program asks for nobody lost anything, and another signal for one button is over with the
                // first one.
                let is_kept =
                    most.is_none() && learned.count() > 0 && !matches!(learned.purpose(), Purpose::Replace(_));
                let is_added = is_kept && learned.purpose() == Purpose::Add;
                let path = if is_added { area.path.clone() } else { Line::default() };
                let learned = is_kept.then(|| learned.clone());
                Some(Work::Learn { hear_as, session, most, learned, path, language: area.names.language() })
            }
            Screen::Naming { what, is_looked_up: false, .. } => {
                area.unnamed(*what).map(|(kind, message)| Work::Name { kind, message })
            }
            _ => None,
        }
    }

    fn finds(area: &mut Infrared, found: Found, language: Language) -> Step {
        match (found, &mut area.screen, &mut area.keys) {
            (Found::Name(name), ..) => area.was_found(&name),
            (Found::Heard(heard), Screen::Learn { selected, .. }, Keys::Learned(learned)) => {
                // On the row of a setting it is for whatever is missing.
                let row = if *selected < learned.rows() { *selected } else { learned.next() };
                let Some(slot) = learned.hear(row, heard) else { return Change::Stay.into() };
                if area.gave.operation == Some(Operation::InfraredListen) {
                    area.gave.add(learned.row(slot, heard).as_str());
                }
                area.was_heard(slot, language)
            }
            (found, Screen::Learn { wrong, .. }, _) => {
                let words = match found {
                    Found::TooLong => words::QUICK_TAP,
                    Found::Missed => words::MISSED,
                    Found::Unknown => words::UNKNOWN_SIGNAL,
                    Found::Full => words::NEEDS_CARD,
                    _ => return Change::Stay.into(),
                };
                *wrong = Some(words.into());
                Change::Heard(Signal::Failed).into()
            }
            (found, ..) => area.finds_any(found),
        }
    }
}

impl Infrared {
    /// Something was heard on this row, so the next one waits.
    pub fn was_heard(&mut self, slot: Slot, language: Language) -> Step {
        let Keys::Learned(learned) = &mut self.keys else { return Change::Stay.into() };
        match (learned.purpose(), slot) {
            (Purpose::Replace(_), _) => self.opened(Screen::Learned { selected: 0 }),
            // A program has no name for it yet, and wants to hear the others.
            (_, Slot::More(at)) if learned.has_no_name(at) && self.most.is_none() => {
                learned.number(at, language);
                let naming = self.naming(Naming::New(at));
                self.opened(naming)
            }
            _ => {
                self.screen = Self::listen(learned.next());
                Change::Heard(Signal::Done).into()
            }
        }
    }

    /// A library has a name for the one that is new, so that is the first one. Whatever the person got to in the meantime
    /// stays selected.
    pub fn was_found(&mut self, name: &Line) -> Step {
        let Screen::Naming { what: what @ Naming::New(at), selected, .. } = self.screen else {
            return Change::Stay.into();
        };
        let before = self.offer(what, selected);
        if let Keys::Learned(learned) = &mut self.keys {
            learned.suggest(at, name.as_str());
        }
        let row = (0..self.offer_count(what)).find(|row| selected > 0 && self.offer(what, *row) == before);
        self.screen = Screen::Naming { what, selected: row.unwrap_or(0), is_looked_up: true };
        Change::Moved.into()
    }

    /// The person chose a name for a button that is new.
    fn call(&mut self, at: usize, row: usize, language: Language) -> Step {
        let what = Naming::New(at);
        let called = match self.offer(what, row) {
            Some(Offer::Button(button)) => Called::Button(button),
            Some(Offer::Climate(climate)) => Called::Climate(climate),
            Some(Offer::Type) => {
                // With the name that a library has for it, unless that is longer than one that can be typed.
                let Keys::Learned(learned) = &self.keys else { return Change::Stay.into() };
                let own = (!learned.has_no_name(at)).then(|| learned.name(Slot::More(at)));
                let keyboard = own.and_then(|own| Self::keyboard_for(&own)).unwrap_or_else(Self::no_name);
                return self.opened(Screen::Typing { what, keyboard });
            }
            // It has that name.
            Some(Offer::Own) => return self.go(Goal::Learn),
            Some(Offer::NoName) => {
                if let Keys::Learned(learned) = &mut self.keys {
                    learned.number(at, language);
                }
                return self.go(Goal::Learn);
            }
            None => return Change::Stay.into(),
        };
        if let Keys::Learned(learned) = &mut self.keys {
            learned.call(at, called);
        }
        self.go(Goal::Learn)
    }

    fn typed(&mut self, what: Naming, name: &Line) -> Step {
        let at = match what {
            Naming::New(at) => at,
            Naming::Remote(_) | Naming::Key(_) => return Change::Stay.into(),
        };
        let Keys::Learned(learned) = &self.keys else { return Change::Stay.into() };
        let free = learned.free(name.as_str(), at);
        if self.corrects(name, free.as_ref()) {
            return Change::Corrected.into();
        }
        let Keys::Learned(learned) = &mut self.keys else { return Change::Stay.into() };
        let called = learned.typed(name.as_str());
        called.into_iter().for_each(|called| learned.call(at, called));
        let selected = learned.next();
        let wrong = called.is_none().then(|| common::NOT_ALL.into());
        self.opened(Screen::Learn { selected, sent: Sent::Nothing, wrong })
    }
}

fn see_kinds(selected: usize, to: &mut Shown<'_>, sight: &See<'_>) {
    let row = |at: usize, show: Give<'_>| {
        let kind = Kind::ALL.get(at).copied().unwrap_or(Kind::Any);
        show(Row::new(sight.say(kind.words()), Action::press(sight.say(common::OPEN))).icon(kind.icon()));
    };
    let list = list(Kind::ALL.len(), selected, &row);
    to.view("learn.kind", &View::new(sight.say(words::LEARN_REMOTE), Content::List(list)));
}

fn see_learn(learned: &Learned, selected: usize, wrong: Option<&Words>, to: &mut Shown<'_>, sight: &See<'_>) {
    let send = Action::at_once(sight.say(common::SEND)).sends();
    let row = |at: usize, show: Give<'_>| {
        if at == learned.rows() {
            return show(choice(words::HEAR_AS, sight.options.hear_as, sight));
        }
        let slot = learned.slot(at);
        let is_again = matches!(learned.purpose(), Purpose::Replace(_));
        let name = learned.say(slot, reader(sight));
        show(match learned.heard(slot) {
            Some(_) => Row::new(Name(name.as_str()), send).detail(Detail::Chosen(true)),
            // The one that is there now, which may have any name.
            None if is_again => Row::fact(Name(name.as_str()), ""),
            None if learned.asks(slot).is_some() => Row::fact(name.as_str(), ""),
            None => Row::fact(sight.say(words::ONE_MORE), ""),
        });
    };
    let asks = learned.asks(learned.slot(selected));
    let title = match (wrong, learned.kind()) {
        (Some(wrong), _) => wrong.of(sight.language()),
        _ if learned.has_all() => sight.say(words::ALL_THERE),
        (None, Kind::Air) if asks == Some(Button::Off) => sight.say(words::TURN_IT_OFF),
        (None, Kind::Air) => sight.say(words::SET_AND_TURN_ON),
        (None, _) => sight.say(words::POINT),
    };
    let list = list(learned.rows() + 1, selected, &row);
    let back = Some(sight.say(common::STOP));
    to.view("learn", &View { back, ..View::new(title, Content::List(list)) });
}
