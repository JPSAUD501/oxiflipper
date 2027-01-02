// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    action::{Action, Aside, draw_wait},
    canvas::{Area, Canvas},
    frame::{Fit, Ink},
    keys::Key,
    letters::{Align, LINE, Weight, count_lines, extent},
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
    is_bare: bool,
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
        Self { words, does: SideDoes::Sends, is_bare: false }
    }

    /// It sends again and again while the key is down: an arrow that goes through a menu.
    pub const fn repeated(words: &'a str) -> Self {
        Self { words, does: SideDoes::Repeats, is_bare: false }
    }

    /// It acts for as long as the key is down, and two of them act together: the pointer of a computer, or a key that
    /// the computer itself repeats. The screen gets a [`Touch::Hold`](crate::Touch::Hold) and a
    /// [`Touch::Release`](crate::Touch::Release).
    pub const fn held(words: &'a str) -> Self {
        Self { words, does: SideDoes::Holds, is_bare: false }
    }

    /// It only brings up other keys, and sends nothing.
    pub const fn shows(words: &'a str) -> Self {
        Self { words, does: SideDoes::Shows, is_bare: false }
    }

    /// The arrow says all of it: Up is the up of the remote. The word is only for whoever reads the screen another way.
    /// When all of them are like this they are around the center, and that is large.
    pub const fn bare(self) -> Self {
        Self { is_bare: true, ..self }
    }

    pub const fn words(self) -> &'a str {
        self.words
    }

    pub const fn does(self) -> SideDoes {
        self.does
    }

    pub const fn is_bare(self) -> bool {
        self.is_bare
    }

    const fn shown(self) -> &'a str {
        if self.is_bare { "" } else { self.words }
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

/// Around the words of a pressed key, on each side.
const EDGE: i32 = 3;
const ARROWS: [Key; 4] = [Key::Up, Key::Down, Key::Left, Key::Right];

