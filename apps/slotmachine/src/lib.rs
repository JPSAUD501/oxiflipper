// SPDX-License-Identifier: GPL-3.0-only

//! A slot machine with play money. Up and Down change the bet, and OK spins.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod saved;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Detail, Key, Line, List, Page, Row, Scroll, Touch, View, step};
use oxiflipper_kit::{About, App, Both, Card, Change, Fault, Group, Language, Origin, Scene, Step, Trouble, With};
use oxiflipper_table::GAME;

use game::{BET_STEP, Game, PARTS, PICTURE, REELS, Spin, Symbol, lasts};
use words::{WORDS, Words};

pub struct SlotMachine {
    game: Game,
    /// The one that turns, or the last one.
    spin: Option<Spin>,
    /// What each reel shows once it stands still, and what was there before the spin.
    reels: [Symbol; REELS],
    before: [Symbol; REELS],
    /// How long they turned so far, while they do.
    turning: Option<u32>,
    /// When they started, or when they showed the last picture.
    since: u32,
    /// The highest win, without its cents, as Momentum keeps it.
    best: u32,
    is_new_best: bool,
    /// How often Up or Down said that it is still down.
    repeats: u32,
    screen: Screen,
    /// What is on the card is not what is here.
    has_changed: bool,
    /// Whether the card was asked for a game. One that nobody saw is not written over.
    knows_card: bool,
    trouble: Option<Trouble>,
}

enum Screen {
    Machine,
    List { selected: usize },
    Prizes(Scroll),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Prizes,
    Money,
    Best,
    NotSaved(Trouble),
}

impl SlotMachine {
    fn is_over(&self) -> bool {
        self.game.is_lost() && self.turning.is_none()
    }

    /// What the reels still have to say is not in it yet.
    fn shown_money(&self) -> u64 {
        let gets = self.spin.filter(|_| self.turning.is_some()).map_or(0, |spin| spin.gets);
        self.game.money.saturating_sub(gets)
    }

    /// Whether what it says is about the money, and not a hint.
    fn has_news(&self) -> bool {
        self.is_over() || self.spin.is_some_and(|spin| spin.win > 0)
    }

    /// `space` goes before an amount.
    fn says(&self, words: &Words, space: char) -> Option<Line> {
        if self.turning.is_some() {
            return None;
        }
        let win = self.spin.map_or(0, |spin| spin.win);
        Some(match self.spin {
            _ if self.is_over() => Line::from_format(format_args!("{}", words.lost)),
            None => Line::from_format(format_args!("{}", words.hint)),
            Some(_) if win == 0 => Line::from_format(format_args!("{}", words.nothing)),
            Some(_) => {
                let start = if self.is_new_best { words.best_win } else { words.win };
                // Two decimals, as in Momentum, and none when there is nothing in them or no room for them.
                let cents = (win % PARTS * 100 + PARTS / 2) / PARTS;
                if cents == 0 || win >= 1_000_000 * PARTS {
                    Line::from_format(format_args!("{start}{space}{}", win / PARTS))
                } else {
                    Line::from_format(format_args!("{start}{space}{}{}{cents:02}", win / PARTS, words.point))
                }
            }
        })
    }

    fn start(&mut self, with: &mut With<'_>) -> Change {
        if self.is_over() {
            return self.new_game();
        }
        let Some(spin) = self.game.spin(with.random) else { return Change::Stay };
        self.before = self.reels;
        for (reel, symbol) in self.reels.iter_mut().zip(spin.reels) {
            *reel = symbol.unwrap_or(*reel);
        }
        (self.spin, self.turning, self.since) = (Some(spin), Some(0), with.now);
        (self.is_new_best, self.has_changed) = (false, true);
        Change::Moved
    }

    /// The reels stand still, on time or because the person does not want to wait. They stop where they would have.
    fn stop(&mut self, with: &mut With<'_>) {
        if self.turning.take().is_none() {
            return;
        }
        let win = self.spin.map_or(0, |spin| (spin.win / PARTS) as u32);
        if win > self.best {
            (self.best, self.is_new_best) = (win, true);
            self.keep_best(with);
        }
    }

    fn keep_best(&mut self, with: &mut With<'_>) {
        // The card that is in now may have a better one.
        let result = saved::best(with.files).and_then(|kept| {
            self.best = self.best.max(kept);
            if self.best > kept { saved::save_best(with.files, self.best) } else { Ok(()) }
        });
        self.trouble = result.err();
    }

