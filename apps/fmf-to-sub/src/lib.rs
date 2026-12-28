// SPDX-License-Identifier: GPL-3.0-only

//! Turns a song into a Sub-GHz recording, which another Flipper plays when it hears it. It never sends anything itself.

#![no_std]
#![forbid(unsafe_code)]

mod convert;
mod icon;
mod settings;
mod words;

pub mod song;
pub mod tone;

use oxiflipper_design::{
    Action, Content, Detail, Icon, Journey, Key, Line, List, Message, Name, Page, Picture, Question, Row, Scroll,
    Signal, Touch, View, step,
};
use oxiflipper_kit::{About, Answer, App, Ask, Both, Card, Change, Fault, Group, Language, License, Origin, Scene};
use oxiflipper_kit::{Right, Rights, Step, Trouble, With, file_named, name_of};

use convert::{Conversion, Went, discard, give_name};
use settings::{Setting, Settings};
use words::{WORDS, Words};

/// Where the Music Player has its songs, as in Momentum.
const SONGS: &str = "/ext/apps_data/music_player";
const FOLDER: &str = "/ext/subghz/";
const ENDS: &str = ".sub";

pub struct FmfToSub {
    screen: Screen,
    home: usize,
    settings: Settings,
    /// They are not on the card yet.
    has_changed: bool,
    /// The song that was chosen last, so that the list opens on it.
    last: Option<Line>,
}

#[expect(clippy::large_enum_variant, reason = "there is no heap")]
enum Screen {
    Home,
    Help(Scroll),
    Converting(Conversion),
    /// The recording is made, and another file has its name. The answers are those of [`answers`].
    IsThere {
        selected: usize,
    },
    Saved,
    Silent,
    Problem(Fault),
}

/// The rows of the first screen, in order.
#[derive(Clone, Copy)]
enum Home {
    Song,
    Setting(Setting),
    Help,
}

const HOME: [Home; 5] = [
    Home::Song,
    Home::Setting(Setting::Frequency),
    Home::Setting(Setting::Modulation),
    Home::Setting(Setting::Keys),
    Home::Help,
];

fn answers(words: &Words) -> [Action<'_>; 2] {
    [Action::press(words.keep), Action::press(words.replace)]
}

const fn message<'a>(icon: Icon, heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Picture::Icon(icon), heading, body, progress: None }
}

impl FmfToSub {
    fn choose(&self, words: &'static Words) -> Change {
        // Those of Momentum have any ending, and the person sees which.
        let (title, empty, at) = (words.which, words.no_songs, self.last.clone());
        Change::Ask(Ask::Browse { title, ends: &[], empty, top: SONGS, at })
    }

    fn begin(&mut self, song: &Line, with: &mut With<'_>) -> Change {
        self.last = Some(song.clone());
        self.save_settings(with);
        self.screen = match Conversion::begin(with.files, song, &self.settings.radio(), with.now) {
            Ok(conversion) => Screen::Converting(conversion),
            Err(fault) => {
                discard(with.files);
                Screen::Problem(fault)
            }
        };
        Change::Opened
    }

    /// The recording of the song that was chosen last, without its ending.
    fn name(&self) -> Line {
        self.settings.name(self.last.as_ref().map_or("", Line::as_str))
    }

    fn end(&mut self, replaces: bool, with: &mut With<'_>) -> Change {
        let folder = Line::from_format(format_args!("{FOLDER}"));
        let given = file_named(self.name().as_str(), ENDS, Some(&folder))
            .and_then(|name| give_name(with.files, name.as_str(), replaces));
        match given {
            Ok(()) => {
                self.screen = Screen::Saved;
                Change::Says(Signal::Done)
            }
            Err(Trouble::Taken) => {
                self.screen = Screen::IsThere { selected: 0 };
                Change::Says(Signal::Attention)
            }
            Err(trouble) => self.fail(trouble.into(), with),
        }
    }

    fn fail(&mut self, fault: Fault, with: &mut With<'_>) -> Change {
        discard(with.files);
        self.screen = Screen::Problem(fault);
        Change::Says(Signal::Failed)
    }

