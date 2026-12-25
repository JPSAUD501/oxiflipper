// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Icon, Key, Keyboard, LONGEST, Line, List, Message, Name, Picture, Row, Touch,
    Turn, Typing, View, free_name, is_same_name, leap, within,
};
use oxiflipper_kit::{Answer, App, Ask, Both, Change, Files, Language, Random, Trouble, With, file_named, name_of};
use oxiflipper_ui::{
    App as Screen, Change as Shown, Device, End, Favorites, Language as Spoken, Nature, NoWork, Settings,
    Shown as Display,
};

use crate::slot::{Slot, is_name};

/// Between the shell and an app: it gives the app what it may have, and asks the person what the app wants to know.
pub struct Host<A> {
    pub app: A,
    pub world: World,
    asking: Option<Asking>,
    pub has_left: bool,
    /// How often the person felt something.
    pub felt: u32,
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
    Files(Folder),
}

/// The files to choose from, one folder at a time.
struct Folder {
    /// Those that are open, from the one of the app on. Each has the row that was chosen in it.
    above: Vec<(Line, usize)>,
    found: Result<Vec<Found>, Trouble>,
    selected: usize,
}

struct Found {
    /// From the folder of the app.
    path: Line,
    is_folder: bool,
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

    /// The folders first. `folder` is from the one of the app, which is "".
    fn files(&mut self, folder: &str, ends: &str) -> Result<Vec<Found>, Trouble> {
        let mut found = Vec::new();
        self.slot.list(folder, &mut |entry| {
            if entry.is_folder || entry.name.ends_with(ends) {
                let between = if folder.is_empty() { "" } else { "/" };
                // What is too long for a line has no name to be opened with.
                if let Ok(path) = file_named(&format!("{folder}{between}{}", entry.name), "", None) {
                    found.push(Found { path, is_folder: entry.is_folder });
                }
            }
            true
        })?;
        found.sort_by_key(|found| !found.is_folder);
        Ok(found)
    }

    /// The name itself when the file can have it, or the closest one that it can have and why.
    fn check(&self, typed: &str, own: Option<&Line>, ends: &str) -> Result<(), (String, Refused)> {
        let is_own = |name: &str| own.is_some_and(|own| is_same_name(name, name_of(own.as_str(), ends)));
        let is_there = |name: &str| file_named(name, ends, own).is_ok_and(|file| self.slot.has(file.as_str()));
        let is_taken = |name: &str| !is_own(name) && is_there(name);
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
        Self { app, world, asking: None, has_left: false, felt: 0 }
    }

    pub fn wake(&mut self) -> Shown {
        let change = self.app.wake(&mut self.world.with());
        self.follow(change)
    }

    /// Whether the keys go to a game, and not through the shell.
    pub fn is_playing(&self) -> bool {
        self.asking.is_none() && !self.has_left && self.app.is_playing()
    }

