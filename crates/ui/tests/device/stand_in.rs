// SPDX-License-Identifier: GPL-3.0-only

//! A small device whose areas ask of each other all that the real ones will: a first screen with tabs, a list of things,
//! and one area that deletes, names and places for all of them.

use oxiflipper_design::{
    Action, Axis, Content, HOLD, Icon, Key, Line, List, Message, Name, Pad, Picture, Question, Row, Side, Signal, Text,
    Touch, View, step,
};
use oxiflipper_protocol::oxi::{Effect, JobFound, Operation, ProblemCode, Request, SignalSendResult};
use oxiflipper_ui::{
    Answer, Area, Around, Arrival, At, Beside, Both, Card, CardTrouble, Change, End, Ending, Errand, Guest, Language,
    Nature, NoOptions, NoWork, Rank, Returned, Route, Says, Settings, Shell, Shown, Sight, Spot, Step, Target, Thing,
    To, Told, Wish, options, words::common,
};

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

    #[derive(Default)]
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

        fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
            matches!(to, To::Screen(_)).then(Self::default)
        }

        /// What is on the right is for the person alone.
        fn nature(&self) -> Nature {
            Nature { is_only_for_person: self.tab == 1, ..Nature::STILL }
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
            pub label: Text<32> = Text::default() => Both("Label", "Etiqueta"),
            pub is_long: bool = false => Both("Long", "Longa"),
        }
    }

    pub struct Things {
        folder: Line,
        row: usize,
        /// Of the one that something is done with.
        name: Line,
        /// What can be done is open over the list, on this row.
        does: Option<usize>,
        heard: Line,
    }

    pub const ACTIONS: [&str; 8] = ["Delete", "Rename", "Move", "Details", "Use", "Draft", "Favorite", "Lock"];

    impl Things {
        fn new(folder: &str, row: usize) -> Self {
            Self { folder: Line::of(folder), row, name: Line::of("Casa"), does: None, heard: Line::default() }
        }

        fn thing(&self) -> Thing {
            let path = Line::from_format(format_args!("{}/{}.nfc", self.folder.as_str(), self.name.as_str()));
            Thing { path, name: self.name.clone(), parts: &[".nfc", ".shd"] }
        }
    }

    impl Area for Things {
        const CARD: Card = Card { files: &[".nfc"], ..card("things") };
        type Options = Options;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(to: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<Self> {
            match to {
                To::Screen(At { entry: "", about, row }) => Some(Self::new(about, row.unwrap_or(0).min(2))),
                To::File(path) => Some(Self::new(path, 0)),
                _ => None,
            }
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
                Some(6) if is_ok => {
                    let target = Target::Thing(self.thing().path);
                    let favorites = around.favorites();
                    let done = match favorites.row(&target) {
                        Some(_) => favorites.remove(&target).map(|_| "no favorite"),
                        None => favorites.add(target, None).map(|_| "favorite"),
                    };
                    self.heard = Line::of(done.unwrap_or("no card"));
                    Change::Moved.into()
                }
                Some(7) if is_ok => {
                    around.asks(Wish::Lock);
                    Change::Stay.into()
                }
                Some(at) if is_ok => Step::Go(match at {
                    0 => Route::Errand(Errand::Delete(self.thing())),
                    1 => Route::Errand(Errand::Name(self.thing())),
                    2 => Route::Errand(Errand::Place(self.thing())),
                    3 => Route::Errand(Errand::Details(self.thing())),
                    4 => Route::Errand(Errand::TakeOver(Line::of("USB"))),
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
            give("", Self::new("/ext/nfc", 0));
        }
    }
}

/// The one area that does this for all of them, with its own question and its own way to say how it went.
pub mod keeper {
    use super::*;

    pub struct Keeper {
        errand: Errand,
        selected: usize,
        answer: Option<Answer>,
    }

    impl Keeper {
        fn name(&self) -> &str {
            match &self.errand {
                Errand::Delete(thing) | Errand::Name(thing) | Errand::Place(thing) | Errand::Details(thing) => {
                    thing.name.as_str()
                }
                Errand::TakeOver(what) => what.as_str(),
                Errand::Pick(_) | Errand::PickMod => "",
            }
        }
    }

    impl Area for Keeper {
        const CARD: Card = Card { is_in_menu: false, ..card("keeper") };
        type Options = NoOptions;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
            let To::Errand(errand) = to else { return None };
            let is_mine = !matches!(errand, Errand::Pick(_) | Errand::PickMod);
            is_mine.then(|| Self { errand: errand.clone(), selected: 0, answer: None })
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
                Errand::Delete(_) => Answer::Trashed(7),
                Errand::Name(_) => other("/ext/nfc/Porta.nfc"),
                Errand::Place(_) => other("/ext/nfc/Trabalho/Casa.nfc"),
                Errand::TakeOver(_) | Errand::Pick(_) | Errand::PickMod | Errand::Details(_) => Answer::Yes,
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
            give("", Self { errand: Errand::TakeOver(Line::of("USB")), selected: 0, answer: None });
        }
    }
}

/// It has something that is nowhere else, so nothing may close it. OK opens one more.
pub mod draft {
    use super::*;

    pub struct Draft {
        is_refused: bool,
    }

    impl Area for Draft {
        const CARD: Card = card("draft");
        type Options = NoOptions;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
            matches!(to, To::Screen(_)).then_some(Self { is_refused: false })
        }

        fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
            let body = if self.is_refused { sight.say(common::TOO_MANY) } else { "Not saved" };
            let action = Some(Action::press("One more"));
            to.view(if self.is_refused { "full" } else { "" }, &View { action, ..View::new("Draft", message(body)) });
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match touch {
                _ if is_ok => Step::Go(Route::to("draft")),
                Touch::Press(Key::Back) => Step::Leave,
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
            give("", Self { is_refused: false });
        }
    }
}

