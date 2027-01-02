// SPDX-License-Identifier: GPL-3.0-only

//! A small device whose areas ask of each other all that the real ones will: a first screen with tabs, a list of things,
//! and one area that deletes, names and places for all of them.

use oxiflipper_design::{
    Action, Axis, Content, Frame, HOLD, Icon, Key, Line, List, Message, Name, Pad, Picture, Question, Row, Side,
    Signal, Text, Touch, View, step,
};
use oxiflipper_protocol::oxi::{Effect, JobFound, Operation, ProblemCode, Request, TagReadResult, TagReadTechnology};
use oxiflipper_ui::{
    Answer, Area, Around, Arrival, At, Beside, Both, Card, CardTrouble, Change, Door, End, Ending, Errand, ErrandKind,
    Guest, Kinds, Language, Lasting, Lead, Nature, Needs, NoOptions, NoWork, Order, Posed, Rank, Returned, Route, Says,
    Settings, Shell, Shown, Sight, Spot, Stays, Step, Target, Thing, To, Told, Wish, options, options::Number,
    words::common,
};

use oxiflipper_pretend::Small;

oxiflipper_ui::areas! {
    first front: Front = super::stand_in::front::Front;
    things: Things = super::stand_in::things::Things;
    keeper: Keeper = super::stand_in::keeper::Keeper;
    draft: Draft = super::stand_in::draft::Draft;
    script: Script = super::stand_in::script::Script;
    gate: Gate = super::stand_in::gate::Gate;
    dolphin: Dolphin = super::stand_in::dolphin::Dolphin;
    pointer: Pointer = super::stand_in::pointer::Pointer;
    radio: Radio = super::stand_in::radio::Radio;
    tape: Tape = super::stand_in::tape::Tape;
}

const fn card(name: &'static str) -> Card {
    Card {
        name,
        title: Both("Area", "Área"),
        icon: Icon::Folder,
        is_in_menu: true,
        entries: &[],
        files: &[],
        operations: &[],
        guests: &[],
    }
}

fn message(body: &str) -> Content<'_> {
    Content::Message(Message { picture: Picture::Icon(Icon::Folder), heading: "", body, progress: None })
}

/// Two places side by side, each with rows that lead somewhere.
pub mod front {
    use super::*;

    #[derive(Default, Stays)]
    pub struct Front {
        tab: usize,
        row: usize,
    }

    /// A press opens it, and a held OK sends it.
    const HELD: usize = 3;

    impl Area for Front {
        const CARD: Card = Card { is_in_menu: false, ..card("front") };
        type Options = NoOptions;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            matches!(to, To::Screen(_)).then(|| *self = Self::default())
        }

        /// What is on the right is for the person alone.
        fn nature(&self) -> Nature {
            Nature { is_only_for_person: self.tab == 1, keeps_notices: self.tab == 1, ..Nature::STILL }
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let last = ["Gate", "Radio"][self.tab];
                let row = Row::new(Name(["Cards", "Gates", "Remotes", last][at]), Action::press("Open"));
                show(if at == HELD && self.tab == 0 { row.held(Action::hold("Send").sends()) } else { row });
            };
            let list = List { count: 4, selected: self.row, row: &row, empty: None };
            to.view(["left", "right"][self.tab], &View::new("Front", Content::List(list)));
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match touch {
                _ if is_ok && (self.tab, self.row) == (1, HELD) => return Step::Go(Route::to("radio")),
                Touch::Hold(Key::Ok) if is_ok && self.row == HELD => {
                    return Step::Go(Route::Use(Line::of("/ext/subghz/Gate.sub")));
                }
                _ if is_ok => {
                    let folder =
                        Line::of(["/ext/nfc", "/ext/subghz", "/ext/infrared", "/ext/subghz/Gate.sub"][self.row]);
                    return Step::Go(Route::Spot(Spot::new("things").about(folder)));
                }
                Touch::Press(Key::Left | Key::Right) => (self.tab, self.row) = (1 - self.tab, 0),
                _ => self.row = step(self.row, 4, touch),
            }
            Change::Moved.into()
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::default());
        }
    }
}

/// A list of what is in a folder, and what can be done with each. It knows no other area.
pub mod things {
    use super::*;

    options! {
        pub struct Options {
            pub label: Text<32> = Text::EMPTY => Both("Label", "Etiqueta"),
            pub is_long: bool = false => Both("Long", "Longa"),
        }
    }

    #[derive(Stays)]
    pub struct Things {
        folder: Line,
        row: usize,
        /// Of the one that something is done with.
        name: Line,
        /// What can be done is open over the list, on this row.
        does: Option<usize>,
        heard: Line,
    }

    pub const ACTIONS: [&str; 7] = ["Delete", "Rename", "Move", "Details", "Draft", "Favorite", "Lock"];

    impl Default for Things {
        fn default() -> Self {
            Self { folder: Line::default(), row: 0, name: Line::of("Casa"), does: None, heard: Line::default() }
        }
    }

