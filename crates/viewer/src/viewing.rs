// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Details, Drawing, Fact, Icon, Key, Line, List, Message, Name, Picture, Row,
    Scroll, Touch, View, step,
};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Change, Language, Rights, Scene, Trouble, With, name_of};

use crate::{document::Document, memory::Memory, words::WORDS};

/// What one app does with the file that is open. [`Viewing`] makes an app of it.
pub trait Viewer: Sized {
    const ABOUT: About;
    const RIGHTS: Rights = Rights::NONE;
    const ICON: Drawing<'static>;
    const SCENES: &'static [Scene];
    /// None is for every file.
    const ENDS: &'static [&'static str] = &[];
    /// What it opens when the person chose the file elsewhere. One for every file says nothing here, because then it
    /// would be asked about at each of them.
    const OPENS: &'static [&'static str] = Self::ENDS;
    /// What to open, while nothing is.
    const INVITE: Both<&'static str>;
    /// The rows of the menu that are its own.
    type Choice: Copy + 'static;

    /// `options` is what [`Viewer::options`] was the last time, or 0.
    fn new(options: u32) -> Self;

    fn options(&self) -> u32 {
        0
    }

    /// Another file is there, and it is not empty. `place` is how far into it the person was the last time.
    fn open(&mut self, place: u32, document: &mut Document, with: &mut With<'_>) -> Result<(), Problem>;

    fn place(&self) -> u32 {
        0
    }

    /// It has the whole display.
    fn draw(&self, document: &Document, language: Language, canvas: &mut Canvas<'_>);

    /// None is a touch that is nothing to it. OK then opens the menu.
    fn touch(&mut self, touch: Touch, document: &mut Document, with: &mut With<'_>) -> Result<Option<Change>, Problem>;

    /// Whether Back ended something here, so the file stays open.
    fn back(&mut self) -> bool {
        false
    }

    fn choices(&self) -> &'static [Self::Choice];

    /// One that is a setting has a [`Detail::Choice`] or a [`Detail::Switch`], and Left and Right choose it as well.
    fn row(&self, choice: Self::Choice, language: Language) -> Row<'static>;

    fn choose(&mut self, choice: Self::Choice, document: &mut Document, with: &mut With<'_>) -> Result<Next, Problem>;

    /// What came of a [`Next::Ask`]. The person is back at the file.
    fn answered(&mut self, _answer: Answer<'_>, _document: &mut Document, _with: &mut With<'_>) -> Result<(), Problem> {
        Ok(())
    }

    /// One more thing that is known of the file.
    fn fact(&self, _language: Language) -> Option<(&'static str, Line)> {
        None
    }

    /// Whether there is more to do with no key pressed, which [`Viewer::work`] does piece by piece.
    fn is_working(&self) -> bool {
        false
    }

    fn work(&mut self, _document: &mut Document, _with: &mut With<'_>) -> Result<(), Problem> {
        Ok(())
    }
}

/// What a row of the menu leads to.
#[expect(clippy::large_enum_variant, reason = "there is no heap, and it only goes to the caller")]
pub enum Next {
    /// The menu goes on.
    Menu,
    File,
    Ask(Ask),
}

/// Why something was not done.
#[derive(Clone, Copy, Debug)]
pub enum Problem {
    Card(Trouble),
    /// What happened, and what to do or to know.
    Said(&'static Both<[&'static str; 2]>),
}

impl From<Trouble> for Problem {
    fn from(trouble: Trouble) -> Self {
        Self::Card(trouble)
    }
}

const EMPTY: Both<[&str; 2]> = Both {
    english: [WORDS.english.empty, WORDS.english.empty_body],
    portuguese: [WORDS.portuguese.empty, WORDS.portuguese.empty_body],
};

/// An app that shows a file.
pub struct Viewing<V> {
    viewer: V,
    document: Option<Document>,
    screen: Screen,
    /// The row of the menu.
    selected: usize,
    last: Memory,
    /// It has just opened with no file, so the first thing is to choose one.
    begins: bool,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
    /// The time of the last call. What is waiting is late since then.
    now: u32,
}

enum Screen {
    Home,
    File,
    Menu,
    Facts(Scroll),
    Problem(Problem),
}

enum MenuRow<C> {
    Own(C),
    Open,
    Facts,
}

impl<V: Viewer> Viewing<V> {
    fn count(&self) -> usize {
        self.viewer.choices().len() + 2
    }

    fn menu_row(&self, at: usize) -> MenuRow<V::Choice> {
        let choices = self.viewer.choices();
        match choices.get(at) {
            Some(choice) => MenuRow::Own(*choice),
            None if at == choices.len() => MenuRow::Open,
            None => MenuRow::Facts,
        }
    }

    fn browse(&self, language: Language) -> Change {
        let words = WORDS.of(language);
        let at = self.document.as_ref().map(|document| line(document.name())).or_else(|| self.last.file.clone());
        Change::Ask(Ask::Browse { title: words.open_file, ends: V::ENDS, empty: words.none_yet, top: "/ext", at })
    }

    fn load(&mut self, file: &Line, with: &mut With<'_>) -> Result<(), Problem> {
        self.keep_place(with);
        (self.document, self.selected) = (None, 0);
        let mut document = Document::open(file, with.files)?;
        if document.size() == 0 {
            return Err(Problem::Said(&EMPTY));
        }
        let place = if self.last.file.as_ref() == Some(file) { self.last.place } else { 0 };
        self.viewer.open(place.min(document.size() - 1), &mut document, with)?;
        self.document = Some(document);
        Ok(())
    }

    /// Goes to the file, or says why not.
    fn follow(&mut self, done: Result<(), Problem>) -> Change {
        self.screen = match done {
            Ok(()) => Screen::File,
            Err(problem) => {
                // What the card did not give again cannot be shown.
                self.document = self.document.take().filter(Document::is_there);
                Screen::Problem(problem)
            }
        };
        Change::Opened
    }

    fn keep_place(&mut self, with: &mut With<'_>) {
        let options = self.viewer.options();
        let (file, place) = match &self.document {
            Some(document) => (Some(line(document.name())), self.viewer.place()),
            None => (self.last.file.clone(), self.last.place),
        };
        let last = Memory { file, place, options };
        if last != self.last {
            last.save(with.files);
            self.last = last;
        }
    }

    fn touch_menu(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let is_sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
        let row = self.menu_row(self.selected);
        let is_setting =
            |choice| matches!(self.viewer.row(choice, with.language).detail, Detail::Choice(_) | Detail::Switch(_));
        match (row, &mut self.document) {
            (MenuRow::Own(choice), Some(document)) if is_ok || is_sideways && is_setting(choice) => {
                match self.viewer.choose(choice, document, with) {
                    Ok(Next::Menu) => Change::Moved,
                    Ok(Next::File) => {
                        self.screen = Screen::File;
                        Change::Returned
                    }
                    Ok(Next::Ask(ask)) => {
                        // The file is there again when the person is done with that.
                        self.screen = Screen::File;
                        Change::Ask(ask)
                    }
                    Err(problem) => self.follow(Err(problem)),
                }
            }
            (MenuRow::Open, _) if is_ok => self.browse(with.language),
            (MenuRow::Facts, _) if is_ok => {
                self.screen = Screen::Facts(Scroll::default());
                Change::Opened
            }
            _ => {
                self.selected = step(self.selected, self.count(), touch);
                Change::Moved
            }
        }
    }

    fn show_menu(&self, document: &Document, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match self.menu_row(at) {
                MenuRow::Own(choice) => self.viewer.row(choice, language),
                MenuRow::Open => Row::of(Action::press(words.open)).icon(Icon::Folder),
                MenuRow::Facts => Row::of(Action::press(words.details)).icon(Icon::Info),
            });
        };
        let list = List { count: self.count(), selected: self.selected, row: &row, empty: None };
        show(&View::new(Name(name_of(document.name(), "")), Content::Menu(list)));
    }

    fn show_facts(&self, document: &Document, scroll: &Scroll, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let (folder, name) = document.name().rsplit_once('/').unwrap_or(("", document.name()));
        let size = document.size();
        let size = Line::from_format(format_args!("{size} {}, 0x{size:X}", words.bytes));
        let own = self.viewer.fact(language);
        let facts = [
            Fact::new(words.name, name),
            Fact::new(words.folder, folder),
            Fact::new(words.size, size.as_str()),
            own.as_ref().map_or(Fact::new("", ""), |(name, value)| Fact::new(name, value.as_str())),
        ];
        let facts = if own.is_some() { &facts } else { &facts[..3] };
        show(&View::new(words.details, Content::Details(Details { facts, scroll })));
    }

    fn show_home(language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let body = V::INVITE.of(language);
        let message = Message { picture: Picture::Icon(Icon::Folder), heading: words.no_file, body, progress: None };
        let view = View::new(*V::ABOUT.name.of(language), Content::Message(message));
        show(&View { action: Some(Action::press(words.open)), ..view });
    }

    fn show_problem(&self, problem: Problem, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let message = match problem {
            Problem::Card(trouble) => trouble.message(language),
            Problem::Said(words) => {
                let [heading, body] = *words.of(language);
                Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None }
            }
        };
        // With a file that is still open, Back goes there.
        let action = self.document.is_none().then_some(Action::press(WORDS.of(language).open));
        show(&View { action, ..View::new(*V::ABOUT.name.of(language), Content::Message(message)) });
    }
}

