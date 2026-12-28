// SPDX-License-Identifier: GPL-3.0-only

//! Jetpack Joyride. OK flies up, and without it the flyer falls. What it keeps is in the file of Momentum's app.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod art;
mod draw;
mod icon;
mod save;
mod words;
mod world;

#[cfg(test)]
mod tests;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Row, Signal, Touch, View, step, within};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, GameOver, Group, Language, NotSaved, OldFile, Origin, Scene, Step, Trouble,
    With,
};

use draw::{count, higher, meters};
use save::Save;
use words::{WORDS, Words};
use world::{METER, Went, World};

/// Milliseconds for each step.
const PACE: u32 = 40;
/// For how long the crash is seen before the end comes.
const LOOK: u32 = 800;

pub struct JetpackJoyride {
    world: World,
    state: State,
    /// When the game last went on.
    stepped: u32,
    /// OK is down.
    is_up: bool,
    /// What the card has, as far as this app knows.
    saved: Save,
    /// What it does not have yet.
    owed: Save,
    /// Why it does not.
    trouble: Option<Trouble>,
}

enum State {
    /// It waits for OK, before the first step or after a pause.
    Ready,
    Playing,
    /// The last picture of a game.
    Crashed {
        since: u32,
        ending: GameOver,
    },
    Paused {
        selected: usize,
    },
    Over(GameOver),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Distance,
    Coins,
    Best,
    AllCoins,
    NotSaved(Trouble),
    Clear,
}

/// A new one, as high as the person holds the device.
fn hall(with: &With<'_>) -> World {
    let mut world = World::new();
    world.fit(higher(with.turn));
    world
}

