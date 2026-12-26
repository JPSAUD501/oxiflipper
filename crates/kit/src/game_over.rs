// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{
    Action, Content, Icon, Key, Label, Line, Message, Picture, Touch, View, numerals_width, step, within,
};

use crate::{Both, Change, Language, NotSaved};

/// The end of a game, the same in all of them: the number that it was about, large, and what that is worth. OK begins
/// the next game, and Down opens what else there is to do, in a list of the game's own.
///
/// It is for a game that ends with a number. One that ends on a board says so over its board.
#[derive(Clone, Copy, Debug)]
pub struct GameOver {
    number: Number,
    /// The best of the games before this one.
    before: Option<u32>,
    how: How,
    is_record: bool,
    /// The selected row of what else there is, while the person looks at it.
    more: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
enum Number {
    Count(u32),
    Seconds(u32),
}

/// How it ended.
#[derive(Clone, Copy, Debug)]
enum How {
    Over,
    Solved,
    Won,
}

/// What a touch is for the game that ended.
#[derive(Clone, PartialEq, Eq, Debug)]
#[expect(clippy::large_enum_variant, reason = "there is no heap, and it is gone as soon as it is read")]
pub enum AtEnd {
    NewGame,
    /// OK on this row of the list of the game.
    Row(usize),
    /// Another touch on this row, for a setting that Left and Right change.
    Aside(usize),
    Screen(Change),
}

struct Words {
    record: &'static str,
    over: &'static str,
    solved: &'static str,
    won: &'static str,
    before: &'static str,
    best: &'static str,
    new_game: &'static str,
    more: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        record: "New best!",
        over: "Game over",
        solved: "Solved!",
        won: "You won!",
        before: "Before",
        best: "Best",
        new_game: "New game",
        more: "More",
    },
    portuguese: Words {
        record: "Novo recorde!",
        over: "Fim de jogo",
        solved: "Resolvido!",
        won: "Você venceu!",
        before: "Antes",
        best: "Recorde",
        new_game: "Novo jogo",
        more: "Mais",
    },
};

/// The display upright, in which every number has to fit.
const NARROW: i32 = 62;

impl Number {
    fn write(self, number: u32) -> Line {
        match self {
            Self::Count(_) => Line::from_format(format_args!("{number}")),
            Self::Seconds(_) => Line::from_format(format_args!("{}:{:02}", number / 60, number % 60)),
        }
    }

    const fn own(self) -> u32 {
        let (Self::Count(number) | Self::Seconds(number)) = self;
        number
    }
}

impl GameOver {
    /// A game that counts. `before` is the best that there was to beat, with 0 for none.
    pub const fn scored(score: u32, before: u32) -> Self {
        let best = if before == 0 { None } else { Some(before) };
        Self { number: Number::Count(score), before: best, how: How::Over, is_record: score > before, more: None }
    }

    /// A puzzle that was solved in this many seconds, where fewer are better.
    pub const fn solved(seconds: u32, before: Option<u32>) -> Self {
        Self::fewest(Number::Seconds(seconds), before, How::Solved)
    }

    /// A puzzle that counts moves and not seconds.
    pub const fn solved_in_moves(moves: u32, before: Option<u32>) -> Self {
        Self::fewest(Number::Count(moves), before, How::Solved)
    }

    /// A game that is won once, as fast as one can.
    pub const fn won(seconds: u32, before: Option<u32>) -> Self {
        Self::fewest(Number::Seconds(seconds), before, How::Won)
    }

    const fn fewest(number: Number, before: Option<u32>, how: How) -> Self {
        let is_record = match before {
            Some(before) => number.own() < before,
            None => true,
        };
        Self { number, before, how, is_record, more: None }
    }

    /// A puzzle that ended after this many seconds and was not solved.
    pub const fn lost(seconds: u32, best: Option<u32>) -> Self {
        Self { number: Number::Seconds(seconds), before: best, how: How::Over, is_record: false, more: None }
    }

    pub const fn is_record(&self) -> bool {
        self.is_record
    }

    /// The person took back what all games before this one had come to.
    pub const fn forget(&mut self) {
        (self.before, self.is_record) = (None, false);
    }

    /// The row of the game's list that is selected, while that list is open. `rows` is how many it has now.
    pub fn more(&self, rows: usize) -> Option<usize> {
        self.more.filter(|_| rows > 0).map(|selected| within(selected, rows))
    }

    /// The title of that list.
    pub const fn more_title(language: Language) -> &'static str {
        WORDS.of(language).more
    }

    /// Shows the end itself, when the list is not open.
    pub fn show<'t>(
        &self,
        title: impl Into<Label<'t>>,
        rows: usize,
        not_saved: Option<NotSaved>,
        language: Language,
        show: &mut dyn FnMut(&View<'_>),
    ) {
        let (words, title) = (WORDS.of(language), title.into());
        let heading = match self.how {
            How::Over if self.is_record => words.record,
            How::Over => words.over,
            // The first one ever is no news beside that it was solved.
            _ if self.is_record && self.before.is_some() => words.record,
            How::Solved => words.solved,
            How::Won => words.won,
        };
        let best = match (not_saved, self.before) {
            (Some(not_saved), _) => Line::of(not_saved.sentence(language)),
            (None, Some(before)) => {
                let word = if self.is_record { words.before } else { words.best };
                Line::from_format(format_args!("{word} {}", self.number.write(before).as_str()))
            }
            (None, None) => Line::default(),
        };
        let number = self.number.write(self.number.own());
        let is_wide = numerals_width(number.as_str()) > NARROW;
        let all = Line::from_format(format_args!("{heading} {}", best.as_str()));
        let message = if is_wide {
            // It is the news all the same, so it goes where the words are largest.
            let picture = if self.is_record { Picture::Dolphin } else { Picture::Icon(Icon::Game) };
            Message { picture, heading: number.as_str(), body: all.as_str(), progress: None }
        } else {
            Message { picture: Picture::Number(number.as_str()), heading, body: best.as_str(), progress: None }
        };
        let mut view = View::new(title, Content::Message(message));
        // Who still plays when the game ends does not begin another one.
        view.action = Some(Action::press(words.new_game).commits());
        view.more = (rows > 0).then_some(words.more);
        show(&view);
    }

    /// `rows` is how many rows the list of the game has.
    pub fn touch(&mut self, touch: Touch, is_ok: bool, rows: usize) -> AtEnd {
        let Some(selected) = self.more(rows) else {
            self.more = None;
            return match touch {
                _ if is_ok => AtEnd::NewGame,
                Touch::Press(Key::Down) if rows > 0 => {
                    self.more = Some(0);
                    AtEnd::Screen(Change::Opened)
                }
                _ => AtEnd::Screen(Change::Stay),
            };
        };
        if is_ok {
            return AtEnd::Row(selected);
        }
        if let Touch::Press(Key::Left | Key::Right) = touch {
            return AtEnd::Aside(selected);
        }
        self.more = Some(step(selected, rows, touch));
        AtEnd::Screen(Change::Moved)
    }

    /// From the list to the end. None is that there is nothing to go back to.
    pub fn back(&mut self) -> Option<Change> {
        self.more.take().map(|_| Change::Returned)
    }
}
