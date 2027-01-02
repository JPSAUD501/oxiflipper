// SPDX-License-Identifier: GPL-3.0-only

//! Ciphers, hashes and encodings, to try and to learn. Each has its lesson, and what comes out can be saved, shown as a
//! QR code, read by a phone as an NFC tag, or go into the next one.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod aes;
mod bytes;
mod ciphers;
mod codes;
mod hashes;
mod icon;
mod lessons;
mod method;
mod parts;
mod rc4;
mod scenes;
mod sha2;
mod tag;
mod words;
mod work;

pub use bytes::{Bytes, LONGEST};
pub use codes::Code;
pub use lessons::lesson;
pub use method::{Group, Key, Keys, Method, Number, Phrase, Way};
pub use work::{Form, Input, Wrong};

use core::{mem, ops::Range};

use bytes::is_text;
use oxiflipper_design::{
    Action, Content, Detail, Icon, Key as Button, Line, List, Message, Name, Page, Picture, Question, Row, Scroll,
    Touch, View, cut, leap, step, within,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Change, Ending, Group as Kind, Language, License, News, Ntag, Origin, Over, Part,
    Refusal, Right, Rights, Scene, Shipped, Trouble, With, file_named,
};
use oxiflipper_qr::{LAST, Level, Mode};
use parts::{end, parts};
use words::{WORDS, Words};

/// Every text and every result is a file with this ending, as in Momentum's app.
const ENDS: &str = ".txt";

