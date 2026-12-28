// SPDX-License-Identifier: GPL-3.0-only

//! What an umpire keeps in the hand: the balls, the strikes and the outs, each on the key of its side.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod count;
mod draw;
mod icon;
mod save;
mod words;

use oxiflipper_design::{Action, Canvas, Content, Key, Line, List, Row, Touch, View, step, within};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Group, Language, License, NotSaved, Origin, Scene, Seen, Step, With,
};

use count::{Count, Counts, Ended};
use draw::draw;
use words::{WORDS, Words};

/// The card is written once the person stops, in milliseconds after the last key.
const STILL: u32 = 2_000;

pub struct UmpireIndicator {
    counts: Counts,
    /// Those that the card has.
    kept: Counts,
    seen: Seen,
    /// What the last key ended.
    ended: Option<Ended>,
    /// The list is over the count, with this row selected.
    menu: Option<usize>,
    /// When to save.
    next: Option<u32>,
    /// Why the card does not have it.
    trouble: Option<NotSaved>,
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    Clear,
    NotSaved(NotSaved),
}

impl UmpireIndicator {
    fn keep(&mut self, with: &mut With<'_>) {
        self.next = None;
        // Who took back what the card did not get has nothing to save any more.
        let is_kept = self.counts == self.kept;
        self.trouble = if is_kept { None } else { save::write(with.files, &mut self.seen, &self.counts).err() };
        if !is_kept && self.trouble.is_none() {
            self.kept = self.counts.clone();
        }
    }

    fn count(&mut self, (count, ended): (Count, Option<Ended>), with: &mut With<'_>) -> Change {
        self.counts.add(count);
        (self.ended, self.next) = (ended, Some(with.now.wrapping_add(STILL)));
        Change::Felt
    }

    fn undo(&mut self, with: &mut With<'_>) -> Change {
        if !self.counts.can_undo() {
            return Change::Stay;
        }
        self.counts.undo();
        (self.ended, self.next) = (None, Some(with.now.wrapping_add(STILL)));
        Change::Felt
    }

    /// The rows of the list.
    fn entries(&self) -> impl Iterator<Item = Entry> + use<> {
        [Entry::GoOn, Entry::Clear].into_iter().chain(self.trouble.map(Entry::NotSaved))
    }

    fn touch_menu(&mut self, at: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let count = self.entries().count();
        match self.entries().nth(within(at, count)) {
            Some(Entry::GoOn) if is_ok => {
                self.menu = None;
                Change::Returned
            }
            Some(Entry::Clear) if is_ok => {
                self.menu = None;
                if self.counts.now() != Count::ZERO {
                    self.count((Count::ZERO, None), with);
                }
                Change::Returned
            }
            Some(Entry::NotSaved(_)) if is_ok => {
                self.keep(with);
                NotSaved::tried_again(self.trouble.is_none())
            }
            _ => {
                self.menu = Some(step(at, count, touch));
                Change::Moved
            }
        }
    }

    fn note(&self, words: &Words) -> &'static str {
        match self.ended {
            Some(Ended::Walk) => words.walk,
            Some(Ended::Strikeout) => words.strikeout,
            Some(Ended::Half) => words.half,
            None => "",
        }
    }

    fn show_menu(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.entries().nth(at) {
            Some(Entry::GoOn) => show(Row::of(Action::press(words.go_on))),
            Some(Entry::Clear) => show(Row::of(Action::press(words.clear))),
            Some(Entry::NotSaved(trouble)) => show(trouble.row(language)),
            None => {}
        };
        let list = List { count: self.entries().count(), selected, row: &row, empty: None };
        show(&View::new(words.count, Content::List(list)));
    }
}

impl App for UmpireIndicator {
    const ABOUT: About = About {
        id: "umpire_indicator",
        name: Both { english: WORDS.english.name, portuguese: WORDS.portuguese.name },
        purpose: Both {
            english: "Count balls, strikes and outs in baseball",
            portuguese: "Conte bolas, strikes e outs no beisebol",
        },
        group: Group::Games,
        folder: "umpire_indicator",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/umpire_indicator",
            authors: "@RocketGod-git",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "a full count", card: FULL, steps: &[] },
        Scene { name: "a walk", card: FULL, steps: &[Step::Press(Key::Left)] },
        Scene { name: "the third out", card: FULL, steps: &[Step::Press(Key::Up)] },
        Scene { name: "the list", card: FULL, steps: &[Step::Press(Key::Back)] },
        Scene {
            name: "without a card",
            card: Card::Out,
            steps: &[Step::Press(Key::Up), Step::Press(Key::Back), Step::Press(Key::Up)],
        },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let (counts, seen) = save::open(with.files);
        let counts = counts.unwrap_or(Counts::new());
        Self { kept: counts.clone(), counts, seen, ended: None, menu: None, next: None, trouble: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        if let Some(selected) = self.menu {
            return self.show_menu(selected, language, show);
        }
        let words = WORDS.of(language);
        let count = self.counts.now();
        let Count { balls, strikes, outs } = count;
        let title = Line::from_format(format_args!(
            "{}: {balls}, {}: {strikes}, {}: {outs}",
            words.balls, words.strikes, words.outs
        ));
        let picture = |canvas: &mut Canvas<'_>| draw(count, self.counts.can_undo(), self.note(words), words, canvas);
        show(&View::new(title.as_str(), Content::Drawing(&picture)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(at) = self.menu {
            return self.touch_menu(at, touch, is_ok, with);
        }
        let now = self.counts.now();
        match touch {
            Touch::Press(Key::Left) => self.count(now.ball(), with),
            Touch::Press(Key::Up) => self.count(now.strike(), with),
            Touch::Press(Key::Right) => self.count(now.out(), with),
            Touch::Press(Key::Down) => self.undo(with),
            Touch::Press(Key::Ok) if now != now.next_batter() => self.count((now.next_batter(), None), with),
            _ => Change::Stay,
        }
    }

    /// The first one opens the list, and the next one closes the app.
    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.menu.is_none().then(|| {
            self.keep(with);
            self.menu = Some(0);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        self.next
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.keep(with);
        Change::Stay
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.keep(with);
    }
}

const FULL: Card = Card::In(&[("count.txt", "Filetype: Oxiflipper Umpire Count\nVersion: 1\nCounts: 212 222 322\n")]);
