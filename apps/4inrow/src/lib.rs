// SPDX-License-Identifier: GPL-3.0-only

//! 4 in a Row, for two people with one device. Left and Right choose a column, and OK lets the piece fall.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod kept;
mod words;

use oxiflipper_design::{
    Action, Canvas, Content, Icon, Key, Line, List, Name, Question, Row, Signal, Touch, View, step, within,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, Origin, Scene, Step, Trouble, With};

use draw::Picture;
use game::{COLUMNS, End, Game, Player};
use kept::{Kept, Score};
use words::{WORDS, Words, pieces};

/// Who still plays as the game ends does not begin another one. It is as long as OK waits on other screens.
const READ: u32 = 700;
/// In the middle.
const FIRST: usize = 3;

pub struct FourInARow {
    game: Game,
    score: Score,
    /// The column of the next piece.
    column: usize,
    state: State,
    /// Nobody could look for a kept game yet, because the card did not answer.
    is_unread: bool,
    /// The card has all of it.
    is_kept: bool,
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy)]
enum State {
    /// The board, also of a game that is over: then it stays until the person had a look.
    Board {
        ready: Ready,
    },
    List {
        selected: usize,
    },
    /// Whether to begin another game, and lose this one.
    Asking {
        selected: usize,
    },
    /// Why the card does not keep the game and the score.
    NotSaved(Trouble),
}

/// Whether OK begins another game already, on the board of one that is over.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ready {
    At(u32),
    Now,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Board,
    Player(Player),
    Clear,
    NotSaved(Trouble),
}

impl FourInARow {
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let first =
            if self.game.end().is_none() { [Entry::GoOn, Entry::NewGame] } else { [Entry::NewGame, Entry::Board] };
        let clear = (self.score != Score::default()).then_some(Entry::Clear);
        let not_saved = self.trouble.map(Entry::NotSaved);
        let players = [Entry::Player(Player::X), Entry::Player(Player::O)];
        // The trouble is before the others, because it has to be in sight.
        first.into_iter().chain(not_saved).chain(players).chain(clear)
    }

    fn keep(&mut self, with: &mut With<'_>) {
        if self.is_kept {
            return;
        }
        self.trouble = self.save(with).err();
        self.is_kept = self.trouble.is_none();
    }

    fn save(&mut self, with: &mut With<'_>) -> Result<(), Trouble> {
        if self.is_unread {
            // The card came later. What was won since then goes on top of what it has.
            let Kept { game, score } = kept::read(with.files)?;
            self.score.add(Player::X, score.x);
            self.score.add(Player::O, score.o);
            if self.game.drops().is_empty() {
                self.game = game;
            }
            self.is_unread = false;
        }
        kept::save(with.files, &self.game, self.score)
    }

    fn begin(&mut self) -> Change {
        (self.game, self.column, self.is_kept) = (Game::new(), FIRST, false);
        self.show_board()
    }

    fn show_board(&mut self) -> Change {
        self.state = State::Board { ready: Ready::Now };
        Change::Opened
    }

    fn play(&mut self, ready: Ready, touch: Touch, with: &mut With<'_>) -> Change {
        if self.game.end().is_some() {
            return if touch == Touch::Press(Key::Ok) && ready == Ready::Now { self.begin() } else { Change::Stay };
        }
        match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => self.column = self.column.saturating_sub(1),
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => self.column = (self.column + 1).min(COLUMNS - 1),
            Touch::Press(Key::Ok) if self.game.drop(self.column) => {
                self.is_kept = false;
                if let Some(end) = self.game.end() {
                    if let End::Won(player) = end {
                        self.score.add(player, 1);
                    }
                    self.keep(with);
                    self.state = State::Board { ready: Ready::At(with.now.wrapping_add(READ)) };
                    return Change::Says(Signal::Done);
                }
            }
            // The picture says that the column is full, and who does not look feels it.
            Touch::Press(Key::Ok) => return Change::Felt,
            _ => return Change::Stay,
        }
        Change::Progress
    }

    fn open_list(&mut self, with: &mut With<'_>) {
        self.keep(with);
        self.state = State::List { selected: 0 };
    }

    fn show_list(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let won = |name, games: u16, show: &mut dyn FnMut(Row<'_>)| {
            show(Row::fact(name, Line::from_format(format_args!("{games}")).as_str()));
        };
        let is_over = self.game.end().is_some();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // With a game on the board it asks first.
            Some(Entry::NewGame) if is_over => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game))),
            Some(Entry::Board) => show(Row::of(Action::press(words.board))),
            Some(Entry::Player(Player::X)) => won(words.player_x, self.score.x, show),
            Some(Entry::Player(Player::O)) => won(words.player_o, self.score.o, show),
            Some(Entry::Clear) => show(Row::of(Action::press(words.clear).commits())),
            // It opens the reason, which has no room in the row when the display is upright.
            Some(Entry::NotSaved(_)) => show(Row::new(words.not_saved, Action::press(words.why))),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        let title = self.game.end().map_or(words.paused, |end| words.end(end));
        show(&View::new(title, Content::List(list)));
    }

    /// What is on the board, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        let player = self.game.turn();
        match self.game.end() {
            Some(end) => Line::from_format(format_args!("{}", words.end(end))),
            None => Line::from_format(format_args!("{}: {player:?}, {}", words.turn, self.column + 1)),
        }
    }
}