    impl Things {
        fn thing(&self) -> Thing {
            let path = Line::from_format(format_args!("{}/{}.nfc", self.folder.as_str(), self.name.as_str()));
            Thing { path, name: self.name.clone(), parts: Kinds::of(&[".nfc", ".shd"]) }
        }
    }

    impl Area for Things {
        const CARD: Card = Card { files: &[".nfc"], ..card("things") };
        type Options = Options;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<()> {
            (self.folder, self.row) = match to {
                To::Screen(At { entry: "", about, row }) => (Line::of(about), row.unwrap_or(0).min(2)),
                To::File(path) => (Line::of(path), 0),
                _ => return None,
            };
            Some(())
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, Options>) {
            let (count, selected) =
                (if self.does.is_some() { ACTIONS.len() } else { 3 }, self.does.unwrap_or(self.row));
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let name = Name(self.name.as_str());
                show(match self.does {
                    Some(_) => Row::of(Action::press(ACTIONS[at])),
                    None => Row::new(name, Action::press("Open")),
                });
            };
            let list = List { count, selected, row: &row, empty: None };
            let title = if self.heard.as_str().is_empty() { &self.folder } else { &self.heard };
            to.view(
                if self.does.is_some() { "does" } else { "" },
                &View::new(Name(title.as_str()), Content::List(list)),
            );
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
            match self.does {
                Some(5) if is_ok => {
                    let target = Target::Thing(self.thing().path);
                    let favorites = around.favorites();
                    let done = match favorites.row(&target) {
                        Some(_) => favorites.remove(&target).map(|_| "no favorite"),
                        None => favorites.add(target, None).map(|_| "favorite"),
                    };
                    self.heard = Line::of(done.unwrap_or("no card"));
                    Change::Moved.into()
                }
                Some(6) if is_ok => {
                    around.asks(Wish::Lock);
                    Change::Stay.into()
                }
                Some(at) if is_ok => Step::Go(match at {
                    0 => Route::Errand(Errand::Delete(self.thing())),
                    1 => Route::Errand(Errand::Name(self.thing())),
                    2 => Route::Errand(Errand::Place(self.thing())),
                    3 => Route::Errand(Errand::Details(self.thing())),
                    _ => Route::to("draft"),
                }),
                None if is_ok => {
                    self.does = Some(0);
                    Change::Opened.into()
                }
                None if touch == Touch::Press(Key::Back) => Step::Leave,
                Some(_) if touch == Touch::Press(Key::Back) => {
                    self.does = None;
                    Change::Returned.into()
                }
                Some(at) => {
                    self.does = Some(step(at, ACTIONS.len(), touch));
                    Change::Moved.into()
                }
                None => {
                    self.row = step(self.row, 3, touch);
                    Change::Moved.into()
                }
            }
        }

        fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
            self.heard = match with {
                Returned::Left => Line::of("left"),
                Returned::Answer(Answer::Yes) => Line::of("free"),
                Returned::Answer(Answer::Path(path) | Answer::Folder(path)) => path.clone(),
                Returned::Answer(Answer::Picked(_)) => Line::of("picked"),
                Returned::Answer(Answer::Trashed(number)) => Line::from_format(format_args!("trash {number}")),
                Returned::Answer(Answer::Deleted) => Line::of("deleted"),
                Returned::Answer(Answer::NotDone(_)) => Line::of("not done"),
                Returned::NotOpened(ProblemCode::TooManyOpen) => Line::of(common::TOO_MANY.of(Language::English)),
                Returned::NotOpened(_) => Line::of("not here"),
            };
            Change::Returned.into()
        }

        /// What was heard of the last errand is only news.
        fn fold(&self) -> Option<Spot> {
            Some(Spot::new("things").about(self.folder.clone()).on_row(self.row))
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self { folder: Line::of("/ext/nfc"), ..Self::default() });
        }
    }
}

/// The one area that does this for all of them, with its own question and its own way to say how it went.
pub mod keeper {
    use super::*;

    #[derive(Stays)]
    pub struct Keeper {
        errand: Errand,
        selected: usize,
        answer: Option<Answer>,
    }

    impl Default for Keeper {
        fn default() -> Self {
            Self { errand: Errand::PickMod, selected: 0, answer: None }
        }
    }

    impl Keeper {
        fn name(&self) -> &str {
            match &self.errand {
                Errand::Delete(thing) | Errand::Name(thing) | Errand::Place(thing) | Errand::Details(thing) => {
                    thing.name.as_str()
                }
                Errand::DeleteMod(what) => what.as_str(),
                Errand::Pick(_) | Errand::PickMod => "",
            }
        }
    }

