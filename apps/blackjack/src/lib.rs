// SPDX-License-Identifier: GPL-3.0-only

//! Blackjack against the dealer, who stays with 17. Any arrow goes through hit, stay and double, and OK does it.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod round;
mod saved;
mod settings;
mod table;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Detail, Key, Line, List, Row, Touch, View, step};
use oxiflipper_kit::{
    About, App, Both, Change, Fault, Group, Language, License, Origin, Scene, Step as Do, Trouble, With,
};

use round::{Outcome, Round, Turn, total};
use saved::{Game, Table};
use settings::{Setting, Settings};
use words::{WORDS, Words, dollars, seconds};

/// From one picture of what moves to the next, in milliseconds.
const FRAME: u32 = 40;
/// No card is longer on its way and no message stays longer, whatever a file says.
const LONGEST: u32 = 10_000;

pub struct Blackjack {
    settings: Settings,
    /// The card did not give them, so these are the ones to begin with.
    are_settings_missing: bool,
    /// They are not on the card yet.
    has_new_settings: bool,
    screen: Screen,
    /// What the money is now, without what is on the table.
    money: u32,
    /// The most that there ever was, as far as this app knows.
    best: u32,
    round: Option<Round>,
    /// Something of the game is not on the card yet.
    is_new: bool,
    step: Step,
    /// When it began, and when the picture last moved.
    since: u32,
    moved: u32,
    /// What OK does. It stays from one card to the next.
    choice: Choice,
    /// Why something is not on the card.
    trouble: Option<Trouble>,
}

#[derive(Clone, Copy)]
enum Screen {
    Table,
    Menu { menu: Menu, selected: usize },
    Settings { menu: Menu, selected: usize },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu {
    Start,
    Paused,
    /// There is not enough money for another round.
    Over,
}

/// What goes on at the table.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    /// This many of the first four cards are there, and the next one is on its way.
    Deal(usize),
    Choose,
    /// The last card of the player, or of the dealer, is on its way.
    Draw {
        is_dealers: bool,
    },
    Say(Notice),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Notice {
    NewRound,
    DealersTurn,
    Outcome(Outcome),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Choice {
    Hit,
    Stay,
    Double,
}

impl Choice {
    const ALL: [Self; 3] = [Self::Hit, Self::Stay, Self::Double];

    const fn word(self, words: &Words) -> &'static str {
        match self {
            Self::Hit => words.hit,
            Self::Stay => words.stay,
            Self::Double => words.double,
        }
    }
}

#[derive(Clone, Copy)]
enum Entry {
    Play,
    GoOn,
    NewGame,
    Settings,
    Money,
    Best,
    NotSaved(Trouble),
}

impl Blackjack {
    fn entries(&self, menu: Menu) -> impl Iterator<Item = Entry> + use<> {
        let (is_start, is_paused) = (menu == Menu::Start, menu == Menu::Paused);
        let first = [is_start.then_some(Entry::Play), is_paused.then_some(Entry::GoOn)];
        let new = (!is_start).then_some(Entry::NewGame);
        let money = (!is_start).then_some(Entry::Money);
        let best = (self.best > 0).then_some(Entry::Best);
        let rest = [new, Some(Entry::Settings), money, best, self.trouble.map(Entry::NotSaved)];
        first.into_iter().chain(rest).flatten()
    }

    /// Asks the card for the settings, and once more when it did not answer before.
    fn read_settings(&mut self, with: &mut With<'_>) {
        if self.are_settings_missing
            && !self.has_new_settings
            && let Ok(settings) = Settings::read(with.files)
        {
            (self.settings, self.are_settings_missing) = (settings, false);
        }
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        self.read_settings(with);
        // Momentum ends the game at once when the first round costs more than there is.
        self.money = self.settings.money.max(self.settings.price);
        self.best = self.best.max(self.money);
        self.new_round(with);
        self.go_on(with)
    }