/// It runs what the person wrote, which may want to send.
pub mod script {
    use super::*;

    /// What the one that runs says of itself.
    pub enum Script {
        Runs,
        Asks { selected: usize },
        Sends,
    }

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct Run;

    impl oxiflipper_ui::Work for Run {
        fn effect(&self) -> Effect {
            Effect::Changes
        }

        fn name(&self) -> &'static str {
            "script.run"
        }
    }

    impl Area for Script {
        const CARD: Card = Card {
            operations: &[Operation::CardFormat],
            guests: &[&PAIRING, &NEWS, &ALARM, &FORMAT, &RUN],
            ..card("script")
        };
        type Options = NoOptions;
        type Work = Run;
        type Found = Script;
        type Held = ();

        fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
            (to == To::Screen(At::START)).then_some(Self::Runs)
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

        fn ask(_: &Request<'_>, _: &mut Around<'_, '_, NoOptions>) -> Result<Self, ProblemCode> {
            Ok(Self::Runs)
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::Runs);
        }
    }
}

/// What it opens for goes out for as long as OK is down.
pub mod gate {
    use super::*;

    pub struct Gate;

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct Send;

    impl oxiflipper_ui::Work for Send {
        fn effect(&self) -> Effect {
            Effect::Sends
        }

        fn name(&self) -> &'static str {
            "gate.send"
        }
    }

    impl Area for Gate {
        const CARD: Card = Card { files: &[".sub"], ..card("gate") };
        type Options = NoOptions;
        type Work = Send;
        type Found = NoWork;
        type Held = ();

        fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
            matches!(to, To::Use(_)).then_some(Self)
        }

        fn nature(&self) -> Nature {
            Nature { says: Says::SendingWhileHeld, ..Nature::STILL }
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            to.view("sends", &View::new("Gate", message("Sends")));
        }

        fn touch(&mut self, _: Touch, _: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            Change::Stay.into()
        }

        fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
            Step::Leave
        }

        fn work(&self) -> Option<Send> {
            Some(Send)
        }

        fn is_unsaved(&self) -> bool {
            false
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self);
        }
    }
}

/// Each arrow is two shortcuts here.
pub mod dolphin {
    use super::*;

    #[derive(Default)]
    pub struct Dolphin {
        pub done: Vec<Touch>,
    }

    impl Area for Dolphin {
        const CARD: Card = card("dolphin");
        type Options = NoOptions;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
            matches!(to, To::Screen(_)).then(Self::default)
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            to.view("", &View::new(LAST[self.last()], Content::Drawing(&|canvas| canvas.hold_arrows())));
        }

        fn touch(&mut self, touch: Touch, _: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
            match touch {
                Touch::Press(Key::Back) => return Step::Leave,
                Touch::Hold(Key::Left) => around.asks(Wish::Lock),
                Touch::Press(_) | Touch::Hold(_) => self.done.push(touch),
                Touch::Repeat(_) | Touch::Release(_) => {}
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

    /// What the last touch did, for the title.
    const LAST: [&str; 3] = ["Nothing", "Pressed", "Held"];

    impl Dolphin {
        fn last(&self) -> usize {
            match self.done.last() {
                None => 0,
                Some(Touch::Hold(_)) => 2,
                Some(_) => 1,
            }
        }
    }
}

/// Of a computer. It goes for as long as an arrow is down, and aslant with two.
pub mod pointer {
    use super::*;

    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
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

        fn name(&self) -> &'static str {
            "pointer.goes"
        }
    }

