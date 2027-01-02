// SPDX-License-Identifier: GPL-3.0-only

//! What moves inside a piece: the black bar of a list, its rows, a switch, a number. A picture is made from how things
//! are now. To show how they got there it needs one thing more, where they were and since when, and that is a [`Trail`].
//! The shell keeps the only one and gives it to each picture for the display, so no screen and no app knows of it.
//!
//! A picture without a trail is at rest. One with a trail says the same, offers the same and ends as the same dots: each
//! piece is drawn at rest first, and then what is on its way is drawn over it, with [`Canvas::again`].

use crate::{
    Text,
    action::{ROW, filled},
    canvas::{Area, Canvas},
    curve::{fall, mix, part as part_of, settle},
    frame::Ink,
    keys::{HOLD, Key, Turn},
    line::cut,
    motion::FRAME,
    numerals::{NUMERAL_HEIGHT, Numerals, Size, numerals_width},
    theme::Face,
};
use oxiflipper_quick::code;

/// How long each thing is on its way, in milliseconds. All of them are assumed, until somebody sees them on a device.
/// What a key moves is at rest as soon as a passage would be.
///
/// The edge of the bar that goes first. The other one comes after it, so the bar stretches and pulls itself together.
const LEADS: u32 = 3 * FRAME;
const FOLLOWS: u32 = 5 * FRAME;
/// Rows, lines and what they uncover. They come to rest with the bar.
const SCROLLS: u32 = FOLLOWS;
/// The place of a row that went, or of a new one. The person did not move anything there, and has to see which it was.
const CLOSES: u32 = 7 * FRAME;
pub(crate) const SLIDES: u32 = 5 * FRAME;
/// The bar of a job. The next number of a fast one comes before this, and then it does not stop in between.
pub(crate) const RUNS: u32 = 9 * FRAME;
pub(crate) const LANDS: u32 = 4 * FRAME;
const DRAINS: u32 = 4 * FRAME;
const FLOWS: u32 = 6 * FRAME;
/// Something that goes on the same way, because its key is held or its numbers keep coming, gets to each place this long
/// after the next one is due. So it never stops in between, and always keeps up.
const BEHIND: u32 = 30;
/// For how long a key is why something changed, in milliseconds.
const RECENT: u32 = 400;

/// What can be on its way. There is one of each on a picture.
#[derive(Clone, Copy)]
pub(crate) enum Part {
    /// The edges of the bar, of the black key of a keyboard, of the tile in a launcher. There is one place where OK is.
    Left,
    Top,
    Right,
    Bottom,
    /// The place among the tabs, and its icon.
    TabStart,
    TabEnd,
    Icon,
    Scroll,
    Thumb,
    /// The lines of the selected row that come, and those of the one before it that go.
    Opens,
    Shuts,
    Gap,
    Choice,
    /// The arrow at the left of a choice, which goes with the width of its value.
    Arrow,
    Switch,
    Number,
    Percent,
    Graph,
    Dots,
    Caret,
    Flow,
    Fill,
}

/// What scrolls: the rows of a list, the lines of a text, the things of a launcher.
const OF_ROWS: u32 = 0;
const OF_TEXT: u32 = 1;
const OF_THINGS: u32 = 2;

const PARTS: usize = Part::Fill as usize + 1;

#[derive(Clone, Copy)]
struct Glide {
    /// Which one it is, when there are more: the choice of this row.
    of: u32,
    to: i32,
    /// How far it still was as it began.
    left: i32,
    since: u32,
    lasts: u16,
    /// Always at the same speed. Anything else begins fast and comes to rest.
    is_even: bool,
    is_seen: bool,
}

impl Glide {
    const fn at_rest(of: u32, to: i32) -> Self {
        Self { of, to, left: 0, since: 0, lasts: 0, is_even: true, is_seen: true }
    }

    /// How long it is on its way, unless it still waits: see [`Trail::hold`].
    fn age(&self, now: u32) -> Option<u32> {
        Some(now.wrapping_sub(self.since)).filter(|age| *age <= u32::MAX / 2)
    }

    fn is_moving(&self, now: u32) -> bool {
        self.left != 0 && self.age(now).is_none_or(|age| age < self.lasts.into())
    }