    fn save_settings(&mut self, with: &mut With<'_>) {
        if self.has_changed {
            self.settings.save(with.files);
            self.has_changed = false;
        }
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, words: &'static Words) -> Change {
        let goes_back = matches!(touch, Touch::Press(Key::Left) | Touch::Repeat(Key::Left));
        let goes_on = matches!(touch, Touch::Press(Key::Right) | Touch::Repeat(Key::Right));
        match HOME[self.home] {
            Home::Song if is_ok => return self.choose(words),
            Home::Help if is_ok => {
                self.screen = Screen::Help(Scroll::default());
                return Change::Opened;
            }
            Home::Setting(setting) if is_ok || goes_back || goes_on => {
                self.settings.change(setting, goes_back);
                self.has_changed = true;
            }
            _ => self.home = step(self.home, HOME.len(), touch),
        }
        Change::Moved
    }

    fn show_home(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let mut choice = |name: &str, value: &str| {
                show(Row::new(name, Action::press(words.change)).detail(Detail::Choice(value.into())));
            };
            match HOME[at] {
                Home::Setting(Setting::Frequency) => {
                    choice(words.frequency, self.settings.megahertz(language).as_str());
                }
                Home::Setting(Setting::Modulation) => choice(words.modulation, self.settings.modulation()),
                Home::Setting(Setting::Keys) => {
                    choice(words.keys, self.settings.keys().as_ref().map_or(words.no_keys, Line::as_str));
                }
                Home::Song => show(Row::new(words.song, Action::press(words.open)).icon(Icon::Sound)),
                Home::Help => show(Row::new(words.help, Action::press(words.read)).icon(Icon::Info)),
            }
        };
        let list = List { count: HOME.len(), selected: self.home, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }
}

