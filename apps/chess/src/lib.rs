// SPDX-License-Identifier: GPL-3.0-only

//! Chess against the Flipper, against another person on the same device, or the Flipper against itself.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod board;
mod draw;
mod game;
mod mind;
mod save;
mod voice;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Detail, Key, Line, List, Row, Touch, View, step};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Fault, Group, Language, License, Origin, Scene, Step, Trouble, With,
};
use oxiflipper_voice::{RATE, Speech};

use board::{Board, Color, Kind, Move, bit};
use draw::{Marks, Side, draw, seen};
use game::{End, Game};
use mind::Mind;
use save::{Player, Settings};
use voice::{Phrase, speech};
use words::{WORDS, Words};

/// How long the person sees the last move before the Flipper answers, in milliseconds.
const ANSWER: u32 = 700;
/// How long the end is there before OK begins another game, for who was still playing.
const READ: u32 = 700;
/// After a thought of this long it is shown how far it is, and the person feels when it is over.
const LONG: u32 = 3_000;
/// From one short vibration to the next.
const BUZZ: u32 = 150;

pub struct Chess {
    game: Game,
    /// The board and the settings as the card has them.
    kept: (Board, Settings),
    settings: Settings,
    state: State,
    /// When the last move was made.
    moved: u32,
    cursor: u8,
    /// How many short vibrations are still to come, and when the next one is.
    buzzes: u8,
    buzz: u32,
    /// The list is over the board, with this row selected.
    menu: Option<usize>,
    /// Why the card does not have the game or the settings.
    trouble: Option<Trouble>,
    /// What the Flipper is saying.
    speech: Option<Speech>,
}

/// What the game waits for.
#[expect(clippy::large_enum_variant, reason = "there is no heap, and a game has one")]
enum State {
    Person {
        picked: Option<Picked>,
    },
    /// The person says what a pawn becomes.
    Promotion {
        from: u8,
        to: u8,
        selected: usize,
    },
    Thinking {
        mind: Mind,
        /// How far it is, once it takes long.
        percent: Option<u8>,
    },
    /// The Flipper knows its move.
    Chosen(Move),
    Over {
        end: End,
        is_ready: bool,
    },
}

/// A piece that the person took up, and where it may go.
#[derive(Clone, Copy)]
struct Picked {
    from: u8,
    targets: u64,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Side(Color),
    Sound,
    Vibration,
    NotSaved(Trouble),
}

impl Chess {
    fn player(&self, color: Color) -> Player {
        match color {
            Color::White => self.settings.white,
            Color::Black => self.settings.black,
        }
    }

    /// The side of the only person, when there is one.
    fn person(&self) -> Option<Color> {
        match (self.settings.white, self.settings.black) {
            (Player::Person, Player::Flipper(_)) => Some(Color::White),
            (Player::Flipper(_), Player::Person) => Some(Color::Black),
            _ => None,
        }
    }

    fn below(&self) -> Color {
        self.person().unwrap_or(Color::White)
    }

    /// Waits for whoever has the turn. What was thought before is thought again.
    fn go_on(&mut self, now: u32) {
        self.moved = now;
        self.state = match (self.game.end(), self.player(self.game.board.turn)) {
            (Some(end), _) => State::Over { end, is_ready: false },
            (None, Player::Person) => State::Person { picked: None },
            (None, Player::Flipper(level)) => {
                State::Thinking { mind: Mind::new(self.game.board, level), percent: None }
            }
        };
    }

    fn take(&mut self, by: Move, with: &mut With<'_>) {
        self.game.take(by);
        self.go_on(with.now);
        self.keep(with);
        if matches!(self.state, State::Over { .. }) {
            self.vibrate(4, with.now);
            self.say(Phrase::End, with);
        }
    }

