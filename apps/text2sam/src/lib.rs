// SPDX-License-Identifier: GPL-3.0-only

//! A robot reads a text aloud, in the manner of the SAM program of 1982. The voice is in `oxiflipper-voice`.

#![no_std]
#![forbid(unsafe_code)]

mod face;
mod talk;
mod text;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List, Message, Name, Picture, Progress, Row, Touch, View, step,
};
use oxiflipper_files::Kind;
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Group, Language, Origin, Scene, Step, Trouble, With,
};
use oxiflipper_player::Kept;
use oxiflipper_voice::{RATE, Tongue, Voice};

use face::FACES;
use talk::Talk;
use text::Text;
use words::{WORDS, Words};

/// Both the speed and the pitch are from 1 to this, and the voice of 1982 is in the middle.
const STEPS: u8 = 9;
/// The language is that of the device until the person takes another: 1 is English and 2 Portuguese.
static KEPT: Kept<3> = Kept {
    kind: Kind { name: "Oxiflipper Text to SAM Settings", versions: 1..=1, kind: () },
    names: ["Language", "Speed", "Pitch"],
    first: [0, STEPS.div_ceil(2), STEPS.div_ceil(2)],
};

pub struct TextToSam {
    screen: Screen,
    selected: usize,
    text: Text,
    /// What the card had against the text, until the person was told.
    trouble: Option<Trouble>,
    is_text_saved: bool,
    asked: Asked,
    /// As [`KEPT`] has them.
    settings: [u8; 3],
    saved: [u8; 3],
}

#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is one of it")]
enum Screen {
    Home,
    Speaking(Talk),
    /// The text has only signs that nobody says.
    Nothing,
    Problem(Trouble),
}

/// What the keyboard is open for.
#[derive(Clone, Copy)]
enum Asked {
    New,
    More,
    Part(usize),
}

#[derive(Clone, Copy)]
enum Home {
    Speak,
    First,
    Part(usize),
    More,
    New,
    File,
    Language,
    Speed,
    Pitch,
}

impl TextToSam {
    fn rows(&self) -> impl Iterator<Item = Home> {
        let has_text = !self.text.is_empty();
        let has_room = has_text && self.text.room_after() > 0;
        let first = if has_text { Home::Speak } else { Home::First };
        core::iter::once(first)
            .chain((0..self.text.parts().count()).map(Home::Part))
            .chain(has_room.then_some(Home::More))
            .chain(has_text.then_some(Home::New))
            .chain([Home::File, Home::Language, Home::Speed, Home::Pitch])
    }

    fn tongue(&self, language: Language) -> Tongue {
        match (self.settings[0], language) {
            (1, _) | (0, Language::English) => Tongue::English,
            _ => Tongue::Portuguese,
        }
    }

    fn voice(&self) -> Voice {
        let [_, speed, pitch] = self.settings.map(|step| step.clamp(1, STEPS));
        // More of either is a shorter time.
        Voice { speed: 112 - 8 * speed, pitch: 104 - 8 * pitch, ..Voice::default() }
    }

    fn speak(&mut self, with: &mut With<'_>) -> Change {
        self.selected = 0;
        let Some(talk) = Talk::new(self.text.as_str(), self.tongue(with.language), self.voice(), with) else {
            self.screen = Screen::Nothing;
            return Change::Opened;
        };
        if with.sound.stream(RATE) {
            self.screen = Screen::Speaking(talk);
        }
        Change::Opened
    }

    /// It said all, or the person has heard enough. Now it tells what it did not want to wait with the voice for.
    fn rest(&mut self) -> Change {
        self.screen = self.trouble.take().map_or(Screen::Home, Screen::Problem);
        Change::Returned
    }

    fn save_text(&mut self, with: &mut With<'_>) {
        let result = self.text.save(with.files);
        self.is_text_saved = result.is_ok();
        self.trouble = result.err();
    }

    fn save_settings(&mut self, with: &mut With<'_>) {
        // What it could not save is not worth an interruption.
        if self.settings != self.saved && KEPT.save(with.files, self.settings).is_ok() {
            self.saved = self.settings;
        }
    }

