// SPDX-License-Identifier: GPL-3.0-only

//! Dice of many shapes, a game of cards for two, and answers by chance. Left and Right go through the kinds, Up and
//! Down change how many dice there are, and OK rolls.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod kind;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Row, Touch, View, step};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, Origin, Scene, Step, With};
use oxiflipper_table::GAME;

use draw::{draw, name};
use kind::{Fell, Kind, MOST};
use words::{WORDS, Words};

/// How long the dice show each face as they roll, and how often they do.
const TUMBLE: u32 = 80;
const TUMBLES: u32 = 4;
/// The same while OK is held, as in Momentum.
const HELD: u32 = 150;

pub struct MultiDice {
    /// Its place in [`Kind::ALL`].
    kind: usize,
    count: u8,
    /// What fell last, and of which kind. It is only shown with that kind.
    last: Option<(Kind, Fell)>,
    /// How many times something fell since the app opened.
    results: u32,
    /// The draws that each player won.
    score: [u32; 2],
    rolling: Option<Rolling>,
    /// What is selected in the list that Back opens over a game of cards.
    list: Option<usize>,
}

/// It changes at each step, and the last one counts.
struct Rolling {
    steps: u32,
    next: u32,
    is_held: bool,
}

const LIST: usize = 4;

impl MultiDice {
    fn kind(&self) -> Kind {
        Kind::ALL[self.kind]
    }

    /// What fell, when it is of the kind that is there now.
    fn fell(&self) -> Option<Fell> {
        self.last.filter(|(kind, _)| *kind == self.kind()).map(|(_, fell)| fell)
    }

    fn roll(&mut self, with: &mut With<'_>) {
        self.last = Some((self.kind(), self.kind().roll(self.count, with.random)));
    }

    fn start(&mut self, is_held: bool, with: &mut With<'_>) {
        self.settle();
        self.roll(with);
        let pace = if is_held { HELD } else { TUMBLE };
        self.rolling = Some(Rolling { steps: 1, next: with.now.wrapping_add(pace), is_held });
    }

    /// What is there now is the result.
    fn settle(&mut self) {
        if self.rolling.take().is_none() {
            return;
        }
        self.results = self.results.saturating_add(1);
        if let Some((_, Fell::Cards([one, other]))) = self.last {
            let won = &mut self.score[usize::from(other > one)];
            *won = won.saturating_add(1);
        }
    }

