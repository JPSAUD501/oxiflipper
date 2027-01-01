// SPDX-License-Identifier: GPL-3.0-only

//! The Tamagotchi of 1996. The person brings the program of the toy, and it runs here on a chip of our own. The pet is
//! in the file of Momentum's app, so it lives on in either of the two.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod art;
mod draw;
mod icon;
mod save;
mod scenes;
mod toy;
mod voice;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, Line, List, Message, Name, Page, Picture as Beside, Question, Row,
    Scroll, Signal, Touch, Turn, View, step, within,
};
use oxiflipper_e0c6s46::{Rom, RomFault};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Change, Clock, Group, Language, NotSaved, Origin, Scene, Seen, Trouble, With,
    file_named, try_again,
};

use draw::Layout;
use save::Found;
use toy::{Buttons, Picture, Toy};
use voice::{Said, Voice};
use words::{WORDS, Words, times};

/// Milliseconds from one piece of the pet's life to the next.
const PACE: u32 = 30;
/// The pet is saved this often by itself, because the power may go away.
const SAVES: u32 = 5 * 60 * 1000;
/// Behind the lock the person is not called more often than this.
const CALLS: u32 = 60 * 1000;
/// How long the key is down that brought the person back. Nothing says when it comes up.
const TAP: u32 = 120;
/// Where Momentum's app has the program, on a card that had it.
const MOMENTUMS: &str = "/ext/apps_assets/tama_p1/rom.bin";

pub struct Tamagotchi {
    rom: Rom,
    toy: Toy,
    voice: Voice,
    screen: Screen,
    /// The row of the list, also while something that it opened is there.
    selected: usize,
    shown: Picture,
    layout: Layout,
    turn: Turn,
    /// The keys of the device that are down, one to a bit.
    down: u8,
    /// The key that brought the person back, and since when.
    tapped: Option<(Key, u32)>,
    saved: Saved,
    /// What the card has: until when the pet lived there, and how it was shown.
    on_card: (Option<u32>, Layout),
    seen: Seen,
    /// When it was last saved, or tried to.
    tried: u32,
    /// When the person was last called.
    called: Option<u32>,
}

enum Screen {
    /// There is no pet, and this is why.
    Waiting(Waiting),
    Pet,
    /// Something of the firmware is over it, or was: the pet lives on, and the next key is for it.
    Covered,
    Paused,
    Keys(Scroll),
    /// Whether to start over.
    NewEgg {
        selected: usize,
    },
    /// The person wants to leave, and the pet was not saved.
    NotSaved(NotSaved),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Waiting {
    NoRom,
    WrongSize,
    WrongContent,
    /// The card did not do it.
    Card(Trouble),
    /// The saved pet is none.
    Broken,
    /// The program went where there is none.
    Stopped,
}

#[derive(PartialEq, Eq, Debug)]
enum Saved {
    /// Not since the app opened.
    NotYet,
    /// With the clock as it was, which has the time and how this person reads it.
    At(Clock),
    Not(NotSaved),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    GoOn,
    Speed,
    Screen,
    Save,
    NotSaved(NotSaved),
    Keys,
    NewEgg,
}

impl Tamagotchi {
    /// Reads the program, and then the pet.
    fn start(&mut self, with: &mut With<'_>) -> Change {
        match self.read_rom(save::ROM, with) {
            Ok(()) => self.hatch(with),
            Err(waiting) => self.wait(waiting),
        }
    }

    fn wait(&mut self, waiting: Waiting) -> Change {
        self.screen = Screen::Waiting(waiting);
        Change::Opened
    }

    fn read_rom(&mut self, name: &str, with: &mut With<'_>) -> Result<(), Waiting> {
        save::open_rom(with.files, name, &mut self.rom).map_err(|fault| match fault {
            RomFault::Reading(Trouble::Gone) => Waiting::NoRom,
            RomFault::Reading(trouble) => Waiting::Card(trouble),
            RomFault::Size => Waiting::WrongSize,
            RomFault::Blank | RomFault::Unknown => Waiting::WrongContent,
        })
    }