    impl Area for Keeper {
        const CARD: Card = Card { is_in_menu: false, ..card("keeper") };
        const LEADS: &'static [(Lead, u8)] = &[
            (Lead::Errand(ErrandKind::Delete), 0),
            (Lead::Errand(ErrandKind::Name), 0),
            (Lead::Errand(ErrandKind::Place), 0),
            (Lead::Errand(ErrandKind::Details), 0),
        ];
        type Options = NoOptions;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            let To::Errand(errand) = to else { return None };
            let is_mine = !matches!(errand, Errand::Pick(_) | Errand::PickMod);
            is_mine.then(|| self.errand = errand.clone())
        }

        fn nature(&self) -> Nature {
            match (&self.errand, &self.answer) {
                (Errand::Details(_), _) => Nature::STILL,
                (_, None) => Nature { says: Says::Asking, ..Nature::STILL },
                (_, Some(_)) => Nature { end: Some(End::Screen(1000)), ..Nature::STILL },
            }
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let name = Name(self.name());
            match (&self.errand, &self.answer) {
                (Errand::Details(_), _) => to.view("details", &View::new(name, message("4 KB"))),
                (_, Some(_)) => to.view("done", &View::new(name, message("Done"))),
                (_, None) => {
                    let answers = &[Action::press("Keep"), Action::press("Do it")];
                    let selected = self.selected;
                    let question = Question { icon: Icon::Warning, thing: name, words: "", by: "", answers, selected };
                    to.view("ask", &View::new("Do it?", Content::Question(question)));
                }
            }
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            if self.answer.is_some() || matches!(self.errand, Errand::Details(_)) {
                return if touch == Touch::Press(Key::Back) { Step::Leave } else { Change::Stay.into() };
            }
            if !is_ok {
                self.selected = step(self.selected, 2, touch);
                return Change::Moved.into();
            }
            if self.selected == 0 {
                return Step::Leave;
            }
            // Nobody can delete that from a card that is locked.
            if let Errand::Delete(thing) = &self.errand
                && thing.name.as_str() == "OXIFLIP.LOG"
            {
                return CardTrouble::of(ProblemCode::CardLocked).map_or(Step::Leave, Step::Card);
            }
            let other = |path: &str| Answer::Path(Line::of(path));
            self.answer = Some(match &self.errand {
                Errand::Delete(thing) if thing.path.as_str().starts_with("/ext/infrared") => Answer::Deleted,
                Errand::Delete(thing) if thing.path.as_str().starts_with("/ext/subghz") => {
                    Answer::NotDone(ProblemCode::NoCard)
                }
                Errand::Delete(_) | Errand::DeleteMod(_) => Answer::Trashed(7),
                Errand::Name(_) => other("/ext/nfc/Porta.nfc"),
                Errand::Place(_) => other("/ext/nfc/Trabalho/Casa.nfc"),
                Errand::Pick(_) | Errand::PickMod | Errand::Details(_) => Answer::Yes,
            });
            Change::Opened.into()
        }

        /// The mark of a thing goes with it, whoever wanted this done.
        fn end(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
            let favorites = around.favorites();
            let _ = match (&self.errand, &self.answer) {
                (Errand::Name(thing) | Errand::Place(thing), Some(Answer::Path(to))) => {
                    favorites.moved(&thing.path, to, false)
                }
                (Errand::Delete(thing), Some(Answer::Trashed(_) | Answer::Deleted)) => {
                    favorites.remove(&Target::Thing(thing.path.clone())).map(|_| ())
                }
                _ => Ok(()),
            };
            self.answer.take().map_or(Step::Leave, Step::Give)
        }

        fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
            Step::Leave
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            let parts = Kinds::of(&[".nfc"]);
            let thing = Thing { path: Line::of("/ext/nfc/Casa.nfc"), name: Line::of("Casa"), parts };
            give("", Self { errand: Errand::Delete(thing), selected: 0, answer: None });
        }
    }
}

/// What is written in it with Up is nowhere else. OK opens one more.
pub mod draft {
    use super::*;

    #[derive(Default, Stays)]
    pub struct Draft {
        written: u32,
        is_refused: bool,
    }

    impl Area for Draft {
        const CARD: Card = card("draft");
        type Options = NoOptions;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            matches!(to, To::Screen(_)).then_some(())
        }

        fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
            let body = if self.is_refused { sight.say(common::TOO_MANY) } else { "Not saved" };
            let action = Some(Action::press("One more"));
            let written = Line::from_format(format_args!("{}", self.written));
            let view = View { action, ..View::new(Name(written.as_str()), message(body)) };
            to.view(if self.is_refused { "full" } else { "" }, &view);
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match touch {
                _ if is_ok => Step::Go(Route::to("draft")),
                Touch::Press(Key::Back) => Step::Leave,
                Touch::Press(Key::Up) => {
                    self.written += 1;
                    Change::Moved.into()
                }
                _ => Change::Stay.into(),
            }
        }

        fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
            self.is_refused = with == Returned::NotOpened(ProblemCode::TooManyOpen);
            Change::Returned.into()
        }

        fn is_unsaved(&self) -> bool {
            true
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::default());
        }
    }
}

/// It runs what the person wrote, which may want to send.
pub mod script {
    use super::*;

    /// What the one that runs says of itself.
    #[derive(Default, Stays)]
    pub enum Script {
        #[default]
        Runs,
        Asks {
            selected: usize,
        },
        Sends,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
    pub struct Run;

    impl oxiflipper_ui::Work for Run {
        fn effect(&self) -> Effect {
            Effect::Changes
        }

