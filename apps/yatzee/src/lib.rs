// SPDX-License-Identifier: GPL-3.0-only

//! Yatzee for one. Up rolls, Left and Right go from die to die, OK keeps one, and Down shows what the dice are worth.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod saved;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Detail, Key, Line, List, Page, Row, Scroll, Touch, View, step};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Fault, Group, Language, License, Origin, Random, Scene, Step, Trouble, With,
};
use oxiflipper_table::GAME;

use game::{BOXES, DICE, GOAL, Game, ROLLS};
use words::{WORDS, Words};

/// How long the dice show each face as they roll, and how often they do.
const TUMBLE: u32 = 80;
const TUMBLES: u8 = 4;

pub struct Yatzee {
    game: Game,
    /// The die that OK is for.
    die: usize,
    tumble: Option<Tumble>,
    screen: Screen,
    best: u16,
    /// What is on the card is not what is here.
    has_changed: bool,
    /// Whether the card was asked for a game. One that nobody saw is not written over.
    knows_card: bool,
    trouble: Option<Trouble>,
}

/// The dice on their way. What they fall on is known before, so nothing is lost when something comes over them.
struct Tumble {
    faces: [u8; DICE],
    left: u8,
    next: u32,
}

enum Screen {
    Dice,
    Points { selected: usize },
    Paused { selected: usize },
    Over { selected: usize, is_best: bool },
    Rules(Scroll),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Total,
    Bonus,
    Best,
    Rules,
    NotSaved(Trouble),
}

fn face(random: &mut Random) -> u8 {
    random.below(6) as u8 + 1
}

fn number(number: u16) -> Line {
    Line::from_format(format_args!("{number}"))
}

impl Yatzee {
    /// What each die shows now, or None before the first roll of a turn.
    fn shown(&self) -> [Option<u8>; DICE] {
        let mut shown = self.game.dice.map(|die| (self.game.rolls > 0).then_some(die));
        if let Some(tumble) = &self.tumble {
            for (at, die) in shown.iter_mut().enumerate().filter(|(at, _)| !self.game.kept[*at]) {
                *die = Some(tumble.faces[at]);
            }
        }
        shown
    }

    fn roll(&mut self, with: &mut With<'_>) -> Change {
        if !self.game.roll(|| face(with.random)) {
            return Change::Stay;
        }
        self.has_changed = true;
        let faces = [(); DICE].map(|()| face(with.random));
        self.tumble = Some(Tumble { faces, left: TUMBLES - 1, next: with.now.wrapping_add(TUMBLE) });
        Change::Moved
    }

    /// Opens the list of the boxes on the one that the dice are worth the most in.
    fn open_points(&mut self) -> Change {
        self.tumble = None;
        let mut selected = 0;
        let mut most = None;
        for at in 0..BOXES {
            // The first of those that are worth the same.
            if self.game.offers(at) > most {
                (selected, most) = (at, self.game.offers(at));
            }
        }
        self.screen = Screen::Points { selected };
        Change::Opened
    }

    fn score(&mut self, at: usize, with: &mut With<'_>) -> Change {
        if !self.game.score(at) {
            return Change::Stay;
        }
        (self.die, self.has_changed, self.screen) = (0, true, Screen::Dice);
        if self.game.is_over() {
            let before = self.best;
            self.keep_best(with);
            self.screen = Screen::Over { selected: 0, is_best: self.best > before && self.best == self.game.total() };
        }
        self.keep(with);
        Change::Opened
    }

    fn keep_best(&mut self, with: &mut With<'_>) {
        let total = if self.game.is_over() { self.game.total() } else { 0 };
        self.best = self.best.max(total);
        match saved::keep_best(with.files, self.best) {
            Ok(best) => (self.best, self.trouble) = (best, None),
            Err(trouble) => self.trouble = Some(trouble),
        }
    }

