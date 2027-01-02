// SPDX-License-Identifier: GPL-3.0-only

use std::cell::Cell;

use oxiflipper_design::{
    Action, Alphabet, Canvas, Commands, Content, Detail, Dial, Dialing, Frame, Icon, Key, Keyboard, LONGEST, Label,
    Line, List, Meaning, Message, Moment, Name, Picture, Progress, Row, Signal, Touch, Turn, Typing, View, free_name,
    is_same_name, leap, within,
};
use oxiflipper_kit::{
    Answer, App, Ask, Both, Bytes, Change, Clock, DateTime, End as Ends, Files, Language, Lasts, Leaves, Led, MADE,
    MOST_FACTS, News, Next, OldFile, Random, Right, Rights, SAMPLES, STROKES, Stroke, Through, Trouble, Typed, When,
    With, file_named, name_of, shipped_name, signal::Pulse,
};
use oxiflipper_ui::{
    App as Screen, Change as Shown, Device, End, Favorites, Language as Spoken, Nature, NoWork, Says, Settings,
    Shown as Display,
};

use crate::{
    bench::{Bench, Leads, Tools},
    body::{Body, Hands},
    computer::{Computer, Tick, Work},
    opened::Opened,
    slot::{Reach, Slot, is_name},
    speaker::{Mouth, Speaker},
};

/// Between the shell and an app: it gives the app what it may have, and asks the person what the app wants to know.
pub struct Host {
    pub app: Box<dyn Opened>,
    pub world: World,
    asking: Option<Asking>,
    /// The app may not type, and hears it in the next tick. At once it could ask again without an end.
    is_refused: bool,
    pub has_left: bool,
    /// Something of the shell is over the screen. The shell says when it comes, and draws this when it is gone.
    is_covered: Cell<bool>,
    /// What the app said meanwhile, and only what matters most of it: one thing is all that the shell says of a screen.
    unheard: Cell<Option<Signal>>,
    /// How often the person felt something.
    pub felt: u32,
    /// What opens after the app.
    pub next: Option<Next>,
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
    pub body: Body,
    pub bench: Bench,
    pub computer: Computer,
    /// The file that the person chose last.
    chosen: Option<Line>,
    /// The clock as it was at `set`.
    clock: Clock,
    set: u32,
    pub opened: u32,
    /// The files that come with the app, by their names.
    shipped: Slot,
    room: Vec<u8>,
}

struct Asking {
    ask: Ask,
    way: Way,
    /// Why the app does not take what is there, until the next key.
    refusal: Option<&'static str>,
}

enum Way {
    /// The words say why it holds another name than the one that was typed.
    Keyboard(Box<Keyboard>, Refused),
    Files(Folder),
    Dial(Dial),
    When(When),
    Typing(Work),
}

/// The files to choose from, one folder at a time.
struct Folder {
    /// The one that nobody leaves upwards. The one of the app is "".
    top: &'static str,
    /// None is for every file.
    ends: Vec<&'static str>,
    /// Those that are open under it. Each has the row that was chosen in the one before.
    above: Vec<(Line, usize)>,
    /// The one that the app asked with. The others have their own name over them.
    first: Line,
    /// Where it is on the card, when there is nothing in it.
    place: String,
    says_place: bool,
    found: Result<Inside, Trouble>,
    selected: usize,
    /// None is that one file is the answer.
    picks: Option<Picks>,
}

/// Several files, in the order in which they were chosen. The first row hands them over.
struct Picks {
    most: usize,
    files: Vec<Line>,
    is_on_first: bool,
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
    no_day: &'static str,
    no_time: &'static str,
    open: &'static str,
    nothing: &'static str,
    where_to: &'static str,
    on_card: &'static str,
    not_shown: &'static str,
    hand_over: &'static str,
    choose: &'static str,
    leave_out: &'static str,
    plug_in: (&'static str, &'static str),
    pair: (&'static str, &'static str),
    types: &'static str,
    stop: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        save: "Save",
        space: "Space",
        erase: "Erase",
        all: "All",
        taken: "Name in use",
        bad_name: "Not in a name",
        no_day: "No such day",
        no_time: "No such time",
        open: "Open",
        nothing: "Nothing here yet",
        where_to: "Where",
        on_card: "On the SD card",
        not_shown: "Not shown",
        hand_over: "Use",
        choose: "Choose",
        leave_out: "Leave out",
        plug_in: ("Plug in the cable", "It types as soon as it is in"),
        pair: ("Choose this name", "Keyboard Flipper"),
        types: "Typing",
        stop: "Stop",
    },
    portuguese: Words {
        save: "Salvar",
        space: "Espaço",
        erase: "Apagar",
        all: "Tudo",
        taken: "Nome em uso",
        bad_name: "Letra inválida",
        no_day: "Esse dia não existe",
        no_time: "Essa hora não existe",
        open: "Abrir",
        nothing: "Nada aqui ainda",
        where_to: "Onde",
        on_card: "No cartão SD",
        not_shown: "Ocultos",
        hand_over: "Usar",
        choose: "Escolher",
        leave_out: "Tirar",
        plug_in: ("Ligue o cabo", "Vai digitar assim que ligar"),
        pair: ("Escolha este nome", "Teclado Flipper"),
        types: "Digitando",
        stop: "Parar",
    },
};