        fn name(&self) -> &str {
            "script.run"
        }

        fn needs(&self) -> Needs {
            Needs::NOTHING
        }
    }

    impl Area for Script {
        const CARD: Card = Card {
            operations: &[Operation::CardFormat, Operation::PinsPower],
            guests: &[&PAIRING, &NEWS, &ALARM, &FORMAT, &RUN],
            ..card("script")
        };
        type Options = NoOptions;
        type Work = Run;
        type Found = Script;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            (to == To::Screen(At::START)).then_some(())
        }

        fn nature(&self) -> Nature {
            let says = match self {
                Self::Runs => Says::Signal(Signal::Working),
                Self::Asks { .. } => Says::Asking,
                Self::Sends => Says::Signal(Signal::Sending),
            };
            Nature { says, ..Nature::STILL }
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            match *self {
                Self::Runs => to.view("", &View::new("Script", message("Runs"))),
                Self::Sends => to.view("sends", &View::new("Script", message("Sends"))),
                Self::Asks { selected } => {
                    let answers = &[Action::press("No"), Action::press("Send").sends().commits()];
                    let thing = Name("Gate");
                    let question = Question { icon: Icon::Warning, thing, words: "", by: "", answers, selected };
                    to.view("asks", &View::new("Send?", Content::Question(question)));
                }
            }
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
            let Self::Asks { selected } = self else { return Change::Stay.into() };
            if !is_ok {
                *selected = step(*selected, 2, touch);
                return Change::Moved.into();
            }
            let is_yes = *selected == 1;
            around.lets(is_yes);
            *self = Self::Runs;
            if is_yes { Change::Opened } else { Change::Returned }.into()
        }

        fn stop(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
            match self {
                Self::Runs => return Step::Leave,
                Self::Asks { .. } => around.lets(false),
                Self::Sends => {}
            }
            *self = Self::Runs;
            Change::Returned.into()
        }

        fn work(&self) -> Option<Run> {
            Some(Run)
        }

        fn heard(&mut self, _: &Run, told: Told<Self>, _: &mut Around<'_, '_, NoOptions>) -> Step {
            let Told::Found(now) = told else { return Change::Stay.into() };
            *self = now;
            Change::Opened.into()
        }

        fn ask(&mut self, _: &Request<'_>, _: &mut Around<'_, '_, NoOptions>) -> Result<(), ProblemCode> {
            Ok(())
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::Runs);
        }
    }
}

/// What it has goes out for as long as OK is down, also when that was before it opened.
pub mod gate {
    use super::*;

    #[derive(Default, Stays)]
    pub struct Gate {
        is_sending: bool,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
    pub struct Send;

    impl oxiflipper_ui::Work for Send {
        fn effect(&self) -> Effect {
            Effect::Sends
        }

        fn name(&self) -> &str {
            "gate.send"
        }

        fn needs(&self) -> Needs {
            Needs::SUBGHZ
        }
    }

    impl Area for Gate {
        const CARD: Card = Card { files: &[".sub"], ..card("gate") };
        type Options = NoOptions;
        type Work = Send;
        type Found = NoWork;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            self.is_sending = matches!(to, To::Use(_));
            matches!(to, To::Use(_) | To::File(_)).then_some(())
        }

        fn nature(&self) -> Nature {
            let says = if self.is_sending { Says::SendingWhileHeld } else { Says::Nothing };
            Nature { says, ..Nature::STILL }
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let action = Some(Action::hold("Send").sends());
            let name = if self.is_sending { "sends" } else { "" };
            to.view(name, &View { action, ..View::new("Gate", message("Sends")) });
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match touch {
                _ if is_ok => {
                    self.is_sending = true;
                    Change::Moved.into()
                }
                Touch::Press(Key::Back) => Step::Leave,
                _ => Change::Stay.into(),
            }
        }

        fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
            Step::Leave
        }

        fn work(&self) -> Option<Send> {
            self.is_sending.then_some(Send)
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::default());
        }
    }
}

/// Each arrow is two shortcuts here.
pub mod dolphin {
    use super::*;

    #[derive(Default, Stays)]
    pub enum Dolphin {
        #[default]
        Rests,
        Pressed,
        Held,
    }

    impl Area for Dolphin {
        const CARD: Card = card("dolphin");
        type Options = NoOptions;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            matches!(to, To::Screen(_)).then_some(())
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let last = match self {
                Self::Rests => "Nothing",
                Self::Pressed => "Pressed",
                Self::Held => "Held",
            };
            to.view("", &View::new(last, Content::Drawing(&|canvas| canvas.hold_arrows())));
        }

        fn touch(&mut self, touch: Touch, _: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
            match touch {
                Touch::Press(Key::Back) => return Step::Leave,
                Touch::Hold(Key::Left) => around.asks(Wish::Lock),
                Touch::Press(_) => *self = Self::Pressed,
                Touch::Hold(_) => *self = Self::Held,
                _ => {}
            }
            Change::Moved.into()
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::default());
        }
    }
}