    fn keep(&mut self, with: &mut With<'_>) {
        if self.trouble.is_some() {
            self.keep_best(with);
        }
        if !self.has_changed || self.trouble.is_some() {
            return;
        }
        let result = if self.knows_card { Ok(None) } else { saved::game(with.files) };
        let is_free = matches!(result, Ok(None));
        self.trouble = match result {
            Ok(None) => saved::save_game(with.files, &self.game).err(),
            // It is of another time, with this card in, and is not lost to one that began without it.
            Ok(Some(_)) => None,
            Err(trouble) => Some(trouble),
        };
        self.has_changed = self.trouble.is_some();
        self.knows_card |= is_free && self.trouble.is_none();
    }

    fn new_game(&mut self) -> Change {
        (self.game, self.spin, self.is_new_best) = (Game::NEW, None, false);
        (self.screen, self.has_changed) = (Screen::Machine, true);
        Change::Opened
    }

    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let go_on = (!self.is_over()).then_some(Entry::GoOn);
        let not_saved = self.trouble.map(Entry::NotSaved);
        let always = [Entry::NewGame, Entry::Prizes, Entry::Money, Entry::Best];
        go_on.into_iter().chain(always).chain(not_saved)
    }

    fn touch_machine(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let is_ok = matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok));
        if self.turning.is_some() {
            if !is_ok {
                return Change::Stay;
            }
            self.stop(with);
            return Change::Moved;
        }
        let key = match touch {
            _ if is_ok => return self.start(with),
            Touch::Press(key @ (Key::Up | Key::Down)) => {
                self.repeats = 0;
                key
            }
            Touch::Repeat(key @ (Key::Up | Key::Down)) => {
                self.repeats += 1;
                key
            }
            _ => return Change::Stay,
        };
        if self.is_over() {
            return Change::Stay;
        }
        // A held key gets faster, or a large bet would take minutes.
        let by = BET_STEP * 10_u32.pow((self.repeats / 10).min(4));
        let before = self.game.bet;
        if key == Key::Up {
            self.game.raise(by)
        } else {
            self.game.lower(by)
        }
        if self.game.bet == before {
            return Change::Stay;
        }
        self.has_changed = true;
        Change::Moved
    }

    fn touch_list(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        if !is_ok {
            self.screen = Screen::List { selected: step(selected, count, touch) };
            return Change::Moved;
        }
        match self.entries().nth(selected) {
            Some(Entry::GoOn) => {
                self.screen = Screen::Machine;
                Change::Returned
            }
            Some(Entry::NewGame) => self.new_game(),
            Some(Entry::Prizes) => {
                self.screen = Screen::Prizes(Scroll::default());
                Change::Opened
            }
            Some(Entry::Best) => {
                self.trouble = saved::save_best(with.files, 0).err();
                if self.trouble.is_none() {
                    (self.best, self.is_new_best) = (0, false);
                }
                Change::Moved
            }
            _ => Change::Stay,
        }
    }

    fn show_list(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let (words, game) = (WORDS.of(language), GAME.of(language));
        let number = |number: u64| Line::from_format(format_args!("{number}"));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(game.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(game.new_game).commits())),
            Some(Entry::Prizes) => show(Row::new(words.prizes, Action::press(words.read))),
            Some(Entry::Money) => show(Row::fact(words.money, number(self.game.money / PARTS).as_str())),
            Some(Entry::Best) if self.best > 0 => {
                let best = number(self.best.into());
                let clear = Row::new(game.best, Action::hold(words.clear).commits());
                show(clear.detail(Detail::Text(best.as_str().into())));
            }
            Some(Entry::Best) => show(Row::fact(game.best, "0")),
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(game.not_saved, Fault::Card(trouble).message(language).heading));
            }
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(if self.is_over() { game.over } else { game.paused }, Content::List(list)));
    }
}

