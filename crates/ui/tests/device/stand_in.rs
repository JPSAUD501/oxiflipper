// SPDX-License-Identifier: GPL-3.0-only

//! A small device whose areas ask of each other all that the real ones will: a first screen with tabs, a list of things,
//! and one area that deletes, names and places for all of them.

use oxiflipper_design::{
    Action, Content, Icon, Key, Line, List, Message, Name, Picture, Question, Row, Text, Touch, View, step,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Answer, Area, Around, At, Both, Card, Change, End, Errand, Language, Nature, NoOptions, NoWork, Returned, Route,
    Says, Settings, Shell, Shown, Sight, Spot, Step, Target, Thing, To, options, words::common,
};

oxiflipper_ui::areas! {
    first front: Front = super::stand_in::front::Front;
    things: Things = super::stand_in::things::Things;
    keeper: Keeper = super::stand_in::keeper::Keeper;
    draft: Draft = super::stand_in::draft::Draft;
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

    impl Area for Front {
        const CARD: Card = Card { is_in_menu: false, ..card("front") };
        type Options = NoOptions;
        type Work = NoWork;
        type Found = NoWork;
        type Held = ();

        fn open(to: To<'_>, _: &mut Around<'_, '_, NoOptions>) -> Option<Self> {
            matches!(to, To::Screen(_)).then(Self::default)
        }

        fn show(&self, to: &mut Shown<'_>, _: &Sight<'_, NoOptions>) {
            let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new(["Cards", "Gates", "Remotes"][at], Action::press("Open")));
            };
            let list = List { count: 3, selected: self.row, row: &row, empty: None };
            to.view(["left", "right"][self.tab], &View::new("Front", Content::List(list)));
        }

        fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, NoOptions>) -> Step {
            match touch {
                _ if is_ok => {
                    let folder = Line::of(["/ext/nfc", "/ext/subghz", "/ext/infrared"][self.row]);
                    return Step::Go(Route::Spot(Spot::new("things").about(folder)));
                }
                Touch::Press(Key::Left | Key::Right) => (self.tab, self.row) = (1 - self.tab, 0),
                _ => self.row = step(self.row, 3, touch),
            }
            Change::Moved.into()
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

    pub const ACTIONS: [&str; 7] = ["Delete", "Rename", "Move", "Details", "Use", "Draft", "Favorite"];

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
                Returned::Answer(Answer::Path(path)) => path.clone(),
                Returned::Answer(Answer::Trashed(number)) => Line::from_format(format_args!("trash {number}")),
                Returned::Answer(Answer::Deleted) => Line::of("deleted"),
                Returned::Answer(Answer::NotDone(_)) => Line::of("not done"),
                Returned::NotOpened(ProblemCode::Busy) => Line::of(common::TOO_MANY.of(Language::English)),
                Returned::NotOpened(_) => Line::of("not here"),
            };
            Change::Returned.into()
        }

        /// What was heard of the last errand is only news.
        fn fold(&self) -> Option<Spot> {
            Some(Spot::new("things").about(self.folder.clone()).on_row(self.row))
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
                Errand::Pick(_) => "",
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
            let is_mine = !matches!(errand, Errand::Pick(_));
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
                    let question = Question { icon: Icon::Warning, thing: name, answers, selected: self.selected };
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
            let other = |path: &str| Answer::Path(Line::of(path));
            self.answer = Some(match &self.errand {
                Errand::Delete(thing) if thing.path.as_str().starts_with("/ext/infrared") => Answer::Deleted,
                Errand::Delete(thing) if thing.path.as_str().starts_with("/ext/subghz") => {
                    Answer::NotDone(ProblemCode::NoCard)
                }
                Errand::Delete(_) => Answer::Trashed(7),
                Errand::Name(_) => other("/ext/nfc/Porta.nfc"),
                Errand::Place(_) => other("/ext/nfc/Trabalho/Casa.nfc"),
                Errand::TakeOver(_) | Errand::Pick(_) | Errand::Details(_) => Answer::Yes,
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
            self.is_refused = with == Returned::NotOpened(ProblemCode::Busy);
            Change::Returned.into()
        }

        fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
            give("", Self { is_refused: false });
        }
    }
}

pub struct Device {
    pub shell: Shell<System>,
    now: u32,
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
