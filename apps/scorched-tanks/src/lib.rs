// SPDX-License-Identifier: GPL-3.0-only

//! Scorched Tanks, for two who hand each other the device. Up and Down aim, Left and Right change the power, OK fires.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_design::{Action, Canvas, Content, DELAY, Key, Line, List, Row, Touch, View, step};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Rgb, Scene, Step, With};

use game::{Flew, Game, MOST_ANGLE, MOST_POWER, Side};
use words::{WORDS, Words};

/// Milliseconds for each step of a shot, and for each step of what a held key changes.
const PACE: u32 = 50;
/// For how long a miss is seen. The next one can aim already.
const MISS: u32 = 400;
/// For how long a hit is seen before the round is over.
const HIT: u32 = 900;
/// For how long the light flashes with a shot.
const FLASH: u16 = 100;

pub struct ScorchedTanks {
    game: Game,
    state: State,
    /// The rounds that each one won.
    wins: [u16; 2],
    /// When the shot last went on.
    flown: u32,
    /// The key that changes the aim, and when it does it again.
    held: Option<(Key, u32)>,
    burst: Option<Burst>,
}

/// Where a shot came down.
struct Burst {
    since: u32,
    at: (i32, i32),
    is_hit: bool,
}

enum State {
    Playing,
    Paused { selected: usize },
    Over { selected: usize, winner: Side },
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NextRound,
    Wins(Side),
    NewMatch,
}

impl Burst {
    const fn ends(&self) -> u32 {
        self.since.wrapping_add(if self.is_hit { HIT } else { MISS })
    }
}

const fn is_due(then: u32, now: u32) -> bool {
    now.wrapping_sub(then) as i32 >= 0
}

impl ScorchedTanks {
    fn round(begins: Side, with: &mut With<'_>) -> Game {
        Game::new(begins, &mut |count| with.random.below(count))
    }

    /// The rows of the list, when it is not playing.
    const fn entries(&self) -> [Entry; 4] {
        let first = if matches!(self.state, State::Over { .. }) { Entry::NextRound } else { Entry::GoOn };
        [first, Entry::Wins(Side::Left), Entry::Wins(Side::Right), Entry::NewMatch]
    }

    fn play(&mut self, with: &With<'_>) -> Change {
        (self.state, self.flown, self.held) = (State::Playing, with.now, None);
        if let Some(burst) = &mut self.burst {
            burst.since = with.now;
        }
        Change::Opened
    }

    /// A key changes the aim by one, as far as it goes.
    fn aim(&mut self, key: Key) -> Change {
        let tank = self.game.aimed();
        let (value, most) = match key {
            Key::Up | Key::Down => (&mut tank.angle, MOST_ANGLE),
            _ => (&mut tank.power, MOST_POWER),
        };
        let is_more = matches!(key, Key::Up | Key::Right);
        *value = if is_more { (*value + 1).min(most) } else { value.saturating_sub(1) };
        Change::Progress
    }

    fn fly(&mut self, with: &mut With<'_>) -> Change {
        // After something that took long the shot does not jump ahead.
        let next = self.flown.wrapping_add(PACE);
        self.flown = if with.now.wrapping_sub(next) > 4 * PACE { with.now } else { next };
        let flew = self.game.fly(&mut |count| with.random.below(count));
        if flew == Flew::Further {
            return Change::Progress;
        }
        self.burst = self.game.landed.map(|at| Burst { since: with.now, at, is_hit: flew == Flew::Hit });
        Change::Felt
    }

    fn show_list(&self, title: &str, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let entries = self.entries();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match entries[at] {
            Entry::GoOn => show(Row::of(Action::press(words.go_on))),
            Entry::NextRound => show(Row::of(Action::press(words.next_round).commits())),
            Entry::Wins(side) => {
                let wins = Line::from_format(format_args!("{}", self.wins[side as usize]));
                show(Row::fact(words.players[side as usize], wins.as_str()));
            }
            Entry::NewMatch => show(Row::of(Action::press(words.new_match).commits())),
        };
        show(&View::new(title, Content::List(List { count: entries.len(), selected, row: &row, empty: None })));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        let (angle, power) = (draw::angle(&self.game), draw::power(&self.game));
        let player = words.players[self.game.turn as usize];
        let (angle, power, wind) = (angle.as_str(), power.as_str(), self.game.wind);
        Line::from_format(format_args!("{player}, {angle}, {power}, {}: {wind}", words.wind))
    }
}