/// Of a computer. It goes for as long as an arrow is down, and aslant with two.
pub mod pointer {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
    pub struct Goes {
        pub right: i8,
        pub down: i8,
    }

    impl Goes {
        const STILL: Self = Self { right: 0, down: 0 };

        const fn with(key: Key) -> Self {
            match key {
                Key::Up => Self { down: -1, ..Self::STILL },
                Key::Down => Self { down: 1, ..Self::STILL },
                Key::Left => Self { right: -1, ..Self::STILL },
                Key::Right => Self { right: 1, ..Self::STILL },
                Key::Ok | Key::Back => Self::STILL,
            }
        }
    }

    impl oxiflipper_ui::Work for Goes {
        fn effect(&self) -> Effect {
            Effect::Sends
        }

        fn name(&self) -> &str {
            "pointer.goes"
        }

        fn needs(&self) -> Needs {
            Needs::NOTHING
        }
    }

    #[derive(Default, Stays)]
    pub struct Pointer(Goes);

    impl Area for Pointer {
        const CARD: Card = card("pointer");
        type Options = NoOptions;
        type Work = Goes;
        type Found = NoWork;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            matches!(to, To::Screen(_)).then_some(())
        }

        fn nature(&self) -> Nature {
            let says = if self.0 == Goes::STILL { Says::Nothing } else { Says::SendingWhileHeld };
            Nature { says, ..Nature::STILL }
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let side = |words| Some(Side::held(words));
            let pad = Pad {
                vertical: Axis::Pair(side("Up"), side("Down")),
                horizontal: Axis::Pair(side("Left"), side("Right")),
                center: Action::press("Click").sends(),
                pressed: None,
            };
            to.view("", &View::new(Name("Desk"), Content::Pad(pad)));
        }

        fn touch(&mut self, touch: Touch, _: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match touch {
                Touch::Press(Key::Back) => return Step::Leave,
                Touch::Hold(key) => {
                    let Goes { right, down } = Goes::with(key);
                    self.0 = Goes {
                        right: if right == 0 { self.0.right } else { right },
                        down: if down == 0 { self.0.down } else { down },
                    };
                }
                Touch::Release(key) => {
                    let gone = Goes::with(key);
                    if gone.right != 0 {
                        self.0.right = 0;
                    } else {
                        self.0.down = 0;
                    }
                }
                _ => {}
            }
            Change::Stay.into()
        }

        fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
            self.0 = Goes::STILL;
            Change::Stay.into()
        }

        fn work(&self) -> Option<Goes> {
            (self.0 != Goes::STILL).then_some(self.0)
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::default());
        }
    }
}

/// A radio and what goes with it: two switches of the device, options that it listens on under, a sweep that takes another
/// speed while it goes, something that is saved, something that is sent, and an operation without a screen.
pub mod radio {
    use super::*;

    options! {
        pub struct Options {
            /// How often the beacon goes out.
            pub every: Number<1, 10> = Number::near(5) => Both("Every", "A cada"),
        }
    }

    #[derive(Clone, PartialEq, Eq, Debug, Stays)]
    pub enum Work {
        Power,
        Beacon {
            every: Number<1, 10>,
        },
        Listen,
        Gps,
        Sweep {
            speed: u32,
        },
        Save,
        Send,
        /// It is asked for by a program, and has no screen.
        Look,
    }

    impl oxiflipper_ui::Work for Work {
        fn effect(&self) -> Effect {
            match self {
                Self::Listen | Self::Gps | Self::Sweep { .. } => Effect::Listens,
                Self::Look => Effect::Reads,
                Self::Power | Self::Save => Effect::Changes,
                Self::Beacon { .. } | Self::Send => Effect::Sends,
            }
        }

        fn needs(&self) -> Needs {
            match self {
                Self::Beacon { .. } | Self::Gps | Self::Save => Needs::NOTHING,
                Self::Power | Self::Listen | Self::Sweep { .. } | Self::Send => Needs::SUBGHZ,
                Self::Look => Needs::NFC,
            }
        }

        fn name(&self) -> &str {
            match self {
                Self::Power => "radio.power",
                Self::Beacon { .. } => "radio.beacon",
                Self::Listen => "radio.listen",
                Self::Gps => "radio.gps",
                Self::Sweep { .. } => "radio.sweep",
                Self::Save => "radio.save",
                Self::Send => "radio.send",
                Self::Look => "radio.look",
            }
        }