pub struct FlipCrypt {
    screen: Screen,
    keys: Keys,
    /// It is the same for every method, so one text can go through all of them.
    text: Bytes,
    /// The person typed it, and there is no file that has it or that gives it back.
    is_unsaved: bool,
    made: Bytes,
    form: Form,
    asked: Asked,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is only one of it")]
enum Screen {
    Home {
        selected: usize,
    },
    Methods {
        group: Group,
        selected: usize,
    },
    Method {
        method: Method,
        selected: usize,
    },
    /// What a method is, or the app. It is in the place of the result: up to here in English, and then in Portuguese.
    Lesson {
        about: lessons::About,
        english: usize,
        scroll: Scroll,
    },
    Setup {
        job: Job,
        selected: usize,
    },
    /// What of a text to change, when the keyboard does not take all of it.
    Parts {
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
    /// The device is a tag with the result.
    Tag {
        job: Job,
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
        then: Then,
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
    Method(Method),
    Setup(Job),
    Options(Job),
}

/// What the text would be lost for.
#[derive(Clone, Copy)]
enum Then {
    Leave,
    /// Another one is written.
    New(Job),
    /// One from a file takes its place.
    File(Job),
    /// The result does.
    Next(Job),
}

#[derive(Clone, Copy)]
enum Problem {
    Wrong(Wrong),
    TooLong,
    /// The file has something in it that is no text.
    NoText,
    Empty,
    CodeTooLong,
    TagTooLong,
    Tag(Refusal),
    Card(Trouble),
}

/// What the keyboard or the list of files was opened for.
enum Asked {
    Phrase(Phrase),
    /// For this part of the text.
    Text(Range<usize>),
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
    Tag,
    Next,
}

const USES: [Use; 4] = [Use::Save, Use::Code, Use::Tag, Use::Next];

impl Job {
    fn verb(self, words: &Words) -> &'static str {
        words.way(self.method.group(), self.way)
    }
}

fn line(text: &str) -> Line {
    Line::from_format(format_args!("{text}"))
}

/// The code with the largest dots, and then the one that reads best when it is dirty.
fn make_code(code: &mut oxiflipper_qr::Code, text: &[u8]) -> Option<()> {
    let mode = Mode::of(text);
    let version = (1..=LAST).find(|version| Level::Low.fits(mode, *version, text.len()))?;
    let level = Level::ALL.into_iter().rfind(|level| level.fits(mode, version, text.len()))?;
    code.become_one(text, mode, version, level).then_some(())
}

fn read(name: &str, text: &mut Bytes, with: &mut With<'_>) -> Result<(), Problem> {
    text.clear();
    text.add_file(name, with.files).map_err(Problem::Card)?;
    if text.is_cut() {
        return Err(Problem::TooLong);
    }
    match text.as_slice() {
        [] => Err(Problem::Empty),
        bytes if is_text(bytes) => Ok(()),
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

    /// Where its lesson is opened.
    fn learning(method: Method) -> Screen {
        Screen::Method { method, selected: method.group().ways().len() }
    }

    fn open_lesson(&mut self, about: lessons::About, with: &mut With<'_>) -> Change {
        self.made.clear();
        // Both of them, because the person may change the language while it is open.
        let read = self.made.add_file(lesson(about, Language::English).as_str(), with.files).and_then(|()| {
            let english = self.made.as_slice().len();
            self.made.add_file(lesson(about, Language::Portuguese).as_str(), with.files).map(|()| english)
        });
        match read {
            Ok(english) => self.open_screen(Screen::Lesson { about, english, scroll: Scroll::default() }),
            Err(trouble) => self.fail(Problem::Card(trouble), about.map_or(After::Home, After::Method)),
        }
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
        Change::Ask(Ask::Secret { title: words.phrase(phrase), longest: oxiflipper_design::LONGEST })
    }

    fn ask_text(&mut self, title: &'static str, part: Range<usize>, text: Line) -> Change {
        self.asked = Asked::Text(part);
        Change::Ask(Ask::Text { title, longest: oxiflipper_design::LONGEST, text })
    }

    /// This part of the text is in the keyboard, to be changed.
    fn ask_part(&mut self, title: &'static str, part: Range<usize>) -> Change {
        let text = line(cut(self.text.as_str(), part.clone()));
        self.ask_text(title, part, text)
    }

    /// Nothing that was there is in the keyboard.
    fn ask_new(&mut self, words: &Words) -> Change {
        self.ask_text(words.text, 0..self.text.as_slice().len(), Line::default())
    }

    fn change_text(&mut self, job: Job, words: &Words) -> Change {
        let part = |at| parts(self.text.as_str()).nth(at);
        match (part(0), part(1)) {
            (None, _) => self.ask_new(words),
            (Some(part), None) => self.ask_part(words.text, part),
            (Some(_), Some(_)) => self.open_screen(Screen::Parts { job, selected: 0 }),
        }
    }

    fn ask_file(&mut self, job: Job, words: &Words) -> Change {
        self.screen = self.setup(job);
        self.asked = Asked::File;
        Change::Ask(Ask::Browse {
            title: words.from_file,
            ends: &[ENDS],
            empty: words.no_file,
            top: "/ext",
            // The list opens in the folder of the app, where the results are.
            at: Some(line("/ext/apps_data/flip_crypt/")),
        })
    }

    /// Whether the text can be made again from the result, with the keys that are chosen.
    fn gives_back(&self, job: Job) -> bool {
        let (made, text) = ((self.made.as_str(), self.form), self.text.as_str());
        job.method.gives_back(job.way, &self.keys, made, text)
    }

    fn ask_whether(&mut self, then: Then) -> Change {
        self.open_screen(Screen::Sure { then, selected: 0 })
    }

    /// The text stays, and so does the person.
    fn keep(&self, then: Then) -> Screen {
        match then {
            Then::Leave => Screen::Home { selected: 0 },
            Then::New(job) => Screen::Parts { job, selected: parts(self.text.as_str()).count() },
            Then::File(job) => {
                let selected = self.needs(job).position(|need| matches!(need, Need::File)).unwrap_or(0);
                Screen::Setup { job, selected }
            }
            Then::Next(job) => Screen::Options { job, selected: Use::Next as usize },
        }
    }

    /// The text is still there until something else is.
    fn lose(&mut self, then: Then, words: &Words) -> Change {
        match then {
            Then::Leave => {
                self.text.clear();
                self.is_unsaved = false;
                self.screen = Screen::Home { selected: 0 };
                Change::Returned
            }
            Then::New(job) => {
                self.screen = self.setup(job);
                self.ask_new(words)
            }
            Then::File(job) => self.ask_file(job, words),
            Then::Next(job) => {
                self.is_unsaved = false;
                self.go_on(job)
            }
        }
    }

    /// What is missing is asked for first.
    fn work(&mut self, job: Job, words: &Words) -> Change {
        for need in self.needs(job) {
            match need {
                Need::Key(Key::Phrase(phrase)) if self.keys.phrase(phrase).as_str().is_empty() => {
                    return self.ask_phrase(phrase, words);
                }
                Need::Text if self.text.as_slice().is_empty() => return self.ask_new(words),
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
                self.is_unsaved = self.is_unsaved && !self.gives_back(job);
                self.open_screen(Screen::Saved { job, name: line(name) })
            }
            Err(trouble) => self.fail(Problem::Card(trouble), After::Options(job)),
        }
    }

    /// The result becomes the text, and the person chooses what to do with it.
    fn go_on(&mut self, job: Job) -> Change {
        mem::swap(&mut self.text, &mut self.made);
        let screen = match (job.method.group(), job.way) {
            (Group::Hashes, _) => Self::methods(job.method),
            (_, Way::To) => Self::method(job.method, Way::From),
            (_, Way::From) => Self::method(job.method, Way::To),
        };
        self.open_screen(screen)
    }

    /// The device is a tag from now on, until the person goes back.
    #[inline(never)] // The memory of the tag is on the stack.
    fn be_tag(&mut self, job: Job, with: &mut With<'_>) -> Change {
        let mut tag = Ntag::EMPTY;
        let Some(length) = tag::write(self.made.as_str(), with.language, tag.memory()) else {
            return self.fail(Problem::TagTooLong, After::Options(job));
        };
        // The number of NXP comes first, and then any. A tag that looks new each time is read each time.
        let random: [u8; 6] = core::array::from_fn(|_| with.random.below(256) as u8);
        let [a, b, c, d, e, f] = random;
        match tag.be(with.hardware.nfc(), [4, a, b, c, d, e, f], length) {
            Ok(()) => self.open_screen(Screen::Tag { job }),
            Err(refusal) => self.fail(Problem::Tag(refusal), After::Options(job)),
        }
    }

    /// It is made where it stays.
    fn show_code(&mut self, job: Job) -> Change {
        self.screen = Screen::Code { job, code: oxiflipper_qr::Code::EMPTY };
        if let Screen::Code { code, .. } = &mut self.screen
            && make_code(code, self.made.as_slice()).is_some()
        {
            return Change::Opened;
        }
        self.fail(Problem::CodeTooLong, After::Options(job))
    }

    fn use_result(&mut self, chosen: Use, job: Job, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match chosen {
            Use::Save => {
                self.asked = Asked::Name;
                let name = with.new_name(job.method.name(with.language));
                Change::Ask(Ask::Name { title: words.name, ends: ENDS, name, own: None })
            }
            Use::Code => self.show_code(job),
            Use::Tag => self.be_tag(job, with),
            Use::Next if self.is_unsaved && !self.gives_back(job) => self.ask_whether(Then::Next(job)),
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
            Some(Need::Text) if is_ok => self.change_text(job, words),
            Some(Need::More) if is_ok => self.ask_part(words.write_more, end(self.text.as_str())),
            Some(Need::File) if is_ok && self.is_unsaved => self.ask_whether(Then::File(job)),
            Some(Need::File) if is_ok => self.ask_file(job, words),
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
                // How long it is tells who typed it whether all of it is there.
                Need::Key(key @ Key::Phrase(phrase)) => {
                    let count = self.keys.phrase(phrase).as_str().chars().count();
                    let letters = words.letters[usize::from(count != 1)];
                    let length = Line::from_format(format_args!("{count} {letters}"));
                    given(words.key(key), if count == 0 { "" } else { length.as_str() }, show);
                }
                Need::Text => given(words.text, self.beginning().as_str(), show),
                Need::More => show(Row::new(words.write_more, Action::press(words.write))),
                Need::File => show(Row::new(words.from_file, Action::press(words.open))),
                Need::Work => show(Row::of(Action::press(job.verb(words)))),
            }
        };
        let list = List { count: self.needs(job).count(), selected, row: &row, empty: None };
        show(&View::new(job.method.name(language), Content::List(list)));
    }

    /// As much as the keyboard takes, which is enough to know which text it is.
    fn beginning(&self) -> Line {
        let text = self.text.as_str();
        let mut parts = parts(text);
        let first = parts.next().map_or("", |part| cut(text, part));
        Line::from_format(format_args!("{first}{}", if parts.next().is_some() { "..." } else { "" }))
    }

    /// The file that was chosen, or the text from before when it does not open. No result is on the screen, so its
    /// place is free.
    fn load(&mut self, name: &str, with: &mut With<'_>) -> Result<(), Problem> {
        read(name, &mut self.made, with)?;
        mem::swap(&mut self.text, &mut self.made);
        self.is_unsaved = false;
        Ok(())
    }

    fn type_text(&mut self, text: &str, part: Range<usize>, job: Job) -> Change {
        if self.text.as_str().get(part.clone()) != Some(text) {
            if !self.text.replace(part, text.as_bytes()) {
                return self.fail(Problem::TooLong, After::Setup(job));
            }
            self.is_unsaved = true;
        }
        let count = parts(self.text.as_str()).count();
        match &mut self.screen {
            // Whoever changes one part may want to change the next one.
            Screen::Parts { selected, .. } if count > 1 => *selected = within(*selected, count),
            _ => self.screen = self.setup(job),
        }
        Change::Returned
    }
}

fn show_problem(problem: Problem, title: &str, language: Language, show: &mut dyn FnMut(&View<'_>)) {
    let words = WORDS.of(language);
    let numbered = |[before, after]: [&str; 2], count: usize| Line::from_format(format_args!("{before}{count}{after}"));
    let body;
    let (heading, body) = match problem {
        Problem::Card(trouble) => return show(&View::new(title, Content::Message(trouble.message(language)))),
        Problem::Tag(refusal) => return show(&View::new(title, Content::Message(refusal.message(language)))),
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
        Problem::Wrong(Wrong::TooLong) => (words.result_too_long, words.result_too_long_body),
        Problem::TooLong => {
            body = numbered(words.too_long_body, LONGEST);
            (words.too_long, body.as_str())
        }
        Problem::NoText => (words.no_text, words.no_text_body),
        Problem::Empty => (words.empty, words.empty_body),
        Problem::CodeTooLong => (words.code_too_long, words.code_too_long_body),
        Problem::TagTooLong => {
            body = numbered(words.too_long_body, tag::ROOM);
            (words.tag_too_long, body.as_str())
        }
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
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    /// To be a tag.
    const RIGHTS: Rights = Rights::NONE.with(Right::Card);
    const UNUSED: &'static [Part] = &[Part::Rfid, Part::ContactKey];
    const FILES: &'static [Shipped] = lessons::LESSONS;

    const OPENS: &'static [&'static str] = &[ENDS];

    const SCENES: &'static [Scene] = scenes::SCENES;

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self {
            screen: Screen::Home { selected: 0 },
            keys: Keys::default(),
            text: Bytes::default(),
            is_unsaved: false,
            made: Bytes::default(),
            form: Form::Text,
            asked: Asked::Name,
        }
    }

    fn opened(&mut self, file: Option<&str>, with: &mut With<'_>) {
        // With a file, its text is there for whatever the person chooses.
        if let Some(problem) = file.and_then(|file| self.load(file, with).err()) {
            self.screen = Screen::Problem { problem, after: After::Home };
        }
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
            Screen::Lesson { about, english, scroll } => {
                let lesson = self.made.as_str();
                let lesson = match language {
                    Language::English => cut(lesson, ..*english),
                    Language::Portuguese => cut(lesson, *english..),
                };
                let title = about.map_or(words.about, |method| method.name(language));
                show(&View::new(title, Content::Page(Page::new(lesson, scroll))));
            }
            Screen::Setup { job, selected } => self.show_setup(*job, *selected, language, show),
            Screen::Parts { selected, .. } => {
                let text = self.text.as_str();
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match parts(text).nth(at) {
                        Some(part) => Row::new(Name(cut(text, part)), Action::press(words.change)),
                        None => Row::of(Action::press(words.write_new)),
                    });
                };
                let count = parts(text).count() + 1;
                let list = List { count, selected: within(*selected, count), row: &row, empty: None };
                show(&View::new(words.text, Content::List(list)));
            }
            Screen::Result { job, scroll } => {
                let title = if self.form == Form::Bytes { words.bytes } else { job.method.name(language) };
                let page = Content::Page(Page::new(self.made.as_str(), scroll));
                show(&View { action: Some(Action::press(words.options)), ..View::new(title, page) });
            }
            Screen::Options { job, selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match USES[at] {
                        Use::Save => Row::of(Action::press(words.save)),
                        Use::Code => Row::new(words.show_code, Action::press(words.show)),
                        Use::Tag => Row::new(words.tag, Action::press(words.start).sends()),
                        Use::Next => Row::new(words.use_it, Action::press(words.use_action)),
                    });
                };
                let list = List { count: USES.len(), selected: *selected, row: &row, empty: None };
                show(&View::new(Name(job.method.name(language)), Content::Menu(list)));
            }
            Screen::Code { job, code } => {
                let name = job.method.name(language);
                let note = Some(Name(self.made.as_str()).into());
                show(&View { note, ..View::new(name, Content::Drawing(&|canvas| code.draw(canvas))) });
            }
            Screen::Tag { job } => {
                let picture = Picture::Emitting(Icon::Card);
                let message = Message { picture, heading: words.hold, body: words.hold_body, progress: None };
                show(&View::new(job.method.name(language), Content::Message(message)));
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
                    After::Method(method) => method.name(language),
                    After::Setup(job) | After::Options(job) => job.method.name(language),
                };
                show_problem(*problem, title, language, show);
            }
            Screen::Sure { selected, .. } => {
                let answers = [Action::press(words.keep), Action::press(words.lose)];
                let beginning = self.beginning();
                let thing = Name(beginning.as_str());
                let question =
                    Question { icon: Icon::Pencil, thing, words: "", by: "", answers: &answers, selected: *selected };
                show(&View::new(words.lose_it, Content::Question(question)));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match &mut self.screen {
            Screen::Home { selected } if is_ok => match Group::ALL.get(*selected) {
                Some(group) => self.open_screen(Screen::Methods { group: *group, selected: 0 }),
                None => self.open_lesson(None, with),
            },
            Screen::Home { selected } => {
                *selected = step(*selected, Group::ALL.len() + 1, touch);
                Change::Moved
            }
            Screen::Result { job, .. } if is_ok => {
                let job = *job;
                self.open_screen(Screen::Options { job, selected: 0 })
            }
            Screen::Lesson { scroll, .. } | Screen::Result { scroll, .. } => {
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
                let Some(way) = ways.get(*selected) else { return self.open_lesson(Some(method), with) };
                let screen = self.setup(Job { method, way: *way });
                self.open_screen(screen)
            }
            Screen::Setup { job, selected } => {
                let (job, selected) = (*job, *selected);
                self.touch_setup(job, selected, touch, is_ok, words)
            }
            Screen::Parts { job, selected } => {
                let (job, text) = (*job, self.text.as_str());
                if !is_ok {
                    *selected = leap(*selected, parts(text).count() + 1, touch);
                    return Change::Moved;
                }
                let part = parts(text).nth(*selected);
                match part {
                    Some(part) => self.ask_part(words.text, part),
                    None if self.is_unsaved => self.ask_whether(Then::New(job)),
                    None => {
                        self.screen = self.setup(job);
                        self.ask_new(words)
                    }
                }
            }
            Screen::Options { job, selected } => {
                let (job, chosen) = (*job, USES.get(*selected).copied());
                match chosen {
                    Some(chosen) if is_ok => self.use_result(chosen, job, with),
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
            Screen::Sure { then, selected: 0 } if is_ok => {
                let then = *then;
                self.screen = self.keep(then);
                Change::Returned
            }
            Screen::Sure { then, .. } if is_ok => {
                let then = *then;
                self.lose(then, words)
            }
            Screen::Sure { selected, .. } => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            Screen::Code { .. } | Screen::Tag { .. } | Screen::Saved { .. } | Screen::Problem { .. } => Change::Stay,
        }
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.screen = match &self.screen {
            Screen::Home { .. } if self.is_unsaved => return Some(self.ask_whether(Then::Leave)),
            Screen::Home { .. } => return None,
            Screen::Methods { group, .. } => Screen::Home { selected: *group as usize },
            Screen::Method { method, .. } => Self::methods(*method),
            Screen::Lesson { about: None, .. } => Screen::Home { selected: Group::ALL.len() },
            Screen::Lesson { about: Some(method), .. } => Self::learning(*method),
            Screen::Setup { job, .. } => Self::method(job.method, job.way),
            Screen::Parts { job, .. } | Screen::Result { job, .. } => self.setup(*job),
            Screen::Options { job, .. } => Screen::Result { job: *job, scroll: Scroll::default() },
            Screen::Code { job, .. } => Screen::Options { job: *job, selected: Use::Code as usize },
            Screen::Tag { job } => Screen::Options { job: *job, selected: Use::Tag as usize },
            Screen::Saved { job, .. } => Screen::Options { job: *job, selected: 0 },
            Screen::Problem { after, .. } => match *after {
                After::Home => Screen::Home { selected: 0 },
                After::Method(method) => Self::learning(method),
                After::Setup(job) => self.setup(job),
                After::Options(job) => Screen::Options { job, selected: 0 },
            },
            Screen::Sure { then, .. } => self.keep(*then),
        };
        Some(Change::Returned)
    }

    fn news(&mut self, news: News<'_>, _with: &mut With<'_>) -> Change {
        match (news, &self.screen) {
            (News::Ended(Part::Nfc, Ending::Refused(refusal)), Screen::Tag { job }) => {
                let job = *job;
                self.fail(Problem::Tag(refusal), After::Options(job))
            }
            (News::Ended(Part::Nfc, _), Screen::Tag { job }) => {
                self.screen = Screen::Options { job: *job, selected: Use::Tag as usize };
                Change::Returned
            }
            _ => Change::Stay,
        }
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        let (Screen::Setup { job, .. } | Screen::Parts { job, .. } | Screen::Options { job, .. }) = self.screen else {
            return Change::Returned;
        };
        match (answer, &self.asked) {
            (Answer::Name(name), _) => self.save(name, job, with),
            (Answer::File(file), _) => match self.load(file.as_str(), with) {
                Ok(()) => {
                    self.screen = self.setup(job);
                    Change::Returned
                }
                Err(problem) => self.fail(problem, After::Setup(job)),
            },
            (Answer::Secret(text), Asked::Phrase(phrase)) => {
                self.keys.set_phrase(*phrase, text);
                self.screen = self.setup(job);
                Change::Returned
            }
            (Answer::Text(text), Asked::Text(part)) => self.type_text(text, part.clone(), job),
            _ => Change::Returned,
        }
    }

    /// Whoever reads the code needs the light, for as long as it takes.
    fn keeps_light(&self) -> bool {
        matches!(self.screen, Screen::Code { .. })
    }
}