    /// The person chose this program. It is only put in the place of another one once it is known to be one.
    fn take_rom(&mut self, name: &str, with: &mut With<'_>) -> Change {
        let kept =
            self.read_rom(name, with).and_then(|()| save::keep_rom(with.files, &self.rom).map_err(Waiting::Card));
        match kept {
            Ok(()) => self.hatch(with),
            Err(waiting) => self.wait(waiting),
        }
    }

    /// Goes on with the pet on the card, or with the egg of a new one.
    fn hatch(&mut self, with: &mut With<'_>) -> Change {
        self.toy = Toy::new(with.now);
        match save::open_pet(with.files, &mut self.seen, &mut self.toy.chip) {
            Ok(found @ (Found::Pet | Found::Nothing)) => {
                let cycles = self.toy.chip.state().cycles;
                self.on_card.0 = (found == Found::Pet).then_some(cycles);
                (self.saved, self.tried) = (Saved::NotYet, with.now);
                self.go_on(with)
            }
            Ok(Found::Broken) => self.wait(Waiting::Broken),
            Err(trouble) => self.wait(Waiting::Card(trouble)),
        }
    }

    /// The time of the pet goes on from here.
    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.toy.go_on_from(with.now);
        self.shown = self.toy.picture();
        self.screen = Screen::Pet;
        Change::Opened
    }

    /// The pet stands still.
    fn hold(&mut self, with: &mut With<'_>) {
        self.let_go();
        self.voice.stop(with.sound);
        self.save(with);
    }

    fn let_go(&mut self) {
        (self.down, self.tapped) = (0, None);
        self.toy.press(Buttons::NONE);
    }

    const fn has_pet(&self) -> bool {
        !matches!(self.screen, Screen::Waiting(_))
    }

    /// The old pet stays on the card under another name.
    fn start_over(&mut self, with: &mut With<'_>) -> Change {
        if let Err(trouble) = save::set_pet_aside(with.files) {
            return if self.has_pet() {
                self.screen = Screen::NotSaved(trouble.into());
                Change::Opened
            } else {
                self.wait(Waiting::Card(trouble))
            };
        }
        self.toy = Toy::new(with.now);
        self.on_card.0 = None;
        self.go_on(with);
        self.save(with);
        Change::Opened
    }

    /// Puts on the card what it does not have.
    fn save(&mut self, with: &mut With<'_>) {
        let now = (Some(self.toy.chip.state().cycles), self.layout);
        self.tried = with.now;
        if !self.has_pet() || now == self.on_card {
            return;
        }
        let mut result = Ok(());
        if now.0 != self.on_card.0 {
            result = save::keep_pet(with.files, &mut self.seen, &self.toy.chip);
        }
        if now.1 != self.on_card.1 {
            result = result.and_then(|()| Ok(save::keep_layout(with.files, self.layout)?));
        }
        self.saved = match result {
            Ok(()) => {
                self.on_card = now;
                Saved::At(with.clock)
            }
            Err(trouble) => Saved::Not(trouble),
        };
    }

    /// The pet lives up to now, with the keys as they were until now.
    fn live(&mut self, with: &mut With<'_>) -> Change {
        let Self { toy, rom, voice, .. } = self;
        if toy.run(rom, with.now, |tone, time| voice.hear(tone, time)).is_err() {
            self.voice.stop(with.sound);
            return self.wait(Waiting::Stopped);
        }
        let is_called = self.voice.give(with.sound) == Said::Unheard
            && self.called.is_none_or(|called| with.now.wrapping_sub(called) >= CALLS);
        let is_tapped = self.tapped.is_some_and(|(_, since)| with.now.wrapping_sub(since) >= TAP);
        if is_tapped {
            self.tapped = None;
            self.toy.press(self.buttons());
        }
        let picture = self.toy.picture();
        let is_new = core::mem::replace(&mut self.shown, picture) != picture || is_tapped;
        let had_trouble = matches!(self.saved, Saved::Not(_));
        if with.now.wrapping_sub(self.tried) >= SAVES {
            self.save(with);
        }
        if is_called {
            self.called = Some(with.now);
            Change::Says(Signal::Attention)
        } else if !had_trouble && matches!(self.saved, Saved::Not(_)) {
            Change::Says(Signal::Failed)
        } else if is_new {
            // Not `Progress`: a pet that moves all day would keep the display lit.
            Change::Moved
        } else {
            Change::Stay
        }
    }