    /// Writes what the card does not have yet.
    fn keep(&mut self, with: &mut With<'_>) {
        self.trouble = None;
        if self.game.board != self.kept.0 {
            match save::write(with.files, &self.game.board) {
                Ok(()) => self.kept.0 = self.game.board,
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
        if self.settings != self.kept.1 {
            match save::write_settings(with.files, &self.settings) {
                Ok(()) => self.kept.1 = self.settings,
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.menu = None;
        self.game = Game::new(Board::new());
        self.cursor = first_cursor(self.below());
        self.go_on(with.now);
        self.keep(with);
        self.vibrate(1, with.now);
        self.say(Phrase::NewGame, with);
        Change::Opened
    }

    fn vibrate(&mut self, times: u8, now: u32) {
        if self.settings.has_vibration {
            (self.buzzes, self.buzz) = (times, now);
        }
    }

    fn say(&mut self, phrase: Phrase, with: &mut With<'_>) {
        if self.settings.has_sound {
            self.speech = speech(phrase, with.language).filter(|_| with.sound.stream(RATE));
        }
    }

    /// The rows of the list.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let go_on = (!matches!(self.state, State::Over { .. })).then_some(Entry::GoOn);
        let others =
            [Entry::NewGame, Entry::Side(Color::White), Entry::Side(Color::Black), Entry::Sound, Entry::Vibration];
        go_on.into_iter().chain(others).chain(self.trouble.map(Entry::NotSaved))
    }

    fn touch_menu(&mut self, at: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let changes = is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right));
        match self.entries().nth(at) {
            Some(Entry::GoOn) if is_ok => {
                self.menu = None;
                self.go_on(with.now);
                Change::Returned
            }
            Some(Entry::NewGame) if is_ok => self.new_game(with),
            Some(Entry::Side(color)) if changes => {
                let below = self.below();
                let player = match color {
                    Color::White => &mut self.settings.white,
                    Color::Black => &mut self.settings.black,
                };
                let count = Player::ALL.len();
                let now = Player::ALL.iter().position(|other| other == player).unwrap_or_default();
                let next = if touch == Touch::Press(Key::Left) { now + count - 1 } else { now + 1 };
                *player = Player::ALL[next % count];
                if self.below() != below {
                    // The board turns, and the cursor stays on its place in the picture.
                    self.cursor = seen(seen(self.cursor, below), self.below());
                }
                self.say(Phrase::Sides, with);
                self.keep(with);
                Change::Moved
            }
            Some(Entry::Sound) if changes => {
                self.settings.has_sound = !self.settings.has_sound;
                with.sound.stop();
                self.say(Phrase::Greeting, with);
                self.keep(with);
                Change::Moved
            }
            Some(Entry::Vibration) if changes => {
                self.settings.has_vibration = !self.settings.has_vibration;
                self.keep(with);
                if self.settings.has_vibration { Change::Felt } else { Change::Moved }
            }
            _ => {
                self.menu = Some(step(at, self.entries().count(), touch));
                Change::Moved
            }
        }
    }

    fn open_menu(&mut self) -> Change {
        self.menu = Some(0);
        self.buzzes = 0;
        Change::Opened
    }

    /// The key goes over the picture, which may have Black below. At the edge a press goes round, in the same row or
    /// column, and a key that stays down does not.
    fn move_cursor(&mut self, touch: Touch) -> Change {
        let (key, goes_round) = match touch {
            Touch::Press(key) => (key, true),
            Touch::Repeat(key) => (key, false),
            _ => return Change::Stay,
        };
        let before = self.cursor;
        let place = seen(before, self.below());
        let (column, row) = (place % 8, place / 8);
        let less = |at: u8| if at > 0 || goes_round { (at + 7) % 8 } else { at };
        let more = |at: u8| if at < 7 || goes_round { (at + 1) % 8 } else { at };
        let (column, row) = match key {
            Key::Left => (less(column), row),
            Key::Right => (more(column), row),
            Key::Up => (column, less(row)),
            Key::Down => (column, more(row)),
            Key::Ok | Key::Back => (column, row),
        };
        self.cursor = seen(row * 8 + column, self.below());
        if self.cursor == before { Change::Stay } else { Change::Moved }
    }

    /// OK on the board. It takes up a piece, or puts it down where it may go, or lets go of it.
    fn act(&mut self, picked: Option<Picked>, with: &mut With<'_>) -> Change {
        let to = self.cursor;
        match picked {
            Some(Picked { from, targets }) if targets & bit(to) != 0 => {
                if self.game.board.is_promotion(from, to) {
                    self.state = State::Promotion { from, to, selected: 0 };
                    return Change::Opened;
                }
                self.take(Move { from, to, becomes: Kind::Queen }, with);
            }
            Some(Picked { from, .. }) if from == to => self.state = State::Person { picked: None },
            _ if self.is_own(to) => {
                let targets = self.game.board.allowed(to);
                self.state = State::Person { picked: Some(Picked { from: to, targets }) };
            }
            Some(_) => self.state = State::Person { picked: None },
            None => return Change::Stay,
        }
        Change::Moved
    }

    fn is_own(&self, square: u8) -> bool {
        self.game.board.side(self.game.board.turn) & bit(square) != 0
    }

    /// Whose turn it is or how the game ended, and what there is to say about it.
    fn said<'a>(&self, words: &'a Words) -> (&'a str, &'a str) {
        let note = if self.game.board.position() == board::Position::Check { words.check } else { "" };
        match self.state {
            State::Over { end, .. } => match end {
                End::Mate { winner } => match (self.person(), winner) {
                    (Some(person), _) if person == winner => (words.won, words.mate),
                    (Some(_), _) => (words.lost, words.mate),
                    (None, Color::White) => (words.white_won, words.by_white),
                    (None, Color::Black) => (words.black_won, words.by_black),
                },
                End::Stalemate => (words.drawn, words.stalemate),
                End::Repeated => (words.drawn, words.repeated),
                End::Quiet => (words.drawn, words.quiet),
                End::Dead => (words.drawn, words.dead),
            },
            _ => match (self.person(), self.player(self.game.board.turn), self.game.board.turn) {
                (Some(_), Player::Person, _) => (words.your_turn, note),
                (Some(_), Player::Flipper(_), _) => (words.thinking, note),
                (None, _, Color::White) => (words.whites_turn, note),
                (None, _, Color::Black) => (words.blacks_turn, note),
            },
        }
    }

