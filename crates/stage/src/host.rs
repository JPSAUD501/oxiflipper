// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;

use oxiflipper_design::{
    Action, Alphabet, Commands, Content, Dial, Dialing, Icon, Key, Keyboard, LONGEST, Line, List, Message, Name,
    Picture, Row, Signal, Touch, Turn, Typing, View, free_name, is_same_name, leap, within,
};
use oxiflipper_kit::{
    Answer, App, Ask, Both, Bytes, Change, Clock, DateTime, Files, Language, Random, Rights, SAMPLES, Trouble, With,
    file_named, name_of,
};
use oxiflipper_ui::{
    App as Screen, Change as Shown, Device, End, Favorites, Language as Spoken, Nature, NoWork, Says, Settings,
    Shown as Display,
};

use crate::{
    slot::{Reach, Slot, is_name},
    speaker::{Mouth, Speaker},
};

/// Between the shell and an app: it gives the app what it may have, and asks the person what the app wants to know.
pub struct Host<A> {
    pub app: A,
    pub world: World,
    asking: Option<Asking>,
    pub has_left: bool,
    /// Something of the shell is over the screen. The shell says when it comes, and draws this when it is gone.
    is_covered: Cell<bool>,
    /// What the app said meanwhile, and only what matters most of it: one thing is all that the shell says of a screen.
    unheard: Cell<Option<Signal>>,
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
    pub rights: Rights,
    pub speaker: Speaker,
    /// The file that the person chose last.
    chosen: Option<Line>,
    /// The clock as it was at `set`.
    clock: Clock,
    set: u32,
    pub opened: u32,
}

struct Asking {
    ask: Ask,
    way: Way,
}

enum Way {
    /// The words say why it holds another name than the one that was typed.
    Keyboard(Box<Keyboard>, Refused),
    Files(Folder),
    Dial(Dial<'static>),
}

/// The files to choose from, one folder at a time.
struct Folder {
    /// The one that nobody leaves upwards. The one of the app is "".
    top: &'static str,
    /// None is for every file.
    ends: Vec<&'static str>,
    /// Those that are open under it. Each has the row that was chosen in the one before.
    above: Vec<(Line, usize)>,
    found: Result<Inside, Trouble>,
    selected: usize,
}

/// What is in a folder.
#[derive(Default)]
struct Inside {
    files: Vec<Found>,
    /// How many there are that an app cannot open, because their names do not fit in a line.
    too_long: usize,
}

struct Found {
    /// As the app takes it.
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
    not_shown: &'static str,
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
        not_shown: "Not shown",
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
        not_shown: "Ocultos",
    },
};

fn language(spoken: Spoken) -> Language {
    match spoken {
        Spoken::English => Language::English,
        Spoken::Portuguese => Language::Portuguese,
    }
}

impl World {
    pub fn new(slot: Slot, clock: Clock, now: u32, language: Language, turn: Turn) -> Self {
        Self {
            now,
            language,
            turn,
            random: Random::new(2026),
            slot,
            rights: Rights::NONE,
            speaker: Speaker::default(),
            chosen: None,
            clock,
            set: now,
            opened: now,
        }
    }

    pub fn clock(&self) -> Clock {
        let time = u32::from(self.clock.millisecond) + self.now.wrapping_sub(self.set);
        let seconds = self.clock.time.seconds() + time / 1000;
        Clock { time: DateTime::from_seconds(seconds), millisecond: (time % 1000) as u16, ..self.clock }
    }

    /// In milliseconds, since the app opened.
    pub fn age(&self) -> u32 {
        self.now.wrapping_sub(self.opened)
    }