    fn ask(&mut self, asked: Asked, words: &'static Words) -> Change {
        self.asked = asked;
        let part = if let Asked::Part(part) = asked { self.text.parts().nth(part) } else { None };
        let (title, longest, text) = match (asked, &part) {
            (Asked::Part(_), Some(part)) => {
                let text = Line::from_format(format_args!("{}", &self.text.as_str()[part.clone()]));
                (words.change, self.text.room(part), text)
            }
            (Asked::More, _) => (words.more, self.text.room_after(), Line::default()),
            _ => (words.new, Text::EMPTY.room_after(), Line::default()),
        };
        Change::Ask(Ask::Text { title, longest, text })
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let row = self.rows().nth(self.selected);
        let forward = match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => Some(false),
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => Some(true),
            _ => None,
        };
        match row {
            Some(Home::Speak) if is_ok => self.speak(with),
            Some(Home::First | Home::New) if is_ok => self.ask(Asked::New, words),
            Some(Home::More) if is_ok => self.ask(Asked::More, words),
            Some(Home::Part(part)) if is_ok => self.ask(Asked::Part(part), words),
            Some(Home::File) if is_ok => Change::Ask(Ask::Browse {
                title: words.file,
                ends: &[".txt"],
                empty: words.no_files,
                top: "/ext",
                at: None,
            }),
            Some(Home::Language) if is_ok || forward.is_some() => {
                self.settings[0] = if self.tongue(with.language) == Tongue::English { 2 } else { 1 };
                Change::Moved
            }
            Some(row @ (Home::Speed | Home::Pitch)) if is_ok || forward.is_some() => {
                let value = &mut self.settings[if matches!(row, Home::Speed) { 1 } else { 2 }];
                *value = match forward {
                    Some(true) => (*value + 1).min(STEPS),
                    Some(false) => (*value - 1).max(1),
                    None => *value % STEPS + 1,
                };
                Change::Moved
            }
            _ => {
                self.selected = step(self.selected, self.rows().count(), touch);
                Change::Moved
            }
        }
    }

    fn show_home(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(row) = self.rows().nth(at) else { return };
            let number = |value: u8| Line::from_format(format_args!("{value}"));
            let choice = |name: &'static str, icon: Icon, value: &str, show: &mut dyn FnMut(Row<'_>)| {
                let detail = Detail::Choice(value.into());
                show(Row::new(name, Action::press(words.change)).icon(icon).detail(detail));
            };
            match row {
                Home::Speak => show(Row::new(words.speak, Action::press(words.play)).icon(Icon::Play)),
                Home::First => show(Row::new(words.first, Action::press(words.write)).icon(Icon::Pencil)),
                Home::Part(part) => {
                    let part = self.text.parts().nth(part).unwrap_or(0..0);
                    show(Row::new(Name(&self.text.as_str()[part]), Action::press(words.change)).icon(Icon::Pencil));
                }
                Home::More => show(Row::new(words.more, Action::press(words.write)).icon(Icon::Plus)),
                Home::New => show(Row::new(words.new_row, Action::press(words.write)).icon(Icon::Plus)),
                Home::File => show(Row::new(words.file, Action::press(words.open)).icon(Icon::SdCard)),
                Home::Language => {
                    let name = if self.tongue(language) == Tongue::English { "EN" } else { "PT" };
                    choice(words.tongue, Icon::Globe, name, show);
                }
                Home::Speed => choice(words.speed, Icon::Clock, number(self.settings[1]).as_str(), show),
                Home::Pitch => choice(words.pitch, Icon::Sound, number(self.settings[2]).as_str(), show),
            }
        };
        let list = List { count: self.rows().count(), selected: self.selected, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }
}

