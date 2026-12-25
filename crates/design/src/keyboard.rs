// SPDX-License-Identifier: GPL-3.0-only

//! Typing with six keys. The letters are in the order of the alphabet, seven to a row, in both ways to hold the device:
//! it takes fewer steps between letters than a wide keyboard, and there is one place to learn for each.

use crate::{
    action::{Action, ROW},
    canvas::{Area, Canvas},
    frame::Ink,
    keys::{Key, SETTLE, Touch, Turn},
    letters::{Align, LINE, Weight, started},
    line::{LONGEST, Line},
};

const ROWS: usize = 4;
const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz-.";
const DIGITS: &str = "1234567890.,-_@/:#&()'\"!?+=*";
const SYMBOLS: &str = "$%;<>[]\\^`{}|~";
const HEX: &str = "0123456789ABCDEF";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Alphabet {
    /// A name starts with a capital.
    Name,
    /// Each letter shows for a moment and then becomes a dot.
    Password,
    Hex,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Lower,
    /// Capital for one letter.
    Capital,
    Upper,
    Digits,
    Symbols,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Command {
    Save,
    Space,
    Erase,
    Case,
    Page,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Letter {
        row: usize,
        column: usize,
    },
    Command(usize),
    /// Left and Right move the cursor in what was typed.
    Field,
}

/// The words for what the keyboard does, in the person's language.
#[derive(Clone, Copy)]
pub struct Commands<'a> {
    pub save: &'a str,
    pub space: &'a str,
    pub erase: &'a str,
    /// What a held OK on `erase` takes away: "All".
    pub all: &'a str,
    /// Why there is a number after the name now: "Name in use". See [`Keyboard::offer`].
    pub taken: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Typing {
    Going,
    Saved,
    /// The person left. What was typed is still in the keyboard.
    Left,
}

#[derive(Clone)]
pub struct Keyboard {
    text: Line,
    longest: usize,
    /// How many letters it may have, from few to many, when not every number of them will do.
    lengths: &'static [usize],
    /// Where the next letter goes, counted in letters.
    cursor: usize,
    alphabet: Alphabet,
    page: Page,
    place: Place,
    /// The accents of the letter that OK was held on, and which one is selected.
    accents: Option<(&'static str, usize)>,
    /// When the last touch put a letter, which a password shows for a moment.
    new_letter: Option<u32>,
    /// The name that was typed has another thing, and this is one that is free, since then.
    offered: Option<u32>,
}

/// What a held OK gives.
enum Held<'a> {
    Letters(Line),
    Clear(&'a str),
    /// These words are in its place.
    Nothing(&'a str),
}

impl Held<'_> {
    /// In the field, in landscape.
    fn width(&self) -> i32 {
        match self {
            Held::Letters(_) => 20,
            Held::Clear(all) => Action::hold(all).width() + 4,
            Held::Nothing(words) => Weight::Regular.width(words) + 4,
        }
    }
}

impl Keyboard {
    /// `longest` is in characters, and at most [`LONGEST`].
    pub fn new(alphabet: Alphabet, longest: usize) -> Self {
        Self {
            text: Line::default(),
            longest: longest.min(LONGEST),
            lengths: &[],
            cursor: 0,
            alphabet,
            page: if alphabet == Alphabet::Name { Page::Capital } else { Page::Lower },
            place: Place::Letter { row: 0, column: 0 },
            accents: None,
            new_letter: None,
            offered: None,
        }
    }

    /// For what only has some lengths, such as the 8 or 14 digits of a card. It cannot be saved with another, and says
    /// how many the next one has.
    pub fn with_lengths(self, lengths: &'static [usize]) -> Self {
        let longest = lengths.last().map_or(self.longest, |last| (*last).min(LONGEST));
        Self { lengths, longest, ..self }
    }

    /// To change a text that is already there. The cursor is at its end. One that is longer than what is typed here keeps
    /// its length, and there is no keyboard for one that is longer than [`LONGEST`]: none of it is ever lost in silence.
    pub fn with_text(self, text: &str) -> Option<Self> {
        let mut line = Line::default();
        if text.chars().count() > LONGEST || !text.chars().all(|letter| line.push(letter)) {
            return None;
        }
        let page = if text.is_empty() { self.page } else { Page::Lower };
        let cursor = line.count();
        Some(Self { cursor, longest: self.longest.max(cursor), text: line, page, ..self })
    }

    /// When another thing has the name that was to be saved: this one from [`free_name`](crate::free_name) takes its place,
    /// and the keyboard says why until the next key. OK is still on "Save", but not for the second half of a double tap.
    pub fn offer(&mut self, name: &str, now: u32) {
        if let Some(changed) = self.clone().with_text(name) {
            *self = Self { offered: Some(now), ..changed };
        }
    }

    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    fn is_full(&self) -> bool {
        self.text.count() >= self.longest
    }

    fn can_save(&self) -> bool {
        !self.text().trim().is_empty() && (self.lengths.is_empty() || self.lengths.contains(&self.text.count()))
    }

    /// Spaces that nobody sees are not a part of a name.
    fn tidy(&mut self) {
        let mut text = Line::default();
        for (word, at) in self.text().split_whitespace().zip(0..) {
            if at > 0 {
                text.push(' ');
            }
            word.chars().for_each(|letter| _ = text.push(letter));
        }
        (self.cursor, self.text) = (text.count(), text);
    }

    /// How many letters there are, when that cannot be seen or the end is near. In the field, where the cursor is.
    fn count(&self) -> Option<Line> {
        if self.place == Place::Field && !self.text().is_empty() {
            return Some(Line::from_format(format_args!("{}/{}", self.cursor, self.text.count())));
        }
        let count = self.text.count();
        let is_name = self.alphabet == Alphabet::Name;
        let next = self.lengths.iter().find(|length| **length >= count).unwrap_or(&self.longest);
        let shows = if is_name { count + 5 >= self.longest } else { count > 0 };
        shows.then(|| Line::from_format(format_args!("{count}/{next}")))
    }

    fn columns(&self) -> usize {
        if self.alphabet == Alphabet::Hex { 4 } else { 7 }
    }

    fn letters(&self) -> &'static str {
        match (self.alphabet, self.page) {
            (Alphabet::Hex, _) => HEX,
            (_, Page::Digits) => DIGITS,
            (_, Page::Symbols) => SYMBOLS,
            _ => LETTERS,
        }
    }

    const fn commands(&self) -> &'static [Command] {
        match self.alphabet {
            Alphabet::Hex => &[Command::Erase, Command::Save],
            _ => &[Command::Space, Command::Erase, Command::Case, Command::Page, Command::Save],
        }
    }

    fn with_case(&self, letter: char) -> char {
        match self.page {
            Page::Capital | Page::Upper => capital(letter),
            _ => letter,
        }
    }

    fn selected(&self) -> Option<char> {
        let Place::Letter { row, column } = self.place else { return None };
        self.letters().chars().nth(row * self.columns() + column).map(|letter| self.with_case(letter))
    }

    /// A number has none, whatever its digits look like.
    fn accents_of(&self, letter: char) -> Option<&'static str> {
        accents_of(letter).filter(|_| self.alphabet != Alphabet::Hex)
    }

    fn put(&mut self, letter: char, now: u32) {
        if !self.is_full() && self.text.insert(self.cursor, letter) {
            self.cursor += 1;
            self.new_letter = Some(now);
            if self.page == Page::Capital {
                self.page = Page::Lower;
            }
        }
    }

    /// `is_ok` is whether the touch does what the picture says a held OK does. Only then it clears everything.
    pub fn touch(&mut self, touch: Touch, is_ok: bool, turn: Turn, now: u32) -> Typing {
        let is_new = self.offered.is_some_and(|since| now.wrapping_sub(since) < SETTLE);
        if is_new && matches!(touch, Touch::Press(Key::Ok) | Touch::Hold(Key::Ok)) {
            return Typing::Going;
        }
        // Letting go of the key that gave a capital is not another touch.
        if !matches!(touch, Touch::Release(_)) {
            (self.new_letter, self.offered) = (None, None);
        }
        if let Some((accents, selected)) = self.accents {
            self.choose_accent(accents, selected, touch, now);
            return Typing::Going;
        }
        match (touch, self.place) {
            (Touch::Press(Key::Back), _) => return Typing::Left,
            (Touch::Hold(Key::Ok), Place::Command(at)) if is_ok && self.commands().get(at) == Some(&Command::Erase) => {
                (self.text, self.cursor) = (Line::default(), 0);
                self.begin_again();
            }
            (Touch::Press(Key::Ok) | Touch::Hold(Key::Ok), Place::Command(at)) => return self.run(at, now),
            (Touch::Press(Key::Ok) | Touch::Hold(Key::Ok), Place::Field) => {
                self.place = Place::Letter { row: 0, column: 0 }
            }
            (Touch::Press(Key::Ok), Place::Letter { .. }) => {
                if let Some(letter) = self.selected() {
                    self.put(letter, now);
                }
            }
            (Touch::Hold(Key::Ok), Place::Letter { .. }) => {
                let Some(letter) = self.selected() else { return Typing::Going };
                match self.accents_of(letter) {
                    Some(accents) => self.accents = Some((accents, 0)),
                    // One without accents gives its capital, so a slow press is never lost.
                    None => self.put(capital(letter), now),
                }
            }
            (Touch::Press(key) | Touch::Repeat(key), _) => self.go(key, turn == Turn::Portrait),
            _ => {}
        }
        Typing::Going
    }

    fn choose_accent(&mut self, accents: &'static str, selected: usize, touch: Touch, now: u32) {
        let count = accents.chars().count();
        match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => {
                self.accents = Some((accents, (selected + count - 1) % count));
            }
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => {
                self.accents = Some((accents, (selected + 1) % count));
            }
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) => {
                self.accents = None;
                if let Some(letter) = accents.chars().nth(selected) {
                    self.put(self.with_case(letter), now);
                }
            }
            Touch::Press(Key::Back) => self.accents = None,
            _ => {}
        }
    }

    /// A name starts with a capital, also when it is typed again.
    fn begin_again(&mut self) {
        if self.text.count() == 0 && self.alphabet == Alphabet::Name && self.page == Page::Lower {
            self.page = Page::Capital;
        }
    }

    fn run(&mut self, at: usize, now: u32) -> Typing {
        match self.commands().get(at) {
            Some(Command::Save) => {
                if self.alphabet == Alphabet::Name {
                    self.tidy();
                }
                return Typing::Saved;
            }
            Some(Command::Space) => self.put(' ', now),
            Some(Command::Erase) => {
                if let Some(before) = self.cursor.checked_sub(1) {
                    self.text.remove(before);
                    self.cursor = before;
                    self.begin_again();
                }
            }
            Some(Command::Case) => {
                self.page = match self.page {
                    Page::Lower => Page::Capital,
                    Page::Capital => Page::Upper,
                    _ => Page::Lower,
                }
            }
            Some(Command::Page) => {
                self.page = match self.page {
                    Page::Digits => Page::Symbols,
                    Page::Symbols => Page::Lower,
                    _ => Page::Digits,
                }
            }
            _ => {}
        }
        Typing::Going
    }

    /// What was typed is over everything. The commands are beside the letters in landscape. In portrait they are under
    /// them, two to a row, and an odd one has the last row for itself. Every edge goes round to the other side, over the
    /// places with nothing in them.
    fn go(&mut self, key: Key, portrait: bool) {
        if self.place == Place::Field {
            match key {
                Key::Left => self.cursor = self.cursor.saturating_sub(1),
                Key::Right => self.cursor = (self.cursor + 1).min(self.text.count()),
                _ => {}
            }
        }
        // Every page fills its rows, and some have fewer of them.
        let (last_column, last_row) = (self.columns() - 1, self.letters().len() / self.columns() - 1);
        // Save is the last one, and is only there when there is something to save.
        let last = self.commands().len() - 1 - usize::from(!self.can_save());
        let side = |column: usize| usize::from(column > last_column / 2);
        let beside = |row: usize| Place::Command(row * last / last_row);
        let letter = |row, column| Place::Letter { row, column };
        self.place = match (self.place, key) {
            (Place::Letter { row: 0, .. }, Key::Up) => Place::Field,
            (Place::Field, Key::Down) => letter(0, 0),
            (Place::Field, Key::Up) if portrait => Place::Command(last),
            (Place::Field, Key::Up) => letter(last_row, 0),
            (Place::Letter { row, column }, Key::Down) if portrait && row == last_row => {
                Place::Command(side(column).min(last))
            }
            (Place::Letter { row, column }, Key::Up) => letter(row - 1, column),
            (Place::Letter { row, column }, Key::Down) => letter((row + 1) % (last_row + 1), column),
            (Place::Letter { row, column: 0 }, Key::Left) if !portrait => beside(row),
            (Place::Letter { row, column }, Key::Left) => letter(row, column.checked_sub(1).unwrap_or(last_column)),
            (Place::Letter { row, column }, Key::Right) if !portrait && column == last_column => beside(row),
            (Place::Letter { row, column }, Key::Right) => {
                letter(row, if column == last_column { 0 } else { column + 1 })
            }

            (Place::Command(at), Key::Up) if portrait => match at.checked_sub(2) {
                Some(above) => Place::Command(above),
                None => letter(last_row, at * last_column),
            },
            (Place::Command(at), Key::Down) if portrait => {
                if at / 2 == last / 2 {
                    letter(0, at % 2 * last_column)
                } else {
                    Place::Command((at + 2).min(last))
                }
            }
            (Place::Command(at), Key::Left | Key::Right) if portrait => Place::Command((at ^ 1).min(last)),
            (Place::Command(at), Key::Up) => at.checked_sub(1).map_or(Place::Field, Place::Command),
            (Place::Command(at), Key::Down) => Place::Command(if at == last { 0 } else { at + 1 }),
            (Place::Command(at), Key::Left) => letter(at * last_row / last.max(1), last_column),
            (Place::Command(at), Key::Right) => letter(at * last_row / last.max(1), 0),
            (place, _) => place,
        };
    }

    /// `name` is what the text is for. In portrait it is in the title.
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, name: &str, words: &Commands<'_>) {
        let mut area = canvas.area();
        let field = area.take_top(12).inset(1, 0);
        let mut hint = self.held(words.all);
        if matches!(hint, Some(Held::Clear(_))) {
            canvas.aim(self.text());
            if !canvas.offer(&Action::hold(words.all)) {
                hint = None;
            }
        }
        let hint = if self.offered.is_some() { Some(Held::Nothing(words.taken)) } else { hint };
        self.field(&mut canvas.part(field), name, hint.as_ref());

        let commands = if canvas.is_portrait() {
            let commands = area.take_bottom((self.commands().len() as i32 + 1) / 2 * ROW);
            // As wide as the field over it.
            let place = area.take_top(12).inset(1, 0);
            self.hint(&mut canvas.part(place), hint.as_ref());
            let grid = area.take_top(((area.height - 1) / ROWS as i32).min(13) * ROWS as i32);
            self.grid(&mut canvas.part(grid));
            canvas.rule(commands.y - 1);
            commands
        } else {
            let commands = area.take_right(38);
            self.grid(&mut canvas.part(area));
            for y in (area.y + 2..area.bottom()).step_by(2) {
                canvas.dot(commands.x, y, Ink::Dark);
            }
            commands
        };
        self.command_keys(&mut canvas.part(commands), words);
    }

    fn field(&self, canvas: &mut Canvas<'_>, name: &str, hint: Option<&Held<'_>>) {
        canvas.outline(canvas.area());
        let mut room = canvas.area().inset(3, 1);
        if !canvas.is_portrait() {
            let count = self
                .count()
                .filter(|_| self.offered.is_none())
                .map_or(0, |count| Weight::Regular.width(count.as_str()) + 4);
            let place = room.take_right(count + hint.map_or(0, Held::width));
            self.hint(&mut canvas.part(place), hint);
        }
        let mut line = canvas.part(room);
        if self.text().is_empty() && !line.is_portrait() {
            let place = Area::new(3, 0, room.width - 4, LINE);
            line.write_lines(name, place, Align::Left, Weight::Bold);
        }

        let now = line.moment().now;
        let shown = |at: usize, letter: char| {
            let is_new = at + 1 == self.cursor && self.new_letter.is_some_and(|then| now.wrapping_sub(then) <= 1000);
            if self.alphabet == Alphabet::Password && !is_new { '•' } else { letter }
        };
        let width_of = |(at, letter): (usize, char)| Weight::Regular.width_of(shown(at, letter)) + 1;
        let letters = || self.text().chars().enumerate();
        // The person is typing at the cursor, so it is the beginning that goes out of sight.
        let mut before = letters().take(self.cursor).map(width_of).sum::<i32>();
        let first = letters()
            .take_while(|letter| {
                let is_out = before > room.width - 2;
                if is_out {
                    before -= width_of(*letter);
                }
                is_out
            })
            .count();
        let mut x = 0;
        for (at, letter) in letters().skip(first) {
            if at == self.cursor {
                x += 2;
            }
            let width = width_of((at, letter));
            if x + width > room.width + 1 {
                break;
            }
            line.write(shown(at, letter).encode_utf8(&mut [0; 4]), x, 1, Align::Left, Weight::Regular);
            x += width;
        }
        line.fill(Area::new(before, 1, 1, 8), Ink::Dark);
        if self.place == Place::Field {
            // Arrows on both sides of the cursor would cover the letters, so the whole field is selected.
            canvas.select(canvas.area().inset(1, 1));
        }
    }

    /// What OK gives when it is held on what is selected.
    fn held<'a>(&self, all: &'a str) -> Option<Held<'a>> {
        if let Place::Command(at) = self.place {
            let clears = self.commands().get(at) == Some(&Command::Erase) && !self.text().is_empty();
            return clears.then_some(Held::Clear(all));
        }
        let letter = self.selected().filter(|_| self.accents.is_none())?;
        let mut held = Line::default();
        match self.accents_of(letter) {
            Some(accents) => _ = accents.chars().all(|accent| held.push(self.with_case(accent))),
            None if letter.is_ascii_lowercase() => _ = held.push(capital(letter)),
            None => return None,
        }
        Some(Held::Letters(held))
    }

    /// What a held OK gives and, at the right, how many letters there are.
    fn hint(&self, canvas: &mut Canvas<'_>, hint: Option<&Held<'_>>) {
        // In landscape it is in the field, which has no row to spare.
        let y = if canvas.is_portrait() { 2 } else { 1 };
        let mut room = canvas.area();
        if let Some(count) = self.count().filter(|_| self.offered.is_none()) {
            let width = Weight::Regular.width(count.as_str());
            canvas.write(count.as_str(), room.right() - 1, y, Align::Right, Weight::Regular);
            if self.is_full() && self.place != Place::Field {
                canvas.select(Area::new(room.right() - width - 2, y - 1, width + 2, LINE));
            }
            room.take_right(width + 5);
        }
        let Some(held) = hint else { return };
        match held {
            Held::Nothing(words) => {
                let place = Area { x: 1, y: y - 1, width: room.width - 1, height: LINE };
                canvas.write_lines(*words, place, Align::Left, Weight::Regular);
            }
            Held::Clear(all) => {
                Action::hold(all).draw(canvas, 1, y - 2, true);
                Action::hold(all).fill(canvas, 1, y - 2, true);
            }
            Held::Letters(letters) => {
                Action::hold("").draw(canvas, 1, y - 2, false);
                let letters = letters.as_str();
                let place = room.right() - 14;
                if !canvas.is_portrait() {
                    let first = letters.chars().next().map_or(0, char::len_utf8);
                    canvas.write(&letters[..first], 14, y, Align::Left, Weight::Regular);
                } else if Weight::Regular.width(letters) <= place {
                    canvas.write(letters, 14, y, Align::Left, Weight::Regular);
                } else {
                    canvas.write(
                        started(letters, place, Weight::Regular).as_str(),
                        14,
                        y,
                        Align::Left,
                        Weight::Regular,
                    );
                }
            }
        }
    }

    /// The letters or, while OK was held on one, only its accents.
    fn grid(&self, canvas: &mut Canvas<'_>) {
        if let Some((accents, selected)) = self.accents {
            let panel = canvas.area().center(accents.chars().count() as i32 * 11 + 6, ROW + 6);
            canvas.outline(panel);
            for (letter, at) in accents.chars().zip(0..) {
                let key = Area::new(panel.x + 3 + at * 11, panel.y + 3, 11, ROW);
                key_cap(canvas, key, self.with_case(letter), at as usize == selected);
            }
            return;
        }
        let columns = self.columns();
        let (width, height) = (canvas.width() / columns as i32, canvas.height() / ROWS as i32);
        let left = (canvas.width() - width * columns as i32) / 2;
        for (letter, at) in self.letters().chars().zip(0..) {
            let (row, column) = (at / columns, at % columns);
            let cell = Area::new(left + column as i32 * width, row as i32 * height, width, height);
            let selected = self.place == Place::Letter { row, column };
            key_cap(canvas, cell.center(width.min(11), ROW), self.with_case(letter), selected);
        }
    }

    fn command_keys(&self, canvas: &mut Canvas<'_>, words: &Commands<'_>) {
        let commands = self.commands();
        let is_beside = !canvas.is_portrait();
        let columns = if is_beside { 1 } else { 2 };
        let height = if is_beside { canvas.height() / commands.len().max(ROWS) as i32 } else { ROW };
        for (command, at) in commands.iter().zip(0..) {
            let label = match command {
                // Its word comes with the first letter.
                Command::Save => {
                    if self.can_save() {
                        words.save
                    } else {
                        ""
                    }
                }
                Command::Space => words.space,
                Command::Erase => words.erase,
                Command::Case => match self.page {
                    Page::Capital => "Abc",
                    Page::Upper => "ABC",
                    _ => "abc",
                },
                Command::Page => match self.page {
                    Page::Digits => "#$%",
                    Page::Symbols => "abc",
                    _ => "123",
                },
            };
            // Alone in its row, it has all of it.
            let width = if at % columns == 0 && at as usize + 1 == commands.len() { 1 } else { columns };
            let width = canvas.width() / width;
            let key = Area::new(at % columns * width, at / columns * height, width, height);
            canvas.write(label, key.x + width / 2, key.y + height / 2 - 3, Align::Center, Weight::Regular);
            if self.place == Place::Command(at as usize) {
                // The rows are a dot short in landscape, and the next one starts with a dot of air.
                canvas.select(Area { height: height.max(ROW), ..key });
            }
        }
    }
}