    fn show_board(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let (state, note) = self.said(words);
        let is_over = matches!(self.state, State::Over { .. });
        let picked = match self.state {
            State::Person { picked } => picked,
            _ => None,
        };
        let ok = match self.state {
            State::Over { is_ready: true, .. } => Some(words.new_game),
            State::Person { picked: Some(Picked { targets, .. }) } if targets & bit(self.cursor) != 0 => Some(words.go),
            State::Person { picked } if self.is_own(self.cursor) && picked.is_none_or(|it| it.from != self.cursor) => {
                Some(words.pick)
            }
            _ => None,
        };
        let marks = Marks {
            below: self.below(),
            cursor: (!is_over && self.has_person()).then_some(self.cursor),
            picked: picked.map(|picked| picked.from),
            targets: picked.map_or(0, |picked| picked.targets),
        };
        let percent = match self.state {
            State::Thinking { percent, .. } => percent,
            _ => None,
        };
        let side = Side { state, note, is_over, ok, percent };
        let picture = |canvas: &mut Canvas<'_>| draw(&self.game.board, &self.game.played, &marks, &side, canvas);

        // What is on the screen, for whoever does not see the picture.
        let last = self.game.played[0].map(|last| (draw::name(last.by.from), draw::name(last.by.to)));
        let title = match &last {
            Some((from, to)) => {
                Line::from_format(format_args!("{}, {state} {note}, {}-{}", words.chess, from.as_str(), to.as_str()))
            }
            None => Line::from_format(format_args!("{}, {state} {note}", words.chess)),
        };
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn has_person(&self) -> bool {
        self.settings.white == Player::Person || self.settings.black == Player::Person
    }

    fn show_menu(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let change = Action::press(words.change);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Side(color)) => {
                let player = match self.player(color) {
                    Player::Person => Line::from_format(format_args!("{}", words.person)),
                    Player::Flipper(level) => Line::from_format(format_args!("{} {}", words.level, level as u8)),
                };
                let name = match color {
                    Color::White => words.white,
                    Color::Black => words.black,
                };
                show(Row::new(name, change).detail(Detail::Choice(player.as_str().into())));
            }
            Some(Entry::Sound) => show(Row::new(words.sound, change).detail(Detail::Switch(self.settings.has_sound))),
            Some(Entry::Vibration) => {
                show(Row::new(words.vibration, change).detail(Detail::Switch(self.settings.has_vibration)));
            }
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(words.not_saved, Fault::Card(trouble).message(language).heading));
            }
            None => {}
        };
        let title = if matches!(self.state, State::Over { .. }) { words.over } else { words.paused };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }
}

/// On the pawn before the king.
fn first_cursor(below: Color) -> u8 {
    match below {
        Color::White => 12,
        Color::Black => 52,
    }
}

