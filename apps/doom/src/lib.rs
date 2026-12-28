// SPDX-License-Identifier: GPL-3.0-only

//! DOOM: a level seen from the eyes of who walks in it. Up and Down walk, Left and Right turn, OK shoots, and walking
//! into a door opens it. Momentum's app has one level with no way out. Here there are three, a map of what was seen when
//! the device is held upright, and a game that goes on another day.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod art;
mod draw;
mod fingers;
mod icon;
mod level;
mod math;
mod save;
#[macro_use]
mod scenes;
mod sounds;
#[cfg(test)]
mod tests;
mod words;
mod world;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Message, Picture, Row, Touch, View, step, within};
use oxiflipper_kit::{About, App, Both, Change, Deed, Group, Language, License, NotSaved, Origin, Scene, Seen, With};

use fingers::Fingers;
use level::LEVELS;
use save::Best;
use sounds::Song;
use words::{WORDS, Words};
use world::{Cry, GUN_SHOT, HEALTHY, PACE, Went, World};

/// How many steps are made at once at most, when the app is called late. The rest of the time is lost, and nobody walks
/// into a foe that they did not see.
const LATE: u32 = 5;

pub struct Doom {
    world: World,
    state: State,
    fingers: Fingers,
    /// When the next step is.
    due: u32,
    /// The steps of the whole game, with those of the times that they died.
    steps: u32,
    /// The game that the card had.
    seen: Seen,
    best: Best,
    song: Song,
    /// Why the game or the best time is not on the card.
    trouble: Option<NotSaved>,
}

#[derive(Clone, Copy)]
enum State {
    /// Before the first step, with a game to go on with or without one.
    Title {
        is_saved: bool,
    },
    Playing,
    Paused {
        selected: usize,
    },
    Died {
        selected: usize,
    },
    /// Out of a level that is not the last one.
    Done {
        selected: usize,
    },
    Out {
        selected: usize,
    },
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    Next,
    TryAgain,
    StartOver,
    NewGame,
    Level,
    Health,
    Foes,
    Time,
    Best,
    AllLevels,
    NotSaved(NotSaved),
}

