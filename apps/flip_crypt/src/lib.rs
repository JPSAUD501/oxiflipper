// SPDX-License-Identifier: GPL-3.0-only

//! Ciphers, hashes and encodings, to try and to learn. Each has its lesson, and what comes out can be saved, shown as a
//! QR code, or go into the next one.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod bytes;
mod ciphers;
mod codes;
mod hashes;
mod lessons;
mod method;
mod scenes;
mod sha2;
mod words;
mod work;

pub use bytes::{LONGEST, Made};
pub use codes::Code;
pub use method::{Group, Key, Keys, Method, Number, Phrase, Way};
pub use work::{Form, Input, Wrong};

use bytes::{Bytes, is_text};
use oxiflipper_design::{
    Action, Area, Canvas, Content, Detail, Icon, Ink, Key as Button, Line, List, Message, Name, Page, Picture,
    Question, Row, Scroll, Touch, View, leap, step,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Change, Group as Kind, Language, License, Origin, Over, Scene, Trouble, With,
    file_named,
};
use oxiflipper_qr::{LAST, Level, Mode};
use words::{WORDS, Words};

/// Every text and every result is a file with this ending, as in Momentum's app.
const ENDS: &str = ".txt";

pub struct FlipCrypt {
    screen: Screen,
    keys: Keys,
    /// It is the same for every method, so one text can go through all of them.
    text: Bytes<LONGEST>,
    /// The person typed it, and nothing was saved since.
    is_new: bool,
    made: Made,
    form: Form,
    asked: Asked,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is only one of it")]
enum Screen {
    Home {
        selected: usize,
    },
    About(Scroll),
    Methods {
        group: Group,
        selected: usize,
    },
    Method {
        method: Method,
        selected: usize,
    },
    Lesson {
        method: Method,
        scroll: Scroll,
    },
    Setup {
        job: Job,
        selected: usize,
    },
    Result {
        job: Job,
        scroll: Scroll,
    },
    Options {
        job: Job,
        selected: usize,
    },
    Code {
        job: Job,
        code: oxiflipper_qr::Code,
    },
    Saved {
        job: Job,
        name: Line,
    },
    Problem {
        problem: Problem,
        after: After,
    },
    /// Whether to lose the text.
    Sure {
        selected: usize,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Job {
    method: Method,
    way: Way,
}

/// Where to go from a problem. What the person had is still there.
#[derive(Clone, Copy)]
enum After {
    Home,
    Setup(Job),
    Options(Job),
}

#[derive(Clone, Copy)]
enum Problem {
    Wrong(Wrong),
    TooLong,
    /// The file has something in it that is no text.
    NoText,
    Empty,
    CodeTooLong,
    Card(Trouble),
}

/// What the keyboard or the list of files was opened for.
#[derive(Clone, Copy)]
enum Asked {
    Phrase(Phrase),
    Text,
    More,
    File,
    Name,
}

/// A row of what a method needs.
#[derive(Clone, Copy)]
enum Need {
    Key(Key),
    Text,
    More,
    File,
    Work,
}

#[derive(Clone, Copy)]
enum Use {
    Save,
    Code,
    Next,
}

const USES: [Use; 3] = [Use::Save, Use::Code, Use::Next];

impl Job {
    fn verb(self, words: &Words) -> &'static str {
        words.way(self.method.group(), self.way)
    }
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

/// The code with the largest dots, and then the one that reads best when it is dirty.
fn code_of(text: &[u8]) -> Option<oxiflipper_qr::Code> {
    let mode = Mode::of(text);
    let version = (1..=LAST).find(|version| Level::Low.fits(mode, *version, text.len()))?;
    let level = Level::ALL.into_iter().rfind(|level| level.fits(mode, version, text.len()))?;
    oxiflipper_qr::Code::new(text, mode, version, level)
}

fn draw(code: &oxiflipper_qr::Code, canvas: &mut Canvas<'_>) {
    let area = canvas.area();
    let side = code.side() as i32;
    let dot = area.width.min(area.height) / side;
    let place = area.center(dot * side, dot * side);
    for (y, x) in (0..side).flat_map(|y| (0..side).map(move |x| (y, x))) {
        if code.is_dark(x as usize, y as usize) {
            canvas.fill(Area::new(place.x + x * dot, place.y + y * dot, dot, dot), Ink::Dark);
        }
    }
}

fn read(name: &str, with: &mut With<'_>) -> Result<Bytes<LONGEST>, Problem> {
    let mut text = Bytes::new();
    loop {
        let mut piece = [0; 128];
        let count = with.files.read(name, text.as_slice().len() as u32, &mut piece).map_err(Problem::Card)?;
        if count == 0 {
            break;
        }
        if !text.fits(count) {
            return Err(Problem::TooLong);
        }
        text.extend(&piece[..count]);
    }
    match text.as_slice() {
        [] => Err(Problem::Empty),
        bytes if is_text(bytes) => Ok(text),
        _ => Err(Problem::NoText),
    }
}

impl FlipCrypt {
    fn needs(&self, job: Job) -> impl Iterator<Item = Need> + use<> {
        let more = (!self.text.as_slice().is_empty()).then_some(Need::More);
        let keys = job.method.keys().iter().map(|key| Need::Key(*key));
        keys.chain([Need::Text]).chain(more).chain([Need::File, Need::Work])
    }

    /// The first thing that is missing, or the work when nothing is.
    fn setup(&self, job: Job) -> Screen {
        let has_text = !self.text.as_slice().is_empty();
        let is_open = |need: &Need| match need {
            Need::Key(Key::Phrase(phrase)) => self.keys.phrase(*phrase).as_str().is_empty(),
            // It has a value from the start, and the person sees it before they write.
            Need::Key(Key::Number(_)) | Need::Text => !has_text,
            Need::Work => true,
            Need::More | Need::File => false,
        };
        let selected = self.needs(job).position(|need| is_open(&need)).unwrap_or(0);
        Screen::Setup { job, selected }
    }

    fn method(method: Method, way: Way) -> Screen {
        Screen::Method { method, selected: way as usize }
    }

    fn methods(method: Method) -> Screen {
        let group = method.group();
        let selected = group.methods().iter().position(|other| *other == method).unwrap_or(0);
        Screen::Methods { group, selected }
    }

    fn open_screen(&mut self, screen: Screen) -> Change {
        self.screen = screen;
        Change::Opened
    }

    fn fail(&mut self, problem: Problem, after: After) -> Change {
        self.open_screen(Screen::Problem { problem, after })
    }

    fn ask_phrase(&mut self, phrase: Phrase, words: &Words) -> Change {
        self.asked = Asked::Phrase(phrase);
        let text = self.keys.phrase(phrase).clone();
        Change::Ask(Ask::Text { title: words.phrase(phrase), longest: oxiflipper_design::LONGEST, text })
    }

    fn ask_text(&mut self, asked: Asked, words: &Words) -> Change {
        self.asked = asked;
        let (title, text) = match asked {
            // One that is too long for the keyboard is there until another one is written.
            Asked::Text if self.text.as_str().chars().count() <= oxiflipper_design::LONGEST => {
                (words.text, line(self.text.as_str()))
            }
            Asked::Text => (words.text, Line::default()),
            _ => (words.write_more, Line::default()),
        };
        Change::Ask(Ask::Text { title, longest: oxiflipper_design::LONGEST, text })
    }

    /// What is missing is asked for first.
    fn work(&mut self, job: Job, words: &Words) -> Change {
        for need in self.needs(job) {
            match need {
                Need::Key(Key::Phrase(phrase)) if self.keys.phrase(phrase).as_str().is_empty() => {
                    return self.ask_phrase(phrase, words);
                }
                Need::Text if self.text.as_slice().is_empty() => return self.ask_text(Asked::Text, words),
                _ => {}
            }
        }
        let input = Input { way: job.way, keys: &self.keys, text: self.text.as_str() };
        match job.method.work(&input, &mut self.made) {
            Ok(form) => {
                self.form = form;
                self.open_screen(Screen::Result { job, scroll: Scroll::default() })
            }
            Err(wrong) => self.fail(Problem::Wrong(wrong), After::Setup(job)),
        }
    }

    fn save(&mut self, name: &str, job: Job, with: &mut With<'_>) -> Change {
        let mut rest = self.made.as_slice();
        let mut fill = |piece: &mut [u8]| {
            let (now, later) = rest.split_at(rest.len().min(piece.len()));
            piece[..now.len()].copy_from_slice(now);
            rest = later;
            now.len()
        };
        let saved =
            file_named(name, ENDS, None).and_then(|file| with.files.save(file.as_str(), Over::Nothing, &mut fill));
        match saved {
            Ok(()) => {
                self.is_new = false;
                self.open_screen(Screen::Saved { job, name: line(name) })
            }
            Err(trouble) => self.fail(Problem::Card(trouble), After::Options(job)),
        }
    }

    /// The result becomes the text, and the person chooses what to do with it.
    fn go_on(&mut self, job: Job) -> Change {
        let made = self.made.as_slice();
        if made.len() > LONGEST {
            return self.fail(Problem::TooLong, After::Options(job));
        }
        self.text.clear();
        self.text.extend(made);
        self.is_new = true;
        let screen = match (job.method.group(), job.way) {
            (Group::Hashes, _) => Self::methods(job.method),
            (_, Way::To) => Self::method(job.method, Way::From),
            (_, Way::From) => Self::method(job.method, Way::To),
        };
        self.open_screen(screen)
    }

    fn use_result(&mut self, chosen: Use, job: Job, words: &Words) -> Change {
        match chosen {
            Use::Save => {
                self.asked = Asked::Name;
                Change::Ask(Ask::Name { title: words.name, ends: ENDS, name: Line::default(), own: None })
            }
            Use::Code => match code_of(self.made.as_slice()) {
                Some(code) => self.open_screen(Screen::Code { job, code }),
                None => self.fail(Problem::CodeTooLong, After::Options(job)),
            },
            Use::Next => self.go_on(job),
        }
    }

    fn touch_setup(&mut self, job: Job, selected: usize, touch: Touch, is_ok: bool, words: &Words) -> Change {
        let is_back = matches!(touch, Touch::Press(Button::Left) | Touch::Repeat(Button::Left));
        let is_sideways = is_back || matches!(touch, Touch::Press(Button::Right) | Touch::Repeat(Button::Right));
        match self.needs(job).nth(selected) {
            Some(Need::Key(Key::Number(number))) if is_ok || is_sideways => {
                self.keys.step(number, is_back);
                Change::Moved
            }
            Some(Need::Key(Key::Phrase(phrase))) if is_ok => self.ask_phrase(phrase, words),
            Some(Need::Text) if is_ok => self.ask_text(Asked::Text, words),
            Some(Need::More) if is_ok => self.ask_text(Asked::More, words),
            Some(Need::File) if is_ok => {
                self.asked = Asked::File;
                Change::Ask(Ask::File { title: words.from_file, ends: ENDS, empty: words.no_file })
            }
            Some(Need::Work) if is_ok => self.work(job, words),
            _ => {
                self.screen = Screen::Setup { job, selected: step(selected, self.needs(job).count(), touch) };
                Change::Moved
            }
        }
    }

    fn show_setup(&self, job: Job, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let given = |name, text: &str, show: &mut dyn FnMut(Row<'_>)| {
            let action = Action::press(if text.is_empty() { words.write } else { words.change });
            let detail = if text.is_empty() { Detail::None } else { Detail::Text(Name(text).into()) };
            show(Row::new(name, action).detail(detail));
        };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(need) = self.needs(job).nth(at) else { return };
            match need {
                Need::Key(Key::Number(number)) => {
                    let value = Line::from_format(format_args!("{}", self.keys.number(number)));
                    let row = Row::new(words.number(number), Action::press(words.change));
                    show(row.detail(Detail::Choice(value.as_str().into())));
                }
                Need::Key(key @ Key::Phrase(phrase)) => given(words.key(key), self.keys.phrase(phrase).as_str(), show),
                Need::Text => given(words.text, self.text.as_str(), show),
                Need::More => show(Row::new(words.write_more, Action::press(words.write))),
                Need::File => show(Row::new(words.from_file, Action::press(words.open))),
                Need::Work => show(Row::of(Action::press(job.verb(words)))),
            }
        };
        let list = List { count: self.needs(job).count(), selected, row: &row, empty: None };
        show(&View::new(job.method.name(language), Content::List(list)));
    }

    /// The file that was chosen, or the text from before when it does not open.
    fn load(&mut self, name: &str, with: &mut With<'_>) -> Result<(), Problem> {
        self.text = read(name, with)?;
        self.is_new = false;
        Ok(())
    }

    fn type_text(&mut self, text: &str, is_more: bool, job: Job) -> Change {
        if is_more && !self.text.fits(text.len()) {
            return self.fail(Problem::TooLong, After::Setup(job));
        }
        if !is_more {
            self.text.clear();
        }
        self.text.extend(text.as_bytes());
        self.is_new = true;
        self.screen = self.setup(job);
        Change::Returned
    }
}

fn show_problem(problem: Problem, title: &str, language: Language, show: &mut dyn FnMut(&View<'_>)) {
    let words = WORDS.of(language);
    let numbered = |[before, after]: [&str; 2], count: usize| Line::from_format(format_args!("{before}{count}{after}"));
    let body;
    let (heading, body) = match problem {
        Problem::Card(trouble) => return show(&View::new(title, Content::Message(trouble.message(language)))),
        Problem::Wrong(Wrong::KeyLetters) => (words.key_letters, words.key_letters_body),
        Problem::Wrong(Wrong::KeyLength(count)) => {
            body = numbered(words.key_length_body, count);
            (words.key_length, body.as_str())
        }
        Problem::Wrong(Wrong::Code(code)) => words.not_code(code),
        Problem::Wrong(Wrong::Alone(count)) => {
            body = numbered(words.alone_body, count);
            (words.alone, body.as_str())
        }
        Problem::Wrong(Wrong::Nothing) => (words.nothing, words.nothing_body),
        Problem::TooLong => (words.too_long, words.too_long_body),
        Problem::NoText => (words.no_text, words.no_text_body),
        Problem::Empty => (words.empty, words.empty_body),
        Problem::CodeTooLong => (words.code_too_long, words.code_too_long_body),
    };
    let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
    show(&View::new(title, Content::Message(message)));
}

impl App for FlipCrypt {
    const ABOUT: About = About {
        id: "flip_crypt",
        name: Both { english: "FlipCrypt", portuguese: "FlipCrypt" },
        purpose: Both {
            english: "Ciphers, hashes and encodings, to try and to learn",
            portuguese: "Cifras, hashes e códigos, para testar e aprender",
        },
        group: Kind::Tools,
        folder: "flip_crypt",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Tyl3rA/FlipCrypt",
            authors: "Tyl3rA",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };

    const SCENES: &'static [Scene] = scenes::SCENES;

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let mut app = Self {
            screen: Screen::Home { selected: 0 },
            keys: Keys::default(),
            text: Bytes::new(),
            is_new: false,
            made: Made::new(),
            form: Form::Text,
            asked: Asked::Text,
        };
        // With a file, its text is there for whatever the person chooses.
        if let Some(problem) = file.and_then(|file| app.load(file, with).err()) {
            app.screen = Screen::Problem { problem, after: After::Home };
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let (open, read) = (Action::press(words.open), Action::press(words.read));
        match &self.screen {
            Screen::Home { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match Group::ALL.get(at) {
                        Some(Group::Ciphers) => Row::new(words.group(Group::Ciphers), open).icon(Icon::Lock),
                        Some(Group::Hashes) => Row::new(words.group(Group::Hashes), open).icon(Icon::Fob),
                        Some(Group::Encodings) => Row::new(words.group(Group::Encodings), open).icon(Icon::Keyboard),
                        None => Row::new(words.about, read).icon(Icon::Info),
                    });
                };
                let list = List { count: Group::ALL.len() + 1, selected: *selected, row: &row, empty: None };
                show(&View::new(words.title, Content::List(list)));
            }
            Screen::About(scroll) => {
                show(&View::new(words.about, Content::Page(Page { text: words.all_about, scroll })));
            }
            Screen::Methods { group, selected } => {
                let methods = group.methods();
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    methods.get(at).into_iter().for_each(|method| show(Row::new(method.name(language), open)));
                };
                let list = List { count: methods.len(), selected: *selected, row: &row, empty: None };
                show(&View::new(words.group(*group), Content::List(list)));
            }
            Screen::Method { method, selected } => {
                let group = method.group();
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match group.ways().get(at) {
                        Some(way) => Row::of(Action::press(words.way(group, *way))),
                        None => Row::new(words.learn, read),
                    });
                };
                let list = List { count: group.ways().len() + 1, selected: *selected, row: &row, empty: None };
                show(&View::new(method.name(language), Content::List(list)));
            }
            Screen::Lesson { method, scroll } => {
                let page = Page { text: method.lesson(language), scroll };
                show(&View::new(method.name(language), Content::Page(page)));
            }
            Screen::Setup { job, selected } => self.show_setup(*job, *selected, language, show),
            Screen::Result { job, scroll } => {
                let title = if self.form == Form::Bytes { words.bytes } else { job.method.name(language) };
                let page = Content::Page(Page { text: self.made.as_str(), scroll });
                show(&View { action: Some(Action::press(words.options)), ..View::new(title, page) });
            }
            Screen::Options { job, selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match USES[at] {
                        Use::Save => Row::of(Action::press(words.save)),
                        Use::Code => Row::new(words.show_code, Action::press(words.show)),
                        Use::Next => Row::new(words.use_it, Action::press(words.use_action)),
                    });
                };
                let list = List { count: USES.len(), selected: *selected, row: &row, empty: None };
                show(&View::new(job.method.name(language), Content::List(list)));
            }
            Screen::Code { job, code } => {
                show(&View::new(job.method.name(language), Content::Drawing(&|canvas| draw(code, canvas))));
            }
            Screen::Saved { name, .. } => {
                let picture = Picture::Icon(Icon::Check);
                let message = Message { picture, heading: words.saved, body: words.saved_body, progress: None };
                let view = View::new(Name(name.as_str()), Content::Message(message));
                show(&View { action: Some(Action::press(words.go_on)), ..view });
            }
            Screen::Problem { problem, after } => {
                let title = match after {
                    After::Home => words.title,
                    After::Setup(job) | After::Options(job) => job.method.name(language),
                };
                show_problem(*problem, title, language, show);
            }
            Screen::Sure { selected } => {
                let answers = [Action::press(words.keep), Action::press(words.lose)];
                let thing = Name(self.text.as_str());
                let question = Question { icon: Icon::Pencil, thing, answers: &answers, selected: *selected };
                show(&View::new(words.lose_it, Content::Question(question)));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match &mut self.screen {
            Screen::Home { selected } if is_ok => {
                let screen = match Group::ALL.get(*selected) {
                    Some(group) => Screen::Methods { group: *group, selected: 0 },
                    None => Screen::About(Scroll::default()),
                };
                self.open_screen(screen)
            }
            Screen::Home { selected } => {
                *selected = step(*selected, Group::ALL.len() + 1, touch);
                Change::Moved
            }
            Screen::Result { job, .. } if is_ok => {
                let job = *job;
                self.open_screen(Screen::Options { job, selected: 0 })
            }
            Screen::About(scroll) | Screen::Lesson { scroll, .. } | Screen::Result { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::Methods { group, selected } => {
                if let (true, Some(method)) = (is_ok, group.methods().get(*selected)) {
                    return self.open_screen(Self::method(*method, Way::To));
                }
                *selected = leap(*selected, group.methods().len(), touch);
                Change::Moved
            }
            Screen::Method { method, selected } => {
                let (method, ways) = (*method, method.group().ways());
                if !is_ok {
                    *selected = step(*selected, ways.len() + 1, touch);
                    return Change::Moved;
                }
                let screen = match ways.get(*selected) {
                    Some(way) => self.setup(Job { method, way: *way }),
                    None => Screen::Lesson { method, scroll: Scroll::default() },
                };
                self.open_screen(screen)
            }
            Screen::Setup { job, selected } => {
                let (job, selected) = (*job, *selected);
                self.touch_setup(job, selected, touch, is_ok, words)
            }
            Screen::Options { job, selected } => {
                let (job, chosen) = (*job, USES.get(*selected).copied());
                match chosen {
                    Some(chosen) if is_ok => self.use_result(chosen, job, words),
                    _ => {
                        *selected = step(*selected, USES.len(), touch);
                        Change::Moved
                    }
                }
            }
            Screen::Saved { job, .. } if is_ok => {
                self.screen = Screen::Options { job: *job, selected: 0 };
                Change::Returned
            }
            Screen::Sure { selected } if is_ok => {
                if *selected == 1 {
                    // The text goes with it, so there is nothing more to ask.
                    self.text.clear();
                    self.is_new = false;
                }
                self.screen = Screen::Home { selected: 0 };
                Change::Returned
            }
            Screen::Sure { selected } => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            Screen::Code { .. } | Screen::Saved { .. } | Screen::Problem { .. } => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.screen = match &self.screen {
            Screen::Home { .. } if self.is_new => {
                self.screen = Screen::Sure { selected: 0 };
                return Some(Change::Opened);
            }
            Screen::Home { .. } => return None,
            Screen::About(_) => Screen::Home { selected: Group::ALL.len() },
            Screen::Methods { group, .. } => Screen::Home { selected: *group as usize },
            Screen::Method { method, .. } => Self::methods(*method),
            Screen::Lesson { method, .. } => Screen::Method { method: *method, selected: method.group().ways().len() },
            Screen::Setup { job, .. } => Self::method(job.method, job.way),
            Screen::Result { job, .. } => self.setup(*job),
            Screen::Options { job, .. } => Screen::Result { job: *job, scroll: Scroll::default() },
            Screen::Code { job, .. } => Screen::Options { job: *job, selected: 1 },
            Screen::Saved { job, .. } => Screen::Options { job: *job, selected: 0 },
            Screen::Problem { after, .. } => match *after {
                After::Home => Screen::Home { selected: 0 },
                After::Setup(job) => self.setup(job),
                After::Options(job) => Screen::Options { job, selected: 0 },
            },
            Screen::Sure { .. } => Screen::Home { selected: 0 },
        };
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        let (Screen::Setup { job, .. } | Screen::Options { job, .. }) = self.screen else { return Change::Returned };
        match (answer, self.asked) {
            (Answer::Name(name), _) => self.save(name, job, with),
            (Answer::File(file), _) => match self.load(file.as_str(), with) {
                Ok(()) => {
                    self.screen = self.setup(job);
                    Change::Returned
                }
                Err(problem) => self.fail(problem, After::Setup(job)),
            },
            (Answer::Text(text), Asked::Phrase(phrase)) => {
                self.keys.set_phrase(phrase, line(text));
                self.screen = self.setup(job);
                Change::Returned
            }
            (Answer::Text(text), asked) => self.type_text(text, matches!(asked, Asked::More), job),
            _ => Change::Returned,
        }
    }

    /// Whoever reads the code needs the light, for as long as it takes.
    fn keeps_light(&self) -> bool {
        matches!(self.screen, Screen::Code { .. })
    }
}