fn key_cap(canvas: &mut Canvas<'_>, area: Area, letter: char, selected: bool) {
    let mut text = Line::default();
    text.push(letter);
    let x = area.x + (area.width - Weight::Regular.width(text.as_str())) / 2;
    canvas.write(text.as_str(), x, area.y + 2, Align::Left, Weight::Regular);
    if selected {
        canvas.select(area);
    }
}

/// The letters here and their accents all have the capital in the same place, 32 codes before.
fn capital(letter: char) -> char {
    match letter {
        'a'..='z' | 'à'..='ü' => char::from_u32(u32::from(letter) - 32).unwrap_or(letter),
        _ => letter,
    }
}

/// The commonest first.
const fn accents_of(letter: char) -> Option<&'static str> {
    Some(match letter.to_ascii_lowercase() {
        'a' => "ãáâàä",
        'c' => "ç",
        'e' => "éêèë",
        'i' => "íîìï",
        'n' => "ñ",
        'o' => "õóôòö",
        'u' => "úüùû",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Content, Frame, Moment, View};

    fn type_keys(keyboard: &mut Keyboard, keys: &str, turn: Turn) -> Typing {
        keys.chars().fold(Typing::Going, |_, key| {
            let touch = match key {
                'u' => Touch::Press(Key::Up),
                'd' => Touch::Press(Key::Down),
                'l' => Touch::Press(Key::Left),
                'r' => Touch::Press(Key::Right),
                'O' => Touch::Hold(Key::Ok),
                'b' => Touch::Press(Key::Back),
                _ => Touch::Press(Key::Ok),
            };
            keyboard.touch(touch, true, turn, 0)
        })
    }

    #[test]
    fn a_capital_in_a_password_shows_for_a_moment_as_any_letter_does() {
        let draw = |keyboard: &Keyboard, now| {
            let mut frame = Frame::new();
            let words = Commands { save: "Save", space: "Space", erase: "Delete", all: "All", taken: "Name in use" };
            let content = Content::Keyboard { keyboard, words };
            let moment = Moment { now, ..Moment::default() };
            View::new("Password", content).draw(&mut Canvas::new(&mut frame, Turn::Landscape, moment));
            frame
        };
        let mut keyboard = Keyboard::new(Alphabet::Password, 63);
        keyboard.touch(Touch::Press(Key::Right), false, Turn::Landscape, 0);
        keyboard.touch(Touch::Hold(Key::Ok), true, Turn::Landscape, 500);
        let before = draw(&keyboard, 510);
        keyboard.touch(Touch::Release(Key::Ok), false, Turn::Landscape, 520);
        assert!(keyboard.text() == "B" && draw(&keyboard, 530) == before && draw(&keyboard, 1600) != before);
    }

    #[test]
    fn a_name_with_an_accent_is_typed_and_saved_in_both_ways_to_hold_it() {
        // P, o, r, t, then a held for its accents, o, and Save.
        let landscape = "ddrolorrrorrouulllllOoddolddo";
        let portrait = "ddrolorrrorrouurrOoddouuuuo";
        for (turn, keys) in [(Turn::Landscape, landscape), (Turn::Portrait, portrait)] {
            let mut keyboard = Keyboard::new(Alphabet::Name, 30);
            let end = type_keys(&mut keyboard, keys, turn);
            assert_eq!((keyboard.text(), end), ("Portão", Typing::Saved), "{turn:?}");
        }
    }

    #[test]
    fn every_letter_it_offers_can_be_drawn() {
        let letters = [LETTERS, DIGITS, SYMBOLS, HEX].into_iter().flat_map(str::chars);
        for letter in letters.flat_map(|letter| accents_of(letter).unwrap_or_default().chars().chain([letter])) {
            assert!(Weight::Regular.has(letter) && Weight::Regular.has(capital(letter)), "{letter}");
        }
    }

    #[test]
    fn a_slow_ok_in_a_number_gives_the_digit() {
        for at in 0..HEX.len() {
            let mut keyboard = Keyboard::new(Alphabet::Hex, 14);
            keyboard.place = Place::Letter { row: at / 4, column: at % 4 };
            type_keys(&mut keyboard, "O", Turn::Landscape);
            assert_eq!(keyboard.text(), &HEX[at..=at]);
        }
    }

    #[test]
    fn a_long_text_is_kept_whole_or_not_taken() {
        let name = "remote_of_the_gate_at_home_old_201.sub";
        let keyboard = Keyboard::new(Alphabet::Name, 30).with_text(name).expect("there is room for it");
        assert_eq!(keyboard.text(), name);
        assert!(Keyboard::new(Alphabet::Name, 30).with_text(&LETTERS.repeat(3)).is_none());
    }

    #[test]
    fn a_name_is_saved_without_spaces_that_nobody_sees() {
        let mut keyboard = Keyboard::new(Alphabet::Name, 30).with_text("  My  gate ").expect("it is short");
        keyboard.place = Place::Command(4);
        assert_eq!(type_keys(&mut keyboard, ".", Turn::Landscape), Typing::Saved);
        assert_eq!(keyboard.text(), "My gate");
    }

    #[test]
    fn a_letter_is_changed_in_the_middle_of_a_text() {
        let mut keyboard = Keyboard::new(Alphabet::Name, 30).with_text("Portáo 2").expect("it is short");
        // Up to the text, and over "2", the space and "o".
        type_keys(&mut keyboard, "ulll", Turn::Landscape);
        keyboard.place = Place::Command(1);
        type_keys(&mut keyboard, ".", Turn::Landscape);
        assert_eq!(keyboard.text(), "Porto 2");
        keyboard.place = Place::Letter { row: 0, column: 0 };
        type_keys(&mut keyboard, "O.", Turn::Landscape);
        assert_eq!(keyboard.text(), "Portão 2");
    }

    #[test]
    fn every_place_can_be_reached_and_left_in_every_direction() {
        let kinds = [(Alphabet::Name, Page::Lower), (Alphabet::Name, Page::Symbols), (Alphabet::Hex, Page::Lower)];
        for ((alphabet, page), text) in kinds.into_iter().flat_map(|kind| [(kind, ""), (kind, "1")]) {
            for portrait in [false, true] {
                let mut keyboard = Keyboard::new(alphabet, 30).with_text(text).expect("it is short");
                keyboard.page = page;
                let letters = keyboard.letters().len();
                let index = |place: Place, columns: usize| match place {
                    Place::Letter { row, column } => row * columns + column,
                    Place::Command(at) => letters + at,
                    Place::Field => 39,
                };
                let places = letters + keyboard.commands().len() - usize::from(text.is_empty()) + 1;
                let mut seen = [false; 40];
                let mut pending = [Place::Command(0); 160];
                let mut left = 1;
                while left > 0 {
                    left -= 1;
                    let place = pending[left];
                    if core::mem::replace(&mut seen[index(place, keyboard.columns())], true) {
                        continue;
                    }
                    for key in [Key::Up, Key::Down, Key::Left, Key::Right] {
                        keyboard.place = place;
                        keyboard.go(key, portrait);
                        pending[left] = keyboard.place;
                        left += 1;
                    }
                }
                assert_eq!(seen.iter().filter(|seen| **seen).count(), places);
            }
        }
    }
}