        fn becomes(&self, next: &Self) -> bool {
            matches!((self, next), (Self::Sweep { .. }, Self::Sweep { .. }))
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
    pub enum Page {
        Rows(usize),
        Options,
        Sweep { speed: u32 },
        Save,
        Saved,
        Send,
        Sent { count: u32 },
    }

    #[derive(Stays)]
    pub struct Radio {
        page: Page,
        /// How many signals it heard, on whatever page.
        heard: u32,
    }

    pub const ROWS: [&str; 6] = ["5 V", "Beacon", "Options", "Sweep", "Save", "Send"];

    impl Default for Radio {
        fn default() -> Self {
            Self { page: Page::Rows(0), heard: 0 }
        }
    }

    impl Radio {
        fn rows(&mut self) -> Step {
            self.page = Page::Rows(0);
            Change::Returned.into()
        }
    }

    impl Area for Radio {
        const CARD: Card = Card { operations: &[Operation::TagRead, Operation::SignalSend], ..card("radio") };
        const LEADS: &'static [(Lead, u8)] = &[(Lead::Tag(TagReadTechnology::Nfc), 0)];
        const DOES: &'static [Operation] = &[Operation::TagRead];
        type Options = Options;
        type Work = Work;
        /// How many.
        type Found = u32;
        type Held = ();

        fn open(&mut self, to: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<()> {
            (to == To::Screen(At::START)).then_some(())
        }

        fn nature(&self) -> Nature {
            let says = match self.page {
                Page::Rows(_) | Page::Options | Page::Sent { .. } => Says::Nothing,
                Page::Sweep { .. } | Page::Save => Says::Signal(Signal::Working),
                Page::Saved => Says::Signal(Signal::Done),
                Page::Send => Says::Signal(Signal::Sending),
            };
            Nature { says, listens_locked: matches!(self.page, Page::Sweep { .. }), ..Nature::STILL }
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, Options>) {
            let count = Line::from_format(format_args!("{}", self.heard));
            let title = Name(count.as_str());
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                let action = Action::press("Open");
                show(Row::new(
                    Name(ROWS[at]),
                    match at {
                        0 | 1 | 4 => action.commits(),
                        5 => action.sends(),
                        _ => action,
                    },
                ));
            };
            let (name, body) = match self.page {
                Page::Rows(selected) => {
                    let list = List { count: ROWS.len(), selected, row: &row, empty: None };
                    return to.view("", &View::new(title, Content::List(list)));
                }
                Page::Options => ("options", Line::of("Options")),
                Page::Sweep { speed } => ("sweep", Line::from_format(format_args!("{speed}"))),
                Page::Save => ("save", Line::of("Saves")),
                Page::Saved => ("saved", Line::of("Saved")),
                Page::Send => ("send", Line::of("Sends")),
                Page::Sent { count } => {
                    let count = Line::from_format(format_args!("{count}"));
                    return to.view("sent", &View::new(Name(count.as_str()), message("Sent")));
                }
            };
            to.view(name, &View::new(title, message(body.as_str())));
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
            match &mut self.page {
                Page::Rows(_) if touch == Touch::Press(Key::Back) => return Step::Leave,
                _ if touch == Touch::Press(Key::Back) => return self.rows(),
                Page::Rows(at @ (0 | 1)) if is_ok => {
                    let beside = [Beside::FiveVolts, Beside::Beacon][*at];
                    around.turns(beside, !around.is_on(beside));
                    return Change::Moved.into();
                }
                Page::Rows(at) if is_ok => {
                    self.page = [Page::Options, Page::Sweep { speed: 1 }, Page::Save, Page::Send][*at - 2];
                    return Change::Opened.into();
                }
                Page::Rows(at) => *at = step(*at, ROWS.len(), touch),
                Page::Sweep { speed } if touch == Touch::Press(Key::Up) => *speed += 1,
                _ => return Change::Stay.into(),
            }
            Change::Moved.into()
        }

        fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
            if self.page != Page::Send {
                return self.rows();
            }
            self.page = Page::Sent { count: 0 };
            Change::Opened.into()
        }

        fn stopped(&mut self, work: &Work, done: u32, _: &mut Around<'_, '_, Options>) -> Step {
            if let (Work::Send, Page::Sent { count }) = (work, &mut self.page) {
                *count = done;
            }
            Change::Stay.into()
        }

        fn work(&self) -> Option<Work> {
            match self.page {
                Page::Sweep { speed } => Some(Work::Sweep { speed }),
                Page::Save => Some(Work::Save),
                Page::Send => Some(Work::Send),
                Page::Rows(_) | Page::Options | Page::Saved | Page::Sent { .. } => None,
            }
        }

        fn beside(&self, beside: Beside) -> Option<Work> {
            match (beside, self.page) {
                (Beside::Listening, Page::Rows(_) | Page::Options) => Some(Work::Listen),
                (Beside::Gps, _) => Some(Work::Gps),
                _ => None,
            }
        }

        fn lasting(beside: Beside, options: &Options) -> Option<Lasting> {
            match beside {
                Beside::FiveVolts => Some(Lasting::FiveVolts),
                Beside::Beacon => Some(Lasting::Beacon { every: options.every, strength: Number::near(0) }),
                _ => None,
            }
        }

        fn work_of(lasting: &Lasting) -> Option<Work> {
            match lasting {
                Lasting::FiveVolts => Some(Work::Power),
                Lasting::Beacon { every, .. } => Some(Work::Beacon { every: *every }),
                Lasting::Disk { .. } => None,
            }
        }

        fn heard(&mut self, work: &Work, told: Told<u32>, _: &mut Around<'_, '_, Options>) -> Step {
            match (work, told) {
                (Work::Listen, Told::Found(count)) => {
                    self.heard += count;
                    Change::Stay.into()
                }
                (Work::Sweep { .. }, Told::Found(count)) => {
                    self.heard += count;
                    Change::Heard(Signal::Done).into()
                }
                (Work::Save, Told::Over(Ending::Done)) => {
                    self.page = Page::Saved;
                    Change::Opened.into()
                }
                (Work::Send, Told::Over(Ending::Done)) => {
                    self.page = Page::Sent { count: 1 };
                    Change::Opened.into()
                }
                (Work::Save, Told::Over(Ending::Failed(code))) => {
                    CardTrouble::of(code).map_or(Change::Stay.into(), Step::Card)
                }
                _ => Change::Stay.into(),
            }
        }

        fn ask(&mut self, _: &Request<'_>, _: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
            self.page = Page::Send;
            Ok(())
        }

        fn does(request: &Request<'_>, _: &mut Around<'_, '_, Options>) -> Option<Result<Work, ProblemCode>> {
            matches!(request, Request::TagRead(_)).then_some(Ok(Work::Look))
        }

        fn gave(found: &u32) -> Option<JobFound<'_>> {
            Some(JobFound::TagRead(TagReadResult { count: *found, ..TagReadResult::default() }))
        }