    #[derive(Default)]
    pub struct Pointer(Goes);

    impl Area for Pointer {
        const CARD: Card = card("pointer");
        type Options = NoOptions;
        type Work = Goes;
        type Found = NoWork;
        type Held = ();

        fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
            matches!(to, To::Screen(_)).then(Self::default)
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
                Touch::Press(_) | Touch::Repeat(_) => {}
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
            /// What the beacon says.
            pub label: Text<32> = Text::default() => Both("Label", "Etiqueta"),
        }
    }

    #[derive(Clone, PartialEq, Eq, Debug)]
    pub enum Work {
        Power,
        Beacon {
            label: Text<32>,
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

        fn name(&self) -> &'static str {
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

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Page {
        Rows(usize),
        Options,
        Sweep { speed: u32 },
        Save,
        Saved,
        Send,
        Sent { count: u32 },
    }

    pub struct Radio {
        page: Page,
        /// How many signals it heard, on whatever page.
        heard: u32,
    }

    pub const ROWS: [&str; 6] = ["5 V", "Beacon", "Options", "Sweep", "Save", "Send"];

    impl Radio {
        const fn new(page: Page) -> Self {
            Self { page, heard: 0 }
        }

        fn rows(&mut self) -> Step {
            self.page = Page::Rows(0);
            Change::Returned.into()
        }
    }

    impl Area for Radio {
        const CARD: Card = Card { operations: &[Operation::TagRead], ..card("radio") };
        type Options = Options;
        type Work = Work;
        /// How many.
        type Found = u32;
        type Held = ();

        fn open(to: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<Self> {
            (to == To::Screen(At::START)).then_some(Self::new(Page::Rows(0)))
        }

        fn nature(&self) -> Nature {
            let says = match self.page {
                Page::Rows(_) | Page::Options | Page::Sent { .. } => Says::Nothing,
                Page::Sweep { .. } | Page::Save => Says::Signal(Signal::Working),
                Page::Saved => Says::Signal(Signal::Done),
                Page::Send => Says::Signal(Signal::Sending),
            };
            Nature { says, ..Nature::STILL }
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

        fn lasting(beside: Beside, options: &Options) -> Option<Work> {
            match beside {
                Beside::FiveVolts => Some(Work::Power),
                Beside::Beacon => Some(Work::Beacon { label: options.label.clone() }),
                _ => None,
            }
        }

        fn heard(&mut self, work: &Work, told: Told<u32>, _: &mut Around<'_, '_, Options>) -> Step {
            match (work, told) {
                (Work::Listen, Told::Found(count)) => {
                    self.heard += count;
                    Change::Stay.into()
                }
                (Work::Save, Told::Over(Ending::Done)) => {
                    self.page = Page::Saved;
                    Change::Opened.into()
                }
                (Work::Save, Told::Over(Ending::Failed(code))) => {
                    CardTrouble::of(code).map_or(Change::Stay.into(), Step::Card)
                }
                _ => Change::Stay.into(),
            }
        }

        fn does(request: &Request<'_>, _: &mut Around<'_, '_, Options>) -> Option<Result<Work, ProblemCode>> {
            matches!(request, Request::TagRead(_)).then_some(Ok(Work::Look))
        }

        fn gave(found: &u32) -> JobFound<'_> {
            JobFound::SignalSend(SignalSendResult { sent: *found })
        }

        fn is_unsaved(&self) -> bool {
            self.page == Page::Save
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self::new(Page::Rows(0)));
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

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, _: Language) {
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

    fn scene(&'static self) -> Arrival {
        Arrival::new(self).from("Maria's phone").and_then(|arrival| arrival.about("SD card")).expect("it is short")
    }
}

pub struct Device {
    pub shell: Shell<System>,
    pub now: u32,
}

impl Device {
    pub fn new() -> Self {
        let mut device = Self { shell: Shell::new(System::default(), Settings::default()), now: 0 };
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
            self.shell.picture();
        }
    }

    /// Goes down to this row of what can be done, from the first one, and does it.
    pub fn does(&mut self, action: &str) {
        let row = things::ACTIONS.iter().position(|other| *other == action).expect("it is one of them");
        (0..row).for_each(|_| self.press(Key::Down));
        self.press(Key::Ok);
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
