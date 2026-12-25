// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Alphabet, Canvas, Commands, Content, Key, Keyboard, LONGEST, Line, List, Message, Name, Picture, Row,
    Touch, Turn, Typing, View, free_name, is_same_name, leap, within,
};
use oxiflipper_kit::{Answer, App, Ask, Both, Change, Files, Language, Random, Trouble, With};
use oxiflipper_ui::{App as Screen, Change as Shown, End, Language as Spoken, Nature, Settings};

use crate::slot::{Slot, is_name};

/// Between the shell and an app: it gives the app what it may have, and asks the person what the app wants to know.
pub struct Host<A> {
    pub app: A,
    pub world: World,
    asking: Option<Asking>,
    pub has_left: bool,
}

/// All that comes from outside of the app.
pub struct World {
    pub now: u32,
    pub language: Language,
    pub turn: Turn,
    pub random: Random,
    pub slot: Slot,
}

struct Asking {
    ask: Ask,
    way: Way,
}

enum Way {
    /// The words say why it holds another name than the one that was typed.
    Keyboard(Box<Keyboard>, Refused),
    Files {
        found: Result<Vec<String>, Trouble>,
        selected: usize,
    },
}

#[derive(Clone, Copy)]
enum Refused {
    Taken,
    BadName,
}

struct Words {
    save: &'static str,
    space: &'static str,
    erase: &'static str,
    all: &'static str,
    taken: &'static str,
    bad_name: &'static str,
    open: &'static str,
    nothing: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        save: "Save",
        space: "Space",
        erase: "Erase",
        all: "All",
        taken: "Name in use",
        bad_name: "Not in a name",
        open: "Open",
        nothing: "Nothing here yet",
    },
    portuguese: Words {
        save: "Salvar",
        space: "Espaço",
        erase: "Apagar",
        all: "Tudo",
        taken: "Nome em uso",
        bad_name: "Letra inválida",
        open: "Abrir",
        nothing: "Nada aqui ainda",
    },
};

fn language(spoken: Spoken) -> Language {
    match spoken {
        Spoken::English => Language::English,
        Spoken::Portuguese => Language::Portuguese,
    }
}

impl World {
    pub fn with(&mut self) -> With<'_> {
        With {
            now: self.now,
            language: self.language,
            turn: self.turn,
            random: &mut self.random,
            files: &mut self.slot,
        }
    }

    fn files(&mut self, ends: &str) -> Result<Vec<String>, Trouble> {
        let mut found = Vec::new();
        self.slot.list("", &mut |entry| {
            if !entry.is_folder && entry.name.ends_with(ends) {
                found.push(entry.name.to_owned());
            }
            true
        })?;
        Ok(found)
    }

    /// The name itself when the file can have it, or the closest one that it can have and why.
    fn check(&self, typed: &str, own: &str, ends: &str) -> Result<(), (String, Refused)> {
        let is_taken = |name: &str| !is_same_name(name, own) && self.slot.has(&format!("{name}{ends}"));
        let clean = typed.replace(|letter: char| !is_name(&format!("{letter}_")), "-");
        let clean = clean.trim().trim_end_matches('.');
        let clean = if clean.is_empty() { "-" } else { clean };
        let free = free_name(clean, is_taken).map_or_else(|| clean.to_owned(), |name| name.as_str().to_owned());
        if clean != typed.trim() {
            Err((free, Refused::BadName))
        } else if free != clean {
            Err((free, Refused::Taken))
        } else {
            Ok(())
        }
    }
}

impl<A: App> Host<A> {
    pub fn new(mut world: World, file: Option<&str>) -> Self {
        let app = A::open(file, &mut world.with());
        Self { app, world, asking: None, has_left: false }
    }

    pub fn wake(&mut self) -> Shown {
        let change = self.app.wake(&mut self.world.with());
        self.follow(change)
    }

    /// Puts a text in the keyboard that is there.
    pub fn type_text(&mut self, text: &str) {
        let Some(Asking { way: Way::Keyboard(keyboard, _), .. }) = &mut self.asking else {
            panic!("there is no keyboard to type \"{text}\" with");
        };
        let new = Keyboard::new(Alphabet::Name, LONGEST).with_text(text);
        **keyboard = new.expect("it is too long to be typed");
    }

    pub fn is_typing(&self) -> bool {
        matches!(&self.asking, Some(Asking { way: Way::Keyboard(..), .. }))
    }

    fn leave(&mut self) -> Shown {
        if !self.has_left {
            self.app.leave(&mut self.world.with());
            self.has_left = true;
        }
        Shown::Returned
    }

    fn follow(&mut self, change: Change) -> Shown {
        match change {
            Change::Stay => Shown::Stay,
            Change::Progress => Shown::Progress,
            Change::Moved => Shown::Moved,
            Change::Keys => Shown::Keys,
            Change::Says(signal) => Shown::Heard(signal),
            Change::Opened => Shown::Opened,
            Change::Returned => Shown::Returned,
            Change::Ask(ask) => {
                let way = match &ask {
                    Ask::Text { longest, text, .. } => Way::keyboard(*longest, text.as_str()),
                    Ask::Name { name, .. } => Way::keyboard(LONGEST, name.as_str()),
                    Ask::File { ends, .. } => Way::Files { found: self.world.files(ends), selected: 0 },
                };
                self.asking = Some(Asking { ask, way });
                Shown::Opened
            }
        }
    }

