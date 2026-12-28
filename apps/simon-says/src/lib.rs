// SPDX-License-Identifier: GPL-3.0-only

//! Simon Says. Simon plays a row of tones on the four sides of a board, the person plays it again with the arrows, and
//! the next row has one more.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod best;
mod draw;
mod game;
mod icon;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_design::{
    Action, Canvas, Content, Key, Line, List, Message, Picture, Row, Signal, Touch, View, step, within,
};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, GameOver, Glow, Group, Language, License, NotSaved, Note, OldFile, Origin,
    Pitch, Rgb, Scene, Step, Trouble, With,
};

use draw::{Look, SIDES};
use game::{Came, Game, Way};
use words::{WORDS, Words};

/// How long a side is dark while Simon plays, and how long he waits before the next one, in milliseconds.
const PACE: u32 = 500;
/// From the end of a round to the next one. What the device says of it is over by then.
const GAP: u32 = 700;
/// For how long the person sees that a move was wrong.
const LOOK: u32 = 1_000;

const fn pitch(way: Way) -> Pitch {
    Pitch(match way {
        Way::Up => 58_733,
        Way::Down => 34_923,
        Way::Left => 49_388,
        Way::Right => 44_000,
    })
}

pub struct SimonSays {
    game: Game,
    state: State,
    /// When this phase of the game began.
    since: u32,
    /// The side that the person holds down.
    held: Option<Way>,
    /// The most rounds that a game had, as far as this app knows.
    best: u16,
    /// Why the best is not on the card.
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy)]
enum State {
    Ready,
    Playing(Phase),
    Paused {
        selected: usize,
    },
    /// And whether there are no more rounds.
    Over {
        ending: GameOver,
        is_through: bool,
    },
}

#[derive(Clone, Copy)]
enum Phase {
    /// Simon is about to begin.
    Gap,
    /// He plays the move with this number, from 0 on.
    Shows(u16),
    /// He played it.
    Rests(u16),
    /// The person plays.
    Listens,
    /// All moves were right.
    Right,
    Wrong,
    /// The last picture of a game, and whether there are no more rounds.
    Ends(bool),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    NotSaved(Trouble),
    Rounds,
    Best,
}