impl<'a> Pad<'a> {
    /// What a key does. More and less of something both have its name.
    fn side(&self, key: Key) -> Option<Side<'a>> {
        let axis = if matches!(key, Key::Up | Key::Down) { self.vertical } else { self.horizontal };
        match axis {
            Axis::Adjust(name) => Some(Side::repeated(name)),
            Axis::Pair(one, other) => {
                if matches!(key, Key::Up | Key::Left) {
                    one
                } else {
                    other
                }
            }
        }
    }

    /// The word of a key as it is written. More and less of something have a sign after the name, or on a line of its
    /// own. It is put together in `line` for each use, because the words of all four keys would take 1 KB of the stack.
    #[inline(never)]
    fn words<'w>(&self, key: Key, is_apart: bool, line: &'w mut Line) -> &'w str
    where
        'a: 'w,
    {
        // More is up, and more is right.
        let parts = match (key, if matches!(key, Key::Up | Key::Down) { self.vertical } else { self.horizontal }) {
            (_, Axis::Pair(..)) => return self.side(key).map_or("", Side::shown),
            (Key::Up | Key::Right, Axis::Adjust(name)) if is_apart => ["+\n", name],
            (Key::Up | Key::Right, Axis::Adjust(name)) => [name, " +"],
            (_, Axis::Adjust(name)) => [name, if is_apart { "\n−" } else { " −" }],
        };
        *line = Line::joined(&parts);
        line.as_str()
    }

    /// Whether no key has a word of its own.
    fn is_bare(&self) -> bool {
        let mut has_one = false;
        for side in ARROWS.iter().filter_map(|key| self.side(*key)) {
            if !side.is_bare {
                return false;
            }
            has_one = true;
        }
        has_one
    }

    #[inline(never)]
    fn draw_arrow(&self, canvas: &mut Canvas<'_>, key: Key, x: i32, y: i32, line: &mut Line) {
        let Some(side) = self.side(key) else { return };
        let words = if side.is_bare { side.words } else { self.words(key, false, line) };
        canvas.draw_arrow(key, x, y, side.sends(words).as_ref());
        if side.is_bare && self.pressed == Some(key) {
            canvas.select(match key {
                Key::Up | Key::Down => Area::new(x - 3, y - 2, 11, 7),
                _ => Area::new(x - 2, y - 3, 7, 11),
            });
        }
    }

    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, now: Option<&str>) {
        let (width, height, portrait) = (canvas.width(), canvas.height(), canvas.is_portrait());
        let (x, y) = (width / 2, height / 2);
        let (is_bare, line) = (self.is_bare(), &mut Line::default());
        let (words, weight, least, tall_button) = match now {
            Some(now) => (now, Weight::Bold, 0, LINE + 1),
            None if is_bare => (self.center.label, Weight::Bold, 33, 21),
            None => (self.center.label, Weight::Regular, 15, 15),
        };
        let button = canvas.area().center((weight.width(words) + 9).max(least), tall_button);
        for side in ARROWS.iter().filter_map(|key| self.side(*key)) {
            canvas.need_words(side.words);
        }
        let (top, bottom) = if is_bare { (button.y - 8, button.bottom() + 5) } else { (1, height - 4) };
        self.draw_arrow(canvas, Key::Up, x - 2, top, line);
        self.draw_arrow(canvas, Key::Down, x - 2, bottom, line);

        // More and less of something, by its name.
        let name = if let Axis::Adjust(name) = self.horizontal { Some(name) } else { None };
        // How much there is for words beside the center, in landscape. With a name over its arrow, both are in the
        // middle.
        let beside = button.x - 9 - 2 * EDGE;
        let wide = |name| Weight::Regular.width_or_more(name) + Weight::Regular.width(" +") + 1;
        let over = name.filter(|name| !portrait && wide(name) > beside);
        let side_y = if over.is_some() { y + LINE / 2 } else { y };
        // Long words in portrait have their own rows, one over the center and one under it, and the arrows go there
        // with them.
        let beside_arrow = width - 9 - EDGE;
        let [left, right] = [Key::Left, Key::Right].map(|key| self.side(key).map_or("", Side::shown));
        let has_rows = portrait
            && name.is_none()
            && Weight::Regular.width_or_more(left) + Weight::Regular.width_or_more(right) + 10 > width;
        let rows = if has_rows { [left, right].map(|words| tall(words, beside_arrow)) } else { [0; 2] };
        let (left_y, right_y) = if has_rows { (y - 10 - rows[0] / 2, y + 10 + rows[1] / 2) } else { (side_y, side_y) };
        let (left_x, right_x) = if is_bare { (button.x - 8, button.right() + 5) } else { (2, width - 5) };
        self.draw_arrow(canvas, Key::Left, left_x, left_y - 2, line);
        self.draw_arrow(canvas, Key::Right, right_x, right_y - 2, line);

        let across = canvas.area().inset(EDGE, 0);
        // A sign that has to be on a line of its own is beside its arrow.
        let is_apart = matches!(self.vertical, Axis::Adjust(_))
            && Weight::Regular.width(self.words(Key::Up, false, line)) > across.width;
        for key in [Key::Up, Key::Down] {
            let words = self.words(key, is_apart, line);
            let tall = tall(words, across.width);
            let y = if key == Key::Up { 5 } else { height - 5 - tall };
            self.lines(canvas, key, words, Area { y, height: tall, ..across }, Align::Center);
        }

        // Under the arrows when the center is wide, and then the name goes between them if it fits.
        let sign = Weight::Regular.width("+");
        let is_wide = button.x - EDGE < across.x + EDGE + 1 + sign + EDGE;
        for (key, align) in [(Key::Left, Align::Left), (Key::Right, Align::Right)] {
            let is_left = key == Key::Left;
            let word = if is_left { left } else { right };
            if has_rows {
                let place = if is_left {
                    Area::new(9, y - 10 - rows[0], beside_arrow, rows[0])
                } else {
                    Area::new(EDGE, y + 10, beside_arrow, rows[1])
                };
                self.lines(canvas, key, word, place, align);
                continue;
            }
            // There is no room beside the center in portrait, so the signs go beside the arrows and the name under all
            // of it, and two words go under their arrows.
            let place = if !portrait {
                Area::new(if is_left { 9 } else { width - 9 - beside }, side_y - y, beside, height)
            } else if name.is_some() {
                Area { y: if is_wide { y + 10 } else { y - 5 }, height: LINE, ..across.inset(EDGE + 1, 0) }
            } else {
                Area { y: y + 10, height: LINE, ..across.inset(1, 0) }
            };
            // A sign alone on a second line says nothing, so it goes beside the arrow and the name over it.
            let words = if name.is_some() && portrait || over.is_some() {
                if is_left { "−" } else { "+" }
            } else {
                self.words(key, false, line)
            };
            let tall_words = tall(words, place.width);
            let middle = Area { y: place.y + (place.height - tall_words) / 2, height: tall_words, ..place };
            self.lines(canvas, key, words, middle, align);
            if let Some(name) = over {
                // It starts over the arrow, to stay away from the words in the middle.
                let (x, width) = (if is_left { 2 } else { place.x }, place.width + 7);
                let height = tall(name, width);
                let place = Area { x, y: side_y - LINE / 2 - height, width, height };
                canvas.write_lines(name, place, align, Weight::Regular);
            }
        }
        if let Some(name) = name.filter(|_| portrait) {
            let is_between =
                Weight::Regular.width_or_more(name) <= across.width - 2 * (EDGE + 1) - 2 * (sign + 2 * EDGE);
            let under = if is_wide && !is_between { LINE + 1 } else { 0 };
            let place = Area { y: y + 10 + under, height: tall(name, across.width), ..across };
            canvas.write_lines(name, place, Align::Center, Weight::Regular);
        }
        if let Some(now) = now {
            canvas.write(now, x, button.y + 2, Align::Center, Weight::Bold);
            if self.pressed == Some(Key::Ok) {
                canvas.select(button);
            }
        } else {
            self.draw_center(canvas, button, weight);
        }
    }

    /// Last, because everything else decides whether OK may send. Until it may, how much of the name went by is there.
    fn draw_center(&self, canvas: &mut Canvas<'_>, button: Area, weight: Weight) {
        canvas.outline(button);
        let (x, y) = (canvas.width() / 2, button.y + (button.height - 5) / 2);
        canvas.write(self.center.label, x, y, Align::Center, weight);
        // It has no mark to say so.
        if self.center.is_held() || self.center.commits {
            canvas.worsen(Fit::Broken);
        }
        if canvas.offer(&self.center, false) {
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
        let (count, widest) = extent(held.label, WIDTH - mark, Weight::Regular);
        let area = canvas.area();
        let place =
            Area::new(area.right() - 2 - mark - widest, area.bottom() - count * LINE, mark + widest, count * LINE);
        // Nothing may be under it: a word of Down, or of Right.
        let is_free = !(place.y..place.bottom()).any(|y| (place.x - 2..place.right()).any(|x| canvas.is_dark(x, y)));
        if count > 2 || !is_free {
            canvas.worsen(Fit::Broken);
        }
        if canvas.offer(held, true) {
            let words = Area { x: place.x + mark, width: widest, ..place };
            canvas.write_lines(held.label, words, Align::Left, Weight::Regular);
            held.draw(canvas, place.x, place.y - 2, false);
            let place = Area { x: place.x - 2, width: place.width + 4, ..place };
            let full = canvas.filled(place.width, canvas.frame.moment.ok_down_for);
            canvas.fill_to(place, full);
        } else {
            draw_wait(canvas, Area { height: 7, ..place });
        }
    }

    /// The words of a key in a place that is as tall as their lines.
    fn lines(&self, canvas: &mut Canvas<'_>, key: Key, words: &str, area: Area, align: Align) {
        if words.is_empty() {
            return;
        }
        canvas.write_lines(words, area, align, Weight::Regular);
        if self.pressed == Some(key) {
            let (_, widest) = extent(words, area.width, Weight::Regular);
            let left = match align {
                Align::Left => area.x,
                Align::Center => area.x + (area.width - widest) / 2,
                Align::Right => area.right() - widest,
            };
            canvas.select(Area::new(left - EDGE, area.y - 1, widest + 2 * EDGE, area.height + 1));
        }
    }
}