    /// A key of a game.
    pub fn play(&mut self, touch: Touch) -> Shown {
        let change = self.app.touch(touch, false, &mut self.world.with());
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
            // The shell has no vibration without a light and a sound yet.
            Change::Felt => {
                self.felt += 1;
                Shown::Moved
            }
            Change::Keys => Shown::Keys,
            Change::Says(signal) => Shown::Heard(signal),
            Change::Opened => Shown::Opened,
            Change::Returned => Shown::Returned,
            Change::Ask(ask) => {
                let way = match &ask {
                    Ask::Text { longest, text, .. } => Way::keyboard(*longest, text.as_str()),
                    Ask::Name { name, .. } => Way::keyboard(LONGEST, name.as_str()),
                    Ask::File { ends, .. } => {
                        let found = self.world.files("", ends);
                        Way::Files(Folder { above: Vec::new(), found, selected: 0 })
                    }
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
                        match self.world.check(&typed, own.as_ref(), ends) {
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
            (Way::Files(folder), Ask::File { ends, .. }) => {
                let found = folder.found.as_deref().unwrap_or_default();
                let shown = if touch == Touch::Press(Key::Back) {
                    let Some((_, selected)) = folder.above.pop() else { return self.answer(Answer::Nothing) };
                    let path = folder.above.last().map_or("", |(path, _)| path.as_str());
                    (folder.found, folder.selected) = (self.world.files(path, ends), selected);
                    Shown::Returned
                } else if let Some(chosen) = found.get(within(folder.selected, found.len())).filter(|_| is_ok) {
                    let path = chosen.path.clone();
                    if !chosen.is_folder {
                        return self.answer(Answer::File(&path));
                    }
                    folder.found = self.world.files(path.as_str(), ends);
                    folder.above.push((path, std::mem::take(&mut folder.selected)));
                    Shown::Opened
                } else {
                    let next = leap(folder.selected, found.len(), touch);
                    let has_moved = std::mem::replace(&mut folder.selected, next) != next;
                    if has_moved { Shown::Moved } else { Shown::Stay }
                };
                self.asking = Some(asking);
                shown
            }
            (Way::Files(_), Ask::Text { .. } | Ask::Name { .. }) => Shown::Stay,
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
    fn show(&self, to: &mut Display<'_>, language: Language) {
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
            Way::Files(Folder { found: Err(trouble), .. }) => Content::Message(trouble.message(language)),
            Way::Files(Folder { above, found: Ok(found), selected }) => {
                let Ask::File { ends, empty, .. } = self.ask else { return };
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Found { path, is_folder } = &found[at];
                    let ends = if *is_folder { "" } else { ends };
                    let row = Row::new(Name(name_of(path.as_str(), ends)), Action::press(words.open));
                    show(if *is_folder { row.icon(Icon::Folder) } else { row });
                };
                let empty = Message { picture: Picture::Dolphin, heading: words.nothing, body: empty, progress: None };
                let content =
                    Content::List(List { count: found.len(), selected: *selected, row: &row, empty: Some(empty) });
                return match above.last() {
                    Some((path, _)) => to.view("files", &View::new(Name(name_of(path.as_str(), "")), content)),
                    None => to.view("files", &View::new(*title, content)),
                };
            }
        };
        to.view("keyboard", &View::new(*title, content));
    }
}

impl<A: App> Screen for Host<A> {
    type Work = NoWork;
    type Found = NoWork;

    fn work(&self) -> Option<NoWork> {
        None
    }

    fn nature(&self) -> Nature {
        // The shell ends what has an end when it covers the screen, and this is how it says that it does.
        let is_running = self.asking.is_none() && self.app.wakes().is_some() || self.is_playing();
        Nature { end: is_running.then_some(End::Screen(u32::MAX)), ..Nature::STILL }
    }

    fn show(&self, to: &mut Display<'_>, settings: &Settings, _: &Favorites) {
        let language = language(settings.language);
        match &self.asking {
            Some(asking) => asking.show(to, language),
            None => {
                let mut count = 0;
                self.app.show(language, &mut |view| {
                    to.view("app", view);
                    count += 1;
                });
                assert_eq!(count, 1, "an app shows one thing at a time");
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut Device<'_>) -> Shown {
        (self.world.now, self.world.turn) = (device.now, device.settings.turn);
        self.world.language = language(device.settings.language);
        if let Some(asking) = self.asking.take() {
            return self.touch_asking(asking, touch, is_ok);
        }
        if self.is_playing() && touch != Touch::Press(Key::Back) {
            return Shown::Stay;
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

    fn end(&mut self, _: &mut Device<'_>) -> Shown {
        self.app.pause(&mut self.world.with());
        assert!(!self.app.is_playing(), "nobody sees the game that goes on");
        Shown::Stay
    }

    fn stop(&mut self, _: &mut Device<'_>) -> Shown {
        Shown::Stay
    }

    fn home(&mut self, _: &mut Device<'_>) {
        self.leave();
    }
}