    /// `is_on` is whether the screen is the app's own, and the speaker with it.
    fn lend<T>(&mut self, is_on: bool, act: impl FnOnce(&mut With<'_>) -> T) -> T {
        let (now, clock) = (self.age(), self.clock());
        act(&mut With {
            now: self.now,
            language: self.language,
            turn: self.turn,
            clock,
            random: &mut self.random,
            files: &mut Reach { slot: &mut self.slot, rights: self.rights, chosen: self.chosen.as_ref() },
            sound: &mut Mouth { speaker: &mut self.speaker, now, is_on },
        })
    }

    fn silence(&mut self) {
        self.speaker.stop(self.age());
    }

    /// The folders first. `folder` is as the app takes it.
    fn files(&mut self, folder: &str, ends: &[&str]) -> Result<Inside, Trouble> {
        let mut inside = Inside::default();
        self.slot.list(folder, &mut |entry| {
            // A computer hides these too.
            let is_hidden = entry.name.starts_with('.');
            let is_asked_for = ends.is_empty() || ends.iter().any(|end| name_of(entry.name, end) != entry.name);
            if !is_hidden && (entry.is_folder || is_asked_for) {
                let between = if folder.is_empty() { "" } else { "/" };
                match file_named(&format!("{folder}{between}{}", entry.name), "", None) {
                    Ok(path) => inside.files.push(Found { path, is_folder: entry.is_folder }),
                    Err(_) => inside.too_long += 1,
                }
            }
            true
        })?;
        inside.files.sort_by_key(|found| !found.is_folder);
        Ok(inside)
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
        world.rights = A::RIGHTS;
        world.slot.give_to(A::ABOUT.folder);
        world.chosen = file.map(|file| file_named(file, "", None).expect("its name is too long"));
        let app = world.lend(true, |with| A::open(file, with));
        let (is_covered, unheard) = (Cell::new(false), Cell::new(None));
        Self { app, world, asking: None, has_left: false, is_covered, unheard, felt: 0 }
    }

    fn call<T>(&mut self, act: impl FnOnce(&mut A, &mut With<'_>) -> T) -> T {
        let is_on = self.asking.is_none() && !self.is_covered.get() && !self.has_left;
        self.world.lend(is_on, |with| act(&mut self.app, with))
    }

    pub fn wake(&mut self) -> Shown {
        let change = self.call(A::wake);
        self.follow_unseen(change)
    }

    pub fn set_clock(&mut self, change: impl FnOnce(&mut Clock)) -> Shown {
        let mut clock = self.world.clock();
        change(&mut clock);
        (self.world.clock, self.world.set) = (clock, self.world.now);
        let change = self.call(A::clock_set);
        self.follow_unseen(change)
    }

    /// Asks for the samples that the speaker needs by now.
    pub fn feed(&mut self) {
        let now = self.world.age();
        // An app that begins again each time that it is asked is asked again later.
        for _ in 0..8 {
            let Some(stream) = self.world.speaker.hungry(now) else { return };
            let mut samples = [0; SAMPLES];
            let count = self.call(|app, with| app.samples(&mut samples, with));
            self.world.speaker.feed(stream, &samples[..count], now);
        }
    }

    /// Whether the keys go to a game, and not through the shell.
    pub fn is_playing(&self) -> bool {
        self.asking.is_none() && !self.has_left && self.app.is_playing()
    }

    /// A key of a game.
    pub fn play(&mut self, touch: Touch) -> Shown {
        let change = self.call(|app, with| app.touch(touch, false, with));
        self.follow(change)
    }

    /// Puts a text in the keyboard that is there, or a number in the dial.
    pub fn type_text(&mut self, text: &str) {
        let Some(asking) = &mut self.asking else { panic!("there is nothing to type \"{text}\" with") };
        let new = match asking.ask {
            Ask::Text { .. } | Ask::Name { .. } => Keyboard::new(Alphabet::Name, LONGEST).with_text(text),
            Ask::Hex { least, most, .. } => hex(least, most).with_text(text),
            Ask::Number { most, .. } => {
                asking.way = Way::dial(text.parse().expect("it is not a number"), most);
                return;
            }
            Ask::File { .. } | Ask::Browse { .. } => panic!("there is nothing to type \"{text}\" with"),
        };
        asking.way = Way::Keyboard(Box::new(new.expect("it cannot be typed")), Refused::Taken);
    }

    /// The keys from the first letter of a new keyboard to its Save.
    pub fn way_to_save(&self) -> &'static [Key] {
        match (self.asking.as_ref().map(|asking| &asking.ask), self.world.turn) {
            (Some(Ask::Number { .. }), _) => &[Key::Ok],
            (_, Turn::Portrait) => &[Key::Up, Key::Up, Key::Ok],
            _ => &[Key::Up, Key::Up, Key::Left, Key::Ok],
        }
    }

    pub fn is_typing(&self) -> bool {
        matches!(&self.asking, Some(Asking { way: Way::Keyboard(..), .. }))
    }

    fn leave(&mut self) -> Shown {
        if !self.has_left {
            self.has_left = true;
            self.call(A::leave);
            self.world.silence();
        }
        Shown::Returned
    }

    /// What the app did while something else may be on the screen. There only what it says gets to the person.
    fn follow_unseen(&mut self, change: Change) -> Shown {
        let is_asking = self.asking.is_some();
        match change {
            Change::Felt if self.is_covered.get() => Shown::Moved,
            // What is said once is lost there. What the screen says calls the person behind the lock, and waits for them
            // under the panel.
            Change::Says(signal) if self.is_covered.get() => {
                let before = self.unheard.get().filter(|before| weight(*before) > weight(signal));
                self.unheard.set(before.or(Some(signal)));
                Shown::Opened
            }
            Change::Says(_) | Change::Ask(_) => self.follow(change),
            _ if is_asking => Shown::Stay,
            _ => self.follow(change),
        }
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
                        let ends = if ends.is_empty() { Vec::new() } else { vec![*ends] };
                        Way::Files(Folder::open(&mut self.world, "", ends, None))
                    }
                    Ask::Browse { ends, top, at, .. } => {
                        assert!(ends.len() <= Ask::ENDS, "nobody can ask this");
                        Way::Files(Folder::open(&mut self.world, top, ends.to_vec(), at.as_ref()))
                    }
                    Ask::Hex { least, most, bytes, .. } => {
                        let text: String = bytes.as_slice().iter().map(|byte| format!("{byte:02X}")).collect();
                        let keyboard = hex(*least, *most).with_text(&text).expect("they are hex");
                        Way::Keyboard(Box::new(keyboard), Refused::Taken)
                    }
                    Ask::Number { least, most, number, .. } => {
                        assert!(least <= most && *most <= Ask::HIGHEST, "nobody can answer this");
                        Way::dial(*number.clamp(least, most), *most)
                    }
                };
                self.asking = Some(Asking { ask, way });
                self.world.silence();
                Shown::Opened
            }
        }
    }

    fn answer(&mut self, answer: Answer<'_>) -> Shown {
        self.asking = None;
        let change = self.call(|app, with| app.answered(answer, with));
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
                        let (ends, own) = match ask {
                            Ask::Name { ends, own, .. } => (ends, own),
                            Ask::Hex { .. } => return self.answer(Answer::Hex(bytes_of(&typed).as_slice())),
                            _ => return self.answer(Answer::Text(&typed)),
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
            (Way::Dial(dial), _) => {
                let number = number_of(dial);
                match touch {
                    Touch::Press(Key::Back) => return self.answer(Answer::Nothing),
                    _ if is_ok => return self.answer(Answer::Number(number)),
                    Touch::Press(key) | Touch::Repeat(key) => dial.press(key),
                    _ => {}
                }
                self.asking = Some(asking);
                Shown::Moved
            }
            (Way::Files(folder), ask) => {
                let (count, files) =
                    folder.found.as_ref().map_or((0, &[][..]), |inside| (inside.rows(), &inside.files));
                let shown = if touch == Touch::Press(Key::Back) {
                    if folder.above.is_empty() {
                        return self.answer(Answer::Nothing);
                    }
                    folder.go_up(&mut self.world);
                    Shown::Returned
                } else if let Some(chosen) = files.get(within(folder.selected, count)).filter(|_| is_ok) {
                    let path = chosen.path.clone();
                    if !chosen.is_folder {
                        // The app may read its own files anyway, so one of those takes the place of nothing.
                        if matches!(ask, Ask::Browse { .. }) {
                            self.world.chosen = Some(path.clone());
                        }
                        return self.answer(Answer::File(&path));
                    }
                    folder.go_down(&mut self.world, path);
                    Shown::Opened
                } else {
                    let next = leap(folder.selected, count, touch);
                    let has_moved = std::mem::replace(&mut folder.selected, next) != next;
                    if has_moved { Shown::Moved } else { Shown::Stay }
                };
                self.asking = Some(asking);
                shown
            }
        }
    }
}