impl App for FourInARow {
    const ABOUT: About = About {
        id: "4inrow",
        name: Both { english: "4 in a Row", portuguese: "4 em Linha" },
        purpose: Both {
            english: "Two people drop pieces, and four in a line win",
            portuguese: "Dois jogam peças, e quatro em linha vencem",
        },
        group: Group::Games,
        folder: "4inrow",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/4inrow",
            authors: "leo-need-more-coffee",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "in the middle of a game", card: KEPT, steps: &[] },
        Scene { name: "over a column that is full", card: KEPT, steps: &[Step::Press(Key::Left)] },
        Scene { name: "won, at once", card: ONE_SHORT, steps: &[Step::Press(Key::Right), Step::Press(Key::Ok)] },
        Scene { name: "a draw", card: LAST_PIECE, steps: &[Step::Press(Key::Left), Step::Press(Key::Ok)] },
        Scene { name: "paused", card: KEPT, steps: &[Step::Press(Key::Back)] },
        Scene {
            name: "a new game in the middle of one",
            card: KEPT,
            steps: &[Step::Press(Key::Back), Step::Press(Key::Down), Step::Press(Key::Ok)],
        },
        Scene {
            name: "over",
            card: ONE_SHORT,
            steps: &[Step::Press(Key::Right), Step::Press(Key::Ok), Step::Press(Key::Back)],
        },
        Scene { name: "paused, with no card", card: Card::Out, steps: &[Step::Press(Key::Ok), Step::Press(Key::Back)] },
        Scene {
            name: "why it is not saved",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Ok),
                Step::Press(Key::Back),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
            ],
        },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let kept = kept::read(with.files);
        // With no card there is still a game. It is only said when there is something to keep.
        let is_unread = kept.is_err();
        let Kept { game, score } = kept.unwrap_or_else(|_| Kept { game: Game::new(), score: Score::default() });
        let state = State::Board { ready: Ready::Now };
        Self { game, score, column: FIRST, state, is_unread, is_kept: true, trouble: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.state {
            State::Board { ready } => {
                let Self { game, column, score, .. } = self;
                let is_ready = ready == Ready::Now;
                let picture = Picture { game, column: *column, score: *score, is_ready, words };
                let draw = |canvas: &mut Canvas<'_>| picture.draw(canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&draw)));
            }
            State::List { selected } => self.show_list(selected, language, show),
            State::Asking { selected } => {
                let answers = [Action::press(words.go_on), Action::press(words.new_game)];
                let thing = pieces(self.game.drops().len(), language);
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
            State::NotSaved(trouble) => {
                let label = if self.game.end().is_some() { words.board } else { words.go_on };
                let view = View::new(words.not_saved, Content::Message(trouble.message(language)));
                show(&View { action: Some(Action::press(label)), ..view });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        let at = match &mut self.state {
            State::Board { ready } => {
                let ready = *ready;
                return self.play(ready, touch, with);
            }
            State::Asking { selected } if is_ok => {
                return if *selected == 0 { self.show_board() } else { self.begin() };
            }
            State::Asking { selected } => {
                *selected = step(*selected, 2, touch);
                return Change::Moved;
            }
            State::NotSaved(_) => return if is_ok { self.show_board() } else { Change::Stay },
            State::List { selected } if is_ok => within(*selected, count),
            State::List { selected } => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
        };
        match self.entries().nth(at) {
            Some(Entry::GoOn | Entry::Board) => self.show_board(),
            Some(Entry::NewGame) if self.game.end().is_some() || self.game.drops().is_empty() => self.begin(),
            Some(Entry::NewGame) => {
                self.state = State::Asking { selected: 0 };
                Change::Opened
            }
            Some(Entry::NotSaved(trouble)) => {
                self.state = State::NotSaved(trouble);
                Change::Opened
            }
            Some(Entry::Clear) => {
                (self.score, self.is_kept) = (Score::default(), false);
                self.keep(with);
                Change::Moved
            }
            Some(Entry::Player(_)) | None => Change::Stay,
        }
    }

    /// The board is a game also when it is over, because its next one begins right there.
    fn is_playing(&self) -> bool {
        matches!(self.state, State::Board { .. })
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match self.state {
            State::Board { .. } => {
                self.open_list(with);
                Some(Change::Opened)
            }
            State::Asking { .. } | State::NotSaved(_) => {
                self.open_list(with);
                Some(Change::Returned)
            }
            State::List { .. } => None,
        }
    }

    fn wakes(&self) -> Option<u32> {
        match self.state {
            State::Board { ready: Ready::At(then) } => Some(then),
            _ => None,
        }
    }

    fn wake(&mut self, _with: &mut With<'_>) -> Change {
        self.state = State::Board { ready: Ready::Now };
        Change::Progress
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if self.is_playing() {
            self.open_list(with);
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }

    /// The other person thinks, with the device in their hand and no finger on a key.
    fn keeps_light(&self) -> bool {
        true
    }
}

/// The third column is full.
const KEPT: Card =
    Card::In(&[("game.txt", "Filetype: Oxiflipper 4 in a Row\nVersion: 1\nX: 3\nO: 12\nColumns: 44333333421\n")]);
/// X has three in a line, and the fifth column makes them four.
const ONE_SHORT: Card =
    Card::In(&[("game.txt", "Filetype: Oxiflipper 4 in a Row\nVersion: 1\nX: 3\nO: 12\nColumns: 346234533343\n")]);
const LAST_PIECE: Card = Card::In(&[(
    "game.txt",
    "Filetype: Oxiflipper 4 in a Row\nVersion: 1\nX: 3\nO: 12\nColumns: 17416622734167236266541545342427713557513\n",
)]);
