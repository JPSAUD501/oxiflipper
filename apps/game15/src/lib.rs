// SPDX-License-Identifier: GPL-3.0-only

//! Game 15. An arrow slides the tile beside the gap into it, until the tiles are in order from 1 to 15.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod kept;
mod words;

use oxiflipper_design::{
    Action, Canvas, Content, Icon, Key, Line, List, Message, Name, Question, Row, Signal, Touch, View, step, within,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, OldFile, Origin, Scene, Step, Trouble, With};

use draw::{Picture, Slide};
use game::{Game, Way};
use kept::{Kept, Last};
use words::{WORDS, best, clock, count, so_far};

/// How long the solved board is there before the result comes, in milliseconds.
const LOOK: u32 = 1000;
/// Who does not move a tile for this long is thinking, and then the card has time for the game. So it is there also
/// when the power goes away.
const REST: u32 = 3000;
/// How long it is felt that a game begins or goes on, as in Momentum.
const BEGINS: u16 = 100;

pub struct Game15 {
    game: Game,
    slide: Option<Slide>,
    /// When the picture of the slide changes next.
    slides: u32,
    best: Option<u16>,
    state: State,
    /// Nobody could look for a kept game yet, because the card did not answer.
    is_unread: bool,
    /// The card has all of it.
    is_kept: bool,
    /// When the game goes to the card, if nothing moves until then.
    rests: Option<u32>,
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy)]
enum State {
    Playing,
    /// The last tile arrived, and the result comes at this time.
    Solved {
        until: u32,
        is_best: bool,
    },
    Paused {
        selected: usize,
    },
    /// The card does not keep the game, and leaving loses it.
    NotKept {
        trouble: Trouble,
        /// For a game that is over, whether it is a new best.
        result: Option<bool>,
    },
    /// Whether to begin another game, and lose this one.
    Asking {
        selected: usize,
    },
    Over {
        selected: usize,
        is_best: bool,
    },
    /// What the card had is no game.
    Damaged,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Moves,
    Time,
    Best,
    NotSaved(Trouble),
}

const fn way(key: Key) -> Option<Way> {
    match key {
        Key::Up => Some(Way::Up),
        Key::Down => Some(Way::Down),
        Key::Left => Some(Way::Left),
        Key::Right => Some(Way::Right),
        Key::Ok | Key::Back => None,
    }
}

/// Which of the two is first, on a clock that goes round.
fn earlier(one: u32, other: u32) -> u32 {
    if one.wrapping_sub(other) as i32 <= 0 { one } else { other }
}

fn is_over(then: u32, now: u32) -> bool {
    now.wrapping_sub(then) as i32 >= 0
}

/// None is that there is none yet.
fn fewer(one: Option<u16>, other: Option<u16>) -> Option<u16> {
    one.into_iter().chain(other).min()
}

impl Game15 {
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let go_on = matches!(self.state, State::Paused { .. }).then_some(Entry::GoOn);
        // Before the others, because it has to be in sight.
        let not_saved = self.trouble.map(Entry::NotSaved);
        let facts = [Entry::Moves, Entry::Time, Entry::Best];
        go_on.into_iter().chain([Entry::NewGame]).chain(not_saved).chain(facts)
    }

    fn keep(&mut self, with: &mut With<'_>) {
        self.rests = None;
        if !self.is_kept {
            self.trouble = self.save(with).err();
            self.is_kept = self.trouble.is_none();
        }
    }

    /// The card is asked again first, because it may be another one than when the app opened, with a better best.
    fn save(&mut self, with: &mut With<'_>) -> Result<(), Trouble> {
        let kept = kept::read(with.files)?;
        self.best = fewer(self.best, kept.best);
        if let (Last::ToGoOn(game), true, 0) = (kept.game, self.is_unread, self.game.moves) {
            self.game = game;
        }
        self.is_unread = false;
        kept::save(with.files, self.best, &self.game)
    }

    fn go_on(&mut self, with: &With<'_>) -> Change {
        self.game.go_on(with.now);
        self.state = State::Playing;
        Change::Opened
    }

    fn begin(&mut self, with: &mut With<'_>) -> Change {
        (self.game, self.slide, self.is_kept) = (Game::deal(with.random), None, false);
        self.go_on(with)
    }

    fn count(&mut self, now: u32) {
        let before = self.game.time;
        self.game.count(now);
        self.is_kept &= self.game.time == before;
    }

    fn stop(&mut self, with: &mut With<'_>) {
        self.count(with.now);
        self.game.stop();
        self.slide = None;
        self.keep(with);
        self.state = State::Paused { selected: 0 };
    }

    fn play(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Change::Stay };
        let Some(way) = way(key) else {
            if touch != Touch::Press(Key::Ok) {
                return Change::Stay;
            }
            self.stop(with);
            return Change::Opened;
        };
        let Some(to) = self.game.slide(way, with.now) else {
            // Who holds an arrow gets to the end of the row, and there is nothing wrong with that.
            return if touch == Touch::Press(key) { Change::Felt } else { Change::Stay };
        };
        self.slide = Some(Slide { to, way, step: 1 });
        self.slides = with.now.wrapping_add(Slide::PACE);
        self.is_kept = false;
        self.rests = Some(with.now.wrapping_add(REST));
        if !self.game.board.is_solved() {
            return Change::Progress;
        }
        let before = self.best;
        self.best = fewer(before, Some(self.game.moves));
        self.keep(with);
        let is_best = self.best == Some(self.game.moves) && self.best != before;
        self.state = State::Solved { until: with.now.wrapping_add(LOOK), is_best };
        Change::Says(Signal::Done)
    }

    fn show_result(&mut self, is_best: bool) -> Change {
        self.slide = None;
        self.state = State::Over { selected: 0, is_best };
        Change::Opened
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        // With a game on the board it asks first. Who still plays as the last tile arrives does not begin another one.
        let asks = matches!(self.state, State::Paused { .. });
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::NewGame) if asks => show(Row::of(Action::press(words.new_game))),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Moves) => show(Row::fact(words.moves, count(self.game.moves).as_str())),
            Some(Entry::Time) => show(Row::fact(words.time, clock(self.game.seconds()).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, best(self.best).as_str())),
            // It opens the reason, which has no room in the row when the display is upright.
            Some(Entry::NotSaved(_)) => show(Row::new(words.not_saved, Action::press(words.why))),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    /// What is on the board, for whoever does not see the picture.
    fn title(&self, name: &str) -> Line {
        let tiles = self.game.board.tiles();
        Line::from_format(format_args!("{name}: {tiles:?}"))
    }
}