impl Inside {
    /// With the one that counts what is not there.
    fn rows(&self) -> usize {
        self.files.len() + usize::from(self.too_long > 0)
    }
}

impl Folder {
    /// `at` is a file in it, or in a folder under it.
    fn open(world: &mut World, top: &'static str, ends: Vec<&'static str>, at: Option<&Line>) -> Self {
        let found = match world.files(top, &ends) {
            // Nobody made it yet.
            Err(Trouble::Gone) => Ok(Inside::default()),
            found => found,
        };
        let mut folder = Self { top, ends, above: Vec::new(), found, selected: 0 };
        let Some(at) = at else { return folder };
        while let Some((row, found)) = folder.find(at.as_str()) {
            let (path, is_folder) = (found.path.clone(), found.is_folder);
            folder.selected = row;
            if !is_folder {
                break;
            }
            folder.go_down(world, path);
        }
        folder
    }

    /// The row with this file, or with a folder that it is in.
    fn find(&self, file: &str) -> Option<(usize, &Found)> {
        let leads_to = |found: &Found| {
            let (start, rest) = file.split_at_checked(found.path.as_str().len()).unwrap_or_default();
            is_same_name(start, found.path.as_str())
                && if found.is_folder { rest.starts_with('/') } else { rest.is_empty() }
        };
        self.found.as_ref().ok()?.files.iter().enumerate().find(|(_, found)| leads_to(found))
    }