    fn place(&self, now: u32) -> i32 {
        if !self.is_moving(now) {
            return self.to;
        }
        let gone = part_of(self.age(now).unwrap_or(0), 0, self.lasts.into());
        mix(self.to - self.left, self.to, if self.is_even { gone } else { settle(gone) })
    }
}

/// A text that gives way to another one.
#[derive(Clone, Default)]
struct Turnover {
    of: u32,
    now: Text<20>,
    before: Text<20>,
}

/// How many rows of a list are known by their names, in short. No way to hold the display shows more of them.
const KNOWN: usize = 12;

/// A list as it was, also while the person was on another screen: what is deleted goes from it as they come back.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Kept {
    pub title: u32,
    pub count: usize,
    pub selected: usize,
    /// The first row in sight, and where it begins.
    pub first: usize,
    pub top: i32,
    /// What the selected row takes more than it would if it were not.
    pub more: i32,
    pub names: [u16; KNOWN],
    /// How far it is from each row to the next one.
    pub talls: [u8; KNOWN],
}

/// What became of a list since it was drawn last.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Became {
    Same,
    /// The row at this place went.
    Lost(usize),
    Got(usize),
    Another,
}

impl Kept {
    fn name(&self, at: usize) -> Option<u16> {
        let name = *self.names.get(at.checked_sub(self.first)?)?;
        (name != 0).then_some(name)
    }

    /// How tall a row is that is in sight.
    fn tall(&self, at: usize) -> i32 {
        at.checked_sub(self.first).and_then(|at| self.talls.get(at)).map_or(ROW, |tall| i32::from(*tall))
    }

    /// Goes by the names, and never guesses: a row that seems to go while another one went would be a lie.
    fn became(&self, new: &Self) -> Became {
        let (longer, shorter) = if self.count > new.count { (self, new) } else { (new, self) };
        let (from, end) = (self.first.min(new.first), self.first.max(new.first) + KNOWN);
        // How many rows from there on have another name, and the first of them, when one list is so much further.
        let others = |from: usize, by: usize| {
            let (mut count, mut first) = (0, shorter.count);
            for at in (from..end).rev() {
                if let (Some(one), Some(other)) = (longer.name(at + by), shorter.name(at))
                    && one != other
                {
                    (count, first) = (count + 1, at);
                }
            }
            (count, first)
        };
        let (count, at) = others(from, 0);
        match longer.count - shorter.count {
            // A row may say something else by now, and is still there.
            0 if count <= 1 => Became::Same,
            1 if longer.name(at).is_some() && others(at, 1).0 == 0 => {
                if self.count > new.count {
                    Became::Lost(at)
                } else {
                    Became::Got(at)
                }
            }
            _ => Became::Another,
        }
    }
}

/// Where the rows of a list are on their way, when they are not at rest.
pub(crate) struct Rows {
    /// How far down all of them still are, because the list goes up.
    down: i32,
    /// What the selected row does not have yet of its place.
    opens: i32,
    /// Which row closes, and what it still has more than a row at rest.
    shuts: (usize, i32),
    /// All rows from this one on are this much further down. Under zero, this one is new and not all there yet.
    gap: (usize, i32),
}

impl Rows {
    /// How far down a row is from its place, and how much taller it is than there.
    pub fn shift(&self, at: usize, selected: usize) -> (i32, i32) {
        let ((shuts, closing), (gap, apart)) = (self.shuts, self.gap);
        let after = |other, dots| if at > other { dots } else { 0 };
        let here = |other, dots| if at == other { dots } else { 0 };
        let down = self.down + after(selected, self.opens) + after(shuts, closing) + after(gap, apart);
        let taller = here(selected, self.opens) + here(shuts, closing);
        if apart < 0 { (down, taller + here(gap, apart)) } else { (down + here(gap, apart), taller) }
    }
}

/// Where things were on the last picture. It is only for the display. For less motion, give none to the canvas.
#[derive(Clone, Default)]
pub struct Trail {
    now: u32,
    /// What it is about: when the screen came, and how the display is held.
    screen: Option<(u32, Turn)>,
    title: u32,
    glides: [Option<Glide>; PARTS],
    /// Something goes on by itself, such as what fills while OK is held.
    is_busy: bool,
    asked: Option<(Key, u32)>,
    /// A number, and a value that Left and Right change.
    texts: [Turnover; 2],
    /// Where OK is on this picture, at rest.
    cursor: Option<Area>,
    /// The row that is drawn, to tell its value from that of another one.
    row: u32,
    reading: (usize, usize),
    /// The newest samples of a graph and its marks.
    samples: (u32, usize),
    /// The last few, the newest first.
    lists: [Kept; 4],
}