    fn new_round(&mut self, with: &mut With<'_>) {
        self.money -= self.settings.price.min(self.money);
        self.round = Some(Round::new(self.settings.price, with.random));
        self.choice = Choice::Hit;
        self.begin(Step::Deal(0), with);
    }

    /// Goes to this step, and past it when it takes no time.
    fn begin(&mut self, step: Step, with: &mut With<'_>) {
        (self.step, self.since, self.moved, self.is_new) = (step, with.now, with.now, true);
        if self.lasts() == Some(0) {
            self.advance(with);
        }
    }

    /// The table is there again, and what went on there begins its time again.
    fn go_on(&mut self, with: &With<'_>) -> Change {
        // The price may be another one since.
        self.screen = if self.round.is_none() && self.money < self.settings.price {
            self.is_new = true;
            Screen::Menu { menu: Menu::Over, selected: 0 }
        } else {
            Screen::Table
        };
        (self.since, self.moved) = (with.now, with.now);
        Change::Opened
    }

    /// How long this step takes, or that the person ends it.
    fn lasts(&self) -> Option<u32> {
        match self.step {
            Step::Choose => None,
            Step::Deal(_) | Step::Draw { .. } => Some(self.settings.card.min(LONGEST)),
            // Without messages nobody would see how a round ended, so that one waits.
            Step::Say(Notice::Outcome(_)) if self.settings.notice == 0 => None,
            Step::Say(_) => Some(self.settings.notice.min(LONGEST)),
        }
    }

    /// The step is over.
    fn advance(&mut self, with: &mut With<'_>) {
        match self.step {
            Step::Choose => {}
            Step::Deal(dealt) if dealt < 3 => self.begin(Step::Deal(dealt + 1), with),
            Step::Deal(_) | Step::Draw { is_dealers: false } => self.ask_or_tell(with),
            Step::Draw { is_dealers: true } | Step::Say(Notice::DealersTurn) => self.play_dealer(with),
            Step::Say(Notice::NewRound) => self.new_round(with),
            Step::Say(Notice::Outcome(_)) if self.money < self.settings.price => {
                self.round = None;
                self.screen = Screen::Menu { menu: Menu::Over, selected: 0 };
                self.keep(with);
            }
            Step::Say(Notice::Outcome(_)) => {
                self.round = None;
                self.begin(Step::Say(Notice::NewRound), with);
            }
        }
    }

    /// The player has all the cards of now.
    fn ask_or_tell(&mut self, with: &mut With<'_>) {
        match self.round.as_ref().map(Round::turn) {
            Some(Turn::Player) => {
                if self.choice == Choice::Double && !self.can_double() {
                    self.choice = Choice::Hit;
                }
                self.begin(Step::Choose, with);
            }
            Some(Turn::Over(Outcome::Busted)) => self.end(Outcome::Busted, with),
            _ => {
                if let Some(round) = &mut self.round {
                    round.is_dealers = true;
                }
                self.begin(Step::Say(Notice::DealersTurn), with);
            }
        }
    }

    fn play_dealer(&mut self, with: &mut With<'_>) {
        let Some(round) = &mut self.round else { return };
        if let Turn::Over(outcome) = round.turn() {
            return self.end(outcome, with);
        }
        round.draw();
        self.begin(Step::Draw { is_dealers: true }, with);
    }

    /// The money moves as soon as it is known where to, so that it is right wherever the person stops.
    fn end(&mut self, outcome: Outcome, with: &mut With<'_>) {
        let pays = self.round.as_ref().map_or(0, |round| round.pays(outcome));
        self.money = self.money.saturating_add(pays);
        self.best = self.best.max(self.money);
        self.begin(Step::Say(Notice::Outcome(outcome)), with);
    }

    fn can_double(&self) -> bool {
        self.round.as_ref().is_some_and(|round| self.money >= round.bet)
    }

    fn choices(&self) -> impl Iterator<Item = Choice> + use<> {
        let can_double = self.can_double();
        Choice::ALL.into_iter().filter(move |choice| *choice != Choice::Double || can_double)
    }

