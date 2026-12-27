// SPDX-License-Identifier: GPL-3.0-only

//! Remotes of TVs and of everything else that listens to infrared light. A saved one is a pad under the keys of the
//! device, a new one is learned button by button without a question in between, and one that nobody has any more is found
//! by trying the signals of many.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{Icon, Line, Signal, Text, Touch, is_same_name};
use oxiflipper_protocol::oxi::{
    InfraredLibrariesResult, InfraredSaveResult, InfraredSendResult, InfraredSignals, InfraredTryResult, JobFound,
    Operation, ProblemCode, Request, SignalSendResult,
};
use oxiflipper_ui::{
    Answer, Area, Around, At, Both, Card, Change, Choice, End, Ending, Entry, Errand, Kinds, Language, Nature, Pick,
    Returned, Route, Says, Shown, Sight, Spot, Stays, Step, Title, To as Opens, Told, options, words::common,
};

mod act;
mod ask;
mod button;
mod held;
mod jobs;
mod keys;
mod light;
mod scenes;
mod screen;
mod show;
mod words;
mod work;

pub use button::{Button, Kind};
pub use held::{Hearing, Held};
pub use jobs::{Ports, run};
pub use keys::{Heard, Learned, State};
pub use light::{Light, Out};
pub use screen::Layer;
pub use work::{
    Edit, Found, Given, HearAs, How, Lengths, Looks, Piece, Reason, Through, To, Trouble, What, Which, Work,
};

use keys::{Keys, Mark, Names};
use screen::{Goal, Heading, LIBRARIES, Naming, Pressed, ROOT, Screen, Sent, Used};
use work::ROWS;