impl App for FmfToSub {
    const ABOUT: About = About {
        id: "fmf_to_sub",
        name: Both { english: "Music to Sub-GHz", portuguese: "Música em Sub-GHz" },
        purpose: Both {
            english: "Turns a song into a signal for a radio",
            portuguese: "Transforma uma música num sinal de rádio",
        },
        group: Group::SubGhz,
        folder: "fmf_to_sub",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/fmf_to_sub",
            authors: "Derek Jamison (@codeallnight)",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[".fmf", "apps_data/music_player/*.txt"];

    const RIGHTS: Rights = Rights::NONE.with(Right::Write);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: SONG, steps: &[] },
        Scene {
            name: "all of the keys",
            card: SONG,
            steps: &[Step::Press(Key::Up), Step::Press(Key::Up), Step::Press(Key::Left)],
        },
        Scene { name: "how it works", card: SONG, steps: &[Step::Press(Key::Up), Step::Press(Key::Ok)] },
        Scene { name: "the songs", card: SONG, steps: &[Step::Press(Key::Ok)] },
        Scene { name: "a long song on its way", card: LONG, steps: CONVERT },
        Scene { name: "it is saved", card: SONG, steps: CONVERT },
        Scene {
            name: "one for a FlipBoard is saved",
            card: SONG,
            steps: &[
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "there is one from before",
            card: SONG,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
        Scene {
            name: "a file that is no song",
            card: Card::In(&[("/ext/apps_data/music_player/Notes.txt", "Buy strings\n")]),
            steps: CONVERT,
        },
        Scene {
            name: "a song without notes",
            card: Card::In(&[("/ext/apps_data/music_player/Rest.txt", "Rest:d=4,o=5,b=100:")]),
            steps: CONVERT,
        },
        Scene { name: "no songs", card: Card::In(&[]), steps: &[Step::Press(Key::Ok)] },
        Scene { name: "no card", card: Card::Out, steps: &[Step::Press(Key::Ok)] },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let settings = Settings::read(with.files);
        let mut app = Self { screen: Screen::Home, home: 0, settings, has_changed: false, last: None };
        if let Some(file) = file {
            app.begin(&Line::from_format(format_args!("{file}")), with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let name = Line::from_format(format_args!("{}{ENDS}", self.name().as_str()));
        let mut offer = |title: &str, message: Message<'_>, action: &str| {
            let action = Some(Action::press(action));
            show(&View { action, ..View::new(title, Content::Message(message)) });
        };
        match &self.screen {
            Screen::Home => self.show_home(language, show),
            Screen::Help(scroll) => show(&View::new(words.help, Content::Page(Page::new(words.text, scroll)))),
            Screen::Converting(conversion) => {
                let body = name_of(conversion.source().as_str(), "");
                let journey = Journey { heading: words.converting, body, percent: conversion.percent() };
                show(&View { back: Some(words.stops), ..View::new(words.title, Content::Journey(journey)) });
            }
            Screen::IsThere { selected } => {
                let (thing, answers) = (Name(name.as_str()), answers(words));
                let question =
                    Question { icon: Icon::Radio, thing, words: "", by: "", answers: &answers, selected: *selected };
                show(&View::new(words.is_there, Content::Question(question)));
            }
            Screen::Saved => {
                let ([before, after], megahertz) = (words.saved_body, self.settings.megahertz(language));
                let body = Line::from_format(format_args!("{before}{}{after}", megahertz.as_str()));
                offer(name.as_str(), message(Icon::Check, words.saved, body.as_str()), words.another);
            }
            Screen::Silent => {
                offer(words.title, message(Icon::Warning, words.silent, words.silent_body), words.another);
            }
            Screen::Problem(fault) => offer(words.title, fault.message(language), words.another),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match &mut self.screen {
            Screen::Home => self.touch_home(touch, is_ok, words),
            Screen::Help(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::IsThere { selected: 0 } if is_ok => {
                discard(with.files);
                self.screen = Screen::Home;
                Change::Returned
            }
            Screen::IsThere { .. } if is_ok => self.end(true, with),
            Screen::IsThere { selected } => {
                *selected = step(*selected, answers(words).len(), touch);
                Change::Moved
            }
            Screen::Saved | Screen::Silent | Screen::Problem(_) if is_ok => self.choose(words),
            Screen::Converting(_) | Screen::Saved | Screen::Silent | Screen::Problem(_) => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match self.screen {
            Screen::Home => return None,
            Screen::Converting(_) | Screen::IsThere { .. } => discard(with.files),
            Screen::Help(_) | Screen::Saved | Screen::Silent | Screen::Problem(_) => {}
        }
        self.screen = Screen::Home;
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.begin(file, with),
            _ => Change::Returned,
        }
    }

    fn wakes(&self) -> Option<u32> {
        // A time that is over is now.
        if let Screen::Converting(conversion) = &self.screen { Some(conversion.began) } else { None }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let Screen::Converting(conversion) = &mut self.screen else { return Change::Stay };
        match conversion.go_on(with.files) {
            Ok(Went::On) => Change::Progress,
            Ok(Went::Over) => self.end(false, with),
            Ok(Went::Silent) => {
                discard(with.files);
                self.screen = Screen::Silent;
                Change::Says(Signal::Failed)
            }
            Err(fault) => self.fail(fault, with),
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        if matches!(self.screen, Screen::Converting(_) | Screen::IsThere { .. }) {
            discard(with.files);
        }
        self.save_settings(with);
    }
}

const CONVERT: &[Step] = &[Step::Press(Key::Ok), Step::Press(Key::Ok)];

const SONG: Card = Card::In(&[(
    "/ext/apps_data/music_player/Scale.fmf",
    "Filetype: Flipper Music Format\nVersion: 0\nBPM: 240\nDuration: 8\nOctave: 5\nNotes: C, D, E, F, G\n",
)]);
const LONG: Card = Card::In(&[(
    "/ext/apps_data/music_player/Evening bells.txt",
    "Evening bells:d=1,o=6,b=90:c,e,g,c,e,g,c,e,g,c,e,g,c,e,g,c,e,g,c,e,g,c,e,g,c,e,g,c,e,g,c,e,g,c,e,g,c,e,g,c,e,g",
)]);