impl<V: Viewer> App for Viewing<V> {
    const ABOUT: About = V::ABOUT;
    const RIGHTS: Rights = V::RIGHTS;
    const ICON: Option<Drawing<'static>> = Some(V::ICON);
    const OPENS: &'static [&'static str] = V::OPENS;
    const SCENES: &'static [Scene] = V::SCENES;

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let last = Memory::read(with.files);
        let mut app = Self {
            viewer: V::new(last.options),
            document: None,
            screen: Screen::Home,
            selected: 0,
            last,
            begins: file.is_none(),
            has_no_home: file.is_some(),
            now: with.now,
        };
        if let Some(file) = file {
            let done = app.load(&line(file), with);
            app.follow(done);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        match (&self.screen, &self.document) {
            (Screen::Problem(problem), _) => self.show_problem(*problem, language, show),
            (Screen::Home, _) | (_, None) => Self::show_home(language, show),
            (Screen::File, Some(document)) => {
                let draw = |canvas: &mut Canvas<'_>| self.viewer.draw(document, language, canvas);
                show(&View::new(Name(name_of(document.name(), "")), Content::Drawing(&draw)));
            }
            (Screen::Menu, Some(document)) => self.show_menu(document, language, show),
            (Screen::Facts(scroll), Some(document)) => self.show_facts(document, scroll, language, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        self.now = with.now;
        match (&self.screen, &mut self.document) {
            (Screen::File, Some(document)) => match self.viewer.touch(touch, document, with) {
                Ok(Some(change)) => change,
                Ok(None) if matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok)) => {
                    // Its rows may be others than the last time.
                    (self.screen, self.selected) = (Screen::Menu, 0);
                    Change::Opened
                }
                Ok(None) => Change::Stay,
                Err(problem) => self.follow(Err(problem)),
            },
            (Screen::Menu, _) => self.touch_menu(touch, is_ok, with),
            (Screen::Facts(scroll), _) => {
                scroll.touch(touch);
                Change::Stay
            }
            _ if is_ok => self.browse(with.language),
            _ => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.now = with.now;
        self.screen = match self.screen {
            Screen::Home => return None,
            Screen::File if self.viewer.back() => return Some(Change::Keys),
            Screen::Menu => Screen::File,
            Screen::Facts(_) => Screen::Menu,
            Screen::Problem(_) if self.document.is_some() => Screen::File,
            Screen::File | Screen::Problem(_) if self.has_no_home => return None,
            Screen::File | Screen::Problem(_) => {
                self.keep_place(with);
                self.document = None;
                Screen::Home
            }
        };
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        self.now = with.now;
        match (answer, &mut self.document) {
            (Answer::Nothing, _) => Change::Returned,
            (Answer::File(file), _) => {
                let done = self.load(file, with);
                self.follow(done)
            }
            (answer, Some(document)) => match self.viewer.answered(answer, document, with) {
                Ok(()) => Change::Returned,
                Err(problem) => self.follow(Err(problem)),
            },
            _ => Change::Returned,
        }
    }

    fn wakes(&self) -> Option<u32> {
        let is_working = self.document.is_some() && self.viewer.is_working();
        (self.begins || is_working).then_some(self.now)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.now = with.now;
        if core::mem::take(&mut self.begins) {
            return self.browse(with.language);
        }
        let Some(document) = &mut self.document else { return Change::Stay };
        match self.viewer.work(document, with) {
            Ok(()) => Change::Progress,
            Err(problem) => self.follow(Err(problem)),
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep_place(with);
    }
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}