impl App for Chess {
    const ABOUT: About = About {
        id: "chess",
        name: Both { english: "Chess", portuguese: "Xadrez" },
        purpose: Both {
            english: "Play chess against the Flipper or a person",
            portuguese: "Jogue xadrez contra o Flipper ou uma pessoa",
        },
        group: Group::Games,
        folder: "flipchess",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/xtruan/flipper-chess",
            authors: "Struan Clark (xtruan)",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "a piece is picked", card: Card::In(&[(FILE, TAKES)]), steps: CAPTURE },
        Scene {
            name: "it thinks for long",
            card: Card::In(&[(FILE, THINKS), (OPTIONS, DEEP)]),
            steps: &[Step::Wait(5_000)],
        },
        Scene { name: "the flipper answered", card: Card::In(&[]), steps: &[OK, UP, UP, OK, Step::Wait(ANSWERED)] },
        Scene { name: "a check", card: Card::In(&[(FILE, CHECK)]), steps: &[] },
        Scene { name: "a pawn gets to the end", card: Card::In(&[(FILE, PROMOTES)]), steps: PROMOTION },
        Scene { name: "it is a knight", card: Card::In(&[(FILE, PROMOTES)]), steps: KNIGHT },
        Scene { name: "you won", card: Card::In(&[(FILE, WINS)]), steps: &[OK, UP, UP, UP, UP, UP, UP, OK] },
        Scene { name: "a draw", card: Card::In(&[(FILE, DRAWN)]), steps: &[] },
        Scene { name: "from the side of black", card: Card::In(&[(FILE, CHECK), (OPTIONS, BLACK)]), steps: &[] },
        Scene { name: "two people, black won", card: Card::In(&[(FILE, FOOLS), (OPTIONS, PEOPLE)]), steps: &[] },
        Scene { name: "paused", card: Card::In(&[]), steps: &[BACK] },
        Scene { name: "the sides", card: Card::In(&[]), steps: &[BACK, DOWN, DOWN, DOWN, OK] },
        Scene { name: "without a card", card: Card::Out, steps: &[OK, UP, UP, OK, BACK, UP] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let board = save::read(with.files).unwrap_or_else(Board::new);
        let settings = save::read_settings(with.files);
        let mut app = Self {
            game: Game::new(board),
            kept: (board, settings),
            settings,
            state: State::Person { picked: None },
            moved: with.now,
            cursor: 0,
            buzzes: 0,
            buzz: with.now,
            menu: None,
            trouble: None,
            speech: None,
        };
        app.cursor = first_cursor(app.below());
        app.go_on(with.now);
        // Nothing of what the Flipper does by itself begins without a key.
        if !app.has_person() {
            app.menu = Some(0);
        }
        app.vibrate(1, with.now);
        app.say(Phrase::Greeting, with);
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match (self.menu, &self.state) {
            (Some(selected), _) => self.show_menu(selected, language, show),
            (None, State::Promotion { selected, .. }) => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let name = match Kind::BETTER.get(at) {
                        Some(Kind::Rook) => words.rook,
                        Some(Kind::Bishop) => words.bishop,
                        Some(Kind::Knight) => words.knight,
                        _ => words.queen,
                    };
                    show(Row::of(Action::press(name)));
                };
                let list = List { count: Kind::BETTER.len(), selected: *selected, row: &row, empty: None };
                show(&View::new(words.promotion, Content::List(list)));
            }
            (None, _) => self.show_board(words, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(at) = self.menu {
            return self.touch_menu(at, touch, is_ok, with);
        }
        let has_person = self.has_person();
        match (touch, &mut self.state) {
            (_, State::Promotion { from, to, selected }) => {
                if is_ok {
                    let becomes = Kind::BETTER.get(*selected).copied().unwrap_or(Kind::Queen);
                    let by = Move { from: *from, to: *to, becomes };
                    self.take(by, with);
                    return Change::Returned;
                }
                *selected = step(*selected, Kind::BETTER.len(), touch);
                Change::Moved
            }
            (Touch::Hold(Key::Ok), _) => self.open_menu(),
            (Touch::Press(Key::Ok), State::Over { is_ready: true, .. }) => self.new_game(with),
            (Touch::Press(Key::Ok), State::Person { picked }) => {
                let picked = *picked;
                self.act(picked, with)
            }
            (_, State::Over { .. }) => Change::Stay,
            _ if has_person => self.move_cursor(touch),
            _ => Change::Stay,
        }
    }