impl JetpackJoyride {
    /// The rows of the list, when it is not playing.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        // Once it is over, what there is beside another game.
        let first: &[Entry] = match self.state {
            State::Over(_) => &[],
            _ => &[Entry::GoOn, Entry::NewGame, Entry::Distance, Entry::Best],
        };
        let rest = [Entry::Coins, Entry::AllCoins, Entry::Clear];
        first.iter().copied().chain(rest).chain(self.trouble.map(Entry::NotSaved))
    }

    /// The game that is there.
    const fn game(&self) -> Save {
        Save { best: self.world.distance, coins: self.world.coins }
    }

    /// Of all games, with this one while it is not over.
    fn all(&self) -> Save {
        let before = self.saved.and(self.owed);
        if matches!(self.state, State::Over(_) | State::Crashed { .. }) { before } else { before.and(self.game()) }
    }

    /// Puts what is owed on the card. The card is asked again, because it may be another one by now.
    fn keep(&mut self, with: &mut With<'_>) {
        if self.owed == Save::default() && self.trouble.is_none() {
            return;
        }
        let kept = Save::read(with.files).and_then(|before| {
            let all = before.and(self.owed);
            if all != before {
                all.write(with.files)?;
            }
            Ok(all)
        });
        match kept {
            Ok(all) => (self.saved, self.owed, self.trouble) = (all, Save::default(), None),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }

    /// The game counts, however it ended. What it brought is there for the next one, or for the way out.
    fn count_game(&mut self, with: &mut With<'_>) {
        if !matches!(self.state, State::Over(_) | State::Crashed { .. }) {
            self.owed = self.owed.and(self.game());
        }
        self.keep(with);
    }

    fn clear(&mut self, with: &mut With<'_>) -> Change {
        match Save::default().write(with.files) {
            Ok(()) => {
                (self.saved, self.owed, self.trouble) = (Save::default(), Save::default(), None);
                if let State::Over(ending) = &mut self.state {
                    ending.forget();
                }
                Change::Says(Signal::Done)
            }
            Err(trouble) => {
                self.trouble = Some(trouble);
                Change::Says(Signal::Failed)
            }
        }
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.count_game(with);
        self.world = hall(with);
        self.play(false, with.now);
        Change::Opened
    }

    fn play(&mut self, is_up: bool, now: u32) {
        (self.state, self.stepped, self.is_up) = (State::Playing, now, is_up);
    }

    fn go(&mut self, with: &mut With<'_>) -> Change {
        // After something that took long the game does not jump ahead.
        let next = self.stepped.wrapping_add(PACE);
        self.stepped = if with.now.wrapping_sub(next) > 4 * PACE { with.now } else { next };
        if self.world.step(self.is_up) != Went::Hit {
            self.world.arrive(self.is_up, with.random);
            return Change::Progress;
        }
        let flew = self.world.meters();
        let before = self.saved.and(self.owed).best / METER;
        self.count_game(with);
        // The card may have come only now, with a better one.
        let best = self.saved.and(self.owed).best / METER;
        let ending = GameOver::scored(flew, if best > flew { best } else { before });
        self.state = State::Crashed { since: with.now, ending };
        if ending.is_record() { Change::Says(Signal::Done) } else { Change::Felt }
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // It takes the place of the one that is there.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Distance) => show(Row::fact(words.distance, meters(self.world.meters()).as_str())),
            Some(Entry::Coins) => show(Row::fact(words.coins, count(self.world.coins).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, meters(self.all().best / METER).as_str())),
            Some(Entry::AllCoins) => show(Row::fact(words.all_coins, count(self.all().coins).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            Some(Entry::Clear) => show(Row::of(Action::hold(words.clear))),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_game(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let scene = draw::Scene {
            world: &self.world,
            is_up: self.is_up,
            has_crashed: matches!(self.state, State::Crashed { .. }),
            hint: matches!(self.state, State::Ready).then_some(words.hint),
        };
        let picture = |canvas: &mut Canvas<'_>| scene.draw(canvas);
        // For whoever does not see the picture.
        let (distance, coins) = (meters(self.world.meters()), count(self.world.coins));
        let (distance, coins) = (distance.as_str(), coins.as_str());
        let title = Line::from_format(format_args!("Jetpack Joyride, {distance}, {}: {coins}", words.coins));
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }
}

impl App for JetpackJoyride {
    const ABOUT: About = About {
        id: "jetpack_joyride",
        name: Both { english: "Jetpack Joyride", portuguese: "Jetpack Joyride" },
        purpose: Both {
            english: "Fly far, take the coins and stay clear of the rockets",
            portuguese: "Voe longe, pegue as moedas e desvie dos foguetes",
        },
        group: Group::Games,
        folder: "jetpack_joyride",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/jetpack_joyride",
            authors: "timstrasser",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OLD_FILE: Option<OldFile> = Some(OldFile { from: "apps/Games/jetpack.save", to: "jetpack.save" });

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: SCORES, steps: &[] },
        Scene { name: "in the middle of a game", card: SCORES, steps: GAME },
        Scene { name: "a rocket that comes", card: SCORES, steps: ROCKET },
        Scene { name: "paused", card: SCORES, steps: PAUSED },
        Scene { name: "the crash", card: SCORES, steps: CRASH },
        Scene { name: "over", card: SCORES, steps: OVER },
        Scene { name: "over, with nothing on the card yet", card: Card::In(&[]), steps: OVER },
        Scene { name: "over, with no card", card: Card::Out, steps: OVER },
        Scene { name: "what else there is then", card: Card::Out, steps: MORE },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            world: hall(with),
            state: State::Ready,
            stepped: with.now,
            is_up: false,
            // With no card there is still a game. It is only said when there is something to keep.
            saved: Save::read(with.files).unwrap_or_default(),
            owed: Save::default(),
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Ready | State::Playing | State::Crashed { .. } => self.show_game(words, show),
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over(ending) => {
                let rows = self.entries().count();
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show(words.meters, rows, self.trouble.map(NotSaved::Card), language, show),
                }
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Ready if touch == Touch::Press(Key::Ok) => {
                self.play(true, with.now);
                return Change::Progress;
            }
            State::Playing => {
                match touch {
                    Touch::Press(Key::Ok) => self.is_up = true,
                    Touch::Release(Key::Ok) => self.is_up = false,
                    _ => {}
                }
                return Change::Stay;
            }
            State::Ready | State::Crashed { .. } => return Change::Stay,
            State::Paused { selected } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            State::Paused { selected } => within(*selected, count),
            State::Over(ending) => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => return self.new_game(with),
                AtEnd::Row(at) => at,
                AtEnd::Aside(_) => return Change::Stay,
                AtEnd::Screen(change) => return change,
            },
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => {
                self.world.fit(higher(with.turn));
                self.state = State::Ready;
                Change::Opened
            }
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            Some(Entry::Clear) => self.clear(with),
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Ready | State::Playing | State::Crashed { .. })
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        if let State::Over(ending) = &mut self.state {
            return ending.back();
        }
        let has_begun = self.world.distance > 0;
        (self.is_playing() && has_begun).then(|| {
            self.pause(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        match self.state {
            State::Playing => Some(self.stepped.wrapping_add(PACE)),
            State::Crashed { since, .. } => Some(since.wrapping_add(LOOK)),
            _ => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if matches!(self.state, State::Playing) {
            return self.go(with);
        }
        self.pause(with);
        Change::Opened
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        self.is_up = false;
        match self.state {
            State::Ready | State::Playing => self.state = State::Paused { selected: 0 },
            State::Crashed { ending, .. } => self.state = State::Over(ending),
            _ => {}
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.count_game(with);
    }
}

/// 1112 m, and 7 coins.
const SCORES: Card = Card::In(&[("jetpack.save", "\u{78}\u{2b}\0\0\u{7}\0\0\0")]);
const TAP: Step = Step::Press(Key::Ok);
const UP: Step = Step::Hold(Key::Ok);
const GAME: &[Step] = &[UP, TAP, TAP, UP, TAP, Step::Wait(700), UP, TAP];
const ROCKET: &[Step] = &[UP, Step::Wait(12_000)];
const PAUSED: &[Step] = &[UP, TAP, TAP, UP, TAP, Step::Press(Key::Back)];
/// A rocket hits the flyer at the end of this wait, whichever way the device is held.
const HIT: Step = Step::Wait(8_300);
const CRASH: &[Step] = &[UP, Step::Wait(3_500), UP, Step::Wait(500), UP, Step::Wait(500), HIT];
const OVER: &[Step] = &[UP, Step::Wait(3_500), UP, Step::Wait(500), UP, Step::Wait(500), HIT, Step::Wait(1_000)];
const DOWN: Step = Step::Press(Key::Down);
const MORE: &[Step] =
    &[UP, Step::Wait(3_500), UP, Step::Wait(500), UP, Step::Wait(500), HIT, Step::Wait(1_000), DOWN, DOWN, DOWN, DOWN];