impl App for SlotMachine {
    const ABOUT: About = About {
        id: "slotmachine",
        name: Both { english: "Slot Machine", portuguese: "Caça-níquel" },
        purpose: Both {
            english: "Bet play money on up to four reels",
            portuguese: "Aposte dinheiro de mentira em até quatro rolos",
        },
        group: Group::Games,
        folder: "slotmachine",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Daniel-dev-s/flipperzero-slots",
            authors: "Daniel-dev-s",
        },
    };

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "a new best", card: Card::In(&[]), steps: &[OK, WAIT] },
        Scene { name: "as the reels turn", card: RICH, steps: &[OK] },
        Scene { name: "after a spin", card: RICH, steps: &[OK, WAIT] },
        Scene { name: "after another one", card: RICH, steps: &[OK, WAIT, OK, WAIT] },
        Scene { name: "after a third one", card: RICH, steps: &[OK, WAIT, OK, WAIT, OK, WAIT] },
        Scene { name: "with no money left", card: POOR, steps: &[] },
        Scene { name: "back", card: RICH, steps: &[BACK] },
        Scene { name: "back, with a card that is not there", card: Card::Out, steps: &[OK, WAIT, OK, WAIT, BACK, UP] },
        Scene { name: "what the reels pay", card: RICH, steps: &[BACK, DOWN, DOWN, OK] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        // With no card there is still a game. It is only said when there is something to keep.
        let game = saved::game(with.files);
        Self {
            knows_card: game.is_ok(),
            game: game.unwrap_or(None).unwrap_or(Game::NEW),
            spin: None,
            reels: [Symbol::PlainTwo; REELS],
            before: [Symbol::PlainTwo; REELS],
            turning: None,
            since: with.now,
            best: saved::best(with.files).unwrap_or(0),
            is_new_best: false,
            repeats: 0,
            screen: Screen::Machine,
            has_changed: false,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.screen {
            Screen::Machine => {
                let picture = |canvas: &mut Canvas<'_>| draw::draw(self, words, GAME.of(language), canvas);
                let title = Line::from_format(format_args!(
                    "{}, {}: {}, {}: {}",
                    words.name,
                    words.money,
                    self.shown_money() / PARTS,
                    words.bet,
                    self.game.bet
                ));
                show(&View::new(title.as_str(), Content::Drawing(&picture)));
            }
            Screen::List { selected } => self.show_list(*selected, language, show),
            Screen::Prizes(scroll) => {
                show(&View::new(words.prizes, Content::Page(Page { text: words.rules, scroll })));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &self.screen {
            Screen::Machine => self.touch_machine(touch, with),
            Screen::List { selected } => self.touch_list(*selected, touch, is_ok, with),
            Screen::Prizes(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
        }
    }

    /// It stops the reels, then it opens the list, and then the app closes.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        match self.screen {
            Screen::Machine if self.turning.is_some() => {
                self.stop(with);
                Some(Change::Moved)
            }
            Screen::Machine => {
                self.keep(with);
                self.screen = Screen::List { selected: 0 };
                Some(Change::Opened)
            }
            Screen::Prizes(_) => {
                let selected = self.entries().take_while(|entry| !matches!(entry, Entry::Prizes)).count();
                self.screen = Screen::List { selected };
                Some(Change::Returned)
            }
            Screen::List { .. } => None,
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.turning.map(|_| self.since.wrapping_add(PICTURE))
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let (Some(time), Some(spin)) = (self.turning, self.spin) else { return Change::Stay };
        // Whole pictures, so that being late now and then does not make the spin longer.
        let pictures = with.now.wrapping_sub(self.since) / PICTURE;
        self.since = self.since.wrapping_add(pictures * PICTURE);
        let time = time.saturating_add(pictures * PICTURE);
        self.turning = Some(time);
        if time >= lasts(spin.count()) {
            self.stop(with);
        }
        Change::Progress
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.stop(with);
        self.keep(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.stop(with);
        self.keep(with);
    }
}

const RICH: Card = Card::In(&[
    ("game.txt", "Filetype: Oxiflipper Slot Machine\nVersion: 1\nMoney: 12480\nSixths: 2\nBet: 1200\n"),
    ("slotmachine.save", "\u{10}\u{e}\0\0"),
]);
const POOR: Card = Card::In(&[
    ("game.txt", "Filetype: Oxiflipper Slot Machine\nVersion: 1\nMoney: 6\nSixths: 4\nBet: 10\n"),
    ("slotmachine.save", "\u{10}\u{e}\0\0"),
]);
const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const WAIT: Step = Step::Wait(3_500);