impl Trail {
    /// Begins a picture. `came` is when its screen did: nothing goes from one screen to another here.
    pub fn begin(&mut self, now: u32, came: u32, turn: Turn) {
        if self.screen != Some((came, turn)) {
            self.screen = Some((came, turn));
            self.glides = [None; PARTS];
        }
        for place in &mut self.glides {
            if let Some(glide) = place
                && !core::mem::replace(&mut glide.is_seen, false)
            {
                *place = None;
            }
        }
        (self.now, self.is_busy, self.cursor, self.row) = (now, false, None, 0);
    }

    /// The person pressed this. What changes now comes from the side of the key.
    pub const fn press(&mut self, key: Key, now: u32) {
        self.asked = Some((key, now));
    }

    /// What is on its way waits for so long, because the whole picture is on its way there. One thing moves after the
    /// other, and the person sees both. Says whether there was any.
    pub fn hold(&mut self, time: u32) -> bool {
        let now = self.now;
        let moving = self.glides.iter_mut().flatten().filter(|glide| glide.is_moving(now));
        moving.fold(false, |_, glide| {
            glide.since = now.wrapping_add(time);
            true
        })
    }

    /// Whether the next picture, [`FRAME`] from this one, is another one.
    pub fn is_moving(&self) -> bool {
        self.is_busy || self.glides.iter().flatten().any(|glide| glide.is_moving(self.now))
    }

    /// Tabs have a title each, and their own places are the same on all of them.
    pub(crate) fn name_screen(&mut self, title: u32) {
        if core::mem::replace(&mut self.title, title) != title {
            for (glide, at) in self.glides.iter_mut().zip(0..) {
                if !(Part::TabStart as usize..=Part::Icon as usize).contains(&at) {
                    *glide = None;
                }
            }
        }
    }

    /// Whether what is next comes from the end of things: from under, or from the right.
    fn goes_on(&self) -> bool {
        let is_recent = |(_, then): &(Key, u32)| self.now.wrapping_sub(*then) < RECENT;
        !matches!(self.asked.filter(is_recent), Some((Key::Up | Key::Left, _)))
    }

    /// Where it is now, on its way to this place, and at most this far from it.
    fn follow(&mut self, part: Part, of: u32, to: i32, lasts: u32, most: i32) -> i32 {
        let now = self.now;
        let glide = &mut self.glides[part as usize];
        let next = match *glide {
            Some(before) if before.of == of && before.to == to => Glide { is_seen: true, ..before },
            Some(before) if before.of == of => {
                let left = to.saturating_sub(before.place(now)).clamp(-most, most);
                let is_same_way = left.signum() == before.left.signum();
                let goes_on = before.age(now).filter(|age| is_same_way && *age < lasts + FRAME + BEHIND);
                if let Some(age) = goes_on {
                    let lasts = (age.max(FRAME) + BEHIND) as u16;
                    Glide { of, to, left, since: now, lasts, is_even: true, is_seen: true }
                } else {
                    Self::from_here(of, to, left, now, lasts)
                }
            }
            _ => Glide::at_rest(of, to),
        };
        *glide = Some(next);
        next.place(now)
    }

    /// What a key does is there on the next picture, so the first one has a step of the way behind it.
    const fn from_here(of: u32, to: i32, left: i32, now: u32, lasts: u32) -> Glide {
        Glide { of, to, left, since: now.wrapping_sub(FRAME), lasts: lasts as u16, is_even: false, is_seen: true }
    }

    fn start(&mut self, part: Part, of: u32, from: i32, to: i32, lasts: u32) -> i32 {
        let glide = Self::from_here(of, to, to - from, self.now, lasts);
        self.glides[part as usize] = Some(glide);
        glide.place(self.now)
    }

    fn forget(&mut self, parts: &[Part]) {
        parts.iter().for_each(|part| self.glides[*part as usize] = None);
    }

    fn place(&self, part: Part) -> Option<Glide> {
        self.glides[part as usize]
    }