    fn go_down(&mut self, world: &mut World, path: Line) {
        self.found = world.files(path.as_str(), &self.ends);
        self.above.push((path, std::mem::take(&mut self.selected)));
    }

    fn go_up(&mut self, world: &mut World) {
        let Some((_, selected)) = self.above.pop() else { return };
        let path = self.above.last().map_or(self.top, |(path, _)| path.as_str());
        (self.found, self.selected) = (world.files(path, &self.ends), selected);
    }
}

/// Which of two signals a person needs more.
fn weight(signal: Signal) -> u8 {
    match signal {
        Signal::Working | Signal::Waiting | Signal::Sending | Signal::ByteOut | Signal::ByteIn | Signal::ByteBroken => {
            0
        }
        Signal::Done => 1,
        Signal::Failed => 2,
        Signal::Attention => 3,
        Signal::Alarm => 4,
    }
}

/// A keyboard for this many bytes.
fn hex(least: usize, most: usize) -> Keyboard {
    const DIGITS: [usize; Bytes::MOST] = {
        let mut digits = [0; Bytes::MOST];
        let mut at = 0;
        while at < digits.len() {
            digits[at] = 2 * (at + 1);
            at += 1;
        }
        digits
    };
    static LENGTHS: [usize; Bytes::MOST] = DIGITS;
    let lengths = least.checked_sub(1).and_then(|first| LENGTHS.get(first..most)).filter(|lengths| !lengths.is_empty());
    Keyboard::new(Alphabet::Hex, 2 * most).with_lengths(lengths.expect("nobody can answer this"))
}

fn bytes_of(text: &str) -> Bytes {
    let digits: Vec<u8> = text.chars().filter_map(|digit| Some(digit.to_digit(16)? as u8)).collect();
    let bytes: Vec<u8> = digits.chunks(2).map(|pair| pair.iter().fold(0, |byte, digit| byte << 4 | digit)).collect();
    Bytes::new(&bytes).expect("the keyboard takes no more")
}

