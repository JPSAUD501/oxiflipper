// SPDX-License-Identifier: GPL-3.0-only

//! The parts that the code of the area is in, one of which is loaded at a time. The area itself stays where it is, so the
//! next part goes on with all that the one before knew.

use core::marker::PhantomData;

use oxiflipper_design::{Key, Line, Signal, Text, Touch};
use oxiflipper_protocol::oxi::{
    InfraredLibrariesResult, InfraredSaveResult, InfraredSendResult, InfraredSignals, InfraredTryResult, JobFound,
    Operation, ProblemCode, Request, SignalSendResult,
};
use oxiflipper_ui::{
    Answer, Around, At, Change, Door, End, Ending, Language, Nature, NewNames, Of, Returned, Says, Shown, Sight, Spot,
    Step, To as Opens, Told, Wrong, words::common,
};

use crate::{
    Found, Infrared, Options, Reason, Work,
    agent::Agent,
    button::Kind,
    editing::Editing,
    keys::{Keys, Learned, Mark, Names},
    learning::Learning,
    remote::Remote,
    saving::{Collecting, Saving},
    screen::{Asked, Goal, Heading, Naming, Pressed, Screen, Sent, Source, Write},
    universal::Universal,
    words,
    work::How,
};

/// What only one part has: its scenes, and what leads into them from outside. What it says nothing of is one of the few
/// screens that every part has, such as the one that says what went wrong.
pub(crate) trait Scenes {
    const PART: u8;