    /// It lets go of a piece first. The next one opens the list, and the one after that closes the app.
    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        if self.menu.is_some() {
            return None;
        }
        let (picked, change) = match self.state {
            State::Promotion { from, .. } => {
                (Some(Picked { from, targets: self.game.board.allowed(from) }), Change::Returned)
            }
            State::Person { picked: Some(_) } => (None, Change::Moved),
            _ => return Some(self.open_menu()),
        };
        self.state = State::Person { picked };
        Some(change)
    }

    fn wakes(&self) -> Option<u32> {
        if self.menu.is_some() {
            return None;
        }
        if self.buzzes > 0 {
            return Some(self.buzz);
        }
        match self.state {
            State::Thinking { .. } => Some(self.moved),
            State::Chosen(_) => Some(self.moved.wrapping_add(ANSWER)),
            State::Over { is_ready: false, .. } => Some(self.moved.wrapping_add(READ)),
            State::Person { .. } | State::Promotion { .. } | State::Over { is_ready: true, .. } => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if self.buzzes > 0 {
            self.buzzes -= 1;
            self.buzz = with.now.wrapping_add(BUZZ);
            return Change::Felt;
        }
        match &mut self.state {
            State::Thinking { mind, percent } => {
                let game = &self.game;
                let chosen = mind.think(|board| game.repeats(board), || with.random.below(256) as u8);
                if let Some(by) = chosen.flatten() {
                    self.state = State::Chosen(by);
                    if with.now.wrapping_sub(self.moved) >= LONG {
                        self.vibrate(1, with.now);
                    }
                    return Change::Progress;
                }
                let before = *percent;
                *percent = (with.now.wrapping_sub(self.moved) >= LONG).then(|| mind.percent());
                if *percent == before { Change::Stay } else { Change::Progress }
            }
            State::Chosen(by) => {
                let by = *by;
                self.take(by, with);
                Change::Progress
            }
            State::Over { is_ready, .. } => {
                *is_ready = true;
                Change::Keys
            }
            State::Person { .. } | State::Promotion { .. } => Change::Stay,
        }
    }

    fn samples(&mut self, into: &mut [i16], _with: &mut With<'_>) -> usize {
        self.speech.as_mut().map_or(0, |speech| speech.fill(into))
    }

    /// The Flipper does not move while nobody sees it.
    fn pause(&mut self, _with: &mut With<'_>) {
        if self.menu.is_none() && matches!(self.state, State::Thinking { .. } | State::Chosen(_)) {
            self.open_menu();
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const LEFT: Step = Step::Press(Key::Left);
const RIGHT: Step = Step::Press(Key::Right);
const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);
/// The first level has moved by then.
const ANSWERED: u32 = 5_000;
const CAPTURE: &[Step] = &[UP, UP, UP, LEFT, OK, UP, UP, RIGHT, RIGHT];
const PROMOTION: &[Step] = &[UP, UP, UP, UP, UP, OK, UP, OK];
const KNIGHT: &[Step] = &[UP, UP, UP, UP, UP, OK, UP, OK, UP, OK];

const FILE: &str = "board_fen.txt";
const OPTIONS: &str = "settings.txt";
/// The bishop on d5 may take, castle or go.
const TAKES: &str = "r1bqk2r/ppp2ppp/2n2n2/3Bp3/1b2P3/2N2N2/PPP2PPP/R1BQK2R w KQkq - 1 7\n";
const CHECK: &str = "rnb1k1nr/pppp1ppp/8/4p3/1b1PP2q/2N3P1/PPP2P1P/R1BQKBNR b KQkq - 0 4\n";
const THINKS: &str = "r1b1kb1r/ppp3pp/2n2p1n/4q3/Q7/2P1B3/PP1N1PPP/R3KBNR b KQkq - 3 8\n";
const PROMOTES: &str = "3r2k1/4P1pp/8/8/8/7P/5PP1/6K1 w - - 0 40\n";
const WINS: &str = "6k1/5ppp/8/8/8/8/4R3/6K1 w - - 0 40\n";
const DRAWN: &str = "7k/5Q2/6K1/8/8/8/8/8 b - - 0 60\n";
const FOOLS: &str = "rnb1kbnr/pppp1ppp/8/4p3/6Pq/5P2/PPPPP2P/RNBQKBNR w KQkq - 1 3\n";
const BLACK: &str = "Filetype: Oxiflipper Chess Settings\nVersion: 1\nWhite: Level 1\nBlack: Person\n";
const DEEP: &str = "Filetype: Oxiflipper Chess Settings\nVersion: 1\nWhite: Person\nBlack: Level 3\n";
const PEOPLE: &str = "Filetype: Oxiflipper Chess Settings\nVersion: 1\nWhite: Person\nBlack: Person\n";