    /// All of the keys of the toy that are down.
    fn buttons(&self) -> Buttons {
        let is_down =
            |key: Key| self.down >> key as usize & 1 != 0 || self.tapped.is_some_and(|(tapped, _)| tapped == key);
        let layout = self.layout();
        let buttons = Key::ALL.into_iter().filter(|key| is_down(*key)).map(|key| layout.buttons(key));
        buttons.fold(Buttons::NONE, Buttons::and)
    }

    /// The one that is seen. Held upright the device has one of its own, with the keys of the usual ones.
    fn layout(&self) -> Layout {
        if self.turn == Turn::Portrait { Layout::default() } else { self.layout }
    }

    fn touch_pet(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let change = self.live(with);
        if !matches!(self.screen, Screen::Pet) {
            return change;
        }
        match touch {
            Touch::Press(key) => self.down |= 1 << key as usize,
            Touch::Release(key) => self.down &= !(1 << key as usize),
            _ => return change,
        }
        self.toy.press(self.buttons());
        // Upright its keys are on the screen too.
        if matches!(change, Change::Stay) { Change::Progress } else { change }
    }

    /// The rows of the list.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let screen = (self.turn != Turn::Portrait).then_some(Entry::Screen);
        let trouble = if let Saved::Not(trouble) = self.saved { Some(Entry::NotSaved(trouble)) } else { None };
        let first = [Entry::GoOn, Entry::Speed].into_iter().chain(screen).chain([Entry::Save]);
        first.chain(trouble).chain([Entry::Keys, Entry::NewEgg])
    }

    fn touch_list(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let is_left = touch == Touch::Press(Key::Left);
        let is_change = is_ok || is_left || touch == Touch::Press(Key::Right);
        match self.entries().nth(within(self.selected, self.entries().count())) {
            Some(Entry::Speed) if is_change => {
                self.toy.speed = if is_left { self.toy.speed.slower() } else { self.toy.speed.faster() };
                Change::Moved
            }
            Some(Entry::Screen) if is_change => {
                self.layout = if is_left { self.layout.previous() } else { self.layout.next() };
                Change::Moved
            }
            Some(Entry::GoOn) if is_ok => self.go_on(with),
            Some(Entry::Save | Entry::NotSaved(_)) if is_ok => {
                self.on_card.0 = None;
                self.save(with);
                NotSaved::tried_again(!matches!(self.saved, Saved::Not(_)))
            }
            Some(Entry::Keys) if is_ok => {
                self.screen = Screen::Keys(Scroll::default());
                Change::Opened
            }
            Some(Entry::NewEgg) if is_ok => {
                self.screen = Screen::NewEgg { selected: 0 };
                Change::Opened
            }
            _ if is_ok => Change::Stay,
            _ => {
                self.selected = step(self.selected, self.entries().count(), touch);
                Change::Moved
            }
        }
    }

    /// What OK does on a screen without a pet.
    fn help(&mut self, waiting: Waiting, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        match waiting {
            Waiting::NoRom | Waiting::WrongSize | Waiting::WrongContent => Change::Ask(Ask::Browse {
                title: words.files,
                ends: &[".bin"],
                empty: words.no_files,
                top: "/ext",
                at: file_named(MOMENTUMS, "", None).ok(),
            }),
            Waiting::Card(_) | Waiting::Stopped => self.start(with),
            Waiting::Broken => self.start_over(with),
        }
    }

    fn show_waiting(&self, waiting: Waiting, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let (message, action) = match waiting {
            Waiting::NoRom => {
                let message = warning(words.no_rom, words.no_rom_body);
                (Message { picture: Beside::Icon(Icon::Game), ..message }, words.choose)
            }
            Waiting::WrongSize => (warning(words.wrong, words.wrong_size), words.choose),
            Waiting::WrongContent => (warning(words.wrong, words.wrong_content), words.choose),
            Waiting::Card(trouble) => (trouble.message(language), try_again(language).label),
            Waiting::Broken => (warning(words.broken, words.broken_body), words.new_egg),
            Waiting::Stopped => (warning(words.stopped, words.stopped_body), words.open_again),
        };
        let action = Some(Action::press(action));
        show(&View { action, ..View::new(words.title, Content::Message(message)) });
    }

    fn show_list(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let change = Action::press(words.change);
            show(match self.entries().nth(at) {
                Some(Entry::GoOn) | None => Row::of(Action::press(words.go_on)),
                Some(Entry::Speed) => {
                    Row::new(words.speed, change).detail(Detail::Choice(times(self.toy.speed).into()))
                }
                Some(Entry::Screen) => {
                    Row::new(words.screen, change).detail(Detail::Choice(words.layout(self.layout).into()))
                }
                Some(Entry::Save) => {
                    let row = Row::of(Action::press(words.save));
                    match &self.saved {
                        Saved::At(clock) => {
                            let time = clock.to_minute(clock.time);
                            return show(row.detail(Detail::Text(time.as_str().into())));
                        }
                        Saved::NotYet | Saved::Not(_) => row,
                    }
                }
                Some(Entry::NotSaved(trouble)) => trouble.row(language),
                Some(Entry::Keys) => Row::of(Action::press(words.keys)).detail(Detail::More),
                Some(Entry::NewEgg) => Row::of(Action::press(words.new_egg)).detail(Detail::More),
            });
        };
        let list = List { count: self.entries().count(), selected: self.selected, row: &row, empty: None };
        show(&View::new(words.paused, Content::List(list)));
    }

    fn show_pet(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        // For whoever does not see the picture.
        let mut title = Line::from_format(format_args!("{}", words.title));
        for (_, name) in words.icons.iter().enumerate().filter(|(icon, _)| self.shown.is_lit(*icon)) {
            title = Line::from_format(format_args!("{}, {name}", title.as_str()));
        }
        let picture = |canvas: &mut Canvas<'_>| draw::draw(&self.shown, self.layout, self.buttons(), canvas);
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }
}