    /// The text that gives way to this one, and how much of the way is left, from -100 to 100. Over zero the new one
    /// comes from the end of things.
    fn turn_over(&mut self, part: Part, of: u32, text: &str) -> Option<(Text<20>, i32)> {
        let step = if self.goes_on() { 100 } else { -100 };
        let before = self.place(part).filter(|glide| glide.of == of);
        let texts = &mut self.texts[usize::from(matches!(part, Part::Choice))];
        let next = Text::whole(text).unwrap_or_default();
        let to = match before {
            Some(glide) if texts.of == of && texts.now != next => {
                texts.before = core::mem::replace(&mut texts.now, next);
                glide.to + step
            }
            Some(glide) if texts.of == of => glide.to,
            _ => {
                *texts = Turnover { of, now: next, before: Text::default() };
                0
            }
        };
        let before = texts.before.clone();
        let left = to - self.follow(part, of, to, SLIDES, 100);
        (left != 0).then_some((before, left))
    }

    /// `under` says how far the first row in sight is under this one, in rows that are not selected.
    fn rows(&mut self, list: Kept, height: i32, under: &dyn Fn(usize) -> i32) -> Option<Rows> {
        let new = Kept { title: self.title, ..list };
        let known = self.lists.iter().position(|kept| kept.title == new.title && kept.count > 0);
        let old = known.map(|at| self.lists[at]);
        let last = known.unwrap_or(self.lists.len() - 1);
        for at in (0..last).rev() {
            self.lists[at + 1] = self.lists[at];
        }
        self.lists[0] = new;
        // Nobody knows how far down a list begins, because its rows are not alike. What counts is how far it went.
        let here = self.place(Part::Scroll).filter(|glide| glide.of == OF_ROWS).map(|glide| glide.to);
        let is_here = here.is_some();
        let became = old.map_or(Became::Another, |old| old.became(&new));
        let old = old.unwrap_or(new);
        let before = match became {
            Became::Same if is_here => Some(old.selected),
            // Where the selected row is by now, if it still is.
            Became::Lost(at) => (old.selected != at).then(|| old.selected - usize::from(old.selected > at)),
            Became::Got(at) if at > old.selected || new.selected == at => {
                Some(old.selected + usize::from(old.selected >= at))
            }
            // Rows that come over the one that the person is at do not move it.
            _ => {
                self.forget(&[Part::Scroll, Part::Opens, Part::Shuts, Part::Gap]);
                self.forget(&[Part::Left, Part::Top, Part::Right, Part::Bottom, Part::Thumb]);
                self.follow(Part::Scroll, OF_ROWS, 0, SCROLLS, height);
                self.follow(Part::Opens, new.selected as u32, new.more, SCROLLS, height);
                return None;
            }
        };
        let scroll = here.unwrap_or(0).wrapping_add(under(old.first)) - (new.top - old.top);
        if !is_here {
            self.start(Part::Scroll, OF_ROWS, 0, 0, SCROLLS);
            self.start(Part::Opens, old.selected as u32, old.more, old.more, SCROLLS);
        }
        match became {
            Became::Lost(at) => {
                self.start(Part::Gap, at as u32, old.tall(at), 0, CLOSES);
            }
            Became::Got(at) => {
                let tall = new.tall(at) - if at == new.selected { new.more } else { 0 };
                self.start(Part::Gap, at as u32, -tall, 0, CLOSES);
            }
            Became::Same | Became::Another => {}
        }
        if before != Some(new.selected) {
            let open = self.place(Part::Opens).map_or(0, |glide| glide.place(self.now));
            match before {
                Some(before) => _ = self.start(Part::Shuts, before as u32, open, 0, SCROLLS),
                None => self.forget(&[Part::Shuts]),
            }
            self.start(Part::Opens, new.selected as u32, 0, new.more, SCROLLS);
        }
        let opens = self.follow(Part::Opens, new.selected as u32, new.more, SCROLLS, height);
        let mut rest = |part| {
            let of = self.place(part).map_or(0, |glide| glide.of);
            (of as usize, self.follow(part, of, 0, CLOSES, height))
        };
        let (shuts, gap) = (rest(Part::Shuts), rest(Part::Gap));
        let down = scroll - self.follow(Part::Scroll, OF_ROWS, scroll, SCROLLS, height);
        let rows = Rows { down, opens: opens - new.more, shuts, gap };
        (rows.down != 0 || rows.opens != 0 || shuts.1 != 0 || gap.1 != 0).then_some(rows)
    }
}