impl Doom {
    /// The rows of the list, when there is one.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let is_later = self.world.number > 0;
        let entries: &[Entry] = match self.state {
            State::Title { .. } | State::Playing => &[],
            State::Paused { .. } if is_later => {
                const { &[Entry::GoOn, Entry::StartOver, Entry::NewGame, Entry::Level, Entry::Health, Entry::Foes] }
            }
            State::Paused { .. } => {
                const { &[Entry::GoOn, Entry::StartOver, Entry::Level, Entry::Health, Entry::Foes] }
            }
            State::Died { .. } if is_later => {
                const { &[Entry::TryAgain, Entry::NewGame, Entry::Level, Entry::Foes, Entry::Time] }
            }
            State::Died { .. } => const { &[Entry::TryAgain, Entry::Level, Entry::Foes, Entry::Time] },
            State::Done { .. } => {
                const { &[Entry::Next, Entry::Level, Entry::Time, Entry::Best, Entry::Foes, Entry::Health] }
            }
            State::Out { .. } => {
                const { &[Entry::NewGame, Entry::AllLevels, Entry::Time, Entry::Best, Entry::Foes, Entry::Health] }
            }
        };
        let time = matches!(self.state, State::Paused { .. }).then_some([Entry::Time, Entry::Best]);
        let has_best = self.best[self.world.number] > 0;
        entries
            .iter()
            .copied()
            .chain(time.into_iter().flatten())
            .filter(move |entry| has_best || !matches!(entry, Entry::Best))
            .chain(self.trouble.map(Entry::NotSaved))
    }

    /// Lets the keys play.
    fn go_on(&mut self, with: &mut With<'_>) -> Change {
        self.song.end();
        with.sound.stop();
        (self.state, self.fingers, self.due) = (State::Playing, Fingers::default(), with.now.wrapping_add(PACE));
        Change::Opened
    }

    fn begin(&mut self, number: usize, health: u8, with: &mut With<'_>) -> Change {
        self.world = World::new(number, health);
        self.go_on(with)
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.steps = 0;
        with.device.did(Deed::Played);
        self.begin(0, HEALTHY, with)
    }

    /// Writes down what there is to go on with, and the best times.
    fn keep(&mut self, with: &mut With<'_>) {
        let (number, files, seen) = (self.world.number, &mut *with.files, &mut self.seen);
        let game = match self.state {
            State::Title { .. } => return,
            State::Playing | State::Paused { .. } if !self.world.is_dead() => {
                save::keep_game(files, seen, &self.world, self.steps)
            }
            State::Playing | State::Paused { .. } | State::Died { .. } => {
                save::keep_game(files, seen, &World::new(number, HEALTHY), self.steps)
            }
            State::Done { .. } => save::keep_game(files, seen, &World::new(number + 1, self.world.health), self.steps),
            // Whoever got out of the last level has nothing to go on with.
            State::Out { .. } => seen.delete(files),
        };
        let best = if self.best == Best::default() { Ok(self.best) } else { save::keep_best(files, self.best) };
        self.best = best.unwrap_or(self.best);
        self.trouble = game.err().or(best.err().map(NotSaved::Card));
    }

    fn stop(&mut self, with: &mut With<'_>) {
        self.state = State::Paused { selected: 0 };
        self.keep(with);
    }

    /// Out of the level.
    fn finish(&mut self, with: &mut With<'_>) -> Change {
        let (time, best) = (seconds(self.world.steps).max(1), &mut self.best[self.world.number]);
        *best = if *best == 0 { time } else { time.min(*best) };
        let is_last = self.world.number + 1 == LEVELS.len();
        self.state = if is_last { State::Out { selected: 0 } } else { State::Done { selected: 0 } };
        with.sound.play(if is_last { sounds::OUT } else { sounds::DONE });
        self.keep(with);
        Change::Opened
    }

    /// Makes the steps that are due.
    fn play(&mut self, with: &mut With<'_>) -> Change {
        let late = with.now.wrapping_sub(self.due) / PACE;
        let count = late.min(LATE - 1) + 1;
        self.due = if late < LATE { self.due.wrapping_add(count * PACE) } else { with.now.wrapping_add(PACE) };
        let mut loudest = None;
        for _ in 0..count {
            let (went, cry) = self.world.step(self.fingers.will());
            self.steps = self.steps.saturating_add(1);
            if self.world.gun == GUN_SHOT {
                self.fingers.has_shot();
            }
            loudest = loudest.max(cry);
            match went {
                Went::On => {}
                Went::Out => return self.finish(with),
                Went::Over => {
                    self.state = State::Died { selected: 0 };
                    self.keep(with);
                    return Change::Opened;
                }
            }
        }
        if let Some(cry) = loudest {
            with.sound.play(sounds::of(cry));
        }
        if matches!(loudest, Some(Cry::Hurt | Cry::Died)) { Change::Felt } else { Change::Progress }
    }

    fn show_title(&self, is_saved: bool, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let level = Line::from_format(format_args!("{} {}", words.level, self.world.number + 1));
        let message = Message {
            picture: Picture::Large(&art::FACE),
            heading: if is_saved { level.as_str() } else { words.goal },
            body: words.keys,
            progress: None,
        };
        let view = View::new("DOOM", Content::Message(message));
        if is_saved {
            let right = Some(Action::press(words.new_game));
            show(&View { action: Some(Action::press(words.go_on)), right, ..view });
        } else {
            show(&View { action: Some(Action::press(words.play)), ..view });
        }
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let (world, words) = (&self.world, WORDS.of(language));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(entry) = self.entries().nth(at) else { return };
            // Whoever still plays as the level ends does not begin another one.
            let act = |name| Row::of(Action::press(name).commits());
            match entry {
                Entry::GoOn => show(Row::of(Action::press(words.go_on))),
                Entry::Next => show(act(words.next)),
                Entry::TryAgain => show(act(words.try_again)),
                Entry::StartOver => show(act(words.start_over)),
                Entry::NewGame => show(act(words.new_game)),
                Entry::Level => show(Row::fact(words.level, of(world.number + 1, LEVELS.len()).as_str())),
                Entry::Health => show(Row::fact(words.health, percent(world.health).as_str())),
                Entry::Foes => show(Row::fact(words.foes, of(world.foes_down(), world.foes.len()).as_str())),
                Entry::Time => show(Row::fact(words.time, time(seconds(world.steps)).as_str())),
                Entry::Best => show(Row::fact(words.best, time(self.best[world.number]).as_str())),
                Entry::AllLevels => show(Row::fact(words.all_levels, time(seconds(self.steps)).as_str())),
                Entry::NotSaved(trouble) => show(trouble.row(language)),
            }
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        let world = &self.world;
        Line::from_format(format_args!(
            "DOOM, {} {}, {} {}, {} {}/{}",
            words.level,
            world.number + 1,
            words.health,
            world.health,
            words.foes,
            world.foes_down(),
            world.foes.len()
        ))
    }
}

