// SPDX-License-Identifier: GPL-3.0-only

//! Bomberduck. The arrows move the duck, and OK leaves a bomb. The way out is under one of the boxes.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod furthest;
mod game;
mod icon;
mod words;

use oxiflipper_design::{
    Action, Canvas, Content, Key, Line, List, Page, Row, Scroll, Signal, Touch, Turn, View, step, within,
};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Deed, Group, Language, License, NotSaved, Origin, Scene, Step, Trouble, With,
};

use draw::draw;
use game::{Act, End, Game, STEP, Way};
use words::{WORDS, Words};

/// Milliseconds for a last look at the field, before the list comes.
const LAST_LOOK: u32 = 1_200;
/// Whoever passes this level has won. There are more after it, as fast as the ones before.
const LAST_LEVEL: u16 = 20;
/// The dolphin counts a win each time that this many more levels are passed, as in Momentum.
const WIN: u16 = 5;

pub struct Bomberduck {
    game: Game,
    state: State,
    /// When the game last went on.
    stepped: u32,
    /// The milliseconds that were played. It stands still in a pause, and so do the bombs.
    clock: u32,
    /// The furthest level that a game got to, as far as this app knows.
    furthest: u16,
    /// Why it is not on the card.
    trouble: Option<Trouble>,
    /// The person did something since the app opened or since they went back to the first level.
    is_begun: bool,
}

enum State {
    Playing,
    /// It is over, and the field is still there.
    Ending(End),
    Stopped(Menu),
    Reading(Menu, Scroll),
}

#[derive(Clone, Copy)]
struct Menu {
    /// None is a pause.
    end: Option<End>,
    selected: usize,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    TryAgain,
    NextLevel,
    /// From the first level.
    NewGame,
    Level,
    Furthest,
    HowToPlay,
    NotSaved(Trouble),
}

/// The way in the field that the person means. Held the other way, its rows are columns.
const fn way(key: Key, turn: Turn) -> Option<Way> {
    Some(match (key, turn) {
        (Key::Up, Turn::Portrait) | (Key::Left, Turn::Landscape | Turn::LeftHanded) => Way::Left,
        (Key::Down, Turn::Portrait) | (Key::Right, Turn::Landscape | Turn::LeftHanded) => Way::Right,
        (Key::Left, Turn::Portrait) | (Key::Up, Turn::Landscape | Turn::LeftHanded) => Way::Up,
        (Key::Right, Turn::Portrait) | (Key::Down, Turn::Landscape | Turn::LeftHanded) => Way::Down,
        (Key::Ok | Key::Back, _) => return None,
    })
}

impl Bomberduck {
    /// The rows of the list, when it is not playing.
    fn entries(&self, end: Option<End>) -> impl Iterator<Item = Entry> + use<> {
        let first = match end {
            None => Entry::GoOn,
            Some(End::Died) => Entry::TryAgain,
            Some(End::Passed) => Entry::NextLevel,
        };
        let new_game = (self.game.level > 0).then_some(Entry::NewGame);
        let not_saved = self.trouble.map(Entry::NotSaved);
        let rest = [Entry::Level, Entry::Furthest, Entry::HowToPlay];
        [first].into_iter().chain(new_game).chain(rest).chain(not_saved)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        (self.state, self.stepped) = (State::Playing, with.now);
        Change::Opened
    }

    fn begin(&mut self, level: u16, with: &mut With<'_>) -> Change {
        self.game = Game::new(level, self.clock, with.random);
        self.go_on(with)
    }

