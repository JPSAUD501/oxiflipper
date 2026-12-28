// SPDX-License-Identifier: GPL-3.0-only

//! Asteroids. Left and Right turn the ship, Up pushes it, Down slows it, and OK shoots.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod best;
mod draw;
mod game;
mod icon;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Page, Row, Scroll, Signal, Touch, Turn, View, step};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Fault, Group, Language, License, OldFile, Origin, Scene, Step, Trouble, With,
};

use draw::{count, draw};
use game::{Game, Hands, Kind, TICK};
use words::{WORDS, Words};

/// Ticks for which the name of what was picked up is there.
const NAMED: u8 = 20;

pub struct Asteroids {
    game: Game,
    state: State,
    /// When the game last went on.
    ticked: u32,
    held: Hands,
    /// The keys that went down since then, so that a quick one is not lost when it is up again before the next tick.
    pressed: Hands,
    picked: Option<(Kind, u8)>,
    /// The best score of any game, as far as this app knows.
    best: u32,
    /// Why the best is not on the card.
    trouble: Option<Trouble>,
}

enum State {
    Playing,
    Stopped(Menu),
    Reading(Menu, Scroll),
}

#[derive(Clone, Copy)]
struct Menu {
    of: Stop,
    selected: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stop {
    Paused,
    Over,
    NewBest,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Score,
    Best,
    HowToPlay,
    NotSaved(Trouble),
}

/// The part of the hands that this key is.
const fn hand(hands: &mut Hands, key: Key) -> Option<&mut bool> {
    Some(match key {
        Key::Left => &mut hands.left,
        Key::Right => &mut hands.right,
        Key::Up => &mut hands.pushes,
        Key::Down => &mut hands.brakes,
        Key::Ok => &mut hands.fires,
        Key::Back => return None,
    })
}

const fn is_upright(turn: Turn) -> bool {
    matches!(turn, Turn::Portrait)
}

impl Asteroids {
    /// The rows of the list, when it is not playing.
    fn entries(&self, of: Stop) -> impl Iterator<Item = Entry> + use<> {
        let go_on = (of == Stop::Paused).then_some(Entry::GoOn);
        let not_saved = self.trouble.map(Entry::NotSaved);
        go_on.into_iter().chain([Entry::NewGame, Entry::Score, Entry::Best, Entry::HowToPlay]).chain(not_saved)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        (self.state, self.ticked) = (State::Playing, with.now);
        (self.held, self.pressed) = (Hands::default(), Hands::default());
        Change::Opened
    }

