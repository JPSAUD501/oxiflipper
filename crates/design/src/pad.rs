// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    action::{Action, Aside, draw_wait},
    canvas::{Area, Canvas},
    frame::{Fit, Ink},
    keys::Key,
    letters::{Align, LINE, Weight, count_lines, wrap},
    line::Line,
};

/// Two directions that belong together.
#[derive(Clone, Copy)]
pub enum Axis<'a> {
    /// More and less of the same thing, such as "Volume".
    Adjust(&'a str),
    /// A thing on each side: up and down, or left and right. A key without one has no arrow, and does nothing.
    Pair(Option<Side<'a>>, Option<Side<'a>>),
}

/// What one key of a [`Pad`] does. More and less of something always repeats.
#[derive(Clone, Copy)]
pub struct Side<'a> {
    words: &'a str,
    does: SideDoes,
}

/// As in [`Side::once`], [`Side::repeated`] and [`Side::shows`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SideDoes {
    Sends,
    Repeats,
    Holds,
    Shows,
}

impl<'a> Side<'a> {
    /// It sends once, however long the key is down: Power, which would turn the thing on and off again.
    pub const fn once(words: &'a str) -> Self {
        Self { words, does: SideDoes::Sends }
    }

    /// It sends again and again while the key is down: an arrow that goes through a menu.
    pub const fn repeated(words: &'a str) -> Self {
        Self { words, does: SideDoes::Repeats }
    }

    /// It acts for as long as the key is down, and two of them act together: the pointer of a computer, or a key that
    /// the computer itself repeats. The screen gets a [`Touch::Hold`](crate::Touch::Hold) and a
    /// [`Touch::Release`](crate::Touch::Release).
    pub const fn held(words: &'a str) -> Self {
        Self { words, does: SideDoes::Holds }
    }

    /// It only brings up other keys, and sends nothing.
    pub const fn shows(words: &'a str) -> Self {
        Self { words, does: SideDoes::Shows }
    }

    pub const fn words(self) -> &'a str {
        self.words
    }

    pub const fn does(self) -> SideDoes {
        self.does
    }

    /// Whether the key sends, and does not only bring up other keys.
    pub const fn is_command(self) -> bool {
        !matches!(self.does, SideDoes::Shows)
    }

    const fn sends(self, words: &str) -> Option<Aside<'_>> {
        match self.does {
            SideDoes::Shows => None,
            SideDoes::Holds => {
                Some(Aside { action: Action::at_once(words).sends(), is_for_value: false, repeats: false })
            }
            does => Some(Aside::sends(words, matches!(does, SideDoes::Repeats))),
        }
    }
}

/// The keys of a remote, each with what it sends. Nothing is selected first: a press is the action.
#[derive(Clone, Copy)]
pub struct Pad<'a> {
    pub vertical: Axis<'a>,
    pub horizontal: Axis<'a>,
    /// What OK does. It is a press, as with the other keys. What a held one does beside it is in
    /// [`View::held`](crate::View::held).
    pub center: Action<'a>,
    /// The key that was just used.
    pub pressed: Option<Key>,
}

fn tall(words: &str, width: i32) -> i32 {
    count_lines(words, width, Weight::Regular) * LINE
}

/// Whether two words have room side by side.
fn fits_under(left: &str, right: &str, width: i32) -> bool {
    Weight::Regular.width(left) + Weight::Regular.width(right) + 10 <= width
}

/// Around the words of a pressed key, on each side.
const EDGE: i32 = 3;