    fn stop(&mut self, end: Option<End>) -> Change {
        self.state = State::Stopped(Menu { end, selected: 0 });
        Change::Opened
    }

    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.game.level > self.furthest || self.trouble.is_some() {
            self.furthest = self.furthest.max(self.game.level);
            match furthest::keep(with.files, self.furthest) {
                Ok(furthest) => (self.furthest, self.trouble) = (furthest, None),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn step(&mut self, act: Option<Act>, with: &mut With<'_>) -> Change {
        self.clock = self.clock.wrapping_add(with.now.wrapping_sub(self.stepped));
        self.stepped = with.now;
        if act.is_some() && !core::mem::replace(&mut self.is_begun, true) {
            with.device.did(Deed::Played);
        }
        let step = self.game.step(act, self.clock, with.random);
        if let Some(end) = step.end {
            self.keep(with);
            self.state = State::Ending(end);
            if end == End::Died {
                return Change::Says(Signal::Failed);
            }
            if self.game.level.is_multiple_of(WIN) {
                with.device.did(Deed::Won);
            }
            return Change::Says(Signal::Done);
        }
        if step.is_felt { Change::Felt } else { Change::Progress }
    }

    fn show_list(&self, Menu { end, selected }: Menu, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries(end).nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // Who still leaves bombs when the game ends does not begin another one.
            Some(Entry::TryAgain) => show(Row::of(Action::press(words.try_again).commits())),
            Some(Entry::NextLevel) => show(Row::of(Action::press(words.next_level).commits())),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Level) => show(Row::fact(words.level, number(self.game.level).as_str())),
            Some(Entry::Furthest) => {
                show(Row::fact(words.furthest, number(self.furthest.max(self.game.level)).as_str()));
            }
            Some(Entry::HowToPlay) => show(Row::of(Action::press(words.how_to_play))),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let title = match end {
            None => words.paused,
            Some(End::Died) => words.died,
            Some(End::Passed) if self.game.level == LAST_LEVEL => words.won,
            Some(End::Passed) => words.passed,
        };
        let list = List { count: self.entries(end).count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        Line::from_format(format_args!("Bomberduck, {} {}", words.level, number(self.game.level).as_str()))
    }
}

/// As people count.
fn number(level: u16) -> Line {
    Line::from_format(format_args!("{}", u32::from(level) + 1))
}

impl App for Bomberduck {
    const ABOUT: About = About {
        id: "bomberduck",
        name: Both { english: "Bomberduck", portuguese: "Bomberduck" },
        purpose: Both {
            english: "A duck blows up boxes to find the way out",
            portuguese: "Um pato explode caixas até achar a saída",
        },
        group: Group::Games,
        folder: "bomberduck",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/bomberduck",
            authors: "leo-need-more-coffee, xMasterX",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "far on", card: FAR, steps: &[] },
        Scene {
            name: "a cat swallowed another",
            card: FAR,
            steps: &[
                Step::Press(Key::Up),
                Step::Press(Key::Right),
                Step::Press(Key::Up),
                Step::Press(Key::Right),
                Step::Press(Key::Down),
                Step::Wait(1_000),
                Step::Press(Key::Right),
                Step::Press(Key::Ok),
                Step::Press(Key::Right),
                Step::Press(Key::Right),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
                Step::Wait(1_000),
                Step::Press(Key::Ok),
            ],
        },
        Scene { name: "a bomb", card: Card::In(&[]), steps: &[Step::Press(Key::Ok), Step::Press(Key::Right)] },
        Scene { name: "paused", card: FAR, steps: &[Step::Press(Key::Back)] },
        Scene {
            name: "how to play",
            card: FAR,
            steps: &[Step::Press(Key::Back), Step::Press(Key::Up), Step::Press(Key::Ok)],
        },
        Scene { name: "it went off", card: FAR, steps: &[Step::Press(Key::Ok), Step::Wait(1_000)] },
        Scene { name: "died", card: FAR, steps: &[Step::Press(Key::Ok), Step::Wait(3_000)] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        // With no card there is still a game. It is only said when there is something to keep.
        let furthest = furthest::read(with.files).unwrap_or(0);
        Self {
            game: Game::new(furthest, 0, with.random),
            state: State::Playing,
            stepped: with.now,
            clock: 0,
            furthest,
            trouble: None,
            is_begun: false,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let end = match &self.state {
            State::Playing => None,
            State::Ending(end) => Some(*end),
            State::Stopped(menu) => return self.show_list(*menu, language, show),
            State::Reading(_, scroll) => {
                let page = Page::new(words.rules, scroll);
                return show(&View::new(words.how_to_play, Content::Page(page)));
            }
        };
        let picture = |canvas: &mut Canvas<'_>| draw(&self.game, end, canvas);
        show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let menu = match &mut self.state {
            State::Playing => {
                let act = match touch {
                    Touch::Press(Key::Ok) => Some(Act::Plant),
                    Touch::Press(key) | Touch::Repeat(key) => way(key, with.turn).map(Act::Go),
                    Touch::Hold(_) | Touch::Release(_) | Touch::Letter(_) => None,
                };
                return if act.is_some() { self.step(act, with) } else { Change::Stay };
            }
            State::Ending(_) => return Change::Stay,
            State::Reading(_, scroll) => {
                scroll.touch(touch);
                return Change::Stay;
            }
            State::Stopped(menu) => *menu,
        };
        let count = self.entries(menu.end).count();
        if !is_ok {
            let selected = step(menu.selected, count, touch);
            self.state = State::Stopped(Menu { selected, ..menu });
            return Change::Moved;
        }
        match self.entries(menu.end).nth(within(menu.selected, count)) {
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::TryAgain | Entry::NextLevel) => self.begin(self.game.level, with),
            Some(Entry::NewGame) => {
                self.is_begun = false;
                self.begin(0, with)
            }
            Some(Entry::HowToPlay) => {
                self.state = State::Reading(menu, Scroll::default());
                Change::Opened
            }
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing | State::Ending(_))
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        match self.state {
            State::Playing => Some(self.stop(None)),
            State::Ending(end) => Some(self.stop(Some(end))),
            State::Reading(menu, _) => {
                self.state = State::Stopped(menu);
                Some(Change::Returned)
            }
            State::Stopped(_) => None,
        }
    }

    fn wakes(&self) -> Option<u32> {
        let wait = match self.state {
            // Nothing goes on until the person does something, so the light can go off.
            State::Playing if self.game.is_still() => return None,
            State::Playing => STEP,
            State::Ending(_) => LAST_LOOK,
            State::Stopped(_) | State::Reading(..) => return None,
        };
        Some(self.stepped.wrapping_add(wait))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        match self.state {
            State::Playing => self.step(None, with),
            State::Ending(end) => self.stop(Some(end)),
            State::Stopped(_) | State::Reading(..) => Change::Stay,
        }
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        match self.state {
            State::Playing => _ = self.stop(None),
            State::Ending(end) => _ = self.stop(Some(end)),
            State::Stopped(_) | State::Reading(..) => {}
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }

    /// The cats come nearer and the bombs burn while the person waits.
    fn keeps_light(&self) -> bool {
        self.wakes().is_some()
    }
}

const FAR: Card = Card::In(&[("level.txt", "Filetype: Oxiflipper Bomberduck Level\nVersion: 1\nLevel: 12\n")]);