fn language(spoken: Spoken) -> Language {
    match spoken {
        Spoken::English => Language::English,
        Spoken::Portuguese => Language::Portuguese,
    }
}

impl World {
    pub fn new(slot: Slot, body: Body, clock: Clock, now: u32, language: Language, turn: Turn) -> Self {
        Self {
            now,
            language,
            turn,
            random: Random::new(2026),
            slot,
            rights: Rights::NONE,
            speaker: Speaker::default(),
            body,
            bench: Bench::default(),
            computer: Computer::default(),
            chosen: None,
            clock,
            set: now,
            opened: now,
            shipped: Slot::default(),
            room: Vec::new(),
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

    /// `is_on` is whether the screen is the app's own, and the speaker and the motor with it.
    fn lend<T>(&mut self, is_on: bool, act: impl FnOnce(&mut With<'_>) -> T) -> T {
        let (now, clock) = (self.age(), self.clock());
        self.slot.now = Some(clock.time);
        act(&mut With {
            now: self.now,
            language: self.language,
            units: self.body.units,
            name: self.body.name,
            turn: self.turn,
            clock,
            battery: self.body.battery,
            naming: self.body.naming,
            random: &mut self.random,
            files: &mut Reach {
                slot: &mut self.slot,
                rights: self.rights,
                chosen: self.chosen.as_ref(),
                shipped: &mut self.shipped,
            },
            sound: &mut Mouth { speaker: &mut self.speaker, now, is_on },
            device: &mut Hands { body: &mut self.body, now, is_on, rights: self.rights },
            hardware: &mut Tools { bench: &mut self.bench, given: self.rights, now },
            room: &mut self.room,
        })
    }

    /// What an app that is not open says of this card, with all that it is allowed to do then: read the file.
    pub fn explain<A: App>(&mut self, file: &str) -> Vec<(String, String)> {
        self.chosen = Some(file_named(file, "", None).expect("its name is too long"));
        let mut facts = Vec::new();
        self.lend(false, |with| {
            A::explain(file, with, &mut |fact| {
                if facts.len() < MOST_FACTS {
                    facts.push((fact.name.to_owned(), fact.value.to_owned()));
                }
            });
        });
        facts
    }

    /// Whether there is such a file on the card, and the app may read it.
    fn may_open(&mut self, next: &Next) -> bool {
        let file = next.file.as_str();
        shipped_name(file).is_none() && self.lend(false, |with| with.files.size(file)).is_ok()
    }

    /// Something is over the screen of the app now.
    fn cover(&mut self) {
        let now = self.age();
        self.speaker.stop(now);
        self.body.rest(now);
        self.bench.leave(Leaves::Panel, now);
    }

    /// The folders first. `folder` is as the app takes it.
    fn files(&mut self, folder: &str, ends: &[&str]) -> Result<Inside, Trouble> {
        let mut inside = Inside::default();
        self.slot.list(folder, &mut |entry| {
            // A computer hides these too.
            let is_hidden = entry.name.starts_with('.');
            // What comes with the firmware is not what the person looks for.
            let is_ours = entry.is_folder && !ends.is_empty() && is_same_name(entry.name, "assets");
            let is_asked_for = ends.is_empty() || ends.iter().any(|end| name_of(entry.name, end) != entry.name);
            if !is_hidden && !is_ours && (entry.is_folder || is_asked_for) {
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

impl Host {
    pub fn new<A: App + 'static>(mut world: World, file: Option<&str>) -> Self {
        world.rights = A::RIGHTS;
        world.bench.named = A::RIGHTS;
        if A::COMMAND.is_some() {
            assert!(A::RIGHTS.has(Right::Terminal), "a command takes the right");
            world.bench.answers_commands();
        }
        world.bench.led = if A::IS_LED { Leads::Not } else { Leads::Never };
        world.slot.give_to(A::ABOUT.folder);
        A::FILES.iter().for_each(|file| world.shipped.put(file.name, file.bytes));
        world.room = vec![0; A::ROOM];
        if let Some(OldFile { from, to }) = A::OLD_FILE {
            // It refuses a name that is taken. Whatever else goes wrong, the next time is another chance.
            let _ = world.slot.rename(&format!("/ext/{from}"), to);
        }
        world.chosen = file.map(|file| file_named(file, "", None).expect("its name is too long"));
        let app = world.lend(true, |with| {
            let mut app = Box::new(A::open(file, with));
            app.opened(file, with);
            app
        });
        let (is_covered, unheard) = (Cell::new(false), Cell::new(None));
        Self { app, world, asking: None, is_refused: false, has_left: false, is_covered, unheard, felt: 0, next: None }
    }

    /// Whether the screen is the app's own.
    pub fn is_on(&self) -> bool {
        self.asking.is_none() && !self.is_covered.get() && !self.has_left
    }

    fn call<T>(&mut self, act: impl FnOnce(&mut dyn Opened, &mut With<'_>) -> T) -> T {
        let is_on = self.is_on();
        self.world.lend(is_on, |with| act(&mut *self.app, with))
    }

    pub fn wake(&mut self) -> Shown {
        let change = self.call(|app, with| app.wake(with));
        self.follow_itself(change)
    }

    /// One stroke more is typed, when the shell says that anything may be sent.
    pub fn type_on(&mut self, may_send: bool) -> Shown {
        if std::mem::take(&mut self.is_refused) {
            return self.answer(Answer::Typed(Typed { end: Ends::NotAllowed, count: 0, left_out: 0 }));
        }
        let Some(Asking { way: Way::Typing(work), .. }) = &mut self.asking else { return Shown::Stay };
        if !may_send {
            return Shown::Stay;
        }
        match work.tick(&mut self.world.computer, self.world.now) {
            Tick::Nothing => Shown::Stay,
            Tick::Typed => Shown::Progress,
            Tick::Hungry(from, asked) => {
                let mut strokes = [Stroke::Rest(0); STROKES];
                let count = self.call(|app, with| app.strokes(from, &mut strokes[..asked], with));
                if let Some(Asking { way: Way::Typing(work), .. }) = &mut self.asking {
                    work.feed(&strokes[..count], asked);
                }
                Shown::Stay
            }
            Tick::Over(typed) => self.answer(Answer::Typed(typed)),
        }
    }

    /// Time goes by for the hardware, and the app hears of one thing that came of it.
    pub fn work_on(&mut self, is_locked: bool) -> Shown {
        let now = self.world.age();
        self.world.bench.go_on(is_locked, now);
        self.world.bench.next().map_or(Shown::Stay, |news| self.tell(news))
    }

    /// Something came from outside. False is that the app does not listen to it.
    pub fn hear(&mut self, news: News<'_>) -> (bool, Shown) {
        if self.has_left || !self.world.bench.takes(&news, self.world.age()) {
            return (false, Shown::Stay);
        }
        if let News::Typed(letter) = news {
            return self.letter(letter);
        }
        let News::Led(led) = news else { return (true, self.tell(news)) };
        if let Led::Open(file) = led {
            self.world.chosen = file_named(file, "", None).ok();
        }
        self.world.bench.has_key = self.is_on() && matches!(led, Led::Press(_) | Led::Tap(_));
        self.world.bench.is_held_by_program |= self.world.bench.has_key;
        if self.world.bench.has_key {
            self.world.bench.used = None;
        }
        let shown = self.tell(news);
        self.world.bench.has_key = false;
        if matches!(led, Led::Release | Led::Tap(_)) {
            self.world.bench.let_go(self.world.age());
        }
        (true, shown)
    }

    /// The person typed this on a computer.
    fn letter(&mut self, letter: char) -> (bool, Shown) {
        let now = self.world.now;
        match &mut self.asking {
            _ if self.is_covered.get() => (false, Shown::Stay),
            Some(Asking { way: Way::Keyboard(keyboard, _), .. }) => (keyboard.type_letter(letter, now), Shown::Moved),
            Some(_) => (false, Shown::Stay),
            None => (true, self.tell(News::Typed(letter))),
        }
    }

    fn tell(&mut self, news: News<'_>) -> Shown {
        if self.has_left {
            return Shown::Stay;
        }
        let change = self.call(|app, with| app.news(news, with));
        self.follow_itself(change)
    }

    pub fn set_clock(&mut self, change: impl FnOnce(&mut Clock)) -> Shown {
        let mut clock = self.world.clock();
        change(&mut clock);
        (self.world.clock, self.world.set) = (clock, self.world.now);
        let change = self.call(|app, with| app.clock_set(with));
        self.follow_itself(change)
    }

    /// The card is this one now.
    pub fn put_card(&mut self, slot: Slot) -> Shown {
        self.world.slot = slot;
        self.world.slot.give_to(self.app.folder());
        let change = self.call(|app, with| app.card_changed(with));
        self.follow_itself(change)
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

    /// Asks for the pulses of a signal that goes out while the app makes it.
    pub fn make(&mut self) {
        let now = self.world.age();
        // An app that begins again each time that it is asked is asked again later.
        for _ in 0..64 {
            let Some((part, room)) = self.world.bench.hungry(now) else { return };
            let mut pulses = [Pulse::low(0); MADE];
            let count = self.call(|app, with| app.pulses(part, &mut pulses[..room], with));
            self.world.bench.feed(part, &pulses[..count.min(room)]);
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
            Ask::Text { longest, .. } => Keyboard::new(Alphabet::Name, longest),
            Ask::Exact { longest, .. } => Keyboard::new(Alphabet::Exact, longest),
            Ask::Optional { longest, .. } => Keyboard::new(Alphabet::Name, longest).or_nothing(),
            Ask::Name { .. } => Keyboard::new(Alphabet::Name, LONGEST),
            Ask::Secret { longest, .. } => Keyboard::new(Alphabet::Password, longest),
            Ask::Hex { least, most, .. } => hex(least, most),
            Ask::Number { least, most, .. } => {
                asking.way = Way::dial(text.parse().expect("it is not a number"), least, most);
                return;
            }
            Ask::Date { .. } | Ask::Time { .. } => {
                if let Way::When(when) = &mut asking.way {
                    *when = when.with_text(text);
                }
                return;
            }
            Ask::File { .. } | Ask::Browse { .. } | Ask::Several { .. } | Ask::Type { .. } => {
                panic!("there is nothing to type \"{text}\" with")
            }
        };
        let new = new.with_text(text).expect("it cannot be typed");
        asking.way = Way::Keyboard(Box::new(new), Refused::Taken);
    }

    /// The keys from the first letter of a new keyboard to its Save.
    pub fn way_to_save(&self) -> &'static [Key] {
        match (self.asking.as_ref().map(|asking| &asking.ask), self.world.turn) {
            (Some(Ask::Number { .. } | Ask::Date { .. } | Ask::Time { .. }), _) => &[Key::Ok],
            (_, Turn::Portrait) => &[Key::Up, Key::Up, Key::Ok],
            _ => &[Key::Up, Key::Up, Key::Left, Key::Ok],
        }
    }

    pub fn is_typing(&self) -> bool {
        matches!(&self.asking, Some(Asking { way: Way::Keyboard(..), .. }))
    }

    pub fn leave(&mut self) -> Shown {
        if !self.has_left {
            self.has_left = true;
            (self.asking, self.is_refused) = (None, false);
            self.call(|app, with| app.leave(with));
            self.world.cover();
            self.world.body.give_back();
            self.world.bench.give_back(self.world.age());
        }
        Shown::Returned
    }

    /// What the app did, and not because of a key.
    fn follow_itself(&mut self, mut change: Change) -> Shown {
        change.by_itself();
        self.follow_unseen(change)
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
            Change::Says(_) | Change::Ask(_) | Change::Leave | Change::Open(_) => self.follow(change),
            _ if is_asking => Shown::Stay,
            _ => self.follow(change),
        }
    }

    fn follow(&mut self, change: Change) -> Shown {
        match change {
            Change::Stay => Shown::Stay,
            // The shell takes any other change on the same screen for the end of what the person allowed.
            Change::Moved | Change::Felt if self.world.bench.sending().is_some() => {
                self.felt += u32::from(change == Change::Felt);
                Shown::Progress
            }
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
            // Only a question that is still there can be refused an answer: see `judge`.
            Change::Returned | Change::Refused(_) => Shown::Returned,
            Change::Ask(ask) => {
                self.is_refused = false;
                let way = match &ask {
                    Ask::Text { longest, text, .. } | Ask::Exact { longest, text, .. } => {
                        assert!(*longest <= Ask::LONGEST, "nobody can type this");
                        let is_exact = matches!(ask, Ask::Exact { .. });
                        let alphabet = if is_exact { Alphabet::Exact } else { Alphabet::Name };
                        Way::keyboard(Keyboard::new(alphabet, *longest), text.as_str())
                    }
                    Ask::Secret { longest, .. } => {
                        assert!(*longest <= Ask::LONGEST, "nobody can type this");
                        Way::Keyboard(Box::new(Keyboard::new(Alphabet::Password, *longest)), Refused::Taken)
                    }
                    Ask::Optional { longest, text, .. } => {
                        assert!(*longest <= Ask::LONGEST, "nobody can type this");
                        Way::keyboard(Keyboard::new(Alphabet::Name, *longest).or_nothing(), text.as_str())
                    }
                    Ask::Name { name, own, .. } => {
                        let new = Keyboard::new(Alphabet::Name, LONGEST);
                        // What is new comes with a name to be taken as it is, and what is there with one to change.
                        let is_new = own.as_ref().is_none_or(|own| own.as_str().ends_with('/'));
                        if is_new {
                            Way::Keyboard(Box::new(new.with_suggestion(name.as_str())), Refused::Taken)
                        } else {
                            Way::keyboard(new, name.as_str())
                        }
                    }
                    Ask::File { ends, .. } => {
                        let ends = if ends.is_empty() { Vec::new() } else { vec![*ends] };
                        Way::Files(Folder::open(&mut self.world, "", ends, None))
                    }
                    Ask::Browse { ends, top, at, .. } => {
                        assert!(ends.len() <= Ask::ENDS, "nobody can ask this");
                        Way::Files(Folder::open(&mut self.world, top, ends.to_vec(), at.as_ref()))
                    }
                    Ask::Several { ends, top, most, .. } => {
                        assert!(ends.len() <= Ask::ENDS && (1..=Ask::FILES).contains(most), "nobody can ask this");
                        let folder = Folder::open(&mut self.world, top, ends.to_vec(), None);
                        let picks = Picks { most: *most, files: Vec::new(), is_on_first: false };
                        Way::Files(Folder { picks: Some(picks), ..folder })
                    }
                    Ask::Hex { least, most, bytes, .. } => {
                        let text: String = bytes.as_slice().iter().map(|byte| format!("{byte:02X}")).collect();
                        let keyboard = hex(*least, *most).with_text(&text).expect("they are hex");
                        Way::Keyboard(Box::new(keyboard), Refused::Taken)
                    }
                    Ask::Number { least, most, number, .. } => {
                        assert!(least <= most, "nobody can answer this");
                        Way::dial(*number.clamp(least, most), *least, *most)
                    }
                    Ask::Date { date, .. } => Way::When(When::date(*date, self.world.clock().order)),
                    Ask::Time { time, .. } => Way::When(When::time(*time, &self.world.clock())),
                    // It did not come from a key that sends.
                    Ask::Type { .. } => {
                        (self.asking, self.is_refused) = (None, true);
                        return Shown::Returned;
                    }
                };
                self.ask(ask, way)
            }
            Change::Leave => self.leave(),
            Change::Open(next) => {
                self.next = self.world.may_open(&next).then_some(next);
                self.leave()
            }
        }
    }

    fn ask(&mut self, ask: Ask, way: Way) -> Shown {
        self.asking = Some(Asking { ask, way, refusal: None });
        self.world.cover();
        Shown::Opened
    }

    /// Whether the picture says that this touch makes the device act on something else.
    fn meaning(&self, touch: Touch, is_ok: bool) -> Option<Meaning> {
        let key = touch.key()?;
        // The shell already waited for a long name to go by.
        let moment = Moment { age: 1_000_000, ..Moment::default() };
        let mut frame = Frame::new();
        let canvas = &mut Canvas::new(&mut frame, self.world.turn, moment);
        self.app.show(self.world.language, &mut |view| view.draw(canvas));
        // Where a held OK does nothing of its own, a slow press is still a press.
        let held = frame.held().filter(|_| touch == Touch::Hold(Key::Ok));
        held.or_else(|| frame.meaning(key)).filter(|_| is_ok || key != Key::Ok)
    }

    fn answer(&mut self, answer: Answer<'_>) -> Shown {
        self.asking = None;
        let change = self.call(|app, with| app.answered(answer, with));
        self.follow_unseen(change)
    }

    /// The app hears it, and the question is over unless the app says that this will not do.
    fn judge(&mut self, mut asking: Asking, answer: Answer<'_>) -> Shown {
        match self.call(|app, with| app.answered(answer, with)) {
            Change::Refused(why) => {
                asking.refusal = Some(why);
                if let Way::Keyboard(keyboard, _) = &mut asking.way {
                    keyboard.refuse();
                }
                self.asking = Some(asking);
                Shown::Corrected
            }
            change => {
                if let (Way::Keyboard(keyboard, _), Ask::Secret { .. }) = (&mut asking.way, &asking.ask) {
                    keyboard.wipe();
                }
                self.follow_unseen(change)
            }
        }
    }

    /// The app hears of one after the other, and may read each meanwhile.
    fn hand_over(&mut self, files: &[Line]) -> Shown {
        self.asking = None;
        let mut change = Change::Returned;
        for (file, left) in files.iter().zip((0..files.len()).rev()) {
            self.world.chosen = Some(file.clone());
            change = self.call(|app, with| app.answered(Answer::OneOf { file, left }, with));
        }
        self.follow(change)
    }

    fn touch_asking(&mut self, mut asking: Asking, touch: Touch, is_ok: bool) -> Shown {
        if !matches!(touch, Touch::Release(_)) {
            asking.refusal = None;
        }
        match (&mut asking.way, &asking.ask) {
            (Way::Keyboard(keyboard, refused), ask) => {
                match keyboard.touch(touch, is_ok, self.world.turn, self.world.now) {
                    Typing::Going => {}
                    Typing::Left => return self.answer(Answer::Nothing),
                    Typing::Saved => {
                        let typed = keyboard.text().to_owned();
                        let (ends, own) = match ask {
                            Ask::Name { ends, own, .. } => (ends, own),
                            Ask::Hex { .. } => return self.judge(asking, Answer::Hex(bytes_of(&typed).as_slice())),
                            Ask::Secret { .. } => return self.judge(asking, Answer::Secret(&typed)),
                            _ => return self.judge(asking, Answer::Text(&typed)),
                        };
                        match self.world.check(&typed, own.as_ref(), ends) {
                            Ok(()) => return self.judge(asking, Answer::Name(typed.trim())),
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
            // Back is `stop` while it types.
            (Way::Typing(_), _) => {
                self.asking = Some(asking);
                Shown::Stay
            }
            (Way::Dial(dial), _) => {
                let number = i32::try_from(number_of(dial));
                match (touch, number) {
                    (Touch::Press(Key::Back), _) => return self.answer(Answer::Nothing),
                    (_, Ok(number)) if is_ok => return self.judge(asking, Answer::Number(number)),
                    (Touch::Press(key) | Touch::Repeat(key), _) => dial.press(key),
                    _ => {}
                }
                self.asking = Some(asking);
                Shown::Moved
            }
            (Way::When(when), _) => {
                match (touch, when.answer()) {
                    (Touch::Press(Key::Back), _) => return self.answer(Answer::Nothing),
                    (_, Some(answer)) if is_ok => return self.judge(asking, answer),
                    (Touch::Press(key) | Touch::Repeat(key), _) => when.press(key),
                    _ => {}
                }
                self.asking = Some(asking);
                Shown::Moved
            }
            (Way::Files(folder), ask) => {
                if let Some(picks) = folder.picks.as_ref().filter(|picks| is_ok && picks.is_on_first) {
                    return self.hand_over(&picks.files.clone());
                }
                let (count, files) =
                    folder.found.as_ref().map_or((0, &[][..]), |inside| (inside.rows(), &inside.files));
                let shown = if touch == Touch::Press(Key::Back) {
                    if core::mem::take(&mut folder.says_place) {
                        self.asking = Some(asking);
                        return Shown::Returned;
                    }
                    if folder.above.is_empty() {
                        return self.answer(Answer::Nothing);
                    }
                    folder.go_up(&mut self.world);
                    Shown::Returned
                } else if folder.is_empty() {
                    if touch != Touch::Press(Key::Down) || folder.says_place || folder.place.is_empty() {
                        self.asking = Some(asking);
                        return Shown::Stay;
                    }
                    folder.says_place = true;
                    Shown::Opened
                } else if let Some(chosen) = files.get(within(folder.selected, count)).filter(|_| is_ok) {
                    let path = chosen.path.clone();
                    if let Some(picks) = folder.picks.as_mut().filter(|_| !chosen.is_folder) {
                        picks.turn(path);
                        self.asking = Some(asking);
                        return Shown::Moved;
                    }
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
                    let (before, first) = (folder.row(), folder.first_rows());
                    let next = leap(before, folder.rows(), touch);
                    if let Some(picks) = &mut folder.picks {
                        picks.is_on_first = next < first;
                    }
                    folder.selected = next.saturating_sub(first);
                    if next != before { Shown::Moved } else { Shown::Stay }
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

impl Picks {
    /// Chooses it, or not any more.
    fn turn(&mut self, file: Line) {
        let before = self.files.len();
        self.files.retain(|other| *other != file);
        if self.files.len() == before && before < self.most {
            self.files.push(file);
        }
    }
}

impl Folder {
    /// Those before the first file: the one that hands over what was chosen, as soon as there is anything to choose.
    fn first_rows(&self) -> usize {
        let has_files = self.found.as_ref().is_ok_and(|inside| inside.rows() > 0);
        usize::from(self.picks.as_ref().is_some_and(|picks| has_files || !picks.files.is_empty()))
    }

    /// Nothing that can be chosen, and nothing to say about what is there.
    fn is_empty(&self) -> bool {
        self.found.is_ok() && self.rows() == 0
    }

    /// The one that is open.
    fn path(&self) -> &str {
        self.above.last().map_or(self.top, |(path, _)| path.as_str())
    }

    fn rows(&self) -> usize {
        self.first_rows() + self.found.as_ref().map_or(0, Inside::rows)
    }

    /// The one that is selected.
    fn row(&self) -> usize {
        let is_on_first = self.picks.as_ref().is_some_and(|picks| picks.is_on_first);
        if is_on_first { 0 } else { within(self.first_rows() + self.selected, self.rows()) }
    }

    /// `at` is a file in it, or in a folder under it.
    fn open(world: &mut World, top: &'static str, ends: Vec<&'static str>, at: Option<&Line>) -> Self {
        let found = match world.files(top, &ends) {
            // Nobody made it yet.
            Err(Trouble::Gone) => Ok(Inside::default()),
            found => found,
        };
        let mut folder = Self {
            top,
            ends,
            above: Vec::new(),
            first: Line::default(),
            place: world.slot.place(top),
            says_place: false,
            found,
            selected: 0,
            picks: None,
        };
        while let Some((row, found)) = at.and_then(|at| folder.find(at.as_str())) {
            let (path, is_folder) = (found.path.clone(), found.is_folder);
            folder.selected = row;
            if !is_folder {
                break;
            }
            folder.go_down(world, path);
        }
        folder.first = Line::from_format(format_args!("{}", folder.path()));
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
        self.place = world.slot.place(path.as_str());
        self.above.push((path, std::mem::take(&mut self.selected)));
    }

    fn go_up(&mut self, world: &mut World) {
        let Some((_, selected)) = self.above.pop() else { return };
        let path = self.path();
        let (found, place) = (world.files(path, &self.ends), world.slot.place(path));
        (self.found, self.selected, self.place) = (found, selected, place);
        if let Some(picks) = &mut self.picks {
            picks.is_on_first = false;
        }
    }
}

/// Which of two signals a person needs more.
fn weight(signal: Signal) -> u8 {
    match signal {
        Signal::Working | Signal::Waiting | Signal::Sending | Signal::ByteOut | Signal::ByteIn | Signal::ByteBroken => {
            0
        }
        Signal::Done | Signal::DoneQuietly | Signal::DoneInLight => 1,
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

/// The digits of the largest numbers can also be of one that is too large.
fn number_of(dial: &Dial) -> i64 {
    dial.text().parse().unwrap_or(i64::MAX)
}

impl Way {
    fn dial(number: i32, least: i32, most: i32) -> Self {
        let digits = least.unsigned_abs().max(most.unsigned_abs()).to_string().len();
        let sign = match (least < 0, number < 0) {
            (false, _) => "",
            (true, false) => "+",
            (true, true) => "-",
        };
        Self::Dial(Dial::new(&format!("{sign}{:0digits$}", number.unsigned_abs())))
    }

    fn keyboard(new: Keyboard, text: &str) -> Self {
        // One that is too long to be changed here is typed again.
        Self::Keyboard(Box::new(new.clone().with_text(text).unwrap_or(new)), Refused::Taken)
    }
}

impl Asking {
    fn show(&self, to: &mut Display<'_>, language: Language) {
        let words = WORDS.of(language);
        let (title, empty) = match &self.ask {
            Ask::Text { title, .. }
            | Ask::Exact { title, .. }
            | Ask::Secret { title, .. }
            | Ask::Name { title, .. }
            | Ask::Hex { title, .. }
            | Ask::Number { title, .. }
            | Ask::Type { title, .. }
            | Ask::Optional { title, .. }
            | Ask::Date { title, .. }
            | Ask::Time { title, .. } => (*title, ""),
            Ask::File { title, empty, .. } | Ask::Browse { title, empty, .. } | Ask::Several { title, empty, .. } => {
                (*title, *empty)
            }
        };
        let content = match &self.way {
            Way::Keyboard(keyboard, refused) => {
                let taken = self.refusal.unwrap_or(match refused {
                    Refused::Taken => words.taken,
                    Refused::BadName => words.bad_name,
                });
                let Words { save, space, erase, all, .. } = *words;
                Content::Keyboard { keyboard, words: Commands { save, space, erase, all, taken } }
            }
            Way::Files(Folder { found: Err(trouble), .. }) => Content::Message(trouble.message(language)),
            Way::Files(folder @ Folder { above, found: Ok(inside), ends, picks, .. }) => {
                let too_long = inside.too_long.to_string();
                let picked = picks.as_ref().map_or(&[][..], |picks| &picks.files);
                let hand_over = format!("{} {}", words.hand_over, picked.len());
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(at) = at.checked_sub(folder.first_rows()) else {
                        let row = Row::of(Action::press(&hand_over));
                        return show(if picked.is_empty() { Row::fact(hand_over.as_str(), "") } else { row });
                    };
                    let Some(Found { path, is_folder }) = inside.files.get(at) else {
                        return show(Row::fact(words.not_shown, too_long.as_str()));
                    };
                    // With several endings the name alone does not say which file it is.
                    let ends = match ends[..] {
                        [end] if !is_folder => end,
                        _ => "",
                    };
                    let row = Row::new(Name(name_of(path.as_str(), ends)), Action::press(words.open));
                    show(match picks {
                        _ if *is_folder => row.icon(Icon::Folder),
                        Some(picks) => {
                            let is_picked = picked.contains(path);
                            let does = Action::press(if is_picked { words.leave_out } else { words.choose });
                            let action = (is_picked || picked.len() < picks.most).then_some(does);
                            let mut row = row.detail(Detail::Chosen(is_picked));
                            row.action = action;
                            row
                        }
                        None => row,
                    });
                };
                let has_own_name = folder.path() != folder.first.as_str();
                let title = match above.last().filter(|_| has_own_name) {
                    Some((path, _)) => Name(name_of(path.as_str(), "")).into(),
                    None => Label::from(title),
                };
                if folder.is_empty() {
                    let (picture, place) = (Picture::Icon(Icon::Folder), folder.place.as_str());
                    let message = if folder.says_place {
                        Message { picture, heading: words.on_card, body: place, progress: None }
                    } else {
                        Message { picture: Picture::Dolphin, heading: words.nothing, body: empty, progress: None }
                    };
                    let more = (!folder.says_place && !place.is_empty()).then_some(words.where_to);
                    return to.view("files", &View { more, ..View::new(title, Content::Message(message)) });
                }
                let list = List { count: folder.rows(), selected: folder.row(), row: &row, empty: None };
                return to.view("files", &View::new(title, Content::List(list)));
            }
            Way::Typing(work) => {
                let (icon, wait) = match work.through {
                    Through::Cable => (Icon::Usb, words.plug_in),
                    Through::Bluetooth => (Icon::Bluetooth, words.pair),
                };
                let message = match work.percent() {
                    None => {
                        Message { picture: Picture::Receiving(icon), heading: wait.0, body: wait.1, progress: None }
                    }
                    Some(percent) => Message {
                        picture: Picture::Emitting(Icon::Keyboard),
                        heading: words.types,
                        body: "",
                        progress: Some(Progress::Known(percent)),
                    },
                };
                let content = Content::Message(message);
                return to.view("typing", &View { back: Some(words.stop), ..View::new(title, content) });
            }
            Way::Dial(dial) => {
                let Ask::Number { least, most, unit, .. } = self.ask else { return };
                let is_in = (i64::from(least)..=i64::from(most)).contains(&number_of(dial));
                let limits = match language {
                    Language::English => format!("From {least} to {most}"),
                    Language::Portuguese => format!("De {least} a {most}"),
                };
                let note = if is_in { self.refusal.unwrap_or_default() } else { limits.as_str() };
                let action = note.is_empty().then_some(Action::press(words.save));
                let content = Content::Dial(Dialing { dial, unit, note });
                return to.view("number", &View { action, ..View::new(title, content) });
            }
            Way::When(when) => {
                let missing = if when.is_date() { words.no_day } else { words.no_time };
                let note = if when.answer().is_some() { self.refusal.unwrap_or_default() } else { missing };
                let action = note.is_empty().then_some(Action::press(words.save));
                let content = Content::Dial(Dialing { dial: when.dial(), unit: "", note });
                return to.view("when", &View { action, ..View::new(title, content) });
            }
        };
        to.view("keyboard", &View::new(title, content));
    }
}

impl Screen for Host {
    type Work = NoWork;
    type Found = NoWork;
    type Picture = &'static mut oxiflipper_ui::LentPicture;
    type Home = Box<oxiflipper_ui::AtHome>;

    fn at_home(&mut self) -> Self::Home {
        Box::default()
    }

    fn work(&self) -> Option<NoWork> {
        None
    }

    fn nature(&self) -> Nature {
        // The shell ends what has an end when it covers the screen, and this is how it says that it does.
        let end = (!self.is_covered.get()).then_some(End::Screen(u32::MAX));
        // Also while it waits for a computer: nothing but the key that began it lets it type.
        let types = matches!(&self.asking, Some(Asking { way: Way::Typing(_), .. }));
        let says = match self.world.bench.sending() {
            Some(Lasts::WhileHeld) => Says::SendingWhileHeld,
            Some(_) => Says::Signal(Signal::Sending),
            None if types => Says::Signal(Signal::Sending),
            None => self.unheard.get().map_or(Says::Nothing, Says::Signal),
        };
        Nature { says, end, ..Nature::STILL }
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
            match self.call(|app, with| app.back(with)) {
                Some(change) => change,
                None => return self.leave(),
            }
        } else {
            let rights = self.app.rights();
            let meaning = if rights == Rights::NONE { None } else { self.meaning(touch, is_ok) };
            let sends = meaning.is_some_and(|meaning| meaning.sends);
            self.world.bench.has_key = sends;
            // A key that repeats or comes up is still the same one.
            if matches!(touch, Touch::Press(_) | Touch::Hold(_)) {
                self.world.bench.used = None;
            }
            self.world.bench.is_final = sends && meaning.is_some_and(|meaning| meaning.commits);
            let change = self.call(|app, with| app.touch(touch, is_ok, with));
            (self.world.bench.has_key, self.world.bench.is_final) = (false, false);
            match change {
                Change::Ask(ask @ Ask::Type { through, count, .. })
                    if sends && rights.and(self.world.rights).has(Right::Keyboard) =>
                {
                    let work = Work::new(through, count, device.now);
                    self.is_refused = false;
                    return self.ask(ask, Way::Typing(work));
                }
                change => change,
            }
        };
        self.follow(change)
    }

    fn end(&mut self, _: &mut Device<'_>) -> Shown {
        self.is_covered.set(true);
        self.world.cover();
        self.call(|app, with| app.pause(with));
        assert!(!self.app.is_playing(), "nobody sees the game that goes on");
        Shown::Stay
    }

    fn stop(&mut self, _: &mut Device<'_>) -> Shown {
        match &self.asking {
            Some(Asking { way: Way::Typing(work), .. }) => {
                let typed = work.over(Ends::Stopped);
                self.answer(Answer::Typed(typed))
            }
            _ => {
                let now = self.world.age();
                self.world.bench.leave(Leaves::Back, now);
                self.world.bench.next().map_or(Shown::Stay, |news| self.tell(news))
            }
        }
    }

    fn home(&mut self, _: &mut Device<'_>) {
        self.leave();
    }
}