options! {
    pub struct Options on "infrared.options" {
        /// What the last remote that was learned is for.
        pub kind: Kind = Kind::Tv => words::KIND,
        /// Where the light goes out.
        pub send_from: SendFrom = SendFrom::Inside => words::SEND_FROM,
        /// Whether a module on pin 2 gets 5 V from pin 1 while it sends.
        pub power_module: bool = false => words::POWER_MODULE,
        pub hear_as: HearAs = HearAs::Automatic => words::HEAR_AS,
        /// The keys that were used last, which are those that a remote opens on when it has them.
        pub layer: Layer = Layer::First => words::OPENS_ON,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum SendFrom {
    Inside,
    Pin2,
    Automatic,
}

impl Choice for SendFrom {
    const ALL: &'static [Self] = &[Self::Inside, Self::Pin2, Self::Automatic];

    fn key(self) -> &'static str {
        match self {
            Self::Inside => "inside",
            Self::Pin2 => "pin_2",
            Self::Automatic => "automatic",
        }
    }

    fn words(self) -> Both {
        match self {
            Self::Inside => Both("Inside", "Interno"),
            Self::Pin2 => Both("Pin 2", "Pino 2"),
            Self::Automatic => Both("Automatic", "Automático"),
        }
    }
}

impl Options {
    const fn through(&self, takes_over: bool) -> Through {
        match self.send_from {
            SendFrom::Inside => Through::Inside,
            SendFrom::Pin2 => Through::Pin2 { is_powered: self.power_module, takes_over },
            SendFrom::Automatic => Through::Automatic,
        }
    }
}

#[derive(Stays)]
pub struct Infrared {
    screen: Screen,
    keys: Keys,
    /// Of the remote or the library. It is empty for a remote that is not saved.
    path: Line,
    /// Where Back goes from the remote.
    from: Goal,
    /// The person began on the first screen of the area.
    is_rooted: bool,
    through: Through,
    hear_as: HearAs,
    layer: Layer,
    used: Used,
    /// Another one for each remote that is learned.
    session: u8,
    /// How many different signals a program wants to hear.
    most: Option<u8>,
    /// What the work that goes on said before it fails.
    trouble: Option<Trouble>,
    /// Whether there was a module on pin 2 when something looked last.
    has_module: Option<bool>,
    /// What had pin 2, and whether the person said that it makes room.
    held_by: Line,
    takes_over: bool,
    gave: Gave,
}

/// What a program that asked for something gets.
#[derive(Default, Stays)]
struct Gave {
    /// What it asked for. There is none after somebody pressed a key, because what is on then is something else.
    operation: Option<Operation>,
    text: Text<ROWS>,
    /// How many went out, the last one that did, or where to go on.
    number: u32,
    revision: u32,
}

/// Where remotes are saved, here and in Momentum.
const FOLDER: &str = "/ext/infrared";
/// Where the libraries that come with the firmware are.
const ASSETS: &str = "/ext/infrared/assets/";
const REMOTE: &str = ".ir";

impl Default for Infrared {
    fn default() -> Self {
        Self::new(Self::listen(0), Keys::Learned(Learned::new(Kind::Any)))
    }
}

impl Infrared {
    fn new(screen: Screen, keys: Keys) -> Self {
        Self {
            screen,
            keys,
            path: Line::default(),
            from: Goal::Leave,
            is_rooted: false,
            through: Through::Inside,
            hear_as: HearAs::Automatic,
            layer: Layer::First,
            used: Used::default(),
            session: 0,
            most: None,
            trouble: None,
            has_module: None,
            held_by: Line::default(),
            takes_over: false,
            gave: Gave::default(),
        }
    }

    fn with(mut self, options: &Options) -> Self {
        self.goes_by(options);
        self
    }

    const fn goes_by(&mut self, options: &Options) {
        (self.through, self.hear_as, self.layer) = (options.through(self.takes_over), options.hear_as, options.layer);
    }

    fn is_sending(&self) -> bool {
        matches!(self.nature().says, Says::SendingWhileHeld | Says::Signal(Signal::Sending))
    }

    fn of(path: Line, then: Goal) -> Self {
        Self { path, ..Self::new(Screen::Opening { then }, Keys::Saved(Names::default())) }
    }
}

impl Area for Infrared {
    const CARD: Card = Card {
        name: "infrared",
        title: words::REMOTES,
        icon: Icon::Remote,
        is_in_menu: true,
        entries: &[
            Entry { name: "learn", words: words::LEARN_REMOTE },
            Entry { name: "learn.kind", words: words::KIND },
            Entry { name: "learned", words: words::WAITS },
            Entry { name: "universal", words: words::UNIVERSAL },
            Entry { name: "options", words: words::SETTINGS },
        ],
        files: &[REMOTE],
        operations: &[
            Operation::SignalSend,
            Operation::InfraredFacts,
            Operation::InfraredSend,
            Operation::InfraredTry,
            Operation::InfraredListen,
            Operation::InfraredSave,
            Operation::InfraredEdit,
            Operation::InfraredLibraries,
        ],
        guests: &[],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn open(&mut self, to: Opens<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let kind = around.options.kind;
        self.keys = Keys::Learned(Learned::new(kind));
        self.goes_by(around.options);
        self.screen = match to {
            Opens::Screen(At { entry: "", about: "", row }) => {
                let selected = row.unwrap_or(0).min(ROOT - 1);
                self.is_rooted = true;
                Screen::Root { selected, waits: None }
            }
            Opens::Screen(At { entry: "learn", .. }) => Self::listen(0),
            Opens::Screen(At { entry: "learn.kind", .. }) => Self::kinds(kind),
            Opens::Screen(At { entry: "learned", .. }) => Screen::Opening { then: Goal::Learned },
            Opens::Screen(At { entry: "universal", row, .. }) => {
                Screen::Universal { selected: row.unwrap_or(0).min(LIBRARIES.len()) }
            }
            Opens::Screen(At { entry: "options", .. }) => Screen::Options { selected: 0, is_looking: false },
            Opens::File(path) | Opens::Screen(At { entry: "", about: path, .. }) => {
                self.path = Line::whole(path)?;
                self.keys = Keys::Saved(Names::default());
                Screen::Opening { then: Goal::Remote }
            }
            // A remote has many buttons, so none is meant.
            Opens::Screen(_) | Opens::Use(_) | Opens::Errand(_) => return None,
        };
        Some(())
    }

    fn nature(&self) -> Nature {
        let says = match &self.screen {
            Screen::Learn { sent: Sent::Now, .. }
            | Screen::Keys { sent: Sent::Now, .. }
            | Screen::Key { is_sending: true, .. }
            | Screen::Tried { is_sending: true, .. }
            | Screen::Pad { pressed: Some(Pressed { is_held: true, .. }), .. } => Says::SendingWhileHeld,
            Screen::Learn { .. } => Says::Signal(Signal::Working),
            Screen::Learned { .. } | Screen::Sent { is_stopped: false } | Screen::Done { .. } => {
                Says::Signal(Signal::Done)
            }
            Screen::Sending { .. } | Screen::Trying { .. } => Says::Signal(Signal::Sending),
            Screen::NoneWorked { .. } => Says::Signal(Signal::Attention),
            Screen::Problem { .. } if self.is_library_missing() => Says::Signal(Signal::Attention),
            Screen::Problem { .. } => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let end = match &self.screen {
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
            self.screen,
            Screen::Sending { .. } | Screen::Trying { .. } | Screen::Writing(..) | Screen::Asked(_)
        );
        Nature { says, end, is_awaited, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        self.see(to, sight);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        self.gave.operation = None;
        let was_sending = self.is_sending();
        let step = self.act(touch, is_ok, around);
        // What goes out does so to its end as it began, also when a program changes the options meanwhile.
        if !was_sending || !self.is_sending() {
            self.goes_by(around.options);
        }
        step
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::Pad { pressed, .. } => *pressed = None,
            Screen::Climate { pressed, .. } => *pressed = None,
            Screen::Learn { wrong, .. } => *wrong = None,
            Screen::Keys { sent, .. } => *sent = Sent::Nothing,
            Screen::Sent { .. } | Screen::Done { then: Goal::Leave, .. } => return Step::Leave,
            Screen::Done { then, .. } => {
                let then = *then;
                return self.reopen(then);
            }
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::Pad { pressed: pressed @ Some(_), .. } => *pressed = None,
            Screen::Climate { pressed: pressed @ Some(_), .. } => *pressed = None,
            Screen::Keys { sent: sent @ Sent::Now, .. } => *sent = Sent::Nothing,
            Screen::Key { is_sending: is_sending @ true, .. } | Screen::Tried { is_sending: is_sending @ true, .. } => {
                *is_sending = false;
            }
            Screen::Learn { sent: sent @ Sent::Now, .. } => *sent = Sent::Nothing,
            Screen::Root { waits: waits @ None, .. } => *waits = Some(false),
            Screen::Naming { is_looked_up: is_looked_up @ false, .. } => *is_looked_up = true,
            Screen::Options { is_looking: is_looking @ true, .. } => *is_looking = false,
            Screen::Learn { .. } if self.keys.count() > 0 => {
                self.screen = Screen::Learned { selected: 0 };
                return Change::Opened.into();
            }
            Screen::Sending { how, .. } => {
                // It is the only end that a held one has.
                let is_stopped = *how != How::Held || self.gave.number == 0;
                self.screen = Screen::Sent { is_stopped };
                return Change::Opened.into();
            }
            _ => return self.cut_short(),
        }
        Change::Returned.into()
    }

    /// What was on its way when it was stopped still went out.
    fn stopped(&mut self, work: &Work, done: u32, _: &mut Around<'_, '_, Options>) -> Step {
        if !matches!(work, Work::Send { .. } | Work::Try { .. }) || self.gave.number == done {
            return Change::Stay.into();
        }
        self.gave.number = done;
        if let Screen::Sent { .. } = self.screen { Change::Progress } else { Change::Stay }.into()
    }

    fn work(&self) -> Option<Work> {
        self.wants()
    }

    fn begins(&mut self, work: &Work) {
        self.trouble = None;
        match (work, &mut self.screen) {
            (Work::Open { .. }, _) => self.keys = Keys::Saved(Names::default()),
            (Work::Draft { .. }, _) => self.keys = Keys::Learned(Learned::new(Kind::Any)),
            (Work::Remotes, Screen::Names { taken, .. }) => *taken = 0,
            // What was learned before stays, and so does the remote that sends.
            _ => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, Options>) -> Step {
        match told {
            Told::Found(Found::Trouble(trouble)) => {
                self.trouble = Some(trouble);
                Change::Stay.into()
            }
            Told::Found(found) => self.found_one(found, around.settings().language),
            Told::Progress { done, .. } => {
                self.gave.number = done;
                if let Screen::Trying { sent, .. } = &mut self.screen {
                    *sent = done;
                    return Change::Progress.into();
                }
                Change::Stay.into()
            }
            Told::Over(Ending::Done) => self.over(),
            Told::Over(Ending::Failed(code)) => self.fail(work, code),
            Told::Over(Ending::Stopped) => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, around: &mut Around<'_, '_, Options>) -> Step {
        self.goes_by(around.options);
        match (with, &self.screen) {
            // Another area came over it, and with that its work was over. Nobody allowed it to begin again.
            (
                Returned::Left,
                Screen::Writing(..) | Screen::Trying { .. } | Screen::Sending { .. } | Screen::Asked(_),
            ) => self.cut_short(),
            (Returned::Left, _) => Change::Returned.into(),
            // It was renamed, or is in another folder.
            (Returned::Answer(Answer::Path(path)), Screen::Edit { selected }) => {
                let then = Goal::Edit(*selected);
                self.path = path.clone();
                self.reopen(then)
            }
            (Returned::Answer(Answer::Path(path)), screen) => {
                let (from, then) = match screen {
                    Screen::Universal { selected } => (Goal::Universal(*selected), Goal::Library(0)),
                    _ => (Goal::Root(0), Goal::Remote),
                };
                (self.path, self.from) = (path.clone(), from);
                self.reopen(then)
            }
            (Returned::Answer(Answer::Trashed(_) | Answer::Deleted), _) => {
                let from = self.from;
                self.go(from)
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
                self.screen = Screen::Problem { heading: Heading::Words(heading.into()), trouble, before, again: None };
                Change::Opened.into()
            }
        }
    }

    fn fold(&self) -> Option<Spot> {
        let spot = Spot::new("infrared");
        match (&self.screen, &self.keys) {
            (Screen::Root { selected, .. }, _) => Some(spot.on_row(*selected)),
            (Screen::Universal { selected }, _) if !self.is_rooted => {
                Some(Spot::new("infrared.universal").on_row(*selected))
            }
            (Screen::Options { .. }, _) if !self.is_rooted => Some(Spot::new("infrared.options")),
            // What was learned is nowhere else.
            (
                Screen::Pad { .. } | Screen::Keys { .. } | Screen::Climate { .. } | Screen::Opening { .. },
                Keys::Saved(_),
            ) if self.from == Goal::Leave => Some(spot.about(self.path.clone())),
            _ => None,
        }
    }

    fn is_unsaved(&self) -> bool {
        match &self.screen {
            Screen::Typing { .. } => true,
            // It is saved, or it waits on the card.
            Screen::Root { .. }
            | Screen::Kinds { .. }
            | Screen::SetIt
            | Screen::Universal { .. }
            | Screen::Options { .. }
            | Screen::Opening { .. }
            | Screen::Done { .. } => false,
            _ => matches!(self.keys, Keys::Learned(_)) && self.keys.count() > 0,
        }
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
        *self = Self::asked(request, around.options)?;
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        let (text, number) = (self.gave.text.as_str(), self.gave.number);
        let signals = InfraredSignals { rows: text, next: number, revision: self.gave.revision };
        match self.gave.operation {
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

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        scenes::all(give);
    }
}

impl Infrared {
    /// The person picks a file of a remote on the card.
    /// It begins on this file, when there is one.
    fn pick(title: Both, last: Option<&Line>) -> Step {
        let files = Kinds::new(Self::CARD.files).unwrap_or_default();
        let folder = last.cloned().unwrap_or_else(|| Line::of(FOLDER));
        let pick =
            Pick { title: Title::Ours(title.into()), files, takes_folder: false, folder, without: Text::default() };
        Step::Go(Route::Errand(Errand::Pick(pick)))
    }

    /// One of the things that a work is there to find.
    fn found_one(&mut self, found: Found, language: Language) -> Step {
        match (found, &mut self.screen, &mut self.keys) {
            (Found::Key { name, place, state }, Screen::Opening { .. }, Keys::Saved(names)) => {
                names.push(name.as_str(), Mark::Signal { place, state });
            }
            (Found::Group { name, count }, Screen::Opening { .. }, keys) => {
                if let Keys::Saved(_) = keys {
                    *keys = Keys::Library(Names::default());
                }
                if let Keys::Library(names) = keys {
                    names.push(name.as_str(), Mark::Group(count));
                }
            }
            (Found::Waits, Screen::Root { waits, .. }, _) => {
                *waits = Some(true);
                return Change::Moved.into();
            }
            (Found::Module(is_there), ..) => self.has_module = Some(is_there),
            (Found::HeldBy(name), ..) => self.held_by = name,
            (Found::Kind(kind), Screen::Opening { .. }, Keys::Learned(learned)) => *learned = Learned::new(kind),
            (Found::For(path), Screen::Opening { .. }, Keys::Learned(learned)) => {
                learned.add();
                self.path = path;
            }
            (Found::Has(name), Screen::Opening { .. }, Keys::Learned(learned)) => learned.is_there(name.as_str()),
            (Found::Kept { name, heard }, Screen::Opening { .. }, Keys::Learned(learned)) => {
                learned.take(name.as_str(), heard);
            }
            (
                Found::Looks(new),
                Screen::Key { looks, .. } | Screen::KeyDetails { looks, .. } | Screen::DeleteKey { looks, .. },
                _,
            ) => {
                *looks = Some(new);
                return Change::Moved.into();
            }
            (Found::Name(name), ..) => return self.was_found(&name),
            (Found::Model(name), Screen::Trying { model, .. }, _) => {
                *model = name;
                return Change::Progress.into();
            }
            (Found::Row(row), ..) => self.gave.add(row.as_str()),
            (Found::More(number), ..) => self.gave.number = number,
            (Found::Revision(revision), ..) => self.gave.revision = revision,
            (Found::Added { name, position }, ..) => {
                (self.gave.text, self.gave.number) = (Text::of(name.as_str()), position);
            }
            (Found::Remote(name), Screen::Names { source, .. }, _) => {
                let source = *source;
                let offers = self.offers(source, language);
                let bit = offers.iter().position(|offer| is_same_name(offer.as_str(), name.as_str()));
                if let (Some(bit), Screen::Names { taken, .. }) = (bit, &mut self.screen) {
                    *taken |= 1 << bit;
                }
            }
            (Found::Free(name), Screen::Writing(screen::Write::New(source), _), _) => {
                let mut keyboard = Self::keyboard(name.as_str());
                keyboard.offer(name.as_str());
                self.screen = Screen::Typing { what: Naming::Remote(*source), keyboard };
                return Change::Opened.into();
            }
            (Found::Heard(heard), Screen::Learn { selected, .. }, Keys::Learned(learned)) => {
                // On the row of a setting it is for whatever is missing.
                let row = if *selected < learned.rows() { *selected } else { learned.next() };
                let Some(slot) = learned.hear(row, heard) else { return Change::Stay.into() };
                if self.gave.operation == Some(Operation::InfraredListen) {
                    self.gave.add(learned.row(slot, heard).as_str());
                }
                return self.was_heard(slot);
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
                return Change::Heard(Signal::Failed).into();
            }
            _ => {}
        }
        Change::Stay.into()
    }
}