        fn is_unsaved(&self) -> bool {
            self.page == Page::Save
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::default());
        }
    }
}

/// Its code is in two parts: one records, and the other plays what is on it, over and over.
pub mod tape {
    use super::*;

    #[derive(Default, Stays)]
    pub struct Tape {
        is_playing: bool,
        length: u32,
    }

    #[derive(Clone, PartialEq, Eq, Debug, Stays)]
    pub struct Play {
        pub length: u32,
    }

    impl oxiflipper_ui::Work for Play {
        fn effect(&self) -> Effect {
            Effect::Sends
        }

        fn name(&self) -> &str {
            "tape.play"
        }

        fn needs(&self) -> Needs {
            Needs::SPEAKER
        }
    }

    impl Area for Tape {
        const CARD: Card = card("tape");
        const PARTS: u8 = 2;
        type Options = NoOptions;
        type Work = Play;
        type Found = NoWork;
        type Held = ();

        fn part(&self) -> u8 {
            u8::from(self.is_playing)
        }

        fn code(part: u8) -> &'static dyn Door<Self> {
            if part == 0 { &Records } else { &Plays }
        }

        fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            Self::code(0).open(self, to, around)
        }

        fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
            Self::code(self.part()).show(self, to, sight);
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
            Self::code(self.part()).touch(self, touch, is_ok, around)
        }

        fn retreat(&mut self, _: &mut Around<'_, '_, NoOptions>) -> bool {
            core::mem::take(&mut self.is_playing)
        }

        fn is_unsaved(&self) -> bool {
            self.length > 0
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            [false, true].into_iter().for_each(|is_playing| give("", Self { is_playing, length: 1 }));
        }
    }

    struct Records;

    impl Door<Tape> for Records {
        fn open(&self, _: &mut Tape, to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            (to == To::Screen(At::START)).then_some(())
        }

        fn show(&self, tape: &Tape, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let length = Line::from_format(format_args!("{}", tape.length));
            let action = Some(Action::press("Play").sends());
            to.view("", &View { action, ..View::new(Name(length.as_str()), message("Records")) });
        }

        fn touch(&self, tape: &mut Tape, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match touch {
                _ if is_ok => {
                    tape.is_playing = true;
                    Change::Opened.into()
                }
                Touch::Press(Key::Back) => Step::Leave,
                Touch::Press(Key::Up) => {
                    tape.length += 1;
                    Change::Moved.into()
                }
                _ => Change::Stay.into(),
            }
        }

        fn is_unsaved(&self, tape: &Tape) -> bool {
            tape.length > 0
        }
    }

    struct Plays;

    impl Door<Tape> for Plays {
        fn open(&self, _: &mut Tape, _: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<()> {
            None
        }

        fn nature(&self, _: &Tape) -> Nature {
            Nature { says: Says::Signal(Signal::Sending), ..Nature::STILL }
        }

        fn show(&self, tape: &Tape, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let length = Line::from_format(format_args!("{}", tape.length));
            to.view("plays", &View::new(Name(length.as_str()), message("Plays")));
        }

        fn touch(&self, _: &mut Tape, _: Touch, _: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            Change::Stay.into()
        }

        fn stop(&self, tape: &mut Tape, _: &mut Around<'_, '_, NoOptions>) -> Step {
            tape.is_playing = false;
            Change::Returned.into()
        }

        fn work(&self, tape: &Tape) -> Option<Play> {
            Some(Play { length: tape.length })
        }

        fn is_unsaved(&self, tape: &Tape) -> bool {
            tape.length > 0
        }
    }
}

/// What comes by itself here.
pub struct Comes {
    name: &'static str,
    rank: Rank,
    /// With one there is only the yes.
    answers: &'static [&'static str],
    opens: Option<&'static str>,
    operation: Option<Operation>,
    /// How many seconds are left when it comes, of the ninety that it counts down. It has a third answer then.
    seconds: Option<u32>,
}