    /// Nothing in the area is another than its [`Default`] yet, but what the options say.
    fn open(area: &mut Infrared, at: At<'_>, options: &Options) -> Option<()>;
    fn ask(area: &mut Infrared, request: &Request<'_>) -> Result<(), Wrong>;
    fn see(area: &Infrared, to: &mut Shown<'_>, sight: &Sight<'_, Options>);
    /// A key that is neither OK nor Back.
    fn arrow(area: &mut Infrared, touch: Touch, around: &mut Around<'_, '_, Options>) -> Step;
    fn ok(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step;

    /// OK was held, where that is a key of its own.
    fn held(area: &mut Infrared, around: &mut Around<'_, '_, Options>) -> Step {
        Self::ok(area, around)
    }

    /// What a key does on the keyboard. A part without one says nothing here, and has none of its code.
    fn types(_: &mut Infrared, _: Touch, _: bool, _: &Around<'_, '_, Options>) -> Option<Step> {
        None
    }

    fn wants(area: &Infrared) -> Option<Work>;
    fn finds(area: &mut Infrared, found: Found, language: Language) -> Step;
}

/// The door of a part.
pub(crate) struct Part<S>(PhantomData<S>);

pub(crate) const COUNT: u8 = 7;

pub(crate) const fn door(part: u8) -> &'static dyn Door<Infrared> {
    match part {
        Learning::PART => &Part::<Learning>(PhantomData),
        Universal::PART => &Part::<Universal>(PhantomData),
        Editing::PART => &Part::<Editing>(PhantomData),
        Saving::PART => &Part::<Saving>(PhantomData),
        Agent::PART => &Part::<Agent>(PhantomData),
        Collecting::PART => &Part::<Collecting>(PhantomData),
        _ => &Part::<Remote>(PhantomData),
    }
}

impl Goal {
    const fn part(self) -> Option<u8> {
        Some(match self {
            Self::Leave => return None,
            Self::Root(_) | Self::Options(_) | Self::Remote | Self::Rest | Self::Keys(_) => Remote::PART,
            Self::Kinds | Self::Learn => Learning::PART,
            Self::Learned => Saving::PART,
            Self::Universal(_) | Self::Library(_) | Self::Tried { .. } => Universal::PART,
            Self::Details | Self::Edit(_) | Self::EditKeys(_) | Self::Order(_) | Self::Key(_) => Editing::PART,
        })
    }
}

impl Infrared {
    /// The part of the screen that is on.
    pub(crate) const fn part_of_screen(&self) -> u8 {
        match &self.screen {
            Screen::Root { .. }
            | Screen::Options { .. }
            | Screen::Pad { .. }
            | Screen::Keys { .. }
            | Screen::Climate { .. }
            | Screen::Sending { .. }
            | Screen::Sent { .. } => Remote::PART,
            Screen::Kinds { .. } | Screen::SetIt | Screen::Learn { .. } => Learning::PART,
            // A program gets its answer from the part that heard it. It is for the person from the first key on.
            Screen::Learned { .. } if self.gave.operation.is_some() => self.on,
            Screen::Names { source: Source::Library { .. }, .. }
            | Screen::SavedSome
            | Screen::Writing(Write::New(Source::Library { .. }), _) => Collecting::PART,
            Screen::Learned { .. }
            | Screen::Names { source: Source::Learned, .. }
            | Screen::Writing(Write::New(Source::Learned) | Write::Learned, _) => Saving::PART,
            Screen::Universal { .. }
            | Screen::Library { .. }
            | Screen::Trying { .. }
            | Screen::NoneWorked { .. }
            | Screen::Tried { .. }
            | Screen::Asked(Asked::Libraries { .. }) => Universal::PART,
            Screen::TooLong { .. }
            | Screen::Details { .. }
            | Screen::Edit { .. }
            | Screen::EditKeys { .. }
            | Screen::Order { .. }
            | Screen::Key { .. }
            | Screen::Carrier { .. }
            | Screen::KeyDetails { .. }
            | Screen::DeleteKey { .. } => Editing::PART,
            Screen::Asked(Asked::List { .. } | Asked::Edit(_)) => Agent::PART,
            Screen::Naming { what, .. } | Screen::Typing { what, .. } => match what {
                Naming::New(_) => Learning::PART,
                Naming::Key(_) => Editing::PART,
                Naming::Remote(Source::Learned) => Saving::PART,
                Naming::Remote(Source::Library { .. }) => Collecting::PART,
            },
            Screen::Writing(
                Write::Rename { .. } | Write::Delete { .. } | Write::Move { .. } | Write::Carrier { .. },
                _,
            ) => Editing::PART,
            // What is read is for the screen that comes after it.
            Screen::Opening { then } => match then.part() {
                Some(part) => part,
                None => self.on,
            },
            // How it went is said by the part that did it, so nothing is loaded for that.
            Screen::Done { .. } | Screen::Problem { .. } | Screen::Why { .. } => self.on,
        }
    }

    /// What more than one part finds.
    pub(crate) fn finds_any(&mut self, found: Found) -> Step {
        match (found, &mut self.screen, &mut self.keys) {
            (Found::Key { name, place, state }, Screen::Opening { .. }, Keys::Saved(names)) => {
                names.push(name.as_str(), Mark::Signal { place, state });
            }
            // The file decides what it is, and another part reads those.
            (Found::Library, Screen::Opening { then }, _) => {
                *then = Goal::Library(0);
                return Change::Progress.into();
            }
            (Found::Module(is_there), ..) => self.has_module = Some(is_there),
            (Found::HeldBy(name), ..) => self.held_by = name,
            (Found::Row(row), ..) => self.gave.add(row.as_str()),
            (Found::More(number), ..) => self.gave.number = number,
            (Found::Revision(revision), ..) => self.gave.revision = revision,
            (Found::Added { name, position }, ..) => {
                (self.gave.text, self.gave.number) = (Text::of(name.as_str()), position);
            }
            _ => {}
        }
        Change::Stay.into()
    }
}

impl<S: Scenes> Part<S> {
    /// Whatever comes next is said by this part, when it is of no other one.
    const fn is_on(area: &mut Infrared) {
        area.on = S::PART;
    }
}

impl<S: Scenes> Door<Infrared> for Part<S> {
    fn open(&self, area: &mut Infrared, to: Opens<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let at = match to {
            Opens::Screen(at) => at,
            Opens::File(path) => At { about: path, ..At::START },
            // A remote has many buttons, so none is meant.
            Opens::Use(_) | Opens::Errand(_) => return None,
        };
        Self::is_on(area);
        area.goes_by(around.options);
        S::open(area, at, around.options)
    }

    fn ask(
        &self,
        area: &mut Infrared,
        request: &Request<'_>,
        around: &mut Around<'_, '_, Options>,
    ) -> Result<(), ProblemCode> {
        Self::is_on(area);
        area.goes_by(around.options);
        area.gave.operation = request.operation_for::<Of<Infrared>>();
        S::ask(area, request).map_err(|wrong| around.refuses(wrong))
    }

    fn nature(&self, area: &Infrared) -> Nature {
        let says = match &area.screen {
            Screen::Sending { .. } | Screen::Trying { .. } => Says::Signal(Signal::Sending),
            _ if area.is_sending() => Says::SendingWhileHeld,
            Screen::Learn { .. } => Says::Signal(Signal::Working),
            Screen::Learned { .. } | Screen::Sent { is_stopped: false } | Screen::Done { .. } | Screen::SavedSome => {
                Says::Signal(Signal::Done)
            }
            Screen::NoneWorked { .. } => Says::Signal(Signal::Attention),
            Screen::Problem { .. } if area.is_library_missing() => Says::Signal(Signal::Attention),
            Screen::Problem { .. } => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match &area.screen {
            Screen::Pad { pressed: Some(Pressed { is_held: false, .. }), .. }
            | Screen::Climate { pressed: Some(_), .. } => Some(End::Mark(200)),
            Screen::Keys { sent: Sent::Done, .. } => Some(End::Mark(600)),
            Screen::Learn { wrong: Some(_), .. } => Some(End::Mark(2000)),
            Screen::Sent { is_stopped: false } | Screen::Done { .. } => Some(End::Screen(1000)),
            // It has a number to read.
            Screen::Sent { is_stopped: true } => Some(End::Screen(3000)),
            _ => None,
        };
        let is_awaited = matches!(
            area.screen,
            Screen::Sending { .. } | Screen::Trying { .. } | Screen::Writing(..) | Screen::Asked(_)
        );
        Nature { says, end, is_awaited, ..Nature::STILL }
    }

    fn show(&self, area: &Infrared, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        S::see(area, to, sight);
    }

    fn touch(&self, area: &mut Infrared, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        Self::is_on(area);
        area.names = NewNames::of(around.settings());
        area.gave.operation = None;
        let was_sending = area.is_sending();
        let step = if let Some(step) = S::types(area, touch, is_ok, around) {
            step
        } else if touch == Touch::Press(Key::Back) {
            area.back()
        } else if is_ok && touch == Touch::Hold(Key::Ok) {
            S::held(area, around)
        } else if is_ok {
            S::ok(area, around)
        } else {
            match touch {
                Touch::Release(Key::Ok) => area.let_go(),
                Touch::Press(_) | Touch::Repeat(_) => S::arrow(area, touch, around),
                // What came up with a key goes with it.
                _ => Change::Stay.into(),
            }
        };
        // What goes out does so to its end as it began, also when a program changes the options meanwhile.
        if !was_sending || !area.is_sending() {
            area.goes_by(around.options);
        }
        step
    }

    fn end(&self, area: &mut Infrared, _: &mut Around<'_, '_, Options>) -> Step {
        Self::is_on(area);
        match &mut area.screen {
            Screen::Pad { pressed, .. } => *pressed = None,
            Screen::Climate { pressed, .. } => *pressed = None,
            Screen::Learn { wrong, .. } => *wrong = None,
            Screen::Keys { sent, .. } => *sent = Sent::Nothing,
            Screen::Sent { .. } | Screen::Done { then: Goal::Leave, .. } => return Step::Leave,
            Screen::Done { then, .. } => {
                let then = *then;
                return area.reopen(then);
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn stop(&self, area: &mut Infrared, _: &mut Around<'_, '_, Options>) -> Step {
        Self::is_on(area);
        match &mut area.screen {
            Screen::Pad { pressed: pressed @ Some(_), .. } => *pressed = None,
            Screen::Climate { pressed: pressed @ Some(_), .. } => *pressed = None,
            Screen::Keys { sent: sent @ Sent::Now, .. } => *sent = Sent::Nothing,
            Screen::Key { is_sending: is_sending @ true, .. } | Screen::Tried { is_sending: is_sending @ true, .. } => {
                *is_sending = false;
            }
            Screen::Learn { sent: sent @ Sent::Now, .. } => *sent = Sent::Nothing,
            Screen::Root { waits: None, .. } => area.nothing_waits(),
            Screen::Naming { is_looked_up: is_looked_up @ false, .. } => *is_looked_up = true,
            Screen::Options { is_looking: is_looking @ true, .. } => *is_looking = false,
            Screen::Learn { .. } if area.keys.count() > 0 => {
                area.screen = Screen::Learned { selected: 0 };
                return Change::Opened.into();
            }
            Screen::Sending { how, .. } => {
                // It is the only end that a held one has.
                let is_stopped = *how != How::Held || area.gave.number == 0;
                area.screen = Screen::Sent { is_stopped };
                return Change::Opened.into();
            }
            _ => return area.cut_short(),
        }
        Change::Returned.into()
    }

    /// What was on its way when it was stopped still went out.
    fn stopped(&self, area: &mut Infrared, work: &Work, done: u32, _: &mut Around<'_, '_, Options>) -> Step {
        if !matches!(work, Work::Send { .. } | Work::Try { .. }) || area.gave.number == done {
            return Change::Stay.into();
        }
        area.gave.number = done;
        if let Screen::Sent { .. } = area.screen { Change::Progress } else { Change::Stay }.into()
    }

    fn work(&self, area: &Infrared) -> Option<Work> {
        S::wants(area)
    }

    fn begins(&self, area: &mut Infrared, work: &Work) {
        area.trouble = None;
        match (work, &mut area.screen) {
            (Work::Open { .. }, _) => area.keys = Keys::Saved(Names::default()),
            (Work::Draft { .. }, _) => area.keys = Keys::Learned(Learned::new(Kind::Any)),
            (Work::Names { .. }, Screen::Names { made, taken, .. }) => (*made, *taken) = (Line::default(), 0),
            // What was learned before stays, and so does the remote that sends.
            _ => {}
        }
    }

    fn heard(&self, area: &mut Infrared, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        Self::is_on(area);
        match told {
            Told::Found(Found::Trouble(trouble)) => {
                area.trouble = Some(trouble);
                Change::Stay.into()
            }
            Told::Found(found) => {
                match &found {
                    Found::Free(name) => around.is_free(name.as_str()),
                    Found::HeldBy(who) => around.is_held_by(who.as_str()),
                    _ => {}
                }
                S::finds(area, found, around.settings().language)
            }
            Told::Progress { done, .. } => {
                area.gave.number = done;
                if let Screen::Trying { sent, .. } = &mut area.screen {
                    *sent = done;
                    return Change::Progress.into();
                }
                Change::Stay.into()
            }
            Told::Over(Ending::Done) => area.over(),
            Told::Over(Ending::Failed(code)) => area.fail(work, code),
            Told::Over(Ending::Stopped) => Change::Stay.into(),
        }
    }

    fn returned(&self, area: &mut Infrared, with: Returned<'_>, around: &mut Around<'_, '_, Options>) -> Step {
        Self::is_on(area);
        area.goes_by(around.options);
        match (with, &area.screen) {
            // Another area came over it, and with that its work was over. Nobody allowed it to begin again.
            (
                Returned::Left,
                Screen::Writing(..) | Screen::Trying { .. } | Screen::Sending { .. } | Screen::Asked(_),
            ) => area.cut_short(),
            (Returned::Left, _) => Change::Returned.into(),
            // It was renamed, or is in another folder.
            (Returned::Answer(Answer::Path(path)), Screen::Edit { selected }) => {
                let then = Goal::Edit(*selected);
                area.path = path.clone();
                area.reopen(then)
            }
            (Returned::Answer(Answer::Path(path)), screen) => {
                let (from, then) = match screen {
                    Screen::Universal { selected } => (Goal::Universal(*selected), Goal::Library(0)),
                    _ => (Goal::Root(0), Goal::Remote),
                };
                (area.path, area.from) = (path.clone(), from);
                area.reopen(then)
            }
            (Returned::Answer(Answer::Trashed(_) | Answer::Deleted), _) => {
                let from = area.from;
                area.go(from)
            }
            (Returned::Answer(Answer::Yes | Answer::Folder(_) | Answer::Picked(_) | Answer::NotDone(_)), _) => {
                Change::Returned.into()
            }
            (Returned::NotOpened(code), screen) => {
                let (heading, before) = match screen {
                    Screen::Edit { selected } => (words::NOTHING_CHANGED, Goal::Edit(*selected)),
                    Screen::Universal { selected } => (words::DOES_NOT_OPEN, Goal::Universal(*selected)),
                    Screen::Options { selected, .. } => (words::DOES_NOT_OPEN, Goal::Options(*selected)),
                    Screen::Problem { before, .. } => (words::DOES_NOT_OPEN, *before),
                    _ => (words::DOES_NOT_OPEN, Goal::Root(0)),
                };
                let heading = if code == ProblemCode::TooManyOpen { common::TOO_MANY } else { heading };
                let trouble = Reason::Unsaid.into();
                area.screen = Screen::Problem { heading: Heading::Words(heading.into()), trouble, before, again: None };
                Change::Opened.into()
            }
        }
    }

    fn fold(&self, area: &Infrared) -> Option<Spot> {
        let spot = Spot::new("infrared");
        match (&area.screen, &area.keys) {
            (Screen::Root { selected, .. }, _) => Some(spot.on_row(*selected)),
            (Screen::Universal { selected }, _) if !area.is_rooted => {
                Some(Spot::new("infrared.universal").on_row(*selected))
            }
            (Screen::Options { .. }, _) if !area.is_rooted => Some(Spot::new("infrared.options")),
            // What was learned is nowhere else.
            (
                Screen::Pad { .. } | Screen::Keys { .. } | Screen::Climate { .. } | Screen::Opening { .. },
                Keys::Saved(_),
            ) if area.from == Goal::Leave => Some(spot.about(area.path.clone())),
            _ => None,
        }
    }

    fn is_unsaved(&self, area: &Infrared) -> bool {
        match &area.screen {
            Screen::Typing { .. } => true,
            // It is saved, or it waits on the card.
            Screen::Root { .. }
            | Screen::Kinds { .. }
            | Screen::SetIt
            | Screen::Universal { .. }
            | Screen::Options { .. }
            | Screen::Opening { .. }
            | Screen::Done { .. } => false,
            _ => matches!(area.keys, Keys::Learned(_)) && area.keys.count() > 0,
        }
    }

    fn found<'a>(&self, area: &'a Infrared) -> JobFound<'a> {
        let (text, number) = (area.gave.text.as_str(), area.gave.number);
        let signals = InfraredSignals { rows: text, next: number, revision: area.gave.revision };
        match area.gave.operation {
            Some(Operation::SignalSend) => JobFound::SignalSend(SignalSendResult { sent: number }),
            Some(Operation::InfraredFacts) => JobFound::InfraredFacts(signals),
            Some(Operation::InfraredSend) => JobFound::InfraredSend(InfraredSendResult { sent: number }),
            Some(Operation::InfraredTry) => JobFound::InfraredTry(InfraredTryResult { last: number }),
            Some(Operation::InfraredListen) => JobFound::InfraredListen(InfraredSignals { next: 0, ..signals }),
            Some(Operation::InfraredSave) => {
                JobFound::InfraredSave(InfraredSaveResult { button: text, position: number })
            }
            Some(Operation::InfraredEdit) => JobFound::InfraredEdit(signals),
            Some(Operation::InfraredLibraries) => {
                JobFound::InfraredLibraries(InfraredLibrariesResult { rows: text, next: number })
            }
            _ => JobFound::Unknown,
        }
    }
}