const fn warning<'a>(heading: &'a str, body: &'a str) -> Message<'a> {
    Message { picture: Beside::Icon(Icon::Warning), heading, body, progress: None }
}

impl App for Tamagotchi {
    const ABOUT: About = About {
        id: "tama_p1",
        name: Both { english: "Tamagotchi", portuguese: "Tamagotchi" },
        purpose: Both {
            english: "Raise the pet of 1996, with the program of the toy",
            portuguese: "Crie o bichinho de 1996, com o programa do brinquedo",
        },
        group: Group::Games,
        folder: "tama_p1",
        old_folder: Some("tama_p1"),
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/tama_p1",
            authors: "GMMan and DroomOne, on TamaLIB by Jean-Christophe Rona",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &["apps_data/tama_p1/*.bin"];

    const SCENES: &'static [Scene] = scenes::ALL;

    const CLOSED: Option<Self> = Some(Self {
        rom: Rom::EMPTY,
        toy: Toy::new(0),
        voice: Voice::new(),
        screen: Screen::Waiting(Waiting::NoRom),
        selected: 0,
        shown: Picture::EMPTY,
        layout: Layout::Big,
        turn: Turn::Landscape,
        down: 0,
        tapped: None,
        saved: Saved::NotYet,
        on_card: (None, Layout::Big),
        seen: Seen::nothing(save::PET),
        tried: 0,
        called: None,
    });

    fn begin(&mut self, file: Option<&str>, with: &mut With<'_>) {
        let layout = save::open_layout(with.files);
        (self.layout, self.on_card.1) = (layout, layout);
        (self.turn, self.tried) = (with.turn, with.now);
        self.toy.go_on_from(with.now);
        match file {
            Some(file) => self.take_rom(file, with),
            None => self.start(with),
        };
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.screen {
            Screen::Waiting(waiting) => self.show_waiting(*waiting, language, show),
            Screen::Pet | Screen::Covered => self.show_pet(words, show),
            Screen::Paused => self.show_list(language, show),
            Screen::Keys(scroll) => {
                let text = match self.layout() {
                    Layout::Small | Layout::Big | Layout::Full => words.all_keys,
                    Layout::TurnedLeft => words.keys_left,
                    Layout::TurnedRight => words.keys_right,
                };
                show(&View::new(words.keys, Content::Page(Page::new(text, scroll))));
            }
            Screen::NewEgg { selected } => {
                let answers = [Action::press(words.keep), Action::press(words.new_egg)];
                let question = Question {
                    icon: Icon::Game,
                    thing: Name(words.title),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                show(&View::new(words.start_over, Content::Question(question)));
            }
            Screen::NotSaved(trouble) => {
                let content = Content::Message(trouble.message(language));
                let action = Some(try_again(language));
                show(&View { action, back: Some(words.leaves), ..View::new(words.not_saved, content) });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        self.turn = with.turn;
        match &mut self.screen {
            Screen::Pet => self.touch_pet(touch, with),
            Screen::Covered => {
                let Touch::Press(key) = touch else { return Change::Stay };
                let change = self.live(with);
                if matches!(self.screen, Screen::Covered) {
                    (self.screen, self.tapped) = (Screen::Pet, Some((key, with.now)));
                    self.toy.press(self.buttons());
                    return Change::Moved;
                }
                change
            }
            Screen::Paused => self.touch_list(touch, is_ok, with),
            Screen::Keys(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::NewEgg { selected: 0 } if is_ok => {
                self.screen = Screen::Paused;
                Change::Returned
            }
            Screen::NewEgg { .. } if is_ok => self.start_over(with),
            Screen::NewEgg { selected } => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            Screen::NotSaved(_) if is_ok => {
                self.save(with);
                if let Saved::Not(trouble) = self.saved {
                    self.screen = Screen::NotSaved(trouble);
                    return Change::Says(Signal::Failed);
                }
                self.screen = Screen::Paused;
                Change::Returned
            }
            Screen::Waiting(waiting) if is_ok => {
                let waiting = *waiting;
                self.help(waiting, with)
            }
            Screen::Waiting(_) | Screen::NotSaved(_) => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.screen, Screen::Pet)
    }

    /// The first one stops the time of the pet, and the next one saves it and closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.turn = with.turn;
        match self.screen {
            Screen::Pet | Screen::Covered => {
                let change = self.live(with);
                if !self.has_pet() {
                    return Some(change);
                }
                self.hold(with);
                (self.screen, self.selected) = (Screen::Paused, 0);
                Some(Change::Opened)
            }
            Screen::Paused => {
                self.save(with);
                let Saved::Not(trouble) = self.saved else { return None };
                self.screen = Screen::NotSaved(trouble);
                Some(Change::Opened)
            }
            Screen::Keys(_) | Screen::NewEgg { .. } => {
                self.screen = Screen::Paused;
                Some(Change::Returned)
            }
            Screen::Waiting(_) | Screen::NotSaved(_) => None,
        }
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.take_rom(file.as_str(), with),
            _ => Change::Returned,
        }
    }

    fn wakes(&self) -> Option<u32> {
        matches!(self.screen, Screen::Pet | Screen::Covered).then(|| self.toy.at.wrapping_add(PACE))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if self.wakes().is_some() { self.live(with) } else { Change::Stay }
    }

    /// The pet lives on behind the lock, as the toy does in a pocket.
    fn pause(&mut self, with: &mut With<'_>) {
        if matches!(self.screen, Screen::Pet) {
            self.hold(with);
            self.screen = Screen::Covered;
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.save(with);
    }
}