/// A name in 16 bits, and never 0.
pub(crate) fn short_of(digest: u32) -> u16 {
    ((digest ^ digest >> 16) as u16).max(1)
}

impl Canvas<'_> {
    /// Where this is now, on its way to its place. Use it for what is only drawn: what a picture says goes by the place
    /// itself.
    pub(crate) fn glide(&mut self, part: Part, to: i32, lasts: u32) -> i32 {
        self.trail().map_or(to, |trail| trail.follow(part, 0, to, lasts, i32::from(i16::MAX)))
    }

    /// The same for the row that is drawn: see [`Self::draws_row`].
    pub(crate) fn glide_in_row(&mut self, part: Part, to: i32, lasts: u32) -> i32 {
        self.trail().map_or(to, |trail| trail.follow(part, trail.row, to, lasts, i32::from(i16::MAX)))
    }

    /// What is drawn next is the selected row, which is this one.
    pub(crate) fn draws_row(&mut self, at: usize) {
        self.trail().into_iter().for_each(|trail| trail.row = at as u32);
    }

    /// Turns over what is selected, where OK is. Once everything is drawn, [`Self::move_cursor`] takes it to where it is
    /// on its way.
    pub(crate) fn select_cursor(&mut self, area: Area) {
        if self.is_again() {
            return;
        }
        self.select(area);
        self.put_cursor(area);
    }

    pub(crate) fn put_cursor(&mut self, area: Area) {
        let place = self.placed(area);
        self.trail().into_iter().for_each(|trail| trail.cursor = Some(place));
    }

    /// Letters turn over under its edge, because it only turns dots around.
    pub(crate) fn move_cursor(&mut self) {
        let Some((rest, now)) = self.cursor() else { return };
        if rest != now {
            self.select(rest);
            self.select(now);
            self.move_focus(now);
        }
    }

    /// Where the cursor belongs, and where it is.
    pub(crate) fn cursor(&mut self) -> Option<(Area, Area)> {
        let trail = self.trail()?;
        let rest = trail.cursor?;
        let mut edges = |[first, last]: [Part; 2], start: i32, end: i32| {
            let is_forward = trail.place(first).is_none_or(|glide| glide.to <= start);
            let (one, other) = if is_forward { (FOLLOWS, LEADS) } else { (LEADS, FOLLOWS) };
            let most = i32::from(i16::MAX);
            (trail.follow(first, 0, start, one, most), trail.follow(last, 0, end, other, most))
        };
        let (left, right) = edges([Part::Left, Part::Right], rest.x, rest.right());
        let (top, bottom) = edges([Part::Top, Part::Bottom], rest.y, rest.bottom());
        let now = Area::new(left, top, (right - left).max(3), (bottom - top).max(3));
        Some((self.in_part(rest), self.in_part(now)))
    }

    /// Where the rows are, when one of them is not in its place. `under` says how far the first row in sight is under
    /// another one, over which it may be too, in rows that are not selected.
    pub(crate) fn move_rows(&mut self, list: Kept, height: i32, under: &dyn Fn(usize) -> i32) -> Option<Rows> {
        self.trail()?.rows(list, height, under)
    }

    /// How far a text still has to go up, for one whose first line in sight starts here. `down_to` says how far down a
    /// place is, if it is there.
    pub(crate) fn scroll_text(
        &mut self,
        first: (usize, usize),
        down_to: &dyn Fn((usize, usize)) -> Option<i32>,
    ) -> i32 {
        let height = self.height();
        let Some(trail) = self.trail() else { return 0 };
        let before = trail.place(Part::Scroll).filter(|glide| glide.of == OF_TEXT).map(|glide| glide.to);
        let last = core::mem::replace(&mut trail.reading, first);
        let by = match before {
            Some(_) if last != first => down_to(first).zip(down_to(last)).map(|(now, then)| now - then),
            Some(_) => Some(0),
            None => None,
        };
        if by.is_none() {
            trail.forget(&[Part::Scroll]);
        }
        let to = before.unwrap_or(0).wrapping_add(by.unwrap_or(0));
        to - trail.follow(Part::Scroll, OF_TEXT, to, SCROLLS, height)
    }

    /// How much of this width is full while a key is on its way to [`HOLD`]. On its way back it runs out again.
    pub(crate) fn filled(&mut self, width: i32, down_for: u32) -> i32 {
        let Some(trail) = self.trail() else { return filled(width, down_for) };
        if (1..HOLD).contains(&down_for) {
            trail.is_busy = true;
            let full = heavy(width, FRAME + down_for * (HOLD - FRAME) / HOLD);
            trail.glides[Part::Fill as usize] = Some(Glide::at_rest(trail.row, full));
            full
        } else if down_for > 0 {
            trail.forget(&[Part::Fill]);
            width
        } else {
            trail.follow(Part::Fill, trail.row, 0, DRAINS, width)
        }
    }

    /// Turns over as much of the area as is full. Its edge leans while it is on its way, like something heavy that is
    /// pushed at its foot.
    pub(crate) fn fill_to(&mut self, area: Area, full: i32) {
        const LEAN: i32 = 3;
        if full <= 0 {
            return;
        }
        if self.trail().is_none() || full >= area.width {
            return self.turn_over(Area { width: full, ..area });
        }
        for row in 0..area.height {
            let is_end = row == 0 || row == area.height - 1;
            let behind = (area.height - 1 - row) * LEAN / area.height.max(1);
            let width = (full - behind).max(0) - i32::from(is_end);
            self.fill(Area::new(area.x + i32::from(is_end), area.y + row, width, 1), Ink::Flip);
        }
    }

    /// Writes a number around the middle of this place, and its digits roll: each one that changed goes, and the next one
    /// comes from the side of the key.
    pub(crate) fn roll_number(&mut self, number: &Numerals<'_>, size: Size, place: Area) {
        self.part(place).write_number(number, size, place.width, 0);
        let text = number.text;
        let Some((before, left)) = self.trail().and_then(|trail| trail.turn_over(Part::Number, 0, text)) else {
            return;
        };
        let before = before.as_str();
        let (tall, wide) = (size.times() * NUMERAL_HEIGHT, |text: &str| size.times() * numerals_width(text));
        // Digit by digit when each has the place of the one before it, and else all of it about the same middle.
        let is_ours = !self.fits_in_theme([text.as_bytes(), b""], Face::Numerals, place.width / size.times());
        let is_alike = is_ours && wide(text) == wide(before) && text.len() == before.len();
        let room = place.width.max(wide(before));
        let window = Area { x: place.x + (place.width - room) / 2, width: room, height: tall, ..place };
        let step = tall + 2;
        let off = step * left / 100;
        let gone = off - step * left.signum();
        self.again(window, |canvas| {
            let mut write = |text: &str, x: i32, width: i32, off: i32| {
                let place = Area { x, y: window.y + off, width, height: tall };
                canvas.part(place).write_number(&Numerals::of(text), size, width, 0);
            };
            if !is_alike {
                write(text, window.x, room, off);
                write(before, window.x, room, gone);
                return;
            }
            let first = place.x + (place.width - wide(text)) / 2;
            let mut start = 0;
            while let Some((_, end)) = code(text.as_bytes(), start) {
                let (new, old) = (cut(text, start..end), cut(before, start..end));
                let x = first + wide(cut(text, ..end)) - wide(new);
                start = end;
                write(new, x, wide(new), if new == old { 0 } else { off });
                if new != old {
                    write(old, x, wide(new), gone);
                }
            }
        });
    }

    /// Slides the value before this one out of its window, and this one in. It is written there already. `write` does
    /// so with a text, this far to the right of its place.
    pub(crate) fn slide_choice(&mut self, text: &str, window: Area, write: &dyn Fn(&mut Canvas<'_>, &str, i32)) {
        let turned = self.trail().and_then(|trail| trail.turn_over(Part::Choice, trail.row, text));
        if let Some((before, left)) = turned {
            let step = window.width + 2;
            let off = step * left / 100;
            self.again(window, |canvas| {
                write(canvas, text, off);
                write(canvas, before.as_str(), off - step * left.signum());
            });
        }
    }

    /// How far to the right a graph still is, when a sample came or more. `since` is how many came after the last mark,
    /// out of so many.
    pub(crate) fn move_graph(&mut self, samples: &[u8], marks: Option<(usize, usize)>) -> i32 {
        const WIDE: i32 = 3;
        const MOST: usize = 4;
        const NEWEST: usize = 16;
        let Some(trail) = self.trail() else { return 0 };
        let short = |samples: &[u8]| {
            let newest = &samples[samples.len().saturating_sub(NEWEST)..];
            newest.iter().fold(samples.len().min(NEWEST) as u32, |sum, sample| {
                (sum ^ u32::from(*sample)).wrapping_mul(0x0100_0193)
            })
        };
        let new = (short(samples), marks.map_or(0, |(since, _)| since));
        let before = trail.place(Part::Graph).map(|glide| glide.to);
        let last = core::mem::replace(&mut trail.samples, new);
        let more = match marks {
            // The marks tell, also while every sample is the same.
            Some((since, every)) if every > MOST => {
                Some((since % every + every - last.1 % every) % every).filter(|more| *more <= MOST)
            }
            _ => (0..=MOST.min(samples.len())).find(|more| short(&samples[..samples.len() - more]) == last.0),
        };
        if more.is_none() {
            trail.forget(&[Part::Graph]);
        }
        let to = before.unwrap_or(0).wrapping_add(more.unwrap_or(0) as i32 * WIDE);
        to - trail.follow(Part::Graph, 0, to, SLIDES, MOST as i32 * WIDE)
    }

    /// Which place a launcher is at, on its way to this one, in 256 parts of the way from one to the next.
    pub(crate) fn flow(&mut self, selected: usize) -> i32 {
        let to = selected as i32 * 256;
        self.trail().map_or(to, |trail| trail.follow(Part::Flow, 0, to, FLOWS, 3 * 256))
    }

    pub(crate) fn is_flowing(&mut self, selected: usize) -> bool {
        self.flow(selected) != selected as i32 * 256
    }

    /// How many dots of the things are over the display, or beside it, on their way to so many.
    pub(crate) fn scroll(&mut self, to: i32, most: i32) -> i32 {
        self.trail().map_or(to, |trail| trail.follow(Part::Scroll, OF_THINGS, to, SCROLLS, most))
    }

    /// How much of the way is left for something that began so long ago, from 0 to 256.
    pub(crate) fn lands(&mut self, age: u32) -> i32 {
        match self.trail() {
            Some(trail) if age + FRAME < LANDS => {
                trail.is_busy = true;
                Trail::from_here(0, 0, -256, trail.now.wrapping_sub(age), LANDS).place(trail.now)
            }
            _ => 0,
        }
    }
}