const fn comes(name: &'static str, rank: Rank, answers: &'static [&'static str]) -> Comes {
    Comes { name, rank, answers, opens: None, operation: None, seconds: None }
}

pub static PAIRING: Comes = comes("pairing", Rank::Question, &["Allow"]);
pub static NEWS: Comes = Comes { opens: Some("things"), ..comes("news", Rank::Notice, &["See"]) };
pub static GOES_OFF: Comes = Comes { seconds: Some(60), ..comes("goes-off", Rank::Notice, &["Now"]) };
pub static ALARM: Comes = comes("alarm", Rank::Alarm, &["Stop"]);
pub static FORMAT: Comes =
    Comes { operation: Some(Operation::CardFormat), ..comes("format", Rank::Question, &["Keep", "Format"]) };
pub static RUN: Comes = Comes { opens: Some("script"), ..comes("run", Rank::Question, &["No", "Run"]) };

impl Guest for Comes {
    fn area(&self) -> &'static str {
        "script"
    }

    fn rank(&self) -> Rank {
        self.rank
    }

    fn count(&self) -> usize {
        self.answers.len()
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>) {
        let answers = self.answers.iter().map(|answer| Action::press(answer).commits()).collect::<Vec<_>>();
        let (thing, by) = (Name(arrival.thing.as_str()), arrival.who.as_str());
        let question = Question { icon: Icon::Warning, thing, words: "", by, answers: &answers, selected };
        to.view(self.name, &View::new(Name(by), Content::Question(question)));
    }

    fn opens(&self, _: &Arrival) -> Option<Spot> {
        self.opens.map(Spot::new)
    }

    fn lasts(&self) -> Option<u32> {
        match (self.rank, self.seconds) {
            (_, Some(_)) => Some(90_000),
            (Rank::Notice, None) => None,
            (Rank::Question, None) => Some(60_000),
            (Rank::Alarm, None) => Some(600_000),
        }
    }

    fn left(&self, _: &Arrival) -> Option<u32> {
        self.seconds.map(|seconds| seconds * 1000)
    }

    fn takes_right(&self) -> bool {
        self.seconds.is_some()
    }

    fn operation(&self) -> Option<Operation> {
        self.operation
    }
}

impl Posed for Comes {
    fn scene(&'static self) -> Arrival {
        Arrival::new(self).from("Maria's phone").and_then(|arrival| arrival.about("SD card")).expect("it is short")
    }
}

pub struct Device {
    pub shell: Shell<System<Small>>,
    pub memory: Small,
    pub now: u32,
}

impl Device {
    pub fn new() -> Self {
        let memory = Small::default();
        let shell = Shell::new(System::new(memory.clone()), Settings::default());
        let mut device = Self { shell, memory, now: 0 };
        device.wait(1000);
        device
    }

    pub fn press(&mut self, key: Key) {
        self.shell.down(key, self.now);
        self.wait(50);
        self.shell.up(key, self.now);
        self.wait(700);
    }

    pub fn hold(&mut self, key: Key) {
        self.shell.down(key, self.now);
        self.wait(HOLD + 100);
        self.shell.up(key, self.now);
        self.wait(700);
    }

    /// Lets it come, and gives it the time that the person needs to see it.
    pub fn come(&mut self, guest: &'static Comes) -> u32 {
        let number = self.shell.come(guest.scene()).expect("there is room for one more");
        self.wait(1000);
        number
    }

    pub fn down(&mut self, key: Key) {
        self.shell.down(key, self.now);
        self.wait(20);
    }

    pub fn up(&mut self, key: Key) {
        self.shell.up(key, self.now);
        self.wait(20);
    }

    pub fn wait(&mut self, milliseconds: u32) {
        for _ in 0..milliseconds / 10 {
            self.now += 10;
            self.shell.tick(self.now);
            if let Some(how) = self.memory.news(self.now) {
                self.shell.arrived(how);
            }
            self.shell.show_on(&mut Frame::new());
        }
    }

    /// Goes down to this row of what can be done, from the first one, and does it.
    pub fn does(&mut self, action: &str) {
        let row = things::ACTIONS.iter().position(|other| *other == action).expect("it is one of them");
        (0..row).for_each(|_| self.press(Key::Down));
        self.press(Key::Ok);
    }

    /// What there is to do now, under this number.
    pub fn order(&mut self, number: u32) -> Option<Order<Work>> {
        let order = self.shell.order(|_| Some(number))?;
        self.shell.whole(order).ok()
    }

    /// The name of the screen, and its title.
    pub fn sees(&mut self) -> (String, String) {
        let look = self.shell.look(0);
        (
            look.name().to_owned(),
            look.lend(|screen| screen.title.map(|title| title.text.to_owned())).unwrap_or_default(),
        )
    }

    pub fn row(&mut self) -> Option<usize> {
        use oxiflipper_protocol::oxi::ScreenContent;
        self.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows.iter().position(|row| row.is_selected),
            _ => None,
        })
    }
}