fn number_of(dial: &Dial<'_>) -> u32 {
    dial.text().parse().unwrap_or(0)
}

impl Way {
    fn dial(number: u32, most: u32) -> Self {
        let digits = most.to_string().len();
        Self::Dial(Dial::new(&format!("{number:0digits$}")))
    }

    fn keyboard(longest: usize, text: &str) -> Self {
        let new = Keyboard::new(Alphabet::Name, longest);
        // One that is too long to be changed here is typed again.
        Self::Keyboard(Box::new(new.clone().with_text(text).unwrap_or(new)), Refused::Taken)
    }
}

impl Asking {
    fn show(&self, to: &mut Display<'_>, language: Language) {
        let words = WORDS.of(language);
        let (title, empty) = match &self.ask {
            Ask::Text { title, .. } | Ask::Name { title, .. } | Ask::Hex { title, .. } | Ask::Number { title, .. } => {
                (*title, "")
            }
            Ask::File { title, empty, .. } | Ask::Browse { title, empty, .. } => (*title, *empty),
        };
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
            Way::Files(Folder { above, found: Ok(inside), selected, ends, .. }) => {
                let too_long = inside.too_long.to_string();
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(Found { path, is_folder }) = inside.files.get(at) else {
                        return show(Row::fact(words.not_shown, too_long.as_str()));
                    };
                    // With several endings the name alone does not say which file it is.
                    let ends = match ends[..] {
                        [end] if !is_folder => end,
                        _ => "",
                    };
                    let row = Row::new(Name(name_of(path.as_str(), ends)), Action::press(words.open));
                    show(if *is_folder { row.icon(Icon::Folder) } else { row });
                };
                let empty = Message { picture: Picture::Dolphin, heading: words.nothing, body: empty, progress: None };
                let content =
                    Content::List(List { count: inside.rows(), selected: *selected, row: &row, empty: Some(empty) });
                return match above.last() {
                    Some((path, _)) => to.view("files", &View::new(Name(name_of(path.as_str(), "")), content)),
                    None => to.view("files", &View::new(title, content)),
                };
            }
            Way::Dial(dial) => {
                let Ask::Number { least, most, unit, .. } = self.ask else { return };
                let is_in = (least..=most).contains(&number_of(dial));
                let limits = match language {
                    Language::English => format!("From {least} to {most}"),
                    Language::Portuguese => format!("De {least} a {most}"),
                };
                let note = if is_in { "" } else { limits.as_str() };
                let action = is_in.then_some(Action::press(words.save));
                let content = Content::Dial(Dialing { dial, unit, note });
                return to.view("number", &View { action, ..View::new(title, content) });
            }
        };
        to.view("keyboard", &View::new(title, content));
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
        let end = (!self.is_covered.get()).then_some(End::Screen(u32::MAX));
        Nature { says: self.unheard.get().map_or(Says::Nothing, Says::Signal), end, ..Nature::STILL }
    }

    fn show(&self, to: &mut Display<'_>, settings: &Settings, _: &Favorites) {
        self.is_covered.set(false);
        self.unheard.set(None);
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
        self.is_covered.set(false);
        self.unheard.set(None);
        (self.world.now, self.world.turn) = (device.now, device.settings.turn);
        self.world.language = language(device.settings.language);
        if let Some(asking) = self.asking.take() {
            return self.touch_asking(asking, touch, is_ok);
        }
        if self.is_playing() && touch != Touch::Press(Key::Back) {
            return Shown::Stay;
        }
        let change = if touch == Touch::Press(Key::Back) {
            match self.call(A::back) {
                Some(change) => change,
                None => return self.leave(),
            }
        } else {
            self.call(|app, with| app.touch(touch, is_ok, with))
        };
        self.follow(change)
    }

    fn end(&mut self, _: &mut Device<'_>) -> Shown {
        self.is_covered.set(true);
        self.world.silence();
        self.call(A::pause);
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
