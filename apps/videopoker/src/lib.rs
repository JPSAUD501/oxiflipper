// SPDX-License-Identifier: GPL-3.0-only

//! Poker against a machine: five cards, a chance to change some of them, and a table that says what they pay.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;
mod pays;
mod play;
mod saved;
mod table;
mod words;

use core::fmt::Write;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Details, Fact, Key, Line, List, Row, Scroll, Touch, View, step, within,
};
use oxiflipper_kit::{
    About, App, Both, Change, Group, Language, License, NotSaved, Origin, Scene, Step as Do, Trouble, With,
};

use pays::{Game, LONGEST};
use play::{CARDS, Play, Stage};
use words::{WORDS, Words, dollars};

pub struct VideoPoker {
    screen: Screen,
    game: Game,
    /// How far into the table of the game the person is.
    scroll: Scroll,
    play: Play,
    /// The most money in any game, as far as this app knows. Nothing before the first one.
    best: u32,
    /// Something here is not on the card yet.
    is_new: bool,
    /// Why not.
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy)]
enum Screen {
    Table,
    Menu {
        menu: Menu,
        selected: usize,
    },
    /// What the hands are worth.
    Pays {
        menu: Menu,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Start,
    Paused,
    /// There is no money for another bet.
    Over,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Entry {
    Play,
    GoOn,
    NewGame,
    Game,
    Pays,
    Money,
    Most,
    Best,
    NotSaved(Trouble),
}

impl VideoPoker {
    fn entries(&self, menu: Menu) -> impl Iterator<Item = Entry> + use<> {
        let first: [Option<Entry>; 2] = match menu {
            Menu::Start => [Some(Entry::Play), None],
            Menu::Paused => [Some(Entry::GoOn), Some(Entry::NewGame)],
            Menu::Over => [Some(Entry::NewGame), None],
        };
        let money = match menu {
            Menu::Start => None,
            Menu::Paused => Some(Entry::Money),
            Menu::Over => Some(Entry::Most),
        };
        let best = (self.best > 0).then_some(Entry::Best);
        let rest = [Some(Entry::Game), Some(Entry::Pays), money, best, self.trouble.map(Entry::NotSaved)];
        first.into_iter().chain(rest).flatten()
    }

    /// Who sees their cards does not change what they pay.
    const fn can_change_game(&self) -> bool {
        !matches!(self.play.stage, Stage::Hold { .. })
    }

    /// The first one comes after the last one, but not by itself while the key stays down.
    fn change_game(&mut self, is_next: bool, is_held: bool) {
        let at = Game::ALL.iter().position(|game| *game == self.game).unwrap_or(0);
        let last = Game::ALL.len() - 1;
        if is_held && at == if is_next { last } else { 0 } {
            return;
        }
        self.game = Game::ALL[(at + if is_next { 1 } else { last }) % Game::ALL.len()];
        self.is_new = true;
        // A hand that is paid would now say another price.
        if matches!(self.play.stage, Stage::Paid { .. }) {
            self.play.next();
        }
    }

    fn press(&mut self, key: Key, with: &mut With<'_>) -> Change {
        self.is_new = true;
        match (&mut self.play.stage, key) {
            (Stage::Bet, Key::Left | Key::Right) => self.play.change_bet(key == Key::Right, false),
            (Stage::Bet, Key::Up) => {
                self.play.bet = self.play.money;
                return Change::Felt;
            }
            (Stage::Bet, Key::Ok) => self.play.deal(with.random),
            (Stage::Hold { selected, .. }, Key::Left) => *selected = (*selected + CARDS - 1) % CARDS,
            (Stage::Hold { selected, .. }, Key::Right) => *selected = (*selected + 1) % CARDS,
            (Stage::Hold { selected, held, .. }, Key::Ok) => held[*selected] = !held[*selected],
            (Stage::Hold { .. }, Key::Down) => {
                self.play.draw(self.game);
                self.best = self.best.max(self.play.most);
            }
            (Stage::Paid { .. }, Key::Ok) => {
                if self.play.next() {
                    return Change::Progress;
                }
                self.screen = Screen::Menu { menu: Menu::Over, selected: 0 };
                self.keep(with);
                return Change::Opened;
            }
            _ => return Change::Stay,
        }
        Change::Progress
    }

    fn keep(&mut self, with: &mut With<'_>) {
        if !self.is_new && self.trouble.is_none() {
            return;
        }
        let play = match self.screen {
            // Whatever is on this card is no game of now.
            Screen::Menu { menu: Menu::Start, .. } | Screen::Pays { menu: Menu::Start } => None,
            _ => Some(&self.play),
        };
        match saved::keep(with.files, self.best, self.game, play, with.random) {
            Ok(best) => (self.best, self.is_new, self.trouble) = (best, false, None),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }

    fn show_menu(&self, menu: Menu, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries(menu).nth(at) {
            Some(Entry::Play) => show(Row::of(Action::press(words.play))),
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Game) if self.can_change_game() => {
                show(Row::fact(words.game, "").detail(Detail::Choice(self.game.name().into())));
            }
            Some(Entry::Game) => show(Row::fact(words.game, self.game.name())),
            Some(Entry::Pays) => show(Row::new(words.pays, Action::press(words.open)).detail(Detail::More)),
            Some(Entry::Money) => show(Row::fact(words.money, dollars(self.play.money).as_str())),
            Some(Entry::Most) => show(Row::fact(words.most, dollars(self.play.most).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, dollars(self.best).as_str())),
            Some(Entry::NotSaved(trouble)) => show(NotSaved::Card(trouble).row(language)),
            None => {}
        };
        let title = match menu {
            Menu::Start => words.title,
            Menu::Paused => words.paused,
            Menu::Over => words.over,
        };
        let list = List { count: self.entries(menu).count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    fn show_pays(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        // All in one line, because each line has room for much more than a number.
        let mut times = Line::default();
        for hand in self.game.table() {
            _ = write!(times, "{}x ", self.game.pays(hand));
        }
        let mut facts = [Fact::new("", ""); LONGEST];
        let mut count = 0;
        for ((fact, times), hand) in facts.iter_mut().zip(times.as_str().split(' ')).zip(self.game.table()) {
            *fact = Fact::new(words.line(self.game, hand), times);
            count += 1;
        }
        let details = Details { facts: &facts[..count], scroll: &self.scroll };
        show(&View::new(words.pays, Content::Details(details)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        let (money, bet) = (dollars(self.play.money), dollars(self.play.bet));
        let (title, money, bet) = (words.title, money.as_str(), bet.as_str());
        let mut line = Line::from_format(format_args!("{title}, {}: {money}, {}: {bet}", words.money, words.bet));
        let (hand, held, is) = match &self.play.stage {
            Stage::Bet => return line,
            Stage::Hold { hand, held, .. } => (hand, held, None),
            Stage::Paid { hand, held, is } => (hand, held, Some(*is)),
        };
        for (card, is_held) in hand.iter().zip(held) {
            _ = write!(line, ", {card}");
            if *is_held {
                _ = write!(line, " {}", words.held);
            }
        }
        if let Some(is) = is {
            _ = write!(line, ", {}", words.hand(is));
        }
        line
    }
}

impl App for VideoPoker {
    const ABOUT: About = About {
        id: "videopoker",
        name: Both { english: "Video Poker", portuguese: "Video Poker" },
        purpose: Both {
            english: "Hold the good cards, draw the others, and win what the table pays",
            portuguese: "Mantenha as boas cartas, troque as outras e ganhe o que a tabela paga",
        },
        group: Group::Games,
        folder: "videopoker",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/xMasterX/all-the-plugins",
            authors: "@PixlEmly, Yaoir",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = scenes::SCENES;

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        // With no card there is still a game. It is only said when there is something to keep.
        let saved = saved::read(with.files, with.random).unwrap_or_default();
        let menu = if saved.play.is_some() { Menu::Paused } else { Menu::Start };
        Self {
            screen: Screen::Menu { menu, selected: 0 },
            game: saved.game.unwrap_or(Game::JacksOrBetter),
            scroll: Scroll::default(),
            play: saved.play.unwrap_or(Play::NEW),
            best: saved.best.unwrap_or(0),
            is_new: false,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.screen {
            Screen::Table => {
                let picture = |canvas: &mut Canvas<'_>| table::draw_table(&self.play, self.game, words, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            Screen::Menu { menu, selected } => self.show_menu(menu, selected, language, show),
            Screen::Pays { .. } => self.show_pays(words, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let (menu, at) = match self.screen {
            Screen::Table => {
                return match (touch, &self.play.stage) {
                    (Touch::Press(key), _) => self.press(key, with),
                    // A large bet is a long way.
                    (Touch::Repeat(key @ (Key::Left | Key::Right)), Stage::Bet) => {
                        self.play.change_bet(key == Key::Right, true);
                        self.is_new = true;
                        Change::Progress
                    }
                    _ => Change::Stay,
                };
            }
            Screen::Pays { .. } => {
                self.scroll.touch(touch);
                return Change::Stay;
            }
            Screen::Menu { menu, selected } => (menu, selected),
        };
        let count = self.entries(menu).count();
        let entry = self.entries(menu).nth(within(at, count));
        if !is_ok {
            match touch {
                Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right))
                    if entry == Some(Entry::Game) && self.can_change_game() =>
                {
                    self.change_game(key == Key::Right, matches!(touch, Touch::Repeat(_)));
                }
                _ => {
                    let selected = step(at, count, touch);
                    self.screen = Screen::Menu { menu, selected };
                }
            }
            return Change::Moved;
        }
        match entry {
            Some(Entry::Play | Entry::NewGame) => {
                (self.play, self.is_new) = (Play::NEW, true);
                self.best = self.best.max(self.play.most);
                self.screen = Screen::Table;
                Change::Opened
            }
            Some(Entry::GoOn) => {
                self.screen = Screen::Table;
                Change::Opened
            }
            Some(Entry::Pays) => {
                (self.screen, self.scroll) = (Screen::Pays { menu }, Scroll::default());
                Change::Opened
            }
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => Change::Stay,
        }
    }

    fn is_playing(&self) -> bool {
        matches!(self.screen, Screen::Table)
    }

    /// The first one stops the game, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match self.screen {
            Screen::Table => {
                self.pause(with);
                Some(Change::Opened)
            }
            Screen::Pays { menu, .. } => {
                let selected = self.entries(menu).position(|entry| entry == Entry::Pays).unwrap_or(0);
                self.screen = Screen::Menu { menu, selected };
                Some(Change::Returned)
            }
            Screen::Menu { .. } => None,
        }
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if self.is_playing() {
            let menu = if self.play.is_over() { Menu::Over } else { Menu::Paused };
            self.screen = Screen::Menu { menu, selected: 0 };
            self.keep(with);
        }
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

mod scenes {
    use super::{Do, Key, Scene};
    use oxiflipper_kit::Card;

    const EMPTY: Card = Card::In(&[]);
    const SOME: Card = Card::In(&[(
        "game.txt",
        "Filetype: Oxiflipper Video Poker\nVersion: 1\nBest: 48250\nGame: Jacks or Better\nMoney: 1240\nMost: 1900\n\
         Bet: 60\nHand: 10H 7S 10C AD JH\nHeld: 1 0 1 0 0\n",
    )]);
    const ROYAL: Card = Card::In(&[(
        "game.txt",
        "Filetype: Oxiflipper Video Poker\nVersion: 1\nBest: 48250\nGame: Double Bonus Bonus\nMoney: 100000\n\
         Most: 101000\nBet: 1000\nHand: 10D JD QD KD AD\nHeld: 1 1 1 1 1\n",
    )]);
    const LAST: Card = Card::In(&[(
        "game.txt",
        "Filetype: Oxiflipper Video Poker\nVersion: 1\nBest: 48250\nGame: 9/5 Jacks or Better\nMoney: 0\nMost: 1900\n\
         Bet: 60\nHand: 10H 7S 9C AD 2H\nHeld: 1 1 1 1 1\n",
    )]);

    const OK: Do = Do::Press(Key::Ok);
    const DOWN: Do = Do::Press(Key::Down);
    const RIGHT: Do = Do::Press(Key::Right);
    const LEFT: Do = Do::Press(Key::Left);
    const BACK: Do = Do::Press(Key::Back);

    pub const SCENES: &[Scene] = &[
        Scene { name: "as it opens", card: EMPTY, steps: &[] },
        Scene { name: "another game", card: EMPTY, steps: &[DOWN, LEFT] },
        Scene { name: "what it pays", card: EMPTY, steps: &[DOWN, LEFT, DOWN, OK, DOWN, DOWN, DOWN] },
        Scene { name: "the bet", card: EMPTY, steps: &[OK, RIGHT] },
        Scene { name: "with a game to go on with", card: SOME, steps: &[] },
        Scene { name: "which cards to hold", card: SOME, steps: &[OK, RIGHT, RIGHT, RIGHT] },
        Scene { name: "what they were", card: SOME, steps: &[OK, DOWN] },
        Scene { name: "a large win", card: ROYAL, steps: &[OK, DOWN] },
        Scene { name: "a large bet", card: ROYAL, steps: &[OK, DOWN, OK, Do::Press(Key::Up)] },
        Scene { name: "nothing", card: LAST, steps: &[OK, DOWN] },
        Scene { name: "out of money", card: LAST, steps: &[OK, DOWN, OK] },
        Scene {
            name: "paused, with a game that is not on the card",
            card: SOME,
            steps: &[OK, RIGHT, Do::PullCard, BACK, Do::Press(Key::Up)],
        },
    ];
}