    fn answer(&mut self, answer: Answer<'_>) -> Shown {
        self.asking = None;
        let change = self.app.answered(answer, &mut self.world.with());
        self.follow(change)
    }

    fn touch_asking(&mut self, mut asking: Asking, touch: Touch, is_ok: bool) -> Shown {
        match (&mut asking.way, &asking.ask) {
            (Way::Keyboard(keyboard, refused), ask) => {
                match keyboard.touch(touch, is_ok, self.world.turn, self.world.now) {
                    Typing::Going => {}
                    Typing::Left => return self.answer(Answer::Nothing),
                    Typing::Saved => {
                        let typed = keyboard.text().to_owned();
                        let Ask::Name { ends, own, .. } = ask else {
                            return self.answer(Answer::Text(&typed));
                        };
                        let own = own.as_ref().map_or("", Line::as_str);
                        match self.world.check(&typed, own, ends) {
                            Ok(()) => return self.answer(Answer::Name(typed.trim())),
                            Err((other, why)) => {
                                keyboard.offer(&other);
                                *refused = why;
                                self.asking = Some(asking);
                                return Shown::Corrected;
                            }
                        }
                    }
                }
                self.asking = Some(asking);
                Shown::Moved
            }
            (Way::Files { found, selected }, _) => {
                let names = found.as_deref().unwrap_or_default();
                if touch == Touch::Press(Key::Back) {
                    return self.answer(Answer::Nothing);
                }
                if let Some(name) = names.get(within(*selected, names.len())).filter(|_| is_ok) {
                    return self.answer(Answer::File(&name.clone()));
                }
                let next = leap(*selected, names.len(), touch);
                let has_moved = std::mem::replace(selected, next) != next;
                self.asking = Some(asking);
                if has_moved { Shown::Moved } else { Shown::Stay }
            }
        }
    }
}

impl Way {
    fn keyboard(longest: usize, text: &str) -> Self {
        let new = Keyboard::new(Alphabet::Name, longest);
        // One that is too long to be changed here is typed again.
        Self::Keyboard(Box::new(new.clone().with_text(text).unwrap_or(new)), Refused::Taken)
    }
}

impl Asking {
    fn draw(&self, canvas: &mut Canvas<'_>, language: Language) {
        let words = WORDS.of(language);
        let (Ask::Text { title, .. } | Ask::Name { title, .. } | Ask::File { title, .. }) = &self.ask;
        let content = match &self.way {
            Way::Keyboard(keyboard, refused) => {
                let taken = match refused {
                    Refused::Taken => words.taken,
                    Refused::BadName => words.bad_name,
                };
                let Words { save, space, erase, all, .. } = *words;
                Content::Keyboard { keyboard, words: Commands { save, space, erase, all, taken } }
            }
            Way::Files { found: Err(trouble), .. } => Content::Message(trouble.message(language)),
            Way::Files { found: Ok(names), selected } => {
                let Ask::File { ends, empty, .. } = self.ask else { return };
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let name = names[at].strip_suffix(ends).unwrap_or(&names[at]);
                    show(Row::new(Name(name), Action::press(words.open)));
                };
                let empty = Message { picture: Picture::Dolphin, heading: words.nothing, body: empty, progress: None };
                let list = List { count: names.len(), selected: *selected, row: &row, empty: Some(empty) };
                return View::new(*title, Content::List(list)).draw(canvas);
            }
        };
        View::new(*title, content).draw(canvas);
    }
}

impl<A: App> Screen for Host<A> {
    fn nature(&self) -> Nature {
        // The shell ends what has an end when it covers the screen, and this is how it says that it does.
        let is_running = self.asking.is_none() && self.app.wakes().is_some();
        Nature { end: is_running.then_some(End::Screen(u32::MAX)), ..Nature::STILL }
    }

    fn draw(&self, canvas: &mut Canvas<'_>, settings: &Settings) {
        let language = language(settings.language);
        match &self.asking {
            Some(asking) => asking.draw(canvas, language),
            None => {
                let mut count = 0;
                self.app.show(language, &mut |view| {
                    view.draw(canvas);
                    count += 1;
                });
                assert_eq!(count, 1, "an app shows one thing at a time");
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, settings: &mut Settings, now: u32) -> Shown {
        (self.world.now, self.world.turn) = (now, settings.turn);
        self.world.language = language(settings.language);
        if let Some(asking) = self.asking.take() {
            return self.touch_asking(asking, touch, is_ok);
        }
        let change = if touch == Touch::Press(Key::Back) {
            match self.app.back(&mut self.world.with()) {
                Some(change) => change,
                None => return self.leave(),
            }
        } else {
            self.app.touch(touch, is_ok, &mut self.world.with())
        };
        self.follow(change)
    }

    fn end(&mut self) -> Shown {
        self.app.pause(&mut self.world.with());
        Shown::Stay
    }

    fn stop(&mut self) -> Shown {
        Shown::Stay
    }

    fn home(&mut self) {
        self.leave();
    }
}