impl SimonSays {
    /// The rows of the list, when nobody plays.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        // The end has said all that there is, beside another game.
        let (first, facts): (&[Entry], &[Entry]) = match self.state {
            State::Over { .. } => (&[], &[]),
            _ => (&[Entry::GoOn, Entry::NewGame], &[Entry::Rounds, Entry::Best]),
        };
        first.iter().copied().chain(self.trouble.map(Entry::NotSaved)).chain(facts.iter().copied())
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        self.game = Game::new(with.random);
        self.go_on(with)
    }

    fn enter(&mut self, phase: Phase, with: &mut With<'_>) {
        (self.state, self.since) = (State::Playing(phase), with.now);
        // Red while Simon plays, so that the person knows whose turn it is.
        let is_simons = matches!(phase, Phase::Gap | Phase::Shows(_) | Phase::Rests(_));
        with.device.light(is_simons.then_some(Glow::new(Rgb::RED)));
    }

    /// Simon plays the round from its beginning, because nobody remembers half of it after a pause.
    fn go_on(&mut self, with: &mut With<'_>) -> Change {
        self.game.again();
        self.held = None;
        self.enter(Phase::Gap, with);
        Change::Opened
    }

    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.game.done() > self.best || self.trouble.is_some() {
            self.best = self.best.max(self.game.done());
            match best::keep(with.files, self.best) {
                Ok(best) => (self.best, self.trouble) = (best, None),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn show_move(&mut self, at: u16, with: &mut With<'_>) -> Change {
        with.sound.play(&[Note::new(pitch(self.game.way(at)), PACE as u16)]);
        self.enter(Phase::Shows(at), with);
        Change::Progress
    }

    /// The person let go, or something ends the tone.
    fn let_go(&mut self, with: &mut With<'_>) {
        if self.held.take().is_some() {
            with.sound.stop();
        }
    }

    fn play(&mut self, phase: Phase, touch: Touch, with: &mut With<'_>) -> Change {
        let (Touch::Press(key) | Touch::Release(key)) = touch else { return Change::Stay };
        let way = match key {
            Key::Up => Way::Up,
            Key::Down => Way::Down,
            Key::Left => Way::Left,
            Key::Right => Way::Right,
            Key::Ok | Key::Back => return Change::Stay,
        };
        if touch == Touch::Release(key) {
            if self.held == Some(way) {
                self.let_go(with);
                return Change::Progress;
            }
            return Change::Stay;
        }
        let Phase::Listens = phase else { return Change::Stay };
        let came = self.game.answer(way);
        self.held = Some(way);
        if let Came::Wrong | Came::Over = came {
            with.sound.stop();
            self.enter(if came == Came::Over { Phase::Ends(false) } else { Phase::Wrong }, with);
            return Change::Says(Signal::Failed);
        }
        with.sound.play(&[Note::held(pitch(way))]);
        match came {
            Came::Round => self.enter(Phase::Right, with),
            Came::All => self.enter(Phase::Ends(true), with),
            Came::Right | Came::Wrong | Came::Over => {}
        }
        Change::Progress
    }

    fn end(&mut self, is_through: bool, with: &mut With<'_>) {
        let (done, before) = (self.game.done(), self.best);
        self.keep(with);
        // The card that is in now may have more than the one from before.
        let before = if self.best > done { self.best } else { before };
        self.state = State::Over { ending: GameOver::scored(done.into(), before.into()), is_through };
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let number = |number: u16| Line::from_format(format_args!("{number}"));
        let done = self.game.done();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // It takes the place of the one that is there.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            Some(Entry::Rounds) => show(Row::fact(words.rounds, number(done).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, number(self.best.max(done)).as_str())),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_game(&self, phase: Phase, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let says = match phase {
            Phase::Gap | Phase::Shows(_) | Phase::Rests(_) => words.listen,
            Phase::Listens => words.your_turn,
            Phase::Right | Phase::Ends(true) => words.right,
            Phase::Wrong | Phase::Ends(false) => words.wrong,
        };
        let lit = if let Phase::Shows(at) = phase { Some(self.game.way(at)) } else { self.held };
        // The number goes up as the next round begins.
        let is_right = matches!(phase, Phase::Right | Phase::Ends(true));
        let round = if is_right { self.game.done() } else { self.game.round };
        let look = Look { lit, says, round, lives: self.game.lives, words };
        let picture = |canvas: &mut Canvas<'_>| look.draw(canvas);
        // For whoever does not see the picture.
        let title = match lit {
            Some(way) => Line::from_format(format_args!("{says}: {}", words.ways[way as usize])),
            None => Line::from_format(format_args!("{says}")),
        };
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }
}