fn seconds(steps: u32) -> u32 {
    (u64::from(steps) * u64::from(PACE) / 1000) as u32
}

fn time(seconds: u32) -> Line {
    Line::from_format(format_args!("{}:{:02}", seconds / 60, seconds % 60))
}

fn of(count: usize, all: usize) -> Line {
    Line::from_format(format_args!("{count}/{all}"))
}

fn percent(health: u8) -> Line {
    Line::from_format(format_args!("{health}%"))
}

impl App for Doom {
    const ABOUT: About = About {
        id: "doom",
        name: Both { english: "DOOM", portuguese: "DOOM" },
        purpose: Both {
            english: "Find the way out, past the demons", portuguese: "Ache a saída, apesar dos demônios"
        },
        group: Group::Games,
        folder: "doom",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/doom",
            authors: "xMasterX, Svarich, hedger, p4nic4ttack, daveruiz",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = scenes::SCENES;

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let (saved, seen) = save::open_game(with.files);
        let is_saved = saved.is_some();
        let (world, steps) = saved.unwrap_or_else(|| (World::new(0, HEALTHY), 0));
        let mut doom = Self {
            world,
            state: State::Title { is_saved },
            fingers: Fingers::default(),
            due: with.now,
            steps,
            seen,
            // With no card there is still a game. It is only said when there is something to keep.
            best: save::read_best(with.files).unwrap_or_default(),
            song: Song::default(),
            trouble: None,
        };
        doom.song.begin(with.now, with.sound);
        doom
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Title { is_saved } => self.show_title(is_saved, words, show),
            State::Playing => {
                let picture = |canvas: &mut Canvas<'_>| draw::draw(&self.world, words, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Died { selected } => self.show_list(words.over, selected, language, show),
            State::Done { selected } => self.show_list(words.done, selected, language, show),
            State::Out { selected } => self.show_list(words.out, selected, language, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Title { is_saved } => {
                return match touch {
                    _ if is_ok && *is_saved => self.go_on(with),
                    _ if is_ok => self.new_game(with),
                    Touch::Press(Key::Right) if *is_saved => self.new_game(with),
                    _ => {
                        self.song.begin(with.now, with.sound);
                        Change::Stay
                    }
                };
            }
            State::Playing => {
                self.fingers.touch(touch);
                return Change::Stay;
            }
            State::Paused { selected }
            | State::Died { selected }
            | State::Done { selected }
            | State::Out { selected } => {
                if !is_ok {
                    *selected = step(*selected, count, touch);
                    return Change::Moved;
                }
                within(*selected, count)
            }
        };
        let World { number, health, .. } = self.world;
        match self.entries().nth(at) {
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::Next) => self.begin(number + 1, health, with),
            Some(Entry::TryAgain | Entry::StartOver) => self.begin(number, HEALTHY, with),
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing)
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        matches!(self.state, State::Playing).then(|| {
            with.sound.stop();
            self.stop(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        match self.state {
            State::Title { .. } => self.song.wakes(),
            State::Playing => Some(self.due),
            _ => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        match self.state {
            State::Playing => self.play(with),
            State::Title { .. } => {
                self.song.go_on(with.sound);
                Change::Stay
            }
            _ => Change::Stay,
        }
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.song.end();
        if matches!(self.state, State::Playing) {
            self.stop(with);
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if matches!(self.state, State::Playing) || self.trouble.is_some() {
            self.keep(with);
        }
    }
}