impl App for Game15 {
    const ABOUT: About = About {
        id: "game15",
        name: Both { english: "Game 15", portuguese: "Jogo 15" },
        purpose: Both {
            english: "Slide the tiles until they are in order",
            portuguese: "Deslize as peças até ficarem em ordem",
        },
        group: Group::Games,
        folder: "game15",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/game15",
            authors: "x27",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OLD_FILE: Option<OldFile> = Some(OldFile { from: "apps/Games/game15.save", to: "game15.save" });

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "a game that was kept", card: KEPT, steps: &[] },
        Scene { name: "after more than an hour", card: LONG, steps: &[] },
        Scene { name: "after two moves", card: KEPT, steps: &[Step::Press(Key::Left), Step::Press(Key::Up)] },
        Scene { name: "paused", card: KEPT, steps: &[Step::Press(Key::Ok)] },
        Scene {
            name: "a new game in the middle of one",
            card: KEPT,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Ok)],
        },
        Scene { name: "solved", card: ONE_SHORT, steps: &[Step::Press(Key::Left)] },
        Scene { name: "over", card: ONE_SHORT, steps: &[Step::Press(Key::Left), Step::Wait(LOOK)] },
        Scene { name: "over, with a new best", card: BETTER, steps: &[Step::Press(Key::Left), Step::Wait(LOOK)] },
        Scene {
            name: "leaving, with no card",
            card: Card::Out,
            steps: &[Step::Press(Key::Up), Step::Press(Key::Left), Step::Press(Key::Back)],
        },
        Scene {
            name: "paused, with no card",
            card: Card::Out,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Down)],
        },
        Scene { name: "a file that is damaged", card: Card::In(&[("game15.save", "2\0\0\0")]), steps: &[] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let kept = kept::read(with.files);
        let (is_unread, trouble) = (kept.is_err(), kept.as_ref().err().copied());
        let Kept { best, game } = kept.unwrap_or(Kept { best: None, game: Last::Over });
        let state = if matches!(game, Last::Damaged) { State::Damaged } else { State::Playing };
        let is_kept = matches!(game, Last::ToGoOn(_));
        let game = match game {
            // Its time goes on with the first key, and not while the person still finds out where they were.
            Last::ToGoOn(game) => game,
            Last::Over | Last::Damaged => Game::deal(with.random),
        };
        Self { game, slide: None, slides: with.now, best, state, is_unread, is_kept, rests: None, trouble }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Playing | State::Solved { .. } => {
                let picture = Picture { game: &self.game, slide: self.slide, best: self.best, words };
                let draw = |canvas: &mut Canvas<'_>| picture.draw(canvas);
                show(&View::new(self.title(words.title).as_str(), Content::Drawing(&draw)));
            }
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over { selected, is_best } => {
                self.show_list(if is_best { words.new_best } else { words.solved }, selected, language, show);
            }
            State::Asking { selected } => {
                let answers = [Action::press(words.go_on), Action::press(words.new_game)];
                let thing = so_far(&self.game, language);
                let question = Question {
                    icon: Icon::Game,
                    thing: Name(thing.as_str()),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected,
                };
                show(&View::new(words.lose_it, Content::Question(question)));
            }
            State::NotKept { trouble, .. } => {
                let view = View::new(words.not_saved, Content::Message(trouble.message(language)));
                show(&View { action: Some(Action::press(words.go_on)), back: Some(words.leave), ..view });
            }
            State::Damaged => {
                let message = Message {
                    picture: oxiflipper_design::Picture::Icon(Icon::Warning),
                    heading: words.damaged,
                    body: words.damaged_body,
                    progress: None,
                };
                let view = View::new(words.title, Content::Message(message));
                show(&View { action: Some(Action::press(words.play)), ..view });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Playing => return self.play(touch, with),
            State::Solved { is_best, .. } => {
                let is_best = *is_best;
                return if matches!(touch, Touch::Press(_)) { self.show_result(is_best) } else { Change::Stay };
            }
            State::NotKept { result: Some(is_best), .. } if is_ok => {
                let is_best = *is_best;
                return self.show_result(is_best);
            }
            State::Damaged | State::NotKept { .. } => return if is_ok { self.go_on(with) } else { Change::Stay },
            State::Asking { selected } if is_ok => {
                return if *selected == 0 { self.go_on(with) } else { self.begin(with) };
            }
            State::Asking { selected } => {
                *selected = step(*selected, 2, touch);
                return Change::Moved;
            }
            State::Paused { selected } | State::Over { selected, .. } if is_ok => within(*selected, count),
            State::Paused { selected } | State::Over { selected, .. } => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => {
                with.device.vibrate(&[BEGINS]);
                self.go_on(with)
            }
            Some(Entry::NewGame) if matches!(self.state, State::Paused { .. }) && self.game.moves > 0 => {
                self.state = State::Asking { selected: 0 };
                Change::Opened
            }
            Some(Entry::NewGame) => self.begin(with),
            Some(Entry::NotSaved(trouble)) => {
                let result = if let State::Over { is_best, .. } = self.state { Some(is_best) } else { None };
                self.state = State::NotKept { trouble, result };
                Change::Opened
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing | State::Solved { .. })
    }

    /// The game is kept, so there is nothing to ask before the app closes, as long as the card takes it.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match self.state {
            State::Playing => {
                self.stop(with);
                self.state = State::NotKept { trouble: self.trouble?, result: None };
                Some(Change::Opened)
            }
            State::Solved { is_best, .. } => Some(self.show_result(is_best)),
            State::Paused { .. } => {
                self.go_on(with);
                Some(Change::Returned)
            }
            State::Asking { .. } => {
                self.state = State::Paused { selected: 0 };
                Some(Change::Returned)
            }
            State::NotKept { .. } | State::Over { .. } | State::Damaged => None,
        }
    }

    fn wakes(&self) -> Option<u32> {
        let result = match self.state {
            State::Playing => None,
            State::Solved { until, .. } => Some(until),
            _ => return None,
        };
        let slides = self.slide.map(|_| self.slides);
        result.into_iter().chain(slides).chain(self.game.next_second()).chain(self.rests).reduce(earlier)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if let State::Solved { until, is_best } = self.state
            && is_over(until, with.now)
        {
            return self.show_result(is_best);
        }
        self.count(with.now);
        if self.slide.is_some() && is_over(self.slides, with.now) {
            let late = with.now.wrapping_sub(self.slides) / Slide::PACE + 1;
            self.slides = self.slides.wrapping_add(late * Slide::PACE);
            let on_its_way = |slide: &Slide| slide.step < Slide::STEPS;
            self.slide =
                self.slide.map(|slide| Slide { step: slide.step.saturating_add(late), ..slide }).filter(on_its_way);
        }
        if self.rests.is_some_and(|then| is_over(then, with.now)) {
            self.keep(with);
        }
        Change::Progress
    }

    fn pause(&mut self, with: &mut With<'_>) {
        match self.state {
            State::Playing => self.stop(with),
            State::Solved { is_best, .. } => _ = self.show_result(is_best),
            _ => {}
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.count(with.now);
        self.keep(with);
    }

    /// The person thinks, with the device in their hand and no finger on a key.
    fn keeps_light(&self) -> bool {
        true
    }
}

/// A best of 96, 42 moves and 1:23.
const KEPT: Card = Card::In(&[(
    "game15.save",
    "\x60\0\0\0\x2a\0\0\0\x7c\x06\0\0\x01\x02\x03\x04\x05\0\x06\x08\x09\x0a\x07\x0c\x0d\x0e\x0b\x0f",
)]);
const LONG: Card = Card::In(&[(
    "game15.save",
    "\x60\0\0\0\x02\x04\0\0\x70\x19\x01\0\x01\x02\x03\x04\x05\0\x06\x08\x09\x0a\x07\x0c\x0d\x0e\x0b\x0f",
)]);
const ONE_SHORT: Card = Card::In(&[(
    "game15.save",
    "\x60\0\0\0\x77\0\0\0\x7c\x16\0\0\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\0\x0f",
)]);
const BETTER: Card = Card::In(&[(
    "game15.save",
    "\x60\0\0\0\x2a\0\0\0\x7c\x06\0\0\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\0\x0f",
)]);

#[cfg(test)]
mod tests;