impl Pad<'_> {
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, now: Option<&str>) {
        let (width, height) = (canvas.width(), canvas.height());
        let (x, y) = (width / 2, height / 2);
        let button = match now {
            Some(now) => canvas.area().center(Weight::Bold.width(now) + 9, LINE + 1),
            None => canvas.area().center((Weight::Regular.width(self.center.label) + 9).max(15), 15),
        };

        for name in [self.vertical, self.horizontal].into_iter().flat_map(Axis::names).flatten() {
            canvas.need_words(name);
        }
        let arrow = |canvas: &mut Canvas<'_>, key, x, y| {
            let side = match (key, self.vertical, self.horizontal) {
                (Key::Up | Key::Down, Axis::Adjust(name), _) | (Key::Left | Key::Right, _, Axis::Adjust(name)) => {
                    Some(Side::repeated(name))
                }
                (Key::Up, Axis::Pair(side, _), _) | (Key::Down, Axis::Pair(_, side), _) => side,
                (Key::Left, _, Axis::Pair(side, _)) | (_, _, Axis::Pair(_, side)) => side,
                _ => None,
            };
            if let Some(side) = side {
                self.with_words(key, false, |words| canvas.draw_arrow(key, x, y, side.sends(words)));
            }
        };
        arrow(canvas, Key::Up, x - 2, 1);
        arrow(canvas, Key::Down, x - 2, height - 4);

        // How much there is for words beside the center, in landscape. With a name over its arrow, both are in the
        // middle.
        let beside = button.x - 9 - 2 * EDGE;
        let is_stacked = !canvas.is_portrait()
            && matches!(self.horizontal, Axis::Adjust(name) if Weight::Regular.width(name) + Weight::Regular.width(" +") + 1 > beside);
        let side_y = if is_stacked { y + LINE / 2 } else { y };
        // Long words in portrait have their own rows, one over the center and one under it, and the arrows go there
        // with them.
        let beside_arrow = width - 9 - EDGE;
        let [left, right] = self.horizontal.names().map(Option::unwrap_or_default);
        let talls = match self.horizontal {
            Axis::Pair(..) if canvas.is_portrait() && !fits_under(left, right, width) => {
                Some([left, right].map(|words| tall(words, beside_arrow)))
            }
            _ => None,
        };
        let (left_y, right_y) = talls.map_or((side_y, side_y), |[left, right]| (y - 10 - left / 2, y + 10 + right / 2));
        arrow(canvas, Key::Left, 2, left_y - 2);
        arrow(canvas, Key::Right, width - 5, right_y - 2);

        let across = canvas.area().inset(EDGE, 0);
        // A sign that has to be on a line of its own is beside its arrow.
        let is_apart = matches!(self.vertical, Axis::Adjust(_))
            && self.with_words(Key::Up, false, |words| Weight::Regular.width(words)) > across.width;
        for key in [Key::Up, Key::Down] {
            self.with_words(key, is_apart, |words| {
                let tall = tall(words, across.width);
                let y = if key == Key::Up { 5 } else { height - 5 - tall };
                self.lines(canvas, key, words, Area { y, height: tall, ..across }, Align::Center);
            });
        }

        match (self.horizontal, canvas.is_portrait(), talls) {
            // There is no room beside the center, so the signs go beside the arrows and the name under all of it.
            (Axis::Adjust(name), true, _) => {
                let sign = Weight::Regular.width("+");
                let place = across.inset(EDGE + 1, 0);
                // Under the arrows when the center is wide, and then the name goes between them if it fits.
                let is_wide = button.x - EDGE < place.x + sign + EDGE;
                let place = Area { y: if is_wide { y + 10 } else { y - 5 }, height: LINE, ..place };
                self.label(canvas, Key::Left, "−", place, Align::Left);
                self.label(canvas, Key::Right, "+", place, Align::Right);
                let is_between = Weight::Regular.width(name) <= place.width - 2 * (sign + 2 * EDGE);
                let under = if is_wide && !is_between { LINE + 1 } else { 0 };
                let place = Area { y: y + 10 + under, height: tall(name, across.width), ..across };
                canvas.write_lines(name, place, Align::Center, Weight::Regular);
            }
            // Both words go under their arrows.
            (Axis::Pair(..), true, None) => {
                let place = Area { y: y + 10, height: LINE, ..across.inset(1, 0) };
                self.label(canvas, Key::Left, left, place, Align::Left);
                self.label(canvas, Key::Right, right, place, Align::Right);
            }
            (Axis::Pair(..), true, Some([left_tall, right_tall])) => {
                let over = Area::new(9, y - 10 - left_tall, beside_arrow, left_tall);
                self.lines(canvas, Key::Left, left, over, Align::Left);
                self.lines(canvas, Key::Right, right, Area::new(EDGE, y + 10, beside_arrow, right_tall), Align::Right);
            }
            (axis, false, _) => {
                let left_place = Area { x: 9, y: side_y - y, width: beside, height };
                let right_place = Area { x: width - 9 - left_place.width, ..left_place };
                for (key, place, align) in
                    [(Key::Left, left_place, Align::Left), (Key::Right, right_place, Align::Right)]
                {
                    match axis {
                        // A sign alone on a second line says nothing, so it goes beside the arrow and the name over it.
                        Axis::Adjust(name) if is_stacked => {
                            let sign = if key == Key::Left { "−" } else { "+" };
                            self.label(canvas, key, sign, place, align);
                            // It starts over the arrow, to stay away from the words in the middle.
                            let aside = Area {
                                x: if align == Align::Left { 2 } else { place.x },
                                width: place.width + 7,
                                ..place
                            };
                            let height = tall(name, aside.width);
                            let over = Area { y: side_y - LINE / 2 - height, height, ..aside };
                            canvas.write_lines(name, over, align, Weight::Regular);
                        }
                        _ => self.with_words(key, false, |words| self.label(canvas, key, words, place, align)),
                    }
                }
            }
        }
        match now {
            Some(now) => {
                canvas.write(now, x, button.y + 2, Align::Center, Weight::Bold);
                if self.pressed == Some(Key::Ok) {
                    canvas.select(button);
                }
            }
            None => self.draw_center(canvas, button),
        }
    }

    /// Last, because everything else decides whether OK may send. Until it may, how much of the name went by is there.
    fn draw_center(&self, canvas: &mut Canvas<'_>, button: Area) {
        canvas.outline(button);
        let (x, y) = (canvas.width() / 2, button.y + 5);
        canvas.write(self.center.label, x, y, Align::Center, Weight::Regular);
        // It has no mark to say so.
        if self.center.is_held() || self.center.commits {
            canvas.worsen(Fit::Broken);
        }
        if canvas.offer(&self.center) {
            if self.pressed == Some(Key::Ok) {
                canvas.select(button);
            }
        } else {
            canvas.fill(button, Ink::Clear);
            draw_wait(canvas, button.inset(0, (button.height - 7) / 2));
        }
    }

    /// What a held OK does, in the corner at the bottom right of a display that lies down. There is no foot under a
    /// pad, because the pad needs all of the height. In portrait it is on a line of its own.
    pub(crate) fn draw_held(canvas: &mut Canvas<'_>, held: &Action<'_>) {
        const WIDTH: i32 = 48;
        let mark = held.mark_width() + 3;
        let lines = || wrap(held.label, WIDTH - mark, Weight::Regular);
        let (count, widest) =
            lines().fold((0, 0), |(count, widest), line| (count + 1, Weight::Regular.width(line).max(widest)));
        let area = canvas.area();
        let place =
            Area::new(area.right() - 2 - mark - widest, area.bottom() - count * LINE, mark + widest, count * LINE);
        // Nothing may be under it: a word of Down, or of Right.
        let is_free = !(place.y..place.bottom()).any(|y| (place.x - 2..place.right()).any(|x| canvas.is_dark(x, y)));
        if count > 2 || !is_free {
            canvas.worsen(Fit::Broken);
        }
        if canvas.offer_held(held) {
            let words = Area { x: place.x + mark, width: widest, ..place };
            canvas.write_lines(held.label, words, Align::Left, Weight::Regular);
            held.draw(canvas, place.x, place.y - 2, false);
            let place = Area { x: place.x - 2, width: place.width + 4, ..place };
            let full = canvas.filled(place.width, canvas.moment().ok_down_for);
            canvas.fill_to(place, full);
        } else {
            draw_wait(canvas, Area { height: 7, ..place });
        }
    }

    /// What a key does, as it is written: more and less of something have a sign after the name, or on a line of its own.
    /// It is put together for each use, because the words of all four keys would take 1 KB of the stack.
    #[inline(never)]
    fn with_words<T>(&self, key: Key, is_apart: bool, act: impl FnOnce(&str) -> T) -> T {
        let (axis, is_first) = match key {
            Key::Up => (self.vertical, true),
            Key::Down => (self.vertical, false),
            Key::Left => (self.horizontal, true),
            _ => (self.horizontal, false),
        };
        match axis {
            Axis::Adjust(name) => {
                // More is up, and more is right.
                let is_more = matches!(key, Key::Up | Key::Right);
                let line = match (is_more, is_apart) {
                    (true, false) => Line::from_format(format_args!("{name} +")),
                    (false, false) => Line::from_format(format_args!("{name} −")),
                    (true, true) => Line::from_format(format_args!("+\n{name}")),
                    (false, true) => Line::from_format(format_args!("{name}\n−")),
                };
                act(line.as_str())
            }
            Axis::Pair(one, other) => act(if is_first { one } else { other }.map_or("", |side| side.words)),
        }
    }

    /// In the middle of the height of its place, on as many lines as it takes.
    fn label(&self, canvas: &mut Canvas<'_>, key: Key, words: &str, area: Area, align: Align) {
        let tall = tall(words, area.width);
        self.lines(canvas, key, words, Area { y: area.y + (area.height - tall) / 2, height: tall, ..area }, align);
    }

    /// The same in a place that is as tall as its lines.
    fn lines(&self, canvas: &mut Canvas<'_>, key: Key, words: &str, area: Area, align: Align) {
        canvas.write_lines(words, area, align, Weight::Regular);
        if self.pressed == Some(key) {
            let lines = wrap(words, area.width, Weight::Regular);
            let widest = lines.map(|line| Weight::Regular.width(line)).max().unwrap_or(0);
            let left = match align {
                Align::Left => area.x,
                Align::Center => area.x + (area.width - widest) / 2,
                Align::Right => area.right() - widest,
            };
            canvas.select(Area::new(left - EDGE, area.y - 1, widest + 2 * EDGE, area.height + 1));
        }
    }
}

impl<'a> Axis<'a> {
    /// What the application calls it, for the keys that do something.
    fn names(self) -> [Option<&'a str>; 2] {
        match self {
            Self::Adjust(name) => [Some(name), None],
            Self::Pair(one, other) => [one, other].map(|side| side.map(|side| side.words)),
        }
    }
}
