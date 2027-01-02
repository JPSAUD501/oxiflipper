// SPDX-License-Identifier: GPL-3.0-only

//! The keyboard of a computer, for six keys. Its letters are where those of [`Keyboard`](crate::Keyboard) are. That one
//! writes a text and gives it at the end. Here each OK is a key that goes down on the computer and comes up again.

use crate::{
    action::Action,
    canvas::{Area, Canvas},
    feel,
    frame::Ink,
    keyboard::{DIGITS, LETTERS, SYMBOLS, capital},
    keys::{Key, Touch, Turn},
    letters::{Align, LINE, Weight},
    line::Text,
    list::{TO_DOWN, TO_LEFT, TO_RIGHT, TO_UP},
    steps::toward,
};
use oxiflipper_stays::Stays;

const ROWS: usize = 4;
/// The letters of a page with places for all of them.
const FULL: usize = 28;
/// How many letters of other languages a layout may bring.
const EXTRA: usize = FULL - SYMBOLS.len();

/// A key of the computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Cap {
    /// What is typed, whichever keys of the layout give it.
    Sign(char),
    Space,
    Erase,
    Enter,
    Escape,
    Tab,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    /// From 1 to 12.
    Function(u8),
    /// A key of the number pad, by its sign: a digit or one of `/ * - + .`.
    Pad(char),
    PadEnter,
    NumLock,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Modifier {
    Shift,
    Control,
    Alt,
    /// Cmd on one computer and Win on another.
    Command,
}

impl Modifier {
    pub const ALL: [Self; 4] = [Self::Shift, Self::Control, Self::Alt, Self::Command];
}

/// The ones that go with a key.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
pub struct Modifiers([Latch; 4]);

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug, Stays)]
enum Latch {
    #[default]
    Up,
    /// For the next key alone.
    Once,
    /// Until OK is pressed on it again. It is down on the computer.
    Kept,
}

impl Modifiers {
    pub fn has(self, modifier: Modifier) -> bool {
        self.0[modifier as usize] != Latch::Up
    }

    pub fn is_kept(self, modifier: Modifier) -> bool {
        self.0[modifier as usize] == Latch::Kept
    }
}

/// What the computer has to be told after a touch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Does {
    Nothing,
    /// The key goes down, with these.
    Down(Cap, Modifiers),
    /// It comes up, and with it the modifiers that were only for it.
    Up(Cap),
    /// The modifier goes down by itself, so that Alt stays down from one Tab to the next.
    Keeps(Modifier),
    LetsGo(Modifier),
    /// The person left. Everything that is down comes up.
    Leaves,
}

/// The words that are not the same in every language or on every computer.
#[derive(Clone, Copy)]
pub struct TypewriterWords<'a> {
    pub space: &'a str,
    pub erase: &'a str,
    pub enter: &'a str,
    /// "Cmd" or "Win".
    pub command: &'a str,
}

/// A [`Typewriter`] as a screen shows it. Only one area has it, so it brings what draws it, and the firmware does not
/// keep that for everyone as it does for the other kinds of [`Content`](crate::Content).
#[derive(Clone, Copy)]
pub struct TypewriterFace<'a> {
    typewriter: &'a Typewriter,
    words: TypewriterWords<'a>,
    draw: fn(&Typewriter, &mut Canvas<'_>, &TypewriterWords<'_>),
    act: fn(&Typewriter, &TypewriterWords<'_>, Give<'_>),
}