impl App for SimonSays {
    const ABOUT: About = About {
        id: "simon_says",
        name: Both { english: "Simon Says", portuguese: "Simon Says" },
        purpose: Both { english: "Play the tones again from memory", portuguese: "Repita os tons de memória" },
        group: Group::Games,
        folder: "simon_says",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/SimplyMinimal/FlipperZero-SimonSays",
            authors: "SimplyMinimal, ShehabAttia96",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OLD_FILE: Option<OldFile> =
        Some(OldFile { from: "apps/Games/game_simon_says.save", to: "game_simon_says.save" });

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "as it opens, with a best", card: BEST, steps: &[] },
        Scene { name: "Simon plays", card: BEST, steps: &[OK] },
        Scene { name: "the person plays", card: BEST, steps: &[OK, FIRST] },
        Scene { name: "a mistake", card: BEST, steps: &[OK, FIRST, WRONG] },
        Scene { name: "the last try", card: BEST, steps: &[OK, FIRST, WRONG, AGAIN, WRONG, AGAIN, WRONG, AGAIN] },
        Scene { name: "over", card: BEST, steps: LOST },
        Scene { name: "over, with a best that is not on the card", card: Card::Out, steps: ONE_ROUND },
        Scene { name: "paused", card: BEST, steps: &[OK, FIRST, Step::Press(Key::Back)] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            game: Game::new(with.random),
            state: State::Ready,
            since: with.now,
            held: None,
            // With no card there is still a game. It is only said when there is something to keep.
            best: best::read(with.files).unwrap_or(0),
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Ready => {
                let best = match self.best {
                    0 => Line::default(),
                    best => Line::from_format(format_args!("{}: {best}", words.best)),
                };
                let picture = Picture::Large(&SIDES);
                let message = Message { picture, heading: best.as_str(), body: words.how, progress: None };
                let view = View::new(*Self::ABOUT.name.of(language), Content::Message(message));
                show(&View { action: Some(Action::press(words.play)), ..view });
            }
            State::Playing(phase) => self.show_game(phase, words, show),
            State::Paused { selected } => self.show_list(words.paused, selected, language, show),
            State::Over { ending, is_through } => {
                let rows = self.entries().count();
                let title = if is_through { words.all } else { words.rounds };
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show(title, rows, self.trouble.map(NotSaved::Card), language, show),
                }
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Ready if is_ok => return self.go_on(with),
            State::Ready => return Change::Stay,
            State::Playing(phase) => {
                let phase = *phase;
                return self.play(phase, touch, with);
            }
            State::Paused { selected } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            State::Paused { selected } => within(*selected, count),
            State::Over { ending, .. } => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => return self.new_game(with),
                AtEnd::Row(at) => at,
                AtEnd::Aside(_) => return Change::Stay,
                AtEnd::Screen(change) => return change,
            },
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.state, State::Playing(_))
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        if let State::Over { ending, .. } = &mut self.state {
            return ending.back();
        }
        self.is_playing().then(|| {
            self.pause(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        let State::Playing(phase) = self.state else { return None };
        let time = match phase {
            Phase::Gap => GAP,
            Phase::Shows(_) | Phase::Rests(_) | Phase::Right => PACE,
            Phase::Wrong | Phase::Ends(_) => LOOK,
            Phase::Listens => return None,
        };
        Some(self.since.wrapping_add(time))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let State::Playing(phase) = self.state else { return Change::Stay };
        match phase {
            Phase::Gap => return self.show_move(0, with),
            Phase::Rests(at) => return self.show_move(at + 1, with),
            Phase::Shows(at) if at + 1 < self.game.round => self.enter(Phase::Rests(at), with),
            Phase::Shows(_) => self.enter(Phase::Listens, with),
            Phase::Right => {
                self.let_go(with);
                self.enter(Phase::Gap, with);
                return Change::Says(Signal::Done);
            }
            Phase::Wrong => {
                self.held = None;
                return self.show_move(0, with);
            }
            Phase::Ends(is_through) => {
                self.let_go(with);
                self.end(is_through, with);
                return Change::Opened;
            }
            Phase::Listens => {}
        }
        Change::Progress
    }

    fn pause(&mut self, with: &mut With<'_>) {
        let State::Playing(phase) = self.state else { return };
        with.sound.stop();
        with.device.light(None);
        self.held = None;
        if let Phase::Ends(is_through) = phase {
            return self.end(is_through, with);
        }
        self.keep(with);
        self.state = State::Paused { selected: 0 };
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const BEST: Card = Card::In(&[("best.txt", "Filetype: Oxiflipper Simon Says Best\nVersion: 1\nRounds: 9\n")]);

const OK: Step = Step::Press(Key::Ok);
/// Until Simon has played the only move of the first round.
const FIRST: Step = Step::Wait(PACE);
/// The same after a mistake.
const AGAIN: Step = Step::Wait(LOOK);
/// The first move of every game in the pictures is Right.
const WRONG: Step = Step::Press(Key::Up);
const LOST: &[Step] = &[OK, FIRST, WRONG, AGAIN, WRONG, AGAIN, WRONG, AGAIN, WRONG, Step::Wait(LOOK)];
/// Until Simon has played the two moves of the second round.
const SECOND: Step = Step::Wait(4 * PACE);
const ONE_ROUND: &[Step] =
    &[OK, FIRST, Step::Press(Key::Right), SECOND, WRONG, SECOND, WRONG, SECOND, WRONG, SECOND, WRONG, Step::Wait(LOOK)];