    fn keep(&mut self, with: &mut With<'_>) {
        // What the card did not take before is tried again.
        if self.trouble.is_some() {
            self.keep_best(with);
        }
        if !self.has_changed || self.trouble.is_some() {
            return;
        }
        let found = if self.knows_card { Ok(None) } else { saved::game(with.files) };
        // One that is over is not there when the app opens again.
        let game = if self.game.is_over() { &Game::NEW } else { &self.game };
        let result = match found {
            Ok(None) => saved::save_game(with.files, game).map(|()| self.knows_card = true),
            // It began on another day, with this card in, and is not lost to one that began without it.
            Ok(Some(_)) => Ok(()),
            Err(trouble) => Err(trouble),
        };
        self.trouble = result.err();
        self.has_changed = self.trouble.is_some();
    }

    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        let is_over = self.game.is_over();
        let not_saved = self.trouble.map(Entry::NotSaved);
        let first = if is_over { None } else { Some(Entry::GoOn) };
        let bonus = is_over.then_some(Entry::Bonus);
        let start = first.into_iter().chain([Entry::NewGame, Entry::Total]).chain(bonus);
        start.chain([Entry::Best, Entry::Rules]).chain(not_saved)
    }

    fn list(&self) -> Screen {
        if self.game.is_over() { Screen::Over { selected: 0, is_best: false } } else { Screen::Paused { selected: 0 } }
    }

    fn touch_dice(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let is_ok = matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok));
        match touch {
            Touch::Press(Key::Up) => self.roll(with),
            Touch::Press(Key::Down) => self.open_points(),
            _ if is_ok && self.game.rolls == 0 => self.roll(with),
            _ if is_ok && self.game.rolls == ROLLS => self.open_points(),
            _ if is_ok => {
                // The person keeps what they see, so the dice lie still from here on.
                self.tumble = None;
                self.game.keep(self.die);
                self.has_changed = true;
                Change::Moved
            }
            Touch::Press(Key::Left | Key::Right) | Touch::Repeat(Key::Left | Key::Right) if self.game.can_keep() => {
                let is_left = matches!(touch, Touch::Press(Key::Left) | Touch::Repeat(Key::Left));
                self.die = (self.die + if is_left { DICE - 1 } else { 1 }) % DICE;
                Change::Moved
            }
            _ => Change::Stay,
        }
    }

    fn touch_list(&mut self, selected: usize, with: &mut With<'_>) -> Change {
        match self.entries().nth(selected) {
            Some(Entry::GoOn) => {
                self.screen = Screen::Dice;
                Change::Returned
            }
            Some(Entry::NewGame) => {
                (self.game, self.die, self.screen, self.has_changed) = (Game::NEW, 0, Screen::Dice, true);
                self.keep(with);
                Change::Opened
            }
            Some(Entry::Rules) => {
                self.screen = Screen::Rules(Scroll::default());
                Change::Opened
            }
            _ => Change::Stay,
        }
    }

    fn show_points(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let game = &self.game;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if at == BOXES {
                let sum = Line::from_format(format_args!("{}/{GOAL}", game.upper()));
                return show(Row::fact(words.upper, sum.as_str()));
            }
            if at > BOXES {
                return show(Row::fact(words.bonus, number(game.bonus()).as_str()));
            }
            match (game.offers(at), game.points(at)) {
                // With a sign it is what they would get.
                (Some(offer), _) => {
                    let offer = Line::from_format(format_args!("+{offer}"));
                    let action = Action::press(words.score).commits();
                    show(Row::new(words.boxes[at], action).detail(Detail::Text(offer.as_str().into())));
                }
                (None, Some(points)) => show(Row::fact(words.boxes[at], number(points).as_str())),
                (None, None) => show(Row::fact(words.boxes[at], "-")),
            }
        };
        let title = Line::from_format(format_args!("{} {}", words.total, game.total()));
        let list = List { count: BOXES + 2, selected, row: &row, empty: None };
        show(&View::new(title.as_str(), Content::List(list)));
    }

    fn show_list(&self, title: &str, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let (words, around) = (WORDS.of(language), GAME.of(language));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(around.go_on))),
            Some(Entry::NewGame) => show(Row::of(Action::press(around.new_game).commits())),
            Some(Entry::Total) => show(Row::fact(words.total, number(self.game.total()).as_str())),
            Some(Entry::Bonus) => show(Row::fact(words.bonus, number(self.game.bonus()).as_str())),
            Some(Entry::Best) => show(Row::fact(around.best, number(self.best).as_str())),
            Some(Entry::Rules) => show(Row::new(words.rules, Action::press(words.read))),
            Some(Entry::NotSaved(trouble)) => {
                show(Row::fact(around.not_saved, Fault::Card(trouble).message(language).heading));
            }
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }

    /// What is on the screen, for whoever does not see the picture.
    fn title(&self, words: &Words) -> Line {
        let [one, two, three, four, five] = self.game.dice;
        if self.game.rolls == 0 {
            Line::from_format(format_args!("Yatzee, {} {}", words.turn, self.game.turn()))
        } else {
            let roll = self.game.rolls;
            Line::from_format(format_args!("Yatzee, {} {roll}: {one} {two} {three} {four} {five}", words.nth_roll))
        }
    }
}