    fn show_list(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let (words, game) = (WORDS.of(language), GAME.of(language));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match at {
            0 => show(Row::of(Action::press(game.go_on))),
            1 => show(Row::of(Action::press(words.new_score).commits())),
            _ => {
                let player = Line::from_format(format_args!("{} {}", words.player, at - 1));
                let won = Line::from_format(format_args!("{}", self.score[(at - 2) % 2]));
                show(Row::fact(player.as_str(), won.as_str()));
            }
        };
        let list = List { count: LIST, selected, row: &row, empty: None };
        show(&View::new(game.paused, Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        let mut title = name(self.kind(), words);
        let mut say = |text: Line| text.as_str().chars().all(|letter| title.push(letter));
        match self.fell() {
            Some(Fell::Dice(dice)) => {
                for (at, die) in dice.into_iter().flatten().enumerate() {
                    say(Line::from_format(format_args!("{} {die}", if at == 0 { ":" } else { " +" })));
                }
            }
            Some(Fell::Cards([one, other])) => {
                for (sign, card) in [(":", one), (if one > other { " >" } else { " <" }, other)] {
                    say(Line::from_format(format_args!("{sign} {} {:?}", card.rank(), card.suit())));
                }
            }
            _ => {}
        }
        title
    }
}

impl App for MultiDice {
    const ABOUT: About = About {
        id: "multi_dice",
        name: Both { english: "Multi-Dice", portuguese: "Multidados" },
        purpose: Both {
            english: "Rolls dice of many shapes, draws cards and answers questions",
            portuguese: "Rola dados de várias formas, tira cartas e responde a perguntas",
        },
        group: Group::Games,
        folder: "multi_dice",
        old_folder: None,
        origin: Origin::Behavior { source: "https://github.com/RogueMaster/flipperzero-dice", authors: "RogueMaster" },
    };

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "one die", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "six of a hundred", card: Card::In(&[]), steps: &[DOWN, RIGHT, OK] },
        Scene { name: "one of six", card: Card::In(&[]), steps: &[LEFT, LEFT, LEFT, LEFT, OK] },
        Scene { name: "five of six", card: Card::In(&[]), steps: &[DOWN, DOWN, LEFT, LEFT, LEFT, LEFT, OK] },
        Scene { name: "before the cards", card: Card::In(&[]), steps: &[RIGHT, RIGHT] },
        Scene { name: "cards", card: Card::In(&[]), steps: &[RIGHT, RIGHT, OK, OK, OK] },
        Scene { name: "back in a game of cards", card: Card::In(&[]), steps: &[RIGHT, RIGHT, OK, OK, OK, BACK] },
        Scene { name: "before a question", card: Card::In(&[]), steps: &[RIGHT, RIGHT, RIGHT] },
        Scene { name: "an answer", card: Card::In(&[]), steps: &[RIGHT, RIGHT, RIGHT, OK] },
        Scene { name: "the devil's answer", card: Card::In(&[]), steps: &[RIGHT, RIGHT, RIGHT, RIGHT, OK] },
        Scene { name: "a dare", card: Card::In(&[]), steps: &[RIGHT, RIGHT, RIGHT, RIGHT, RIGHT, OK] },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { kind: 0, count: 1, last: None, results: 0, score: [0; 2], rolling: None, list: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        if let Some(selected) = self.list {
            return self.show_list(selected, language, show);
        }
        let words = WORDS.of(language);
        let picture = |canvas: &mut Canvas<'_>| draw(self, words, canvas);
        show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(selected) = &mut self.list {
            if !is_ok {
                *selected = step(*selected, LIST, touch);
                return Change::Moved;
            }
            match *selected {
                0 => {}
                1 => (self.score, self.last) = ([0; 2], None),
                _ => return Change::Stay,
            }
            self.list = None;
            return Change::Returned;
        }
        match touch {
            Touch::Press(Key::Ok) => self.start(false, with),
            Touch::Hold(Key::Ok) => self.start(true, with),
            Touch::Release(Key::Ok) if self.rolling.as_ref().is_some_and(|rolling| rolling.is_held) => self.settle(),
            Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right)) => {
                self.settle();
                let by = if key == Key::Right { 1 } else { Kind::ALL.len() - 1 };
                self.kind = (self.kind + by) % Kind::ALL.len();
            }
            // Only where it says how many there are.
            Touch::Press(key @ (Key::Up | Key::Down)) | Touch::Repeat(key @ (Key::Up | Key::Down))
                if matches!(self.kind(), Kind::Die(_)) =>
            {
                self.settle();
                let by = if key == Key::Up { 0 } else { MOST - 2 };
                self.count = (self.count + by) % MOST + 1;
            }
            _ => return Change::Stay,
        }
        Change::Moved
    }

    /// What rolls stops first. A game of cards that somebody won a draw of is not over with one key.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        if self.rolling.is_some() {
            self.settle();
            return Some(Change::Moved);
        }
        let is_game = self.list.is_none() && self.kind() == Kind::War && self.score != [0; 2];
        is_game.then(|| {
            self.list = Some(0);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        self.rolling.as_ref().map(|rolling| rolling.next)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.roll(with);
        if let Some(rolling) = &mut self.rolling {
            rolling.steps = rolling.steps.wrapping_add(1);
            rolling.next = with.now.wrapping_add(if rolling.is_held { HELD } else { TUMBLE });
            if !rolling.is_held && rolling.steps >= TUMBLES {
                self.settle();
            }
        }
        Change::Progress
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        self.settle();
    }
}

const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);
const DOWN: Step = Step::Press(Key::Down);
const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);

#[cfg(test)]
mod tests {
    use super::*;
    use oxiflipper_design::{Fit, Frame, Moment, Turn};

    /// Chance decides which of the words there are, so no picture of a scene shows that all of them fit.
    #[test]
    fn every_answer_and_every_dare_fits() {
        let mut app =
            MultiDice { kind: 0, count: 1, last: None, results: 99, score: [1_200, 999], rolling: None, list: None };
        let mut broken = Vec::new();
        for (at, kind) in Kind::ALL.into_iter().enumerate() {
            app.kind = at;
            let all: Vec<Fell> = match kind {
                Kind::Die(faces) => (1..=6)
                    .map(|count| {
                        let mut dice = [None; 6];
                        dice[..count].fill(Some(faces));
                        Fell::Dice(dice)
                    })
                    .collect(),
                Kind::War => (0..52).map(|card| Fell::Cards([kind::Card(card), kind::Card((card + 5) % 52)])).collect(),
                Kind::Ball | Kind::DevilBall => (0..20).map(Fell::Answer).collect(),
                Kind::Dare => (0..6 * 6 * 6 * 6)
                    .map(|part| Fell::Dare([part % 6, part / 6 % 6, part / 36 % 6, part / 216]))
                    .collect(),
            };
            for fell in all {
                app.last = Some((kind, fell));
                for language in [Language::English, Language::Portuguese] {
                    for turn in [Turn::Landscape, Turn::Portrait] {
                        let mut frame = Frame::new();
                        let mut canvas = Canvas::new(&mut frame, turn, Moment::default());
                        app.show(language, &mut |view| view.draw(&mut canvas));
                        if frame.fit() != Fit::Whole {
                            broken.push(format!("{fell:?} {language:?} {turn:?}"));
                        }
                    }
                }
            }
        }
        assert!(broken.is_empty(), "{broken:#?}");
    }
}