type Give<'g> = &'g mut dyn FnMut(Action<'_>);

impl<'a> TypewriterFace<'a> {
    pub fn new(typewriter: &'a Typewriter, words: TypewriterWords<'a>) -> Self {
        Self { typewriter, words, draw: Typewriter::draw, act: Typewriter::act }
    }

    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>) {
        (self.draw)(self.typewriter, canvas, &self.words);
    }

    /// Gives what OK does.
    pub fn act(&self, give: Give<'_>) {
        (self.act)(self.typewriter, &self.words, give);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
enum Page {
    Letters,
    Digits,
    Symbols,
    Named,
    Functions,
    /// The number pad, which has no other page and nothing beside it.
    Pad,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Cap(Cap),
    Modifier(Modifier),
    /// The next page.
    Next,
}

#[derive(Clone, Stays)]
pub struct Typewriter {
    page: Page,
    /// Counted over the caps of the page and then the ones beside them.
    at: usize,
    modifiers: Modifiers,
    /// The one that is down.
    down: Option<Cap>,
    /// The letters that the layout has beside ours.
    extra: Text<{ 4 * EXTRA }>,
    /// The signs that it does not have, a bit for each by its code.
    missing: [u32; 4],
    has_num_lock: bool,
}

/// The arrows are where they are on the keyboard of a computer, and what goes farther that way is beside them.
const NAMED: [Option<Cap>; 12] = [
    Some(Cap::Escape),
    Some(Cap::Tab),
    Some(Cap::Delete),
    Some(Cap::Home),
    Some(Cap::Up),
    Some(Cap::PageUp),
    Some(Cap::Left),
    Some(Cap::Down),
    Some(Cap::Right),
    Some(Cap::End),
    None,
    Some(Cap::PageDown),
];

/// The number pad, each with its column, its row, and how many of them it takes.
const PAD: [(Cap, Area); 18] = {
    const fn one(cap: Cap, x: i32, y: i32) -> (Cap, Area) {
        (cap, Area::new(x, y, 1, 1))
    }
    [
        one(Cap::NumLock, 0, 0),
        one(Cap::Pad('/'), 1, 0),
        one(Cap::Pad('*'), 2, 0),
        one(Cap::Pad('-'), 3, 0),
        one(Cap::Pad('7'), 0, 1),
        one(Cap::Pad('8'), 1, 1),
        one(Cap::Pad('9'), 2, 1),
        one(Cap::Pad('+'), 3, 1),
        one(Cap::Pad('4'), 0, 2),
        one(Cap::Pad('5'), 1, 2),
        one(Cap::Pad('6'), 2, 2),
        one(Cap::Erase, 3, 2),
        one(Cap::Pad('1'), 0, 3),
        one(Cap::Pad('2'), 1, 3),
        one(Cap::Pad('3'), 2, 3),
        (Cap::PadEnter, Area::new(3, 3, 1, 2)),
        (Cap::Pad('0'), Area::new(0, 4, 2, 1)),
        one(Cap::Pad('.'), 2, 4),
    ]
};
/// In portrait the two with words have a row of their own, under the others.
fn pad_cell(at: usize, portrait: bool) -> Area {
    let (cap, cell) = PAD[at];
    match cap {
        Cap::Pad('+') if portrait => Area::new(3, 1, 1, 3),
        Cap::Pad('.') if portrait => Area::new(2, 4, 2, 1),
        Cap::Erase if portrait => Area::new(0, 5, 2, 1),
        Cap::PadEnter if portrait => Area::new(2, 5, 2, 1),
        _ => cell,
    }
}

/// The one in the middle, where a finger finds the others from.
const FIVE: usize = 9;

/// Two columns of four, in both ways to hold the device.
const BESIDE: [Place; 8] = [
    Place::Cap(Cap::Space),
    Place::Modifier(Modifier::Shift),
    Place::Cap(Cap::Erase),
    Place::Modifier(Modifier::Control),
    Place::Cap(Cap::Enter),
    Place::Modifier(Modifier::Alt),
    Place::Next,
    Place::Modifier(Modifier::Command),
];

impl Typewriter {
    /// `extra` is the letters that the layout of the computer has beside a to z, such as "ç", and `has` is whether it
    /// has a sign. One that nobody could type is not there.
    pub fn new(extra: &str, has: impl Fn(char) -> bool) -> Self {
        Self::with_layout(extra, &has)
    }

    fn with_layout(extra: &str, has: &dyn Fn(char) -> bool) -> Self {
        let mut typewriter = Self::of(Page::Letters, 0);
        for signs in [LETTERS, DIGITS, SYMBOLS] {
            for sign in signs.bytes().filter(|sign| !has(char::from(*sign))) {
                typewriter.missing[usize::from(sign / 32 % 4)] |= 1 << (sign % 32);
            }
        }
        extra.chars().take(EXTRA).for_each(|letter| _ = typewriter.extra.push(letter));
        // A layout of another alphabet may have none of ours, and then it begins beside them.
        typewriter.at = (0..typewriter.count()).find(|at| typewriter.place_at(*at).is_some()).unwrap_or(0);
        typewriter
    }

    /// Only the number pad.
    pub fn numbers() -> Self {
        Self::of(Page::Pad, FIVE)
    }

    fn of(page: Page, at: usize) -> Self {
        Self {
            page,
            at,
            modifiers: Modifiers::default(),
            down: None,
            extra: Text::default(),
            missing: [0; 4],
            has_num_lock: false,
        }
    }

    /// The computer says whether its Num Lock is on.
    pub const fn set_num_lock(&mut self, is_on: bool) {
        self.has_num_lock = is_on;
    }

    pub const fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    const fn is_pad(&self) -> bool {
        matches!(self.page, Page::Pad)
    }

    /// Of the page, and how many places they have.
    const fn columns(&self) -> (usize, usize) {
        match self.page {
            Page::Letters | Page::Digits | Page::Symbols => (7, FULL),
            Page::Named => (3, NAMED.len()),
            Page::Functions => (4, 12),
            Page::Pad => (4, PAD.len()),
        }
    }

    fn sign_at(&self, at: usize) -> Option<char> {
        let extra = self.extra.count();
        // One or two letters more have a place after "z", because "-" and "." are with the digits too. More of them
        // stay together, with the signs.
        let (signs, ours) = match self.page {
            Page::Letters => (LETTERS, if matches!(extra, 1 | 2) { 26 } else { FULL }),
            Page::Digits => (DIGITS, FULL),
            Page::Symbols => (SYMBOLS, if extra > 2 { SYMBOLS.len() } else { FULL }),
            _ => return None,
        };
        let sign = if at >= ours {
            self.extra.letter(at - ours)?
        } else {
            let sign = *signs.as_bytes().get(at)?;
            if self.missing[usize::from(sign / 32 % 4)] >> (sign % 32) & 1 != 0 {
                return None;
            }
            sign.into()
        };
        Some(if self.modifiers.has(Modifier::Shift) { capital(sign) } else { sign })
    }

    fn place_at(&self, at: usize) -> Option<Place> {
        let (_, count) = self.columns();
        if let Some(beside) = at.checked_sub(count) {
            return BESIDE.get(beside).copied().filter(|_| !self.is_pad());
        }
        let cap = match self.page {
            Page::Letters | Page::Digits | Page::Symbols => self.sign_at(at).map(Cap::Sign),
            Page::Named => NAMED.get(at).copied().flatten(),
            Page::Functions => Some(Cap::Function(at as u8 + 1)),
            Page::Pad => PAD.get(at).map(|(cap, _)| *cap),
        };
        cap.map(Place::Cap)
    }

    fn count(&self) -> usize {
        self.columns().1 + if self.is_pad() { 0 } else { BESIDE.len() }
    }

    fn selected(&self) -> Option<Place> {
        self.place_at(self.at)
    }

    /// Where a place is, in columns and rows. In portrait each of the two columns beside the page is under a half of
    /// it.
    fn cell(&self, at: usize, portrait: bool) -> Option<Area> {
        self.place_at(at)?;
        let (columns, count) = self.columns();
        let Some(beside) = at.checked_sub(count) else {
            let (x, y) = ((at % columns) as i32, (at / columns) as i32);
            return Some(if self.is_pad() { pad_cell(at, portrait) } else { Area::new(x, y, 1, 1) });
        };
        let (columns, half, row) = (columns as i32, (columns as i32 + 1) / 2, (beside / 2) as i32);
        Some(match (portrait, beside % 2) {
            (false, side) => Area::new(columns + side as i32, row, 1, 1),
            (true, 0) => Area::new(0, ROWS as i32 + row, half, 1),
            (true, _) => Area::new(half, ROWS as i32 + row, columns - half, 1),
        })
    }

    /// `is_ok` is whether the touch does what the picture says OK does.
    pub fn touch(&mut self, touch: Touch, is_ok: bool, turn: Turn) -> Does {
        match touch {
            Touch::Press(Key::Back) => return Does::Leaves,
            Touch::Release(Key::Ok) => {
                let Some(cap) = self.down.take() else { return Does::Nothing };
                for latch in self.modifiers.0.iter_mut().filter(|latch| **latch == Latch::Once) {
                    *latch = Latch::Up;
                }
                return Does::Up(cap);
            }
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) if is_ok => match self.selected() {
                Some(Place::Cap(cap)) if touch == Touch::Hold(Key::Ok) => {
                    self.down = Some(cap);
                    return Does::Down(cap, self.modifiers);
                }
                Some(Place::Modifier(modifier)) => return self.latch(modifier),
                Some(Place::Next) => self.turn_page(),
                _ => {}
            },
            // The finger is on a key of the computer, and the picture stays where it is.
            Touch::Press(key) | Touch::Repeat(key) if self.down.is_none() && key != Key::Ok => {
                let portrait = turn == Turn::Portrait;
                let (_, count) = self.columns();
                // Up and Down stay on the page, or beside it, where the two are not one over the other.
                let stays = !portrait && matches!(key, Key::Up | Key::Down);
                let is_on_page = self.at < count;
                let place = |at| self.cell(at, portrait).filter(|_| !stays || (at < count) == is_on_page);
                self.at = toward(self.count(), &place, self.at, key, matches!(touch, Touch::Press(_)));
            }
            _ => {}
        }
        Does::Nothing
    }

    fn latch(&mut self, modifier: Modifier) -> Does {
        let latch = &mut self.modifiers.0[modifier as usize];
        let (after, does) = match latch {
            Latch::Up => (Latch::Once, Does::Nothing),
            Latch::Once => (Latch::Kept, Does::Keeps(modifier)),
            Latch::Kept => (Latch::Up, Does::LetsGo(modifier)),
        };
        *latch = after;
        does
    }

    /// OK stays on what turns the pages.
    fn turn_page(&mut self) {
        let beside = self.at - self.columns().1;
        self.page = self.next_page();
        self.at = self.columns().1 + beside;
    }

    const fn next_page(&self) -> Page {
        match self.page {
            Page::Letters => Page::Digits,
            Page::Digits => Page::Symbols,
            Page::Symbols => Page::Named,
            Page::Named => Page::Functions,
            Page::Functions | Page::Pad => Page::Letters,
        }
    }

    /// Gives what OK does.
    fn act(&self, words: &TypewriterWords<'_>, give: Give<'_>) {
        let Some(place) = self.selected() else { return };
        let mut sign = Text::EMPTY;
        let told = self.words(place, words, &mut sign);
        give(match place {
            Place::Cap(_) => Action::at_once(told).sends(),
            Place::Modifier(_) => Action::press(told).sends(),
            Place::Next => Action::press(told),
        });
    }

    /// What is on a key. `sign` is for the ones that are put together.
    fn words<'w>(&self, place: Place, words: &TypewriterWords<'w>, sign: &'w mut Text<4>) -> &'w str {
        let cap = match place {
            Place::Cap(cap) => cap,
            Place::Modifier(Modifier::Shift) => return "Shift",
            Place::Modifier(Modifier::Control) => return "Ctrl",
            Place::Modifier(Modifier::Alt) => return "Alt",
            Place::Modifier(Modifier::Command) => return words.command,
            Place::Next => {
                return match self.next_page() {
                    Page::Letters | Page::Pad => "abc",
                    Page::Digits => "123",
                    Page::Symbols => "#$%",
                    Page::Named => "Esc",
                    Page::Functions => "F1",
                };
            }
        };
        match cap {
            Cap::Pad('-') => "−",
            Cap::Sign(letter) | Cap::Pad(letter) => {
                sign.push(letter);
                sign.as_str()
            }
            Cap::Function(number) => {
                sign.push('F');
                sign.put_decimal(number.into());
                sign.as_str()
            }
            Cap::Space => words.space,
            Cap::Erase => words.erase,
            Cap::Enter | Cap::PadEnter => words.enter,
            Cap::Escape => "Esc",
            Cap::Tab => "Tab",
            Cap::Delete => "Del",
            Cap::Home => "Home",
            Cap::End => "End",
            Cap::PageUp => "PgUp",
            Cap::PageDown => "PgDn",
            Cap::NumLock => "Num",
            Cap::Up => "Up",
            Cap::Down => "Down",
            Cap::Left => "Left",
            Cap::Right => "Right",
        }
    }

    /// Where a place is drawn.
    fn key(&self, at: usize, room: Area, portrait: bool) -> Option<Area> {
        let cell = self.cell(at, portrait)?;
        let (columns, count) = self.columns();
        if self.is_pad() {
            // In landscape the words are all in the last column. In portrait there is one in the first.
            let (first, last, rows) = if portrait { (19, 15, 6) } else { (28, 44, 5) };
            let wide = (room.width - first - last) / 2;
            let edge = |column: i32| match column {
                0 => room.x,
                4 => room.right(),
                _ => room.x + first + (column - 1) * wide,
            };
            let (x, tall) = (edge(cell.x), room.height / rows);
            return Some(Area::new(x, room.y + cell.y * tall, edge(cell.right()) - x, cell.height * tall));
        }
        // The first of the two columns has the longer words.
        let first = if portrait { room.width * 9 / 16 } else { 35 };
        let beside = if portrait { room.width } else { first + 25 };
        let tall = room.height / if portrait { 2 * ROWS } else { ROWS } as i32;
        Some(if at < count {
            let page = if portrait { room.width } else { room.width - beside - 1 };
            let wide = page / columns as i32;
            Area::new(room.x + (page - wide * columns as i32) / 2 + cell.x * wide, room.y + cell.y * tall, wide, tall)
        } else {
            let is_first = (at - count).is_multiple_of(2);
            let x = room.right() - beside + if is_first { 0 } else { first };
            let width = if is_first { first } else { beside - first };
            Area::new(x, room.y + cell.y * tall, width, tall)
        })
    }

    fn draw(&self, canvas: &mut Canvas<'_>, words: &TypewriterWords<'_>) {
        let (room, portrait) = (canvas.area(), canvas.is_portrait());
        let (_, count) = self.columns();
        canvas.frame.said.is_answered = true;
        canvas.frame.said.feel.at = Some(feel::Place { at: self.at, of: 0 });
        self.draw_keys(canvas, room, words);
        // Its ring goes from key to key. Letters under it are still whole when it passes.
        if let Some((rest, now)) = canvas.cursor().filter(|(rest, now)| rest != now) {
            let (x, y) = (rest.x.min(now.x), rest.y.min(now.y));
            let both = Area::new(x, y, rest.right().max(now.right()) - x, rest.bottom().max(now.bottom()) - y);
            canvas.again(both, |canvas| {
                self.draw_keys(canvas, room, words);
                canvas.outline(now);
            });
        }
        if let Some(line) = self.key(count, room, portrait).filter(|_| !self.is_pad()) {
            if portrait {
                canvas.rule(line.y - 1);
            } else {
                (line.y + 1..room.bottom()).step_by(2).for_each(|y| canvas.dot(line.x - 1, y, Ink::Dark));
            }
        }
        self.act(words, &mut |action| _ = canvas.offer(&action, false));
    }

    #[inline(never)]
    fn draw_keys(&self, canvas: &mut Canvas<'_>, room: Area, words: &TypewriterWords<'_>) {
        for at in 0..self.count() {
            if let (Some(place), Some(key)) = (self.place_at(at), self.key(at, room, canvas.is_portrait())) {
                self.draw_key(canvas, place, key, at == self.at, words);
            }
        }
    }

    /// A line around it is where OK is. It is black while it is down on the computer, or will be with the next key.
    fn draw_key(
        &self,
        canvas: &mut Canvas<'_>,
        place: Place,
        key: Area,
        is_selected: bool,
        words: &TypewriterWords<'_>,
    ) {
        let arrow = match place {
            Place::Cap(Cap::Up) => Some(&TO_UP),
            Place::Cap(Cap::Down) => Some(&TO_DOWN),
            Place::Cap(Cap::Left) => Some(&TO_LEFT),
            Place::Cap(Cap::Right) => Some(&TO_RIGHT),
            _ => None,
        };
        // The capitals and what is under them are not in the middle of a line of text.
        let top = key.y + (key.height - 7) / 2;
        let mut sign = Text::EMPTY;
        let told = self.words(place, words, &mut sign);
        let width = arrow.map_or(Weight::Regular.width_or_more(told), |arrow| arrow.width());
        let left = key.x + (key.width - width) / 2;
        if let Some(arrow) = arrow {
            canvas.draw(arrow, left, key.y + (key.height - arrow.height()) / 2);
        } else {
            canvas.write(told, left, top, Align::Left, Weight::Regular);
        }
        // Not all of the display's width, or two keys beside each other would be one.
        let is_full = key.width < 12 || width + 8 > key.width;
        let wide = if is_full { key } else { Area::new(left - 4, key.y, width + 8, key.height) };
        let ring = wide.center(wide.width, key.height.min(LINE + 3));
        let (is_down, is_kept) = match place {
            Place::Cap(Cap::NumLock) if self.down != Some(Cap::NumLock) => (self.has_num_lock, false),
            Place::Cap(cap) => (self.down == Some(cap) && is_selected, false),
            Place::Modifier(modifier) => (self.modifiers.has(modifier), self.modifiers.is_kept(modifier)),
            Place::Next => (false, false),
        };
        if is_selected && !canvas.is_again() {
            canvas.outline(ring);
            canvas.put_cursor(ring);
        }
        if is_down {
            let inside = Area::new(left, top, width, 7).inset(-2, -2);
            let (x, y) = (inside.x.max(key.x), inside.y.max(key.y));
            let inside = Area::new(x, y, inside.right().min(key.right()) - x, inside.bottom().min(key.bottom()) - y);
            canvas.select(inside);
            if is_kept {
                canvas.fill(Area::new(left, top + 7, width, 1), Ink::Flip);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PRESS: Touch = Touch::Press(Key::Ok);
    const HOLD: Touch = Touch::Hold(Key::Ok);
    const RELEASE: Touch = Touch::Release(Key::Ok);

    fn at(page: Page, place: Place) -> Typewriter {
        let typewriter = Typewriter::of(page, 0);
        let at = (0..typewriter.count()).find(|at| typewriter.place_at(*at) == Some(place)).unwrap_or(usize::MAX);
        Typewriter { at, ..typewriter }
    }

    #[test]
    fn a_modifier_goes_with_one_key_or_stays() {
        let mut keys = at(Page::Letters, Place::Modifier(Modifier::Alt));
        assert_eq!(keys.touch(PRESS, true, Turn::Landscape), Does::Nothing);
        assert_eq!(keys.touch(RELEASE, true, Turn::Landscape), Does::Nothing);
        keys.at = 0;
        let Does::Down(Cap::Sign('a'), with) = keys.touch(HOLD, true, Turn::Landscape) else { panic!("no key") };
        assert!(with.has(Modifier::Alt) && !with.has(Modifier::Shift));
        assert_eq!(keys.touch(RELEASE, true, Turn::Landscape), Does::Up(Cap::Sign('a')));
        assert!(!keys.modifiers().has(Modifier::Alt));

        let mut keys = at(Page::Letters, Place::Modifier(Modifier::Alt));
        keys.touch(PRESS, true, Turn::Landscape);
        assert_eq!(keys.touch(PRESS, true, Turn::Landscape), Does::Keeps(Modifier::Alt));
        let beside = keys.at;
        keys.at = 0;
        keys.touch(HOLD, true, Turn::Landscape);
        keys.touch(RELEASE, true, Turn::Landscape);
        assert!(keys.modifiers().is_kept(Modifier::Alt));
        keys.at = beside;
        assert_eq!(keys.touch(PRESS, true, Turn::Landscape), Does::LetsGo(Modifier::Alt));
    }

    #[test]
    fn the_arrows_get_to_every_key() {
        let pages = [Page::Letters, Page::Digits, Page::Symbols, Page::Named, Page::Functions, Page::Pad];
        for (page, turn) in pages.into_iter().flat_map(|page| [(page, Turn::Landscape), (page, Turn::Portrait)]) {
            let start = Typewriter::of(page, if page == Page::Pad { FIVE } else { 0 });
            let mut found = [false; FULL + BESIDE.len()];
            found[start.at] = true;
            for _ in 0..found.len() {
                for from in 0..start.count() {
                    for key in [Key::Up, Key::Down, Key::Left, Key::Right] {
                        let mut keys = Typewriter { at: from, ..start.clone() };
                        keys.touch(Touch::Press(key), true, turn);
                        found[keys.at] |= found[from];
                    }
                }
            }
            for (at, found) in found.into_iter().enumerate().take(start.count()) {
                assert_eq!(found, start.place_at(at).is_some(), "{page:?} {turn:?} {at}");
            }
        }
    }

    #[test]
    fn a_layout_without_our_letters_begins_where_there_is_a_key() {
        let mut keys = Typewriter::new("йцукен", |sign| !sign.is_ascii_alphabetic());
        assert!(keys.selected().is_some());
        let from = keys.at;
        keys.touch(Touch::Press(Key::Right), true, Turn::Landscape);
        assert_ne!(keys.at, from);
    }
}
