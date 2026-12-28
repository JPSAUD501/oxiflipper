// SPDX-License-Identifier: GPL-3.0-only

//! Counts, one press at a time. It is also the least that an app has to be, to begin another one from.

#![no_std]
#![forbid(unsafe_code)]

mod icon;

use oxiflipper_design::{Action, Area, Canvas, Content, Detail, Ink, Key, LINE, Line, List, Row, Touch, View};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Group, Language, Mark, Origin, Scene, Step, With, draw_foot, draw_mark,
};
use oxiflipper_timepiece::segments;

struct Words {
    title: &'static str,
    zero: &'static str,
    options: &'static str,
    vibrate: &'static str,
    change: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words { title: "Counter", zero: "Back to 0", options: "Options", vibrate: "Vibrate", change: "Change" },
    portuguese: Words { title: "Contador", zero: "Zerar", options: "Opções", vibrate: "Vibrar", change: "Mudar" },
};

/// As far as Momentum's app counts.
const MOST: i32 = 99_999;
/// With the sign it takes as much room.
const LEAST: i32 = -9999;
/// Beside the digits, with the air between them.
const SIGN: i32 = 11;
const ARROW: i32 = 5;

pub struct Counter {
    count: i32,
    vibrates: bool,
    /// The options are there, and not the number.
    has_options: bool,
    /// At its end the number stays the same, and this still shows.
    pressed: Option<Key>,
}

impl Counter {
    /// The number as large as it fits, between the arrows that change it, or over them where that leaves it more room.
    fn draw(&self, words: &Words, canvas: &mut Canvas<'_>) {
        let options = (Mark::Down, words.options);
        let foot = [options, (Mark::Hold, words.zero)];
        let top = draw_foot(canvas, if self.count == 0 { &foot[..1] } else { &foot });
        let mut place = Area { height: top, ..canvas.area() }.inset(2, 4);
        let sides = if canvas.is_portrait() {
            place.take_bottom(LINE)
        } else {
            let sides = place.center(place.width, LINE);
            place = place.inset(ARROW + 4, 0);
            sides
        };
        let y = sides.y + 1;
        for (key, mark, x) in
            [(Key::Left, Mark::Left, sides.x + 1), (Key::Right, Mark::Right, sides.right() - ARROW + 1)]
        {
            draw_mark(canvas, mark, x, y);
            if self.pressed == Some(key) {
                canvas.select(Area::new(x - 1, y, ARROW, 7));
            }
        }

        if self.count < 0 {
            place.take_left(SIGN);
        }
        let digits = Line::from_format(format_args!("{}", self.count.unsigned_abs()));
        // Many of them are narrow, and tall ones would be hard to read.
        let height = (place.width / digits.count() as i32 * 9 / 4).min(place.height);
        let digits = segments::write(canvas, digits.as_str(), place.center(place.width, height));
        if self.count < 0 {
            canvas.fill(Area::new(digits.x - SIGN, digits.y + height / 2 - 1, SIGN - 4, 3), Ink::Dark);
        }
    }

    fn step(&mut self, key: Key) -> Change {
        let before = self.count;
        let step = if key == Key::Left { -1 } else { 1 };
        (self.count, self.pressed) = ((self.count + step).clamp(LEAST, MOST), Some(key));
        if self.vibrates && self.count > before { Change::Felt } else { Change::Moved }
    }
}

impl App for Counter {
    const ABOUT: About = About {
        id: "counter",
        name: Both { english: "Counter", portuguese: "Contador" },
        purpose: Both { english: "Counts one more with each press", portuguese: "Conta mais um a cada toque" },
        group: Group::Tools,
        folder: "counter",
        old_folder: None,
        origin: Origin::Behavior { source: "https://github.com/Krulknul/dolphin-counter", authors: "Krulknul" },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene {
            name: "with a count",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Right),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Left),
            ],
        },
        Scene { name: "with more digits", card: Card::Out, steps: &[Step::Press(Key::Ok); 28] },
        Scene { name: "under zero", card: Card::Out, steps: &[Step::Press(Key::Left)] },
        Scene { name: "options", card: Card::Out, steps: &[Step::Press(Key::Down), Step::Press(Key::Ok)] },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { count: 0, vibrates: false, has_options: false, pressed: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        if self.has_options {
            let row = |_, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new(words.vibrate, Action::press(words.change)).detail(Detail::Switch(self.vibrates)));
            };
            let list = List { count: 1, selected: 0, row: &row, empty: None };
            return show(&View::new(words.options, Content::List(list)));
        }
        // An agent reads the number here.
        let title = Line::from_format(format_args!("{} {}", words.title, self.count));
        show(&View::new(title.as_str(), Content::Drawing(&|canvas| self.draw(words, canvas))));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _with: &mut With<'_>) -> Change {
        if self.has_options {
            if !is_ok && !matches!(touch, Touch::Press(Key::Left | Key::Right)) {
                return Change::Stay;
            }
            self.vibrates = !self.vibrates;
            return Change::Moved;
        }
        match touch {
            Touch::Hold(Key::Ok) => (self.count, self.pressed) = (0, None),
            // One press is one, however long it takes.
            Touch::Press(Key::Left) => return self.step(Key::Left),
            Touch::Press(Key::Right | Key::Up | Key::Ok) => return self.step(Key::Right),
            Touch::Press(Key::Down) => {
                (self.has_options, self.pressed) = (true, None);
                return Change::Opened;
            }
            _ => return Change::Stay,
        }
        Change::Moved
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        core::mem::take(&mut self.has_options).then_some(Change::Returned)
    }
}
