// SPDX-License-Identifier: GPL-3.0-only

//! Yatzee for one. Up rolls, Left and Right go from die to die, OK keeps one, and Down shows what the dice are worth.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod draw;
mod game;
mod icon;
mod saved;
mod words;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Key, Line, List, Page, Row, Scroll, Touch, View, step, within,
};
use oxiflipper_kit::{
    About, App, AtEnd, Both, Card, Change, GameOver, Group, Language, License, NotSaved, Origin, Random, Scene, Step,
    Trouble, With,
};
use oxiflipper_table::{GAME, Keeper};

use game::{BOXES, DICE, GOAL, Game, ROLLS};
use words::{WORDS, Words};

/// How long the dice show each face as they roll, and how often they do.
const TUMBLE: u32 = 80;
const TUMBLES: u8 = 4;

pub struct Yatzee {
    game: Game,
    keeper: Keeper<Game>,
    /// The die that OK is for.
    die: usize,
    tumble: Option<Tumble>,
    screen: Screen,
    best: u16,
    /// Why the best total is not on the card.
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
    Points {
        selected: usize,
    },
    Paused {
        selected: usize,
    },
    Over(GameOver),
    /// They come from the pause, or from the end of a game.
    Rules(Scroll, Option<GameOver>),
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    NewGame,
    Total,
    Bonus,
    Best,
    Rules,
    NotSaved(NotSaved),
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
        (self.die, self.screen) = (0, Screen::Dice);
        if self.game.is_over() {
            let before = self.best;
            self.keep_best(with);
            // The card that is in now may have more than the one from before.
            let total = self.game.total();
            let before = if self.best > total { self.best } else { before };
            self.screen = Screen::Over(GameOver::scored(total.into(), before.into()));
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
        // One that is over is not there when the app opens again.
        let game = if self.game.is_over() { &Game::NEW } else { &self.game };
        self.keeper.save(game, with.files);
    }

    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        // Once it is over, what there is beside another game.
        let rows: &[Entry] = if self.game.is_over() {
            &[Entry::Bonus, Entry::Rules]
        } else {
            &[Entry::GoOn, Entry::NewGame, Entry::Total, Entry::Best, Entry::Rules]
        };
        rows.iter().copied().chain(self.not_saved().map(Entry::NotSaved))
    }

    fn not_saved(&self) -> Option<NotSaved> {
        self.trouble.map(NotSaved::Card).or(self.keeper.not_saved())
    }

    fn new_game(&mut self, with: &mut With<'_>) -> Change {
        (self.game, self.die, self.screen) = (Game::NEW, 0, Screen::Dice);
        self.keep(with);
        Change::Opened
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

    fn touch_row(&mut self, selected: usize, with: &mut With<'_>) -> Change {
        match self.entries().nth(selected) {
            Some(Entry::GoOn) => {
                self.screen = Screen::Dice;
                Change::Returned
            }
            Some(Entry::NewGame) => self.new_game(with),
            Some(Entry::Rules) => {
                let end = if let Screen::Over(ending) = self.screen { Some(ending) } else { None };
                self.screen = Screen::Rules(Scroll::default(), end);
                Change::Opened
            }
            Some(Entry::NotSaved(_)) => {
                self.keep(with);
                NotSaved::tried_again(self.not_saved().is_none())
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
            Some(Entry::NotSaved(not_saved)) => show(not_saved.row(language)),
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
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "between two rolls", card: MIDDLE, steps: &[RIGHT] },
        Scene { name: "after the last roll", card: LAST, steps: &[] },
        Scene { name: "what the dice are worth", card: MIDDLE, steps: &[DOWN] },
        Scene { name: "before a roll, the end of the list", card: Card::In(&[]), steps: &[DOWN, UP] },
        Scene { name: "back", card: MIDDLE, steps: &[BACK] },
        Scene { name: "the rules", card: MIDDLE, steps: &[BACK, UP, OK] },
        Scene { name: "over, with a new best", card: LAST, steps: &[OK, WAIT, OK] },
        Scene { name: "over, with the card pulled out", card: LAST, steps: &[Step::PullCard, OK, WAIT, OK] },
        Scene { name: "what else there is then", card: LAST, steps: &[Step::PullCard, OK, WAIT, OK, DOWN, DOWN, DOWN] },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let (game, keeper) = Keeper::open(with.files);
        Self {
            game,
            keeper,
            die: 0,
            tumble: None,
            screen: Screen::Dice,
            best: saved::best(with.files).unwrap_or(0),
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
            Screen::Over(ending) => {
                let rows = self.entries().count();
                match ending.more(rows) {
                    Some(selected) => self.show_list(GameOver::more_title(language), selected, language, show),
                    None => ending.show("Yatzee", rows, self.not_saved(), language, show),
                }
            }
            Screen::Rules(scroll, _) => show(&View::new(words.rules, Content::Page(Page::new(words.text, scroll)))),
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
            Screen::Paused { selected } if is_ok => {
                let at = within(*selected, count);
                self.touch_row(at, with)
            }
            Screen::Over(ending) => match ending.touch(touch, is_ok, count) {
                AtEnd::NewGame => self.new_game(with),
                AtEnd::Row(at) => self.touch_row(at, with),
                AtEnd::Aside(_) => Change::Stay,
                AtEnd::Screen(change) => change,
            },
            Screen::Points { selected } => {
                *selected = step(*selected, BOXES + 2, touch);
                Change::Moved
            }
            Screen::Paused { selected } => {
                *selected = step(*selected, count, touch);
                Change::Moved
            }
            Screen::Rules(scroll, _) => {
                scroll.touch(touch);
                Change::Stay
            }
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.tumble = None;
        match &mut self.screen {
            Screen::Dice => {
                self.keep(with);
                self.screen = Screen::Paused { selected: 0 };
                Some(Change::Opened)
            }
            Screen::Points { .. } => {
                self.screen = Screen::Dice;
                Some(Change::Returned)
            }
            Screen::Rules(_, end) => {
                self.screen = end.map_or(Screen::Paused { selected: 0 }, Screen::Over);
                Some(Change::Returned)
            }
            Screen::Over(ending) => ending.back(),
            Screen::Paused { .. } => None,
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