    fn choose(&mut self, with: &mut With<'_>) {
        let Some(round) = &mut self.round else { return };
        match self.choice {
            Choice::Hit => {
                round.draw();
                self.begin(Step::Draw { is_dealers: false }, with);
            }
            Choice::Stay => {
                round.is_dealers = true;
                self.begin(Step::Say(Notice::DealersTurn), with);
            }
            Choice::Double => {
                self.money -= round.bet.min(self.money);
                round.double();
                self.begin(Step::Draw { is_dealers: false }, with);
            }
        }
    }

    fn play(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let Touch::Press(key) = touch else { return Change::Stay };
        if self.step != Step::Choose {
            // Any key goes past what only moves.
            self.advance(with);
        } else if key == Key::Ok {
            self.choose(with);
        } else {
            let (at, count) = (self.choices().position(|choice| choice == self.choice), self.choices().count());
            let by = if matches!(key, Key::Down | Key::Right) { 1 } else { count - 1 };
            self.choice = self.choices().nth((at.unwrap_or(0) + by) % count).unwrap_or(Choice::Hit);
        }
        self.seen()
    }

    /// The screen that a step at the table left.
    fn seen(&self) -> Change {
        if matches!(self.screen, Screen::Table) { Change::Progress } else { Change::Opened }
    }

    /// The round is over, and its money is where it goes.
    fn is_settled(&self) -> bool {
        self.round.is_none() || matches!(self.step, Step::Say(Notice::Outcome(_)))
    }