/// Begins as something that is hard to move, and gets there at the end of the hold.
fn heavy(width: i32, down_for: u32) -> i32 {
    let time = part_of(down_for, 0, HOLD);
    // Half of it goes with the time, so that it is seen to begin at once.
    mix(0, width, (time + fall(time)) / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key that stays down comes again every 110 ms. The bar would stand still in between, or fall behind.
    #[test]
    fn a_bar_goes_on_at_one_speed_while_the_key_is_held() {
        let mut trail = Trail::default();
        let mut last = 0;
        for time in (0..1_100).step_by(FRAME as usize) {
            trail.begin(time, 0, Turn::Landscape);
            let to = time as i32 / 110 * ROW;
            let now = trail.follow(Part::Top, 0, to, LEADS, i32::from(i16::MAX));
            if time > 330 {
                assert!((ROW / 6..=ROW / 2).contains(&(now - last)), "{} dots at {time}", now - last);
                assert!(to - now < ROW * 3 / 2);
            }
            last = now;
        }
    }

    #[test]
    fn a_row_that_went_is_found_by_the_names_of_the_others() {
        let list = |names: &[u16], count| {
            let mut kept = Kept { count, ..Kept::default() };
            kept.names[..names.len()].copy_from_slice(names);
            kept
        };
        let all = list(&[1, 2, 3, 4], 4);
        assert_eq!(all.became(&list(&[1, 3, 4], 3)), Became::Lost(1));
        assert_eq!(list(&[1, 3, 4], 3).became(&all), Became::Got(1));
        assert_eq!(all.became(&list(&[1, 2, 3], 3)), Became::Lost(3));
        // One more went under another name, so nobody can tell which.
        assert_eq!(all.became(&list(&[4, 3, 1], 3)), Became::Another);
        assert_eq!(all.became(&list(&[5, 6, 7, 8], 4)), Became::Another);
    }
}