impl App for ScorchedTanks {
    const ABOUT: About = About {
        id: "scorched_tanks",
        name: Both { english: "Scorched Tanks", portuguese: "Scorched Tanks" },
        purpose: Both {
            english: "Two players shoot over a hill, in turns",
            portuguese: "Dois jogadores atiram por cima de um morro, um de cada vez",
        },
        group: Group::Games,
        folder: "scorched_tanks",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/jasniec/flipper-scorched-tanks-game",
            authors: "jasniec",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: NONE, steps: &[] },
        Scene { name: "a shot over the display", card: NONE, steps: HIGH },
        Scene { name: "a miss, and the turn of the other one", card: NONE, steps: &[OK, Step::Wait(1_000)] },
        Scene { name: "a hit", card: NONE, steps: HIT_IT },
        Scene { name: "paused", card: NONE, steps: &[Step::Press(Key::Back)] },
        Scene { name: "the round is over", card: NONE, steps: WON },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let game = Self::round(Side::Left, with);
        Self { game, state: State::Playing, wins: [0; 2], flown: with.now, held: None, burst: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Playing => {
                let picture = |canvas: &mut Canvas<'_>| draw::draw(&self.game, self.burst.as_ref(), words, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, words, show),
            State::Over { selected, winner } => {
                self.show_list(words.wins[winner as usize], selected, words, show);
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let entries = self.entries();
        let at = match &mut self.state {
            State::Playing => {
                let is_busy = self.game.is_flying() || self.burst.as_ref().is_some_and(|burst| burst.is_hit);
                return match touch {
                    Touch::Release(key) if self.held.is_some_and(|(held, _)| held == key) => {
                        self.held = None;
                        Change::Stay
                    }
                    _ if is_busy => Change::Stay,
                    Touch::Press(Key::Ok) => {
                        self.game.fire();
                        with.device.blink(Rgb::WHITE, FLASH);
                        (self.flown, self.held, self.burst) = (with.now, None, None);
                        Change::Felt
                    }
                    Touch::Press(key @ (Key::Up | Key::Down | Key::Left | Key::Right)) => {
                        self.held = Some((key, with.now.wrapping_add(DELAY)));
                        self.aim(key)
                    }
                    _ => Change::Stay,
                };
            }
            State::Paused { selected } | State::Over { selected, .. } if !is_ok => {
                *selected = step(*selected, entries.len(), touch);
                return Change::Moved;
            }
            State::Paused { selected } | State::Over { selected, .. } => *selected,
        };
        match entries.get(at) {
            Some(Entry::GoOn) => self.play(with),
            Some(Entry::NextRound) => {
                // Who was hit begins.
                self.game = Self::round(self.game.turn.other(), with);
                self.play(with)
            }
            Some(Entry::NewMatch) => {
                (self.game, self.wins, self.burst) = (Self::round(Side::Left, with), [0; 2], None);
                self.play(with)
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing)
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.is_playing().then(|| {
            self.pause(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        let State::Playing = self.state else { return None };
        let shot = self.game.is_flying().then(|| self.flown.wrapping_add(PACE));
        let burst = self.burst.as_ref().map(Burst::ends);
        let next = [shot, burst, self.held.map(|(_, next)| next)].into_iter().flatten();
        next.reduce(|one, other| if is_due(one, other) { one } else { other })
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if let Some(burst) = self.burst.take_if(|burst| is_due(burst.ends(), with.now)) {
            if burst.is_hit {
                let winner = self.game.turn;
                self.wins[winner as usize] = self.wins[winner as usize].saturating_add(1);
                self.state = State::Over { selected: 0, winner };
                return Change::Opened;
            }
            return Change::Progress;
        }
        if self.game.is_flying() {
            return self.fly(with);
        }
        match self.held {
            Some((key, next)) if is_due(next, with.now) => {
                self.held = Some((key, with.now.wrapping_add(PACE)));
                self.aim(key)
            }
            _ => Change::Stay,
        }
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        if self.is_playing() {
            self.state = State::Paused { selected: 0 };
        }
    }
}

const NONE: Card = Card::In(&[]);
const OK: Step = Step::Press(Key::Ok);
const UP: Step = Step::Hold(Key::Up);
const MORE: Step = Step::Hold(Key::Right);
const HIGH: &[Step] = &[UP, UP, UP, MORE, MORE, MORE, MORE, MORE, MORE, OK];
/// An angle of 51 and a power of 76.
const HIT_IT: &[Step] = &[UP, MORE, MORE, MORE, MORE, Step::Press(Key::Right), Step::Press(Key::Right), OK, FLIGHT];
const WON: &[Step] =
    &[UP, MORE, MORE, MORE, MORE, Step::Press(Key::Right), Step::Press(Key::Right), OK, FLIGHT, Step::Wait(1_000)];
const FLIGHT: Step = Step::Wait(1_000);