    fn keep(&mut self, with: &mut With<'_>) {
        let menu = match self.screen {
            Screen::Table => Menu::Paused,
            Screen::Menu { menu, .. } | Screen::Settings { menu, .. } => menu,
        };
        self.trouble = None;
        if self.is_new {
            let round = self.round.as_ref().filter(|_| !self.is_settled());
            let table = round.map(|round| Table {
                bet: round.bet,
                dealer: round.dealer,
                player: round.player,
                is_dealers: round.is_dealers,
            });
            let is_on = table.is_some() || self.money > 0;
            let game = (is_on && menu == Menu::Paused).then_some(Game { money: self.money, table });
            match saved::keep(with.files, self.best, game.as_ref()) {
                Ok(best) => (self.best, self.is_new) = (best, false),
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
        if self.has_new_settings {
            match self.settings.save(with.files) {
                Ok(()) => self.has_new_settings = false,
                Err(trouble) => self.trouble = Some(trouble),
            }
        }
    }

    /// What was on the table as the app closed.
    fn put_back(&mut self, game: Game, with: &mut With<'_>) {
        self.money = game.money;
        let on_table = game
            .table
            .and_then(|table| Round::from_table(table.dealer, table.player, table.bet, table.is_dealers, with.random));
        self.round = on_table;
        self.step = match self.round.as_ref().map(Round::turn) {
            None => Step::Say(Notice::NewRound),
            Some(Turn::Player) => Step::Choose,
            // It says again whose turn it is, or how the round ended.
            Some(_) => Step::Say(Notice::DealersTurn),
        };
    }

    fn show_menu(&self, menu: Menu, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries(menu).nth(at) {
            Some(Entry::Play) => show(Row::of(Action::press(words.play))),
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            // Who still plays when the game ends does not begin another one.
            Some(Entry::NewGame) => show(Row::of(Action::press(words.new_game).commits())),
            Some(Entry::Settings) => show(Row::new(words.settings, Action::press(words.open)).detail(Detail::More)),
            Some(Entry::Money) => show(Row::fact(words.money, dollars(self.money).as_str())),
            Some(Entry::Best) => show(Row::fact(words.best, dollars(self.best).as_str())),
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(words.not_saved, Fault::Card(trouble).message(language).heading));
            }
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

    fn show_settings(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let Settings { card, notice, money, price, .. } = self.settings;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (name, value) = match Setting::ALL[at] {
                Setting::Money => (words.starts_with, dollars(money)),
                Setting::Price => (words.price, dollars(price)),
                Setting::Card => (words.card, seconds(card, words)),
                Setting::Notice if notice == 0 => (words.notice, Line::from_format(format_args!("{}", words.until_ok))),
                Setting::Notice => (words.notice, seconds(notice, words)),
            };
            show(Row::fact(name, "").detail(Detail::Choice(value.as_str().into())));
        };
        let list = List { count: Setting::ALL.len(), selected, row: &row, empty: None };
        show(&View::new(words.settings, Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        let cards = self.round.as_ref().map(|round| (total(&round.player), total(&round.dealer[1..])));
        let (you, dealer) = cards.unwrap_or_default();
        let money = dollars(self.money);
        let title = words.title;
        Line::from_format(format_args!("{title}, {}: {you}, {}: {dealer}, {}", words.you, words.dealer, money.as_str()))
    }
}

impl App for Blackjack {
    const ABOUT: About = About {
        id: "blackjack",
        name: Both { english: "Blackjack", portuguese: "Blackjack" },
        purpose: Both {
            english: "Get closer to 21 than the dealer",
            portuguese: "Chegue mais perto de 21 do que a banca",
        },
        group: Group::Games,
        folder: "blackjack",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/doofy-dev/flipper_blackjack",
            authors: "Tibor Tálosi",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };

    const SCENES: &'static [Scene] = scenes::SCENES;

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        // With no card there is still a game. It is only said when there is something to keep.
        let saved = saved::read(with.files).unwrap_or(saved::Saved::NOTHING);
        let mut app = Self {
            settings: Settings::FIRST,
            are_settings_missing: true,
            has_new_settings: false,
            screen: Screen::Menu { menu: Menu::Start, selected: 0 },
            money: 0,
            best: saved.best.unwrap_or(0),
            round: None,
            is_new: false,
            step: Step::Say(Notice::NewRound),
            since: with.now,
            moved: with.now,
            choice: Choice::Hit,
            trouble: None,
        };
        app.read_settings(with);
        if let Some(game) = saved.game {
            app.put_back(game, with);
            app.screen = Screen::Menu { menu: Menu::Paused, selected: 0 };
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match self.screen {
            Screen::Table => {
                let picture = |canvas: &mut Canvas<'_>| self.draw(words, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            Screen::Menu { menu, selected } => self.show_menu(menu, selected, language, show),
            Screen::Settings { selected, .. } => self.show_settings(selected, words, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = match self.screen {
            Screen::Menu { menu, .. } => self.entries(menu).count(),
            Screen::Table | Screen::Settings { .. } => Setting::ALL.len(),
        };
        let (menu, at) = match &mut self.screen {
            Screen::Table => return self.play(touch, with),
            Screen::Settings { selected, .. } => {
                match touch {
                    Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right)) => {
                        let before = self.settings;
                        self.settings.change(Setting::ALL[*selected], key == Key::Right);
                        self.has_new_settings |= self.settings != before;
                    }
                    _ => *selected = step(*selected, count, touch),
                }
                return Change::Moved;
            }
            Screen::Menu { selected, .. } if !is_ok => {
                *selected = step(*selected, count, touch);
                return Change::Moved;
            }
            Screen::Menu { menu, selected } => (*menu, *selected),
        };
        match self.entries(menu).nth(at) {
            Some(Entry::Play | Entry::NewGame) => self.new_game(with),
            Some(Entry::GoOn) => self.go_on(with),
            Some(Entry::Settings) => {
                self.read_settings(with);
                self.screen = Screen::Settings { menu, selected: 0 };
                Change::Opened
            }
            Some(Entry::Money | Entry::Best | Entry::NotSaved(_)) | None => Change::Stay,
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
            Screen::Settings { menu, .. } => {
                let selected = self.entries(menu).position(|entry| matches!(entry, Entry::Settings)).unwrap_or(0);
                self.screen = Screen::Menu { menu, selected };
                self.keep(with);
                Some(Change::Returned)
            }
            Screen::Menu { .. } => None,
        }
    }

    fn wakes(&self) -> Option<u32> {
        let Screen::Table = self.screen else { return None };
        let end = self.since.wrapping_add(self.lasts()?);
        let left = end.wrapping_sub(self.moved);
        let moves = matches!(self.step, Step::Deal(_) | Step::Draw { .. });
        Some(if moves && left > FRAME { self.moved.wrapping_add(FRAME) } else { end })
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.moved = with.now;
        if self.lasts().is_some_and(|time| with.now.wrapping_sub(self.since) >= time) {
            self.advance(with);
        }
        self.seen()
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if self.is_playing() {
            self.screen = Screen::Menu { menu: Menu::Paused, selected: 0 };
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
    /// So that a card is there at once and a message stays.
    const FAST: &str = "Filetype: Blackjack config file\nVersion: 1\nAnimationDuration: 0\nMessageDuration: 1900\n\
                        StartingMoney: 200\nRoundPrice: 50\nSoundEffects: true\n";
    const SOME: Card = Card::In(&[
        ("blackjack.settings", FAST),
        (
            "game.txt",
            "Filetype: Oxiflipper Blackjack\nVersion: 1\nBest: 1250\nMoney: 940\nBet: 50\nDealer: 10H 6S\n\
             Player: 4D 7C\nStays: false\n",
        ),
    ]);
    const MANY: Card = Card::In(&[
        ("blackjack.settings", FAST),
        (
            "game.txt",
            "Filetype: Oxiflipper Blackjack\nVersion: 1\nBest: 1250000\nMoney: 940000\nBet: 5000\n\
             Dealer: 2H 2S AD AC AH 2C AS 3D\n\
             Player: AH AS AD AC AS AH 2D 2C 2S 2H 2D 2C\nStays: false\n",
        ),
    ]);
    const LAST: Card = Card::In(&[
        ("blackjack.settings", FAST),
        (
            "game.txt",
            "Filetype: Oxiflipper Blackjack\nVersion: 1\nBest: 420\nMoney: 30\nBet: 50\nDealer: 10H KS\nPlayer: 10C 9D\n\
             Stays: false\n",
        ),
    ]);
    const WON: Card = Card::In(&[
        ("blackjack.settings", FAST),
        (
            "game.txt",
            "Filetype: Oxiflipper Blackjack\nVersion: 1\nBest: 420\nMoney: 150\nBet: 50\nDealer: 9H KS\nPlayer: QC JD\n\
             Stays: false\n",
        ),
    ]);

    const OK: Do = Do::Press(Key::Ok);
    const DOWN: Do = Do::Press(Key::Down);
    const BACK: Do = Do::Press(Key::Back);

    pub const SCENES: &[Scene] = &[
        Scene { name: "as it opens", card: EMPTY, steps: &[] },
        Scene { name: "settings", card: EMPTY, steps: &[DOWN, OK, DOWN] },
        Scene {
            name: "settings, with messages that wait",
            card: Card::In(&[(
                "blackjack.settings",
                "Filetype: Blackjack config file\nVersion: 1\nMessageDuration: 100\n",
            )]),
            steps: &[DOWN, OK, DOWN, DOWN, DOWN, Do::Press(Key::Left)],
        },
        Scene { name: "while a card is on its way", card: EMPTY, steps: &[OK, Do::Wait(1_000)] },
        Scene { name: "what to do", card: SOME, steps: &[OK] },
        Scene { name: "about to double", card: SOME, steps: &[OK, Do::Press(Key::Up)] },
        Scene { name: "the turn of the dealer", card: SOME, steps: &[OK, Do::Press(Key::Up), OK] },
        Scene { name: "with too many cards for one look", card: MANY, steps: &[OK] },
        Scene { name: "won", card: WON, steps: &[OK, DOWN, OK, OK] },
        Scene { name: "over 21", card: LAST, steps: &[OK, OK] },
        Scene { name: "without money", card: LAST, steps: &[OK, OK, OK] },
        Scene {
            name: "paused, with a game that is not on the card",
            card: SOME,
            steps: &[OK, OK, Do::PullCard, BACK, Do::Press(Key::Up)],
        },
    ];
}
