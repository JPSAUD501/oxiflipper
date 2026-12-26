// SPDX-License-Identifier: GPL-3.0-only

use crate::{
    action::{Action, Aside, draw_wait, filled},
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
    does: Does,
    is_bare: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Does {
    Sends,
    Repeats,
    Holds,
    Shows,
}

impl<'a> Side<'a> {
    /// It sends once, however long the key is down: Power, which would turn the thing on and off again.
    pub const fn once(words: &'a str) -> Self {
        Self { words, does: Does::Sends, is_bare: false }
    }

    /// It sends again and again while the key is down: an arrow that goes through a menu.
    pub const fn repeated(words: &'a str) -> Self {
        Self { words, does: Does::Repeats, is_bare: false }
    }

    /// It acts for as long as the key is down, and two of them act together: the pointer of a computer, or a key that
    /// the computer itself repeats. The screen gets a [`Touch::Hold`](crate::Touch::Hold) and a
    /// [`Touch::Release`](crate::Touch::Release).
    pub const fn held(words: &'a str) -> Self {
        Self { words, does: Does::Holds, is_bare: false }
    }

    /// It only brings up other keys, and sends nothing.
    pub const fn shows(words: &'a str) -> Self {
        Self { words, does: Does::Shows, is_bare: false }
    }

    /// The arrow says all of it: Up is the up of the remote. The word is only for whoever reads the screen another way.
    /// When all of them are like this they are around the center, and that is large.
    pub const fn bare(self) -> Self {
        Self { is_bare: true, ..self }
    }

    pub const fn words(&self) -> &'a str {
        self.words
    }

    const fn shown(&self) -> &'a str {
        if self.is_bare { "" } else { self.words }
    }

    /// Whether the key sends, and does not only bring up other keys.
    pub const fn is_command(&self) -> bool {
        !matches!(self.does, Does::Shows)
    }

    const fn sends(self, words: &str) -> Option<Aside<'_>> {
        match self.does {
            Does::Shows => None,
            Does::Holds => Some(Aside { action: Action::at_once(words).sends(), is_for_value: false, repeats: false }),
            does => Some(Aside::sends(words, matches!(does, Does::Repeats))),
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
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        let (width, height) = (canvas.width(), canvas.height());
        let (x, y) = (width / 2, height / 2);
        let is_bare = self.is_bare();
        let button = match is_bare {
            true => canvas.area().center((Weight::Bold.width(self.center.label) + 9).max(33), 21),
            false => canvas.area().center((Weight::Regular.width(self.center.label) + 9).max(15), 15),
        };

        for name in [self.vertical, self.horizontal].into_iter().flat_map(Axis::names).flatten() {
            canvas.need_words(name);
        }
        let (words, aside) = (self.vertical.words(true), self.horizontal.words(false));
        let arrow = |canvas: &mut Canvas<'_>, key, x, y, words: &Line| {
            let words = words.as_str();
            let side = match (key, self.vertical, self.horizontal) {
                (Key::Up | Key::Down, Axis::Adjust(_), _) | (Key::Left | Key::Right, _, Axis::Adjust(_)) => {
                    Some(Side::repeated(words))
                }
                (Key::Up, Axis::Pair(side, _), _) | (Key::Down, Axis::Pair(_, side), _) => side,
                (Key::Left, _, Axis::Pair(side, _)) | (_, _, Axis::Pair(_, side)) => side,
                _ => None,
            };
            if let Some(side) = side {
                canvas.draw_arrow(key, x, y, side.sends(if side.is_bare { side.words } else { words }));
                if side.is_bare && self.pressed == Some(key) {
                    canvas.select(match key {
                        Key::Up | Key::Down => Area::new(x - 3, y - 2, 11, 7),
                        _ => Area::new(x - 2, y - 3, 7, 11),
                    });
                }
            }
        };
        let (top, bottom) = if is_bare { (button.y - 8, button.bottom() + 5) } else { (1, height - 4) };
        arrow(canvas, Key::Up, x - 2, top, &words.0);
        arrow(canvas, Key::Down, x - 2, bottom, &words.1);

        // How much there is for words beside the center, in landscape. With a name over its arrow, both are in the
        // middle.
        let beside = button.x - 9 - 2 * EDGE;
        let is_stacked = !canvas.is_portrait()
            && matches!(self.horizontal, Axis::Adjust(name) if Weight::Regular.width(name) + Weight::Regular.width(" +") + 1 > beside);
        let side_y = if is_stacked { y + LINE / 2 } else { y };
        // Long words in portrait have their own rows, one over the center and one under it, and the arrows go there
        // with them.
        let beside_arrow = width - 9 - EDGE;
        let (left_y, right_y) = match self.horizontal {
            Axis::Pair(..) if canvas.is_portrait() && !fits_under(aside.0.as_str(), aside.1.as_str(), width) => {
                (y - 10 - tall(aside.0.as_str(), beside_arrow) / 2, y + 10 + tall(aside.1.as_str(), beside_arrow) / 2)
            }
            _ => (side_y, side_y),
        };
        let (left_x, right_x) = if is_bare { (button.x - 8, button.right() + 5) } else { (2, width - 5) };
        arrow(canvas, Key::Left, left_x, left_y - 2, &aside.0);
        arrow(canvas, Key::Right, right_x, right_y - 2, &aside.1);

        let across = canvas.area().inset(EDGE, 0);
        let (up, down) = match (self.vertical, words) {
            // A sign that has to be on a line of its own is beside its arrow.
            (Axis::Adjust(name), (up, _)) if Weight::Regular.width(up.as_str()) > across.width => {
                (Line::from_format(format_args!("+\n{name}")), Line::from_format(format_args!("{name}\n−")))
            }
            (_, words) => words,
        };
        let over = Area { y: 5, height: tall(up.as_str(), across.width), ..across };
        self.label(canvas, Key::Up, up.as_str(), over, Align::Center);
        let tall_down = tall(down.as_str(), across.width);
        let under = Area { y: height - 5 - tall_down, height: tall_down, ..across };
        self.label(canvas, Key::Down, down.as_str(), under, Align::Center);

        match (self.horizontal, canvas.is_portrait()) {
            // There is no room beside the center, so the signs go beside the arrows and the name under all of it.
            (Axis::Adjust(name), true) => {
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
            (Axis::Pair(..), true) if fits_under(aside.0.as_str(), aside.1.as_str(), width) => {
                let place = Area { y: y + 10, height: LINE, ..across.inset(1, 0) };
                self.label(canvas, Key::Left, aside.0.as_str(), place, Align::Left);
                self.label(canvas, Key::Right, aside.1.as_str(), place, Align::Right);
            }
            (Axis::Pair(..), true) => {
                let (left, right) = (aside.0.as_str(), aside.1.as_str());
                let place = |x, y, words| Area::new(x, y, beside_arrow, tall(words, beside_arrow));
                let over = place(9, y - 10 - tall(left, beside_arrow), left);
                self.label(canvas, Key::Left, left, over, Align::Left);
                self.label(canvas, Key::Right, right, place(EDGE, y + 10, right), Align::Right);
            }
            (axis, false) => {
                let (left, right) = aside;
                let left_place = Area { x: 9, y: side_y - y, width: beside, height };
                let right_place = Area { x: width - 9 - left_place.width, ..left_place };
                let sides =
                    [(Key::Left, left, left_place, Align::Left), (Key::Right, right, right_place, Align::Right)];
                for (key, words, place, align) in sides {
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
                        _ => self.label(canvas, key, words.as_str(), place, align),
                    }
                }
            }
        }
        self.draw_center(canvas, button);
    }

    /// Last, because everything else decides whether OK may send. Until it may, how much of the name went by is there.
    fn draw_center(&self, canvas: &mut Canvas<'_>, button: Area) {
        canvas.outline(button);
        let (x, y) = (canvas.width() / 2, button.y + (button.height - 5) / 2);
        let weight = if self.is_bare() { Weight::Bold } else { Weight::Regular };
        canvas.write(self.center.label, x, y, Align::Center, weight);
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
            if held.is_filling(canvas) {
                let width = filled(place.width + 4, canvas.moment().ok_down_for);
                canvas.select(Area { x: place.x - 2, width, ..place });
            }
        } else {
            draw_wait(canvas, Area { height: 7, ..place });
        }
    }

    /// Whether no key has a word of its own.
    fn is_bare(&self) -> bool {
        let sides = || [self.vertical, self.horizontal].into_iter().flat_map(Axis::sides).flatten();
        sides().next().is_some() && sides().all(|side| side.is_bare)
    }

    /// In the middle of the height of its place, on as many lines as it takes.
    fn label(&self, canvas: &mut Canvas<'_>, key: Key, words: &str, area: Area, align: Align) {
        if words.is_empty() {
            return;
        }
        let lines = || wrap(words, area.width, Weight::Regular);
        let widest = lines().map(|line| Weight::Regular.width(line)).max().unwrap_or(0);
        let tall = tall(words, area.width);
        let place = Area { y: area.y + (area.height - tall) / 2, height: tall, ..area };
        canvas.write_lines(words, place, align, Weight::Regular);
        if self.pressed == Some(key) {
            let left = match align {
                Align::Left => area.x,
                Align::Center => area.x + (area.width - widest) / 2,
                Align::Right => area.right() - widest,
            };
            canvas.select(Area::new(left - EDGE, place.y - 1, widest + 2 * EDGE, tall + 1));
        }
    }
}

impl<'a> Axis<'a> {
    /// What the application calls it, for the keys that do something.
    fn names(self) -> [Option<&'a str>; 2] {
        match self {
            Self::Adjust(name) => [Some(name), None],
            Self::Pair(..) => self.sides().map(|side| side.map(|side| side.words)),
        }
    }

    /// More and less always say what of.
    fn sides(self) -> [Option<Side<'a>>; 2] {
        match self {
            Self::Adjust(name) => [Some(Side::repeated(name)); 2],
            Self::Pair(one, other) => [one, other],
        }
    }

    /// For Up or Left, and for Down or Right. More is up, and more is right.
    fn words(&self, is_vertical: bool) -> (Line, Line) {
        match self {
            Self::Adjust(name) => {
                let [less, more] = ['−', '+'].map(|sign| Line::from_format(format_args!("{name} {sign}")));
                if is_vertical { (more, less) } else { (less, more) }
            }
            Self::Pair(one, other) => {
                let [one, other] = [one, other].map(|side| side.map_or("", |side| side.shown()));
                (Line::from_format(format_args!("{one}")), Line::from_format(format_args!("{other}")))
            }
        }
    }
}