    fn stop(&mut self, of: Stop) {
        self.state = State::Stopped(Menu { of, selected: 0 });
    }

    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.game.score > self.best || self.trouble.is_some() {
            self.best = self.best.max(self.game.score);
            match best::keep(with.files, self.best) {
                Ok(best) => (self.best, self.trouble) = (best, None),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn play(&mut self, touch: Touch) -> Change {
        match touch {
            Touch::Press(key) => {
                for hands in [&mut self.held, &mut self.pressed] {
                    if let Some(hand) = hand(hands, key) {
                        *hand = true;
                    }
                }
                // The engine, the brake and the gun are felt as they start. What goes on does not go on shaking.
                if matches!(key, Key::Left | Key::Right) { Change::Stay } else { Change::Felt }
            }
            Touch::Release(key) => {
                if let Some(hand) = hand(&mut self.held, key) {
                    *hand = false;
                }
                Change::Stay
            }
            Touch::Repeat(_) | Touch::Hold(_) | Touch::Letter(_) => Change::Stay,
        }
    }

    fn show_list(&self, Menu { of, selected }: Menu, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries(of).nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // Who still shoots when the game ends does not begin another one.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Score) => show(Row::fact(words.score, count(self.game.score).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, count(self.best.max(self.game.score)).as_str())),
            Some(Entry::HowToPlay) => show(Row::of(Action::press(words.how_to_play))),
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(words.not_saved, Fault::Card(trouble).message(language).heading));
            }
            None => {}
        };
        let title = match of {
            Stop::Paused => words.paused,
            Stop::Over => words.over,
            Stop::NewBest => words.new_best,
        };
        let list = List { count: self.entries(of).count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        Line::from_format(format_args!("Asteroids, {}: {}", words.score, self.game.score))
    }
}

impl App for Asteroids {
    const ABOUT: About = About {
        id: "asteroids",
        name: Both { english: "Asteroids", portuguese: "Asteroids" },
        purpose: Both {
            english: "Shoot the rocks before one hits the ship",
            portuguese: "Atire nas pedras antes que uma acerte a nave",
        },
        group: Group::Games,
        folder: "asteroids",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/asteroids",
            authors: "antirez, SimplyMinimal",
            license: License::Bsd2,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OLD_FILE: Option<OldFile> =
        Some(OldFile { from: "apps/Games/game_asteroids.save", to: "game_asteroids.save" });

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene {
            name: "in the middle of a game",
            card: BEST,
            steps: &[
                Step::Press(Key::Up),
                Step::Press(Key::Right),
                Step::Hold(Key::Up),
                Step::Press(Key::Down),
                Step::Hold(Key::Up),
                Step::Press(Key::Ok),
                Step::Hold(Key::Up),
                Step::Press(Key::Down),
                Step::Press(Key::Right),
                Step::Press(Key::Up),
                Step::Hold(Key::Right),
                Step::Press(Key::Ok),
                Step::Press(Key::Left),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "something was picked up",
            card: BEST,
            steps: &[
                Step::Press(Key::Down),
                Step::Hold(Key::Ok),
                Step::Hold(Key::Ok),
                Step::Press(Key::Left),
                Step::Hold(Key::Up),
                Step::Hold(Key::Up),
                Step::Press(Key::Left),
                Step::Press(Key::Down),
                Step::Hold(Key::Ok),
                Step::Hold(Key::Up),
                Step::Hold(Key::Ok),
                Step::Wait(500),
                Step::Hold(Key::Left),
            ],
        },
        Scene {
            name: "a ship is lost",
            card: BEST,
            steps: &[
                Step::Hold(Key::Right),
                Step::Press(Key::Up),
                Step::Hold(Key::Up),
                Step::Press(Key::Left),
                Step::Hold(Key::Ok),
                Step::Hold(Key::Ok),
                Step::Hold(Key::Left),
                Step::Hold(Key::Ok),
                Step::Press(Key::Down),
                Step::Wait(500),
            ],
        },
        Scene { name: "paused", card: BEST, steps: &[Step::Press(Key::Back)] },
        Scene {
            name: "how to play",
            card: BEST,
            steps: &[Step::Press(Key::Back), Step::Press(Key::Up), Step::Press(Key::Ok)],
        },
        Scene { name: "over", card: BEST, steps: &[Step::Wait(300_000)] },
        Scene {
            name: "a new best that the card did not take",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Up),
                Step::Press(Key::Right),
                Step::Hold(Key::Up),
                Step::Press(Key::Down),
                Step::Hold(Key::Up),
                Step::Press(Key::Ok),
                Step::Hold(Key::Up),
                Step::Press(Key::Down),
                Step::Press(Key::Right),
                Step::Press(Key::Up),
                Step::Hold(Key::Right),
                Step::Press(Key::Ok),
                Step::Press(Key::Left),
                Step::Press(Key::Ok),
                Step::Wait(300_000),
            ],
        },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            game: Game::new(is_upright(with.turn)),
            state: State::Playing,
            ticked: with.now,
            held: Hands::default(),
            pressed: Hands::default(),
            picked: None,
            // With no card there is still a game. It is only said when there is something to keep.
            best: best::read(with.files).unwrap_or(0),
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.state {
            State::Playing => {
                let picked = self.picked.map(|(kind, _)| kind);
                let picture = |canvas: &mut Canvas<'_>| draw(&self.game, picked, words, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            State::Stopped(menu) => self.show_list(*menu, language, show),
            State::Reading(_, scroll) => {
                show(&View::new(words.how_to_play, Content::Page(Page::new(words.rules, scroll))));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let menu = match &mut self.state {
            State::Playing => return self.play(touch),
            State::Reading(_, scroll) => {
                scroll.touch(touch);
                return Change::Stay;
            }
            State::Stopped(menu) => *menu,
        };
        if !is_ok {
            let selected = step(menu.selected, self.entries(menu.of).count(), touch);
            self.state = State::Stopped(Menu { selected, ..menu });
            return Change::Moved;
        }
        match self.entries(menu.of).nth(menu.selected) {
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::NewGame) => {
                self.keep(with);
                (self.game, self.picked) = (Game::new(is_upright(with.turn)), None);
                self.go_on(with)
            }
            Some(Entry::HowToPlay) => {
                self.state = State::Reading(menu, Scroll::default());
                Change::Opened
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing)
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        match self.state {
            State::Playing => {
                self.stop(Stop::Paused);
                Some(Change::Opened)
            }
            State::Reading(menu, _) => {
                self.state = State::Stopped(menu);
                Some(Change::Returned)
            }
            State::Stopped(_) => None,
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.is_playing().then(|| self.ticked.wrapping_add(TICK))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.ticked = with.now;
        let pressed = core::mem::take(&mut self.pressed);
        let hands = Hands {
            left: self.held.left || pressed.left,
            right: self.held.right || pressed.right,
            pushes: self.held.pushes || pressed.pushes,
            brakes: self.held.brakes || pressed.brakes,
            fires: self.held.fires || pressed.fires,
        };
        let tick = self.game.tick(hands, is_upright(with.turn), with.random);
        let named = self.picked.filter(|(_, left)| *left > 0).map(|(kind, left)| (kind, left - 1));
        self.picked = tick.picked.map(|kind| (kind, NAMED)).or(named);
        if tick.is_end {
            let before = self.best;
            self.keep(with);
            let is_best = self.best > before && self.best == self.game.score;
            self.stop(if is_best { Stop::NewBest } else { Stop::Over });
            Change::Opened
        } else if tick.has_crashed {
            Change::Says(Signal::Failed)
        } else if tick.picked == Some(Kind::Bomb) {
            Change::Says(Signal::Done)
        } else if tick.is_hit || tick.picked.is_some() {
            Change::Felt
        } else {
            Change::Progress
        }
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        if self.is_playing() {
            self.stop(Stop::Paused);
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

/// As Momentum's app leaves it: a best score of 42.
const BEST: Card = Card::In(&[("game_asteroids.save", SAVED)]);
const SAVED: &str = "\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0*\0\0\0";