impl App for Yatzee {
    const ABOUT: About = About {
        id: "yatzee",
        name: Both { english: "Yatzee", portuguese: "Yatzee" },
        purpose: Both {
            english: "Five dice, thirteen boxes, and the best total you can get",
            portuguese: "Cinco dados, treze casas e o maior total que você conseguir",
        },
        group: Group::Games,
        folder: "yatzee",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/yatzee",
            authors: "emfleak",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "between two rolls", card: MIDDLE, steps: &[RIGHT] },
        Scene { name: "after the last roll", card: LAST, steps: &[] },
        Scene { name: "what the dice are worth", card: MIDDLE, steps: &[DOWN] },
        Scene { name: "before a roll, the end of the list", card: Card::In(&[]), steps: &[DOWN, UP] },
        Scene { name: "back", card: MIDDLE, steps: &[BACK] },
        Scene { name: "the rules", card: MIDDLE, steps: &[BACK, UP, OK] },
        Scene { name: "over, with a new best", card: LAST, steps: &[OK, WAIT, OK] },
        Scene { name: "over, with the card pulled out", card: LAST, steps: &[Step::PullCard, OK, WAIT, OK, WAIT, UP] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        // With no card there is still a game. It is only said when there is something to keep.
        let game = saved::game(with.files);
        Self {
            knows_card: game.is_ok(),
            game: game.unwrap_or(None).unwrap_or(Game::NEW),
            die: 0,
            tumble: None,
            screen: Screen::Dice,
            best: saved::best(with.files).unwrap_or(0),
            has_changed: false,
            trouble: None,
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let (words, around) = (WORDS.of(language), GAME.of(language));
        match &self.screen {
            Screen::Dice => {
                let picture = |canvas: &mut Canvas<'_>| draw::draw(self, words, canvas);
                show(&View::new(self.title(words).as_str(), Content::Drawing(&picture)));
            }
            Screen::Points { selected } => self.show_points(*selected, words, show),
            Screen::Paused { selected } => self.show_list(around.paused, *selected, language, show),
            Screen::Over { selected, is_best } => {
                self.show_list(if *is_best { around.new_best } else { around.over }, *selected, language, show);
            }
            Screen::Rules(scroll) => show(&View::new(words.rules, Content::Page(Page { text: words.text, scroll }))),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        match &mut self.screen {
            Screen::Dice => self.touch_dice(touch, with),
            Screen::Points { selected } if is_ok => {
                let at = *selected;
                if at < BOXES { self.score(at, with) } else { Change::Stay }
            }
            Screen::Paused { selected } | Screen::Over { selected, .. } if is_ok => {
                let at = *selected;
                self.touch_list(at, with)
            }
            Screen::Points { selected } => {
                *selected = step(*selected, BOXES + 2, touch);
                Change::Moved
            }
            Screen::Paused { selected } | Screen::Over { selected, .. } => {
                *selected = step(*selected, count, touch);
                Change::Moved
            }
            Screen::Rules(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.tumble = None;
        match self.screen {
            Screen::Dice => {
                self.keep(with);
                self.screen = Screen::Paused { selected: 0 };
                Some(Change::Opened)
            }
            Screen::Points { .. } => {
                self.screen = Screen::Dice;
                Some(Change::Returned)
            }
            Screen::Rules(_) => {
                self.screen = self.list();
                Some(Change::Returned)
            }
            Screen::Paused { .. } | Screen::Over { .. } => None,
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.tumble.as_ref().map(|tumble| tumble.next)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if let Some(tumble) = &mut self.tumble {
            tumble.faces = tumble.faces.map(|_| face(with.random));
            tumble.next = with.now.wrapping_add(TUMBLE);
            tumble.left -= 1;
            if tumble.left == 0 {
                self.tumble = None;
            }
        }
        Change::Progress
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.tumble = None;
        self.keep(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const MIDDLE: Card = Card::In(&[
    (
        "game.txt",
        "Filetype: Oxiflipper Yatzee Game\nVersion: 1\nDice: 5 2 5 5 1\nKept: true false true true false\nRolls: 1\n\
         Boxes: 3 6 -1 -1 -1 18 -1 -1 25 -1 -1 -1 50\nExtra: 1\n",
    ),
    ("best.txt", "Filetype: Oxiflipper Yatzee Best\nVersion: 1\nPoints: 241\n"),
]);
const LAST: Card = Card::In(&[
    (
        "game.txt",
        "Filetype: Oxiflipper Yatzee Game\nVersion: 1\nDice: 2 3 4 5 6\nKept: false true true true true\nRolls: 3\n\
         Boxes: 3 6 12 12 15 18 22 0 25 30 -1 21 50\nExtra: 0\n",
    ),
    ("best.txt", "Filetype: Oxiflipper Yatzee Best\nVersion: 1\nPoints: 241\n"),
]);
const OK: Step = Step::Press(Key::Ok);
const BACK: Step = Step::Press(Key::Back);
const UP: Step = Step::Press(Key::Up);
const DOWN: Step = Step::Press(Key::Down);
const RIGHT: Step = Step::Press(Key::Right);
const WAIT: Step = Step::Wait(2_000);