impl App for TextToSam {
    const ABOUT: About = About {
        id: "text2sam",
        name: Both { english: "Text to SAM", portuguese: "Texto para SAM" },
        purpose: Both { english: "A robot reads a text aloud", portuguese: "Um robô lê um texto em voz alta" },
        group: Group::Media,
        folder: "text2sam",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Round-Pi/flipperzero-text2sam",
            authors: "Round-Pi, Willy-JL",
        },
    };

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "a text to write", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "it speaks", card: Card::In(&[]), steps: &[OK, Step::Type("Hello, my name is Sam.")] },
        Scene { name: "with a text", card: SHORT, steps: &[] },
        Scene { name: "a long text", card: LONG, steps: &[DOWN] },
        Scene { name: "a part of it to change", card: LONG, steps: &[DOWN, OK] },
        Scene {
            name: "another voice",
            card: SHORT,
            steps: &[UP, Step::Press(Key::Right), UP, Step::Press(Key::Left), UP, Step::Press(Key::Right)],
        },
        Scene { name: "a file to read", card: FILES, steps: &[DOWN, OK] },
        Scene { name: "no file to read", card: Card::In(&[]), steps: &[DOWN, OK] },
        Scene { name: "nothing to say", card: SIGNS, steps: &[OK] },
        Scene { name: "no card to keep it", card: Card::Out, steps: &[OK, Step::Type("Hi"), Step::Wait(1_500)] },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let settings = KEPT.read(with.files);
        let settings = [settings[0], settings[1].clamp(1, STEPS), settings[2].clamp(1, STEPS)];
        let mut app = Self {
            screen: Screen::Home,
            selected: 0,
            text: Text::read(with.files),
            trouble: None,
            is_text_saved: true,
            asked: Asked::New,
            settings,
            saved: settings,
        };
        if let Some(file) = file {
            match Text::open(with.files, file) {
                Ok(text) => (app.text, app.is_text_saved) = (text, false),
                Err(trouble) => app.screen = Screen::Problem(trouble),
            }
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let message = match &self.screen {
            Screen::Home => return self.show_home(language, show),
            Screen::Speaking(talk) => {
                let picture = Picture::Large(&FACES[usize::from(talk.mouth) % FACES.len()]);
                let progress = Some(Progress::Known(talk.percent()));
                let message = Message { picture, heading: words.speaks, body: "", progress };
                let action = Some(Action::press(words.stop));
                return show(&View { action, ..View::new(words.title, Content::Message(message)) });
            }
            Screen::Nothing => {
                let [heading, body] = words.nothing;
                Message { picture: Picture::Icon(Icon::Info), heading, body, progress: None }
            }
            Screen::Problem(trouble) => trouble.message(language),
        };
        show(&View::new(words.title, Content::Message(message)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match self.screen {
            Screen::Home => self.touch_home(touch, is_ok, with),
            Screen::Speaking(_) if is_ok => {
                with.sound.stop();
                self.rest()
            }
            _ => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match self.screen {
            Screen::Home => None,
            Screen::Speaking(_) => {
                with.sound.stop();
                Some(self.rest())
            }
            _ => {
                self.screen = Screen::Home;
                Some(Change::Returned)
            }
        }
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::Text(new) => match self.asked {
                Asked::New => {
                    self.text = Text::EMPTY;
                    self.text.add(new);
                }
                Asked::More => self.text.add(new),
                Asked::Part(part) => {
                    let Some(part) = self.text.parts().nth(part) else { return Change::Returned };
                    self.text.change(part, new);
                }
            },
            Answer::File(file) => match Text::open(with.files, file.as_str()) {
                Ok(text) => self.text = text,
                Err(trouble) => {
                    self.screen = Screen::Problem(trouble);
                    return Change::Opened;
                }
            },
            _ => return Change::Returned,
        }
        self.save_text(with);
        self.speak(with)
    }

    fn wakes(&self) -> Option<u32> {
        if let Screen::Speaking(talk) = &self.screen { Some(talk.wakes) } else { None }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let Screen::Speaking(talk) = &mut self.screen else { return Change::Stay };
        if talk.turn(with.now) {
            return Change::Progress;
        }
        with.sound.stop();
        self.rest()
    }

    fn samples(&mut self, into: &mut [i16], with: &mut With<'_>) -> usize {
        if let Screen::Speaking(talk) = &mut self.screen { talk.give(into, with.now) } else { 0 }
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if let Screen::Speaking(_) = self.screen {
            with.sound.stop();
            self.rest();
        }
        self.save_settings(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        if !self.is_text_saved {
            self.save_text(with);
        }
        self.save_settings(with);
    }

    fn keeps_light(&self) -> bool {
        matches!(self.screen, Screen::Speaking(_))
    }
}

const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);

const SHORT: Card = Card::In(&[("message.txt", "Hi, Sam.\0m.\0")]);
const LONG: Card =
    Card::In(&[("message.txt", "Good morning. The gate is open, and the dog is in the garden. At ten.\0")]);
const FILES: Card = Card::In(&[("/ext/Poem.txt", "Roses are red."), ("/ext/sam.txt", "I am Sam.")]);
const SIGNS: Card = Card::In(&[("message.txt", "...\0")]);
