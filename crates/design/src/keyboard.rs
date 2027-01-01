// SPDX-License-Identifier: GPL-3.0-only

//! Typing with six keys. The letters are in the order of the alphabet, seven to a row, in both ways to hold the device:
//! it takes fewer steps between letters than a wide keyboard, and there is one place to learn for each.

use crate::{
    action::{Action, ROW, draw_wait},
    canvas::{Area, Canvas},
    feel,
    frame::Ink,
    glide::{LANDS, Part as Moves},
    keys::{Key, Touch, Turn},
    letters::{ABOVE, Align, LINE, MORE, Name, Weight, more, number_of, started},
    line::{LONGEST, Line, Number, Text, count_letters, cut},
    theme::{Face, Room},
};
use oxiflipper_stays::Stays;

const ROWS: usize = 4;
pub(crate) const LETTERS: &str = "abcdefghijklmnopqrstuvwxyz-.";
pub(crate) const DIGITS: &str = "1234567890.,-_@/:#&()'\"!?+=*";
pub(crate) const SYMBOLS: &str = "$%;<>[]\\^`{}|~";
const HEX: &str = "0123456789ABCDEF";
/// As many letters as there is room for, each in one byte.
const MOST: usize = 4 * LONGEST;

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Alphabet {
    /// A name starts with a capital.
    Name,
    /// A text that goes into something else, where every space counts. Those that nobody would see are made visible.
    Exact,
    /// The name of a file on the card, which takes none of `< > : " / \ | ? *`.
    File,
    /// Letters and digits and nothing else, such as the name that the device gives itself.
    Plain,
    /// Each letter shows for a moment and then becomes a dot.
    Password,
    Hex,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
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

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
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
    /// Why there is a number after the name now: "Name in use". Or why the text was refused. See [`Keyboard::offer`].
    pub taken: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Typing {
    Going,
    Saved,
    /// The person left. What was typed is still in the keyboard.
    Left,
}

/// What a key of a computer does in the text, when it is not a letter.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Edit {
    /// The cursor goes by a letter, or as far as it can.
    Left,
    Right,
    Start,
    End,
    /// All of the text goes, at once.
    Clear,
    /// As OK on Save.
    Save,
}

#[derive(Clone, Stays)]
pub struct Keyboard {
    text: Line,
    longest: usize,
    /// How many letters it may have, a bit for each number of them. None is set when every number will do.
    lengths: u128,
    /// It can be saved from so many letters on.
    least: u16,
    /// Where the next letter goes, counted in letters.
    cursor: usize,
    alphabet: Alphabet,
    page: Page,
    place: Place,
    /// The letter that OK was held on, and which of its accents is selected.
    accents: Option<(char, usize)>,
    /// When the last touch put a letter, which a password shows for a moment.
    new_letter: Option<u32>,
    /// The name that was typed has another thing, and this is one that is free.
    is_offered: bool,
    /// The text cannot be saved as it is.
    is_refused: bool,
    /// Nobody typed this text, and all of it is selected: see [`Keyboard::with_suggestion`] and [`Keyboard::replaced`].
    is_suggested: bool,
}

/// What a held OK gives.
enum Held<'a> {
    Letters(Text<32>),
    Clear(Action<'a>),
    /// These words are in its place.
    Nothing(&'a str),
}

impl Held<'_> {
    /// In the field, in landscape.
    fn width(&self) -> i32 {
        match self {
            Held::Letters(_) => 20,
            Held::Clear(all) => all.width() + 4,
            Held::Nothing(words) => Weight::Regular.width(words) + 4,
        }
    }
}

impl Alphabet {
    /// A name starts with a capital, and says how many letters it has when its end is near.
    const fn is_of_names(self) -> bool {
        matches!(self, Self::Name | Self::Exact | Self::File | Self::Plain)
    }

    /// Spaces that nobody sees are not a part of a name.
    const fn is_tidied(self) -> bool {
        matches!(self, Self::Name | Self::File | Self::Plain)
    }

    /// Whether a text of this kind may have this letter in it, wherever it comes from.
    fn takes(self, letter: char) -> bool {
        match self {
            Self::Name | Self::Exact | Self::Password => true,
            Self::File => {
                !letter.is_control() && !matches!(letter, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
            }
            Self::Plain => letter.is_ascii_alphanumeric(),
            Self::Hex => matches!(letter, '0'..='9' | 'A'..='F'),
        }
    }
}

impl Keyboard {
    /// `longest` is in characters. What the device itself keeps has at most [`LONGEST`] of them, and what a script asks
    /// for may have as many as a [`Line`] has bytes.
    #[inline(never)]
    pub fn new(alphabet: Alphabet, longest: usize) -> Self {
        Self {
            text: Line::default(),
            longest: longest.min(MOST),
            lengths: 0,
            least: 1,
            cursor: 0,
            alphabet,
            page: if alphabet.is_of_names() { Page::Capital } else { Page::Lower },
            place: Place::Letter { row: 0, column: 0 },
            accents: None,
            new_letter: None,
            is_offered: false,
            is_refused: false,
            is_suggested: false,
        }
    }

    /// For what only has some lengths, such as the 8 or 14 digits of a card. It cannot be saved with another, and says
    /// how many the next one has.
    pub fn with_lengths(self, lengths: &[usize]) -> Self {
        let longest = lengths.last().map_or(self.longest, |last| (*last).min(MOST));
        let lengths = lengths.iter().filter(|length| **length < 128).fold(0, |all, length| all | 1 << length);
        Self { lengths, longest, ..self }
    }

    /// For what a person may leave out, such as the phone of a contact: it can be saved with nothing in it.
    pub fn or_nothing(self) -> Self {
        self.with_least(0)
    }

    /// For a text that has to have so many letters, or that may have none at all with 0.
    pub fn with_least(self, least: usize) -> Self {
        Self { least: least.min(self.longest) as u16, ..self }
    }

    /// The text that is there is selected as a [suggestion](Self::with_suggestion) is, and the keys begin at the letters.
    pub fn replaced(self) -> Self {
        // A new one starts as any other does.
        let page = if self.alphabet.is_of_names() { Page::Capital } else { self.page };
        Self { is_suggested: !self.text().is_empty(), page, ..self }
    }

    /// To change a text that is already there. The cursor is at its end. One that is longer than what is typed here
    /// keeps its length. There is no keyboard for one that is longer than both this keyboard and [`LONGEST`] allow, and
    /// none for one with a letter that its alphabet does not take: nothing is ever lost in silence, or saved as what it
    /// is not.
    pub fn with_text(self, text: &str) -> Option<Self> {
        let mut line = Line::default();
        let mut takes = |letter: char| {
            let letter = if self.alphabet == Alphabet::Hex { letter.to_ascii_uppercase() } else { letter };
            self.alphabet.takes(letter) && line.push(letter)
        };
        if count_letters(text) > self.longest.max(LONGEST) || !text.chars().all(&mut takes) {
            return None;
        }
        let page = if text.is_empty() { self.page } else { Page::Lower };
        let cursor = line.count();
        Some(Self { cursor, longest: self.longest.max(cursor), text: line, page, is_suggested: false, ..self })
    }

    /// With a name that the device made, to be saved as it is with one OK. All of it is selected until the person
    /// touches it: the first letter takes its place, one Erase takes it away, a space goes on after it, and whoever goes
    /// up into the text changes it. What this keyboard does not take is not suggested.
    pub fn with_suggestion(self, name: &str) -> Self {
        let Some(typed) = self.clone().with_text(name).filter(Self::can_save) else { return self };
        let page = if typed.alphabet.is_of_names() { Page::Capital } else { typed.page };
        let place = Place::Command(typed.commands().len() - 1);
        Self { page, place, is_suggested: true, ..typed }
    }

    /// With the cursor before this letter, counted from 0: a name that is changed goes on before the ending that says
    /// what kind of file it is.
    pub fn with_cursor(self, at: usize) -> Self {
        Self { cursor: at.min(self.text.count()), ..self }
    }

    /// When another thing has the name that was to be saved: this one from [`free_name`](crate::free_name) takes its
    /// place, and the keyboard says why until the next key. OK is still on "Save", so whoever runs it takes no key
    /// until there was time to see the name. For anything else that keeps a text from being saved there is
    /// [`Keyboard::refuse`].
    pub fn offer(&mut self, name: &str) {
        if let Some(changed) = self.clone().with_text(name) {
            *self = Self { is_offered: true, ..changed };
        }
    }

    /// This text cannot be saved. It stays as it was typed, and [`Commands::taken`] says why in the place of the letters
    /// until the next key, so there is room for a sentence.
    pub const fn refuse(&mut self) {
        self.is_refused = true;
    }

    pub fn text(&self) -> &str {
        self.text.as_str()
    }

    /// Whether nobody but who types it may read it.
    pub fn is_secret(&self) -> bool {
        self.alphabet == Alphabet::Password
    }

    /// Nothing of what was typed is in the memory after this. For a secret that somebody else has now.
    pub fn wipe(&mut self) {
        self.text.wipe();
        (self.cursor, self.is_suggested) = (0, false);
    }

    fn is_full(&self) -> bool {
        self.text.count() >= self.longest || self.text.room() == 0
    }

    fn may_have(&self, letters: usize) -> bool {
        self.lengths == 0 || (letters < 128 && self.lengths >> letters & 1 == 1)
    }

    /// How many letters there are when it is saved.
    fn count_saved(&self) -> usize {
        if !self.alphabet.is_tidied() {
            return self.text.count();
        }
        let words = self.text().split_whitespace();
        words.map(|word| count_letters(word) + 1).sum::<usize>().saturating_sub(1)
    }

    /// Whether there is a text that may be kept.
    pub fn can_save(&self) -> bool {
        self.count_saved() >= usize::from(self.least) && self.may_have(self.text.count())
    }

    /// As it is saved: see [`Alphabet::is_tidied`].
    fn tidied(&self) -> Self {
        let mut text = Line::default();
        for (word, at) in self.text().split_whitespace().zip(0..) {
            if at > 0 {
                text.push(' ');
            }
            word.chars().for_each(|letter| _ = text.push(letter));
        }
        Self { cursor: text.count(), text, ..self.clone() }
    }

    /// What tells a name with letters that are not here from another one.
    fn number(&self) -> Option<Number> {
        let is_known = |letter: char| letter == ' ' || oxiflipper_quick::kind(letter.into()) == 0;
        let is_told = matches!(self.alphabet, Alphabet::Name | Alphabet::Exact | Alphabet::File)
            && !self.text().chars().all(is_known);
        is_told.then(|| Number::from_format(format_args!("#{:04X}", number_of(self.text()))))
    }

    /// What tells it from another name on Save, or how many letters there are, when that cannot be seen or the end is
    /// near. In the field, where the cursor is.
    fn count(&self) -> Option<Number> {
        if self.place == Place::Field && !self.text().is_empty() {
            return Some(Number::from_format(format_args!("{}/{}", self.cursor, self.text.count())));
        }
        let count = self.text.count();
        let is_name = self.alphabet.is_of_names();
        // A name from elsewhere may have letters that are not here, and look like another one.
        if let Some(number) = self.number().filter(|_| self.is_on(Command::Save)) {
            return Some(number);
        }
        // What is missing until it can be saved. An empty field has the name in this place.
        if (1..self.least.into()).contains(&count) {
            return Some(Number::from_format(format_args!("{count}/{}", self.least)));
        }
        let next =
            (count..self.longest).find(|length| self.lengths != 0 && self.may_have(*length)).unwrap_or(self.longest);
        let shows = if is_name { count + 5 >= self.longest } else { count > 0 };
        shows.then(|| Number::from_format(format_args!("{count}/{next}")))
    }

    /// Beside the words that say why the name is another one, only what tells it apart has a place. In portrait that is
    /// in the field.
    fn count_beside(&self, portrait: bool) -> Option<Number> {
        if self.is_offered { self.number().filter(|_| !portrait) } else { self.count() }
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
            Alphabet::Plain => &[Command::Erase, Command::Case, Command::Page, Command::Save],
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
        self.letter_at(row, column).map(|letter| self.with_case(letter))
    }

    /// There is nothing in the place of a letter that this text cannot have. All of the others keep theirs, so there is
    /// one place to learn for each, whatever is typed.
    fn letter_at(&self, row: usize, column: usize) -> Option<char> {
        let letter = self.letters().chars().nth(row * self.columns() + column)?;
        self.alphabet.takes(letter).then_some(letter)
    }

    fn has_letters(&self, row: usize) -> bool {
        (0..self.columns()).any(|column| self.letter_at(row, column).is_some())
    }

    /// A number has none, whatever its digits look like.
    fn accents_of(&self, letter: char) -> Option<&'static str> {
        accents_of(letter).filter(|_| !matches!(self.alphabet, Alphabet::Hex | Alphabet::Plain))
    }

    /// Types a letter that came some other way than by a key: from a computer, or from a program that acts for the
    /// person, as a [`Touch::Letter`]. It goes where the cursor is, and [`Touch::ERASE`] takes away the one before. OK is on "Save"
    /// after that, where there is something to save, because nobody goes there with the arrows for a text that is whole.
    /// Says whether it did: not when the text is full, or cannot have it.
    pub fn type_letter(&mut self, letter: char, now: u32) -> bool {
        let letter = if self.alphabet == Alphabet::Hex { letter.to_ascii_uppercase() } else { letter };
        let count = self.text.count();
        if Touch::Letter(letter) == Touch::ERASE {
            self.erase();
        } else if self.alphabet.takes(letter) && !letter.is_control() {
            self.put(letter, now);
        }
        if self.text.count() == count {
            return false;
        }
        (self.accents, self.is_offered, self.is_refused) = (None, false, false);
        self.place = if self.can_save() {
            Place::Command(self.commands().len() - 1)
        } else {
            Place::Letter { row: 0, column: 0 }
        };
        true
    }

    /// What OK does on a command, when that is more than to go on typing.
    pub fn action<'a>(&self, words: &Commands<'a>) -> Option<Action<'a>> {
        if self.is_on(Command::Save) {
            return Some(Action::press(words.save).commits());
        }
        match self.held(words.all) {
            Some(Held::Clear(all)) => Some(all),
            _ => None,
        }
    }

    fn clear(&mut self) {
        (self.text, self.cursor, self.is_suggested) = (Line::default(), 0, false);
        self.begin_again();
    }

    fn put(&mut self, letter: char, now: u32) {
        if self.is_suggested && letter != ' ' {
            self.clear();
        }
        self.is_suggested = false;
        if !self.is_full() && self.text.insert(self.cursor, letter) {
            self.cursor += 1;
            self.new_letter = Some(now);
            if self.page == Page::Capital {
                self.page = Page::Lower;
            }
        }
    }

    /// `is_ok` is whether the touch does what the picture says OK does. Only then it saves, or clears everything.
    pub fn touch(&mut self, touch: Touch, is_ok: bool, turn: Turn, now: u32) -> Typing {
        // Letting go of the key that gave a capital is not another touch.
        if !matches!(touch, Touch::Release(_)) {
            (self.new_letter, self.is_offered, self.is_refused) = (None, false, false);
        }
        match touch {
            Touch::Letter(letter) => {
                self.type_letter(letter, now);
                return Typing::Going;
            }
            Touch::Edit(edit) => return self.edit(edit),
            _ => {}
        }
        if let Some((letter, selected)) = self.accents {
            self.choose_accent(letter, selected, touch, now);
            return Typing::Going;
        }
        match (touch, self.place) {
            (Touch::Press(Key::Back), _) => return Typing::Left,
            (Touch::Hold(Key::Ok), _) if is_ok && self.is_on(Command::Erase) => self.clear(),
            (Touch::Press(Key::Ok) | Touch::Hold(Key::Ok), Place::Command(at))
                if is_ok || !self.is_on(Command::Save) =>
            {
                return self.run(at, now);
            }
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
                    Some(_) => self.accents = Some((letter, 0)),
                    // One without accents gives its capital, so a slow press is never lost.
                    None => self.put(capital(letter), now),
                }
            }
            (Touch::Press(key) | Touch::Repeat(key), _) => self.go(key, turn == Turn::Portrait),
            _ => {}
        }
        Typing::Going
    }

    fn edit(&mut self, edit: Edit) -> Typing {
        self.accents = None;
        match edit {
            Edit::Left => self.cursor = self.cursor.saturating_sub(1),
            Edit::Right => self.cursor = (self.cursor + 1).min(self.text.count()),
            Edit::Start => self.cursor = 0,
            Edit::End => self.cursor = self.text.count(),
            Edit::Clear => self.clear(),
            Edit::Save if self.can_save() => return self.save(),
            Edit::Save => {}
        }
        Typing::Going
    }

    fn save(&mut self) -> Typing {
        if self.alphabet.is_tidied() {
            *self = self.tidied();
        }
        Typing::Saved
    }

    fn choose_accent(&mut self, of: char, selected: usize, touch: Touch, now: u32) {
        let accents = accents_of(of).unwrap_or_default();
        let count = count_letters(accents).max(1);
        match touch {
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => {
                self.accents = Some((of, (selected + count - 1) % count));
            }
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => {
                self.accents = Some((of, (selected + 1) % count));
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
        if self.text.count() == 0 && self.alphabet.is_of_names() && self.page == Page::Lower {
            self.page = Page::Capital;
        }
    }

    fn erase(&mut self) {
        if self.is_suggested {
            self.clear();
        } else if let Some(before) = self.cursor.checked_sub(1) {
            self.text.remove(before);
            self.cursor = before;
            self.begin_again();
        }
    }

    fn run(&mut self, at: usize, now: u32) -> Typing {
        match self.commands().get(at) {
            Some(Command::Save) => return self.save(),
            Some(Command::Space) => self.put(' ', now),
            Some(Command::Erase) if self.is_suggested => self.clear(),
            Some(Command::Erase) => self.erase(),
            Some(Command::Case) => {
                self.page = match self.page {
                    Page::Lower => Page::Capital,
                    // From the symbols the other command goes to the small ones.
                    Page::Capital | Page::Symbols => Page::Upper,
                    Page::Digits if self.alphabet == Alphabet::Plain => Page::Upper,
                    _ => Page::Lower,
                }
            }
            Some(Command::Page) => {
                self.page = match self.page {
                    Page::Digits if self.alphabet == Alphabet::Plain => Page::Lower,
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
    /// them, two to a row, and an odd one has the last row for itself. Every edge goes round to the other side, over
    /// the places with nothing in them.
    fn go(&mut self, key: Key, portrait: bool) {
        self.step(key, portrait);
        // Where there is no letter the key goes on, the same way, until there is something.
        while let Place::Letter { row, column } = self.place
            && self.letter_at(row, column).is_none()
        {
            self.step(key, portrait);
        }
        self.is_suggested &= self.place != Place::Field;
    }

    fn step(&mut self, key: Key, portrait: bool) {
        if self.place == Place::Field {
            match key {
                Key::Left => self.cursor = self.cursor.saturating_sub(1),
                Key::Right => self.cursor = (self.cursor + 1).min(self.text.count()),
                _ => {}
            }
        }
        // Some pages have fewer rows with letters in them than others.
        let last_column = self.columns() - 1;
        let last_row = (0..ROWS).rev().find(|row| self.has_letters(*row)).unwrap_or(0);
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
        // On Save the person sees what is saved.
        if self.is_on(Command::Save) && self.alphabet.is_tidied() {
            return self.draw_tidied(canvas, name, words);
        }
        self.draw_as_typed(canvas, name, words);
    }

    /// Apart, because a second text is only on the stack while this one is drawn.
    #[inline(never)]
    fn draw_tidied(&self, canvas: &mut Canvas<'_>, name: &str, words: &Commands<'_>) {
        let tidied = self.tidied();
        let shown = if tidied.text() == self.text() { self } else { &tidied };
        shown.draw_as_typed(canvas, name, words);
    }

    #[inline(never)]
    fn draw_as_typed(&self, canvas: &mut Canvas<'_>, name: &str, words: &Commands<'_>) {
        let mut area = canvas.area();
        let field = area.take_top(12).inset(1, 0);
        canvas.frame.said.is_answered = true;
        let at = match self.place {
            Place::Letter { row, column } => 1 + row * 16 + column,
            Place::Command(at) => 256 + at,
            Place::Field => 512 + self.cursor,
        };
        let feel = &mut canvas.frame.said.feel;
        (feel.at, feel.typed) = (Some(feel::Place { at, of: 0 }), Some(self.text.count()));
        let mut hint = self.held(words.all);
        if let Some(Held::Clear(all)) = &hint {
            canvas.frame.said.aim(self.text());
            if !canvas.offer(all, false) {
                hint = None;
            }
        }
        let hint = if self.is_offered { Some(Held::Nothing(words.taken)) } else { hint };
        // What is typed, what is saved and what is erased are read in our letters. A theme has the keys.
        let is_whole = self.field(&mut canvas.part(field).in_theme(None), name, hint.as_ref());

        let commands = if canvas.is_portrait() {
            let commands = area.take_bottom((self.commands().len() as i32 + 1) / 2 * ROW);
            // As wide as the field over it.
            let place = area.take_top(12).inset(1, 0);
            self.hint(&mut canvas.part(place).in_theme(None), hint.as_ref());
            let grid = area.take_top(((area.height - 1) / ROWS as i32).min(13) * ROWS as i32);
            self.middle(&mut canvas.part(grid), is_whole, words.taken);
            canvas.rule(commands.y - 1);
            commands
        } else {
            let commands = area.take_right(38);
            self.middle(&mut canvas.part(area), is_whole, words.taken);
            for y in (area.y + 2..area.bottom()).step_by(2) {
                canvas.dot(commands.x, y, Ink::Dark);
            }
            commands
        };
        if self.is_on(Command::Save) {
            canvas.frame.said.aim(self.text());
            self.action(words).iter().for_each(|save| _ = canvas.offer(save, false));
        }
        self.command_keys(&mut canvas.part(commands), words);
        // Between two letters, or from them to a word beside them.
        canvas.move_cursor();
    }

    /// The letters and, on Save, all of a text that the field has no room for: nobody keeps what they could not read. A
    /// password is never there. Why it is refused comes before all of that.
    fn middle(&self, canvas: &mut Canvas<'_>, is_whole: bool, refusal: &str) {
        if self.is_refused {
            canvas.write_lines(refusal, canvas.area().inset(2, 1), Align::Left, Weight::Regular);
            return;
        }
        if is_whole || !self.is_on(Command::Save) || self.alphabet == Alphabet::Password {
            return self.grid(canvas);
        }
        let room = canvas.area().inset(2, 1);
        canvas.plain().write_target(Name(self.text()).into(), room, Align::Left, Weight::Regular);
    }

    /// Whether there was room for all of the text.
    fn field(&self, canvas: &mut Canvas<'_>, name: &str, hint: Option<&Held<'_>>) -> bool {
        canvas.outline(canvas.area());
        let mut room = canvas.area().inset(3, 1);
        if let Some(number) = self.number().filter(|_| self.is_offered && canvas.is_portrait()) {
            let place = room.take_right(Weight::Regular.width(number.as_str()) + 3);
            canvas.write(number.as_str(), place.right(), place.y + 1, Align::Right, Weight::Regular);
        }
        if !canvas.is_portrait() {
            let count = self.count_beside(false).map_or(0, |count| Weight::Regular.width(count.as_str()) + 4);
            let place = room.take_right(count + hint.map_or(0, Held::width));
            self.hint(&mut canvas.part(place), hint);
        }
        let mut line = canvas.part(room);
        if self.text().is_empty() && !line.is_portrait() {
            let place = Area::new(3, 0, room.width - 4, LINE);
            line.write_lines(name, place, Align::Left, Weight::Bold);
        }

        /// How long the letter of a password that was just written is seen, in milliseconds.
        const SEEN: u32 = 1000;
        let now = line.frame.moment.now;
        let left = self.new_letter.and_then(|then| SEEN.checked_sub(now.wrapping_sub(then))).filter(|left| *left > 0);
        if let Some(left) = left.filter(|_| self.alphabet == Alphabet::Password) {
            line.moves(left);
        }
        let shown = |at: usize, letter: char| {
            let is_new = at + 1 == self.cursor && left.is_some();
            match self.alphabet {
                Alphabet::Password if !is_new => '•',
                Alphabet::Exact if letter == ' ' && self.is_unseen(at) => '␣',
                _ => letter,
            }
        };
        let width_of = |(at, letter): (usize, char)| Weight::Regular.width_of(shown(at, letter)) + 1;
        let letters = || self.text().chars().enumerate();
        // The person is typing at the cursor, so it is the beginning that goes out of sight first. Dots are where there
        // is more, and never over the cursor.
        let mut before = letters().take(self.cursor).map(width_of).sum::<i32>();
        let after = letters().skip(self.cursor).map(width_of).sum::<i32>();
        let (most, dot) = (room.width - 2, more(Weight::Regular));
        let limit = if after > 0 { most - dot } else { most };
        let dots = if before + after > most && before > limit { dot } else { 0 };
        if dots > 0 {
            line.write(MORE, 0, 1, Align::Left, Weight::Regular);
        }
        let first = letters()
            .take_while(|letter| {
                let is_out = dots > 0 && before > limit - dots;
                if is_out {
                    before -= width_of(*letter);
                }
                is_out
            })
            .count();
        let is_cut = dots + before + after > most;
        let end = if is_cut { room.width + 1 - dot } else { room.width + 1 };
        let mut x = dots;
        for (at, letter) in letters().skip(first) {
            if at == self.cursor {
                x += 2;
            }
            let width = width_of((at, letter));
            if x + width > end {
                break;
            }
            line.write(shown(at, letter).encode_utf8(&mut [0; 4]), x, 1, Align::Left, Weight::Regular);
            if at + 1 == self.cursor
                && let Some(then) = self.new_letter
            {
                // It comes up from the keys.
                let under = line.lands(now.wrapping_sub(then)) * LINE / 256;
                if under > 0 {
                    line.again(Area::new(x, 0, width, LINE), |line| {
                        let letter = shown(at, letter);
                        line.write(letter.encode_utf8(&mut [0; 4]), x, 1 + under, Align::Left, Weight::Regular);
                    });
                }
            }
            x += width;
        }
        if is_cut {
            line.write(MORE, x, 1, Align::Left, Weight::Regular);
        }
        let caret = line.glide(Moves::Caret, dots + before, LANDS);
        if self.is_suggested {
            line.select(Area::new(0, 0, x, LINE));
        } else {
            line.fill(Area::new(caret, 1, 1, 8), Ink::Dark);
        }
        if self.place == Place::Field {
            // Arrows on both sides of the cursor would cover the letters, so the whole field is selected.
            canvas.select_cursor(canvas.area().inset(1, 1));
        }
        first == 0 && !is_cut
    }

    /// Whether nobody sees the space at this place: it is at an end of the text, or beside another one.
    fn is_unseen(&self, at: usize) -> bool {
        let is_space = |at: usize| self.text().chars().nth(at).is_none_or(|letter| letter == ' ');
        at == 0 || is_space(at - 1) || is_space(at + 1)
    }

    fn is_on(&self, command: Command) -> bool {
        matches!(self.place, Place::Command(at) if self.commands().get(at) == Some(&command))
    }

    /// What OK gives when it is held on what is selected.
    fn held<'a>(&self, all: &'a str) -> Option<Held<'a>> {
        if let Place::Command(_) = self.place {
            let clears = self.is_on(Command::Erase) && !self.text().is_empty();
            return clears.then_some(Held::Clear(Action::hold(all)));
        }
        let letter = self.selected().filter(|_| self.accents.is_none())?;
        let mut held = Text::default();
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
        if let Some(count) = self.count_beside(canvas.is_portrait()) {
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
                all.draw(canvas, 1, y - 2, true);
                all.fill(canvas, 1, y - 2, true);
            }
            Held::Letters(letters) => {
                Action::hold("").harmless().draw(canvas, 1, y - 2, false);
                let letters = letters.as_str();
                let place = room.right() - 14;
                if !canvas.is_portrait() {
                    let first = letters.chars().next().map_or(0, char::len_utf8);
                    canvas.write(cut(letters, ..first), 14, y, Align::Left, Weight::Regular);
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
        if let Some((letter, selected)) = self.accents {
            let accents = accents_of(letter).unwrap_or_default();
            let panel = canvas.area().center(count_letters(accents) as i32 * 11 + 6, ROW + 6);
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
        for (at, letter) in self.letters().chars().enumerate().filter(|(_, letter)| self.alphabet.takes(*letter)) {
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
                    Page::Upper | Page::Symbols => "ABC",
                    Page::Digits if self.alphabet == Alphabet::Plain => "ABC",
                    _ => "abc",
                },
                Command::Page => match self.page {
                    Page::Digits if self.alphabet == Alphabet::Plain => "abc",
                    Page::Digits => "#$%",
                    Page::Symbols => "abc",
                    _ => "123",
                },
            };
            // Alone in its row, it has all of it.
            let width = if at % columns == 0 && at as usize + 1 == commands.len() { 1 } else { columns };
            let width = canvas.width() / width;
            let key = Area::new(at % columns * width, at / columns * height, width, height);
            if *command == Command::Save && canvas.frame.said.name_passed.is_some() {
                draw_wait(canvas, Area { y: key.y + height / 2 - 3, height: 7, ..key }.inset(4, 0));
            } else {
                let canvas = &mut canvas.plain_if(matches!(command, Command::Save | Command::Erase));
                let own = Weight::Regular.width(label);
                let left = key.x + width / 2 - own / 2;
                write_key(canvas, label, own, left, key.y + height / 2 - 3, width - 2);
            }
            if self.place == Place::Command(at as usize) {
                // The rows are a dot short in landscape, and the next one starts with a dot of air.
                let key = Area { height: height.max(ROW), ..key };
                // There is no room for the mark of OK, so it is the key that is not full yet.
                if *command == Command::Save
                    && (canvas.frame.moment.too_early[Key::Ok as usize] || !canvas.frame.said.can_offer_hold())
                {
                    canvas.outline(key);
                } else if canvas.frame.moment.armed != Some(Key::Ok) {
                    canvas.select_cursor(key);
                }
            }
        }
    }
}

/// What is on a key, with how wide it is in our letters. It is alone in the middle of it, where a theme has this much room.
fn write_key(canvas: &mut Canvas<'_>, text: &str, own: i32, left: i32, y: i32, most: i32) {
    let room = Room { x: left + own / 2, align: Align::Center, top: y - ABOVE, own, most };
    if !canvas.write_in_theme([text.as_bytes(), b""], Face::Keys, room) {
        canvas.write_ours(text, left, y, Align::Left, Weight::Regular);
    }
}

fn key_cap(canvas: &mut Canvas<'_>, area: Area, letter: char, selected: bool) {
    let own = Weight::Regular.width_of(letter);
    let left = area.x + (area.width - own) / 2;
    write_key(canvas, letter.encode_utf8(&mut [0; 4]), own, left, area.y + 2, area.width - 2);
    if selected {
        canvas.select_cursor(area);
    }
}

/// The letters here and their accents all have the capital in the same place, 32 codes before.
pub(crate) fn capital(letter: char) -> char {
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
    extern crate std;

    use std::{string::String, vec::Vec};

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
    fn a_text_in_which_every_space_counts_keeps_them() {
        for text in ["  a  b ", "   "] {
            let save = |alphabet| {
                let mut keyboard = Keyboard::new(alphabet, 30).with_text(text)?;
                let end = type_keys(&mut keyboard, "uulo", Turn::Landscape);
                Some((String::from(keyboard.text()), end))
            };
            assert_eq!(save(Alphabet::Exact), Some((String::from(text), Typing::Saved)));
        }
    }

    #[test]
    fn what_comes_without_keys_goes_before_the_ending_and_can_be_saved() {
        let named = Keyboard::new(Alphabet::File, 30).with_text("Casa.nfc").expect("it is short");
        let mut keyboard = named.with_cursor(4);
        while keyboard.type_letter('\u{8}', 0) {}
        assert!("Portão".chars().all(|letter| keyboard.type_letter(letter, 0)));
        assert!(!keyboard.type_letter('/', 0));
        let end = keyboard.touch(Touch::Press(Key::Ok), true, Turn::Landscape, 0);
        assert_eq!((keyboard.text(), end), ("Portão.nfc", Typing::Saved));

        // "Save" is not there while there is nothing to save.
        let mut keyboard = Keyboard::new(Alphabet::Hex, 2).with_lengths(&[2]);
        for (letter, is_whole) in [('0', false), ('4', true), ('\u{8}', false)] {
            assert!(keyboard.type_letter(letter, 0));
            assert_eq!(keyboard.is_on(Command::Save), is_whole);
        }
    }

    #[test]
    fn the_first_letter_takes_the_place_of_a_text_that_is_only_there_to_begin_with() {
        let after = |keys| {
            let mut keyboard = Keyboard::new(Alphabet::Exact, 30).with_text("Gate").expect("it is short").replaced();
            type_keys(&mut keyboard, keys, Turn::Landscape);
            String::from(keyboard.text())
        };
        // Two letters. One after "Delete". One after the cursor went into the text.
        assert_eq!(["..", "ldd.uur.", "uld."].map(after), ["Aa", "A", "GatAe"]);
    }

    #[test]
    fn a_text_is_saved_from_as_many_letters_on_as_were_asked() {
        let can_save = |alphabet, least, text| {
            let keyboard = Keyboard::new(alphabet, 30).with_least(least).with_text(text).expect("it is short");
            keyboard.can_save()
        };
        assert!(can_save(Alphabet::Exact, 0, "") && !can_save(Alphabet::Exact, 1, ""));
        assert!(can_save(Alphabet::Exact, 3, "a  ") && !can_save(Alphabet::File, 3, "a  "));
        assert!(can_save(Alphabet::File, 3, "a b") && !can_save(Alphabet::File, 1, "  "));
    }

    #[test]
    fn every_letter_it_offers_can_be_drawn() {
        let letters = [LETTERS, DIGITS, SYMBOLS, HEX].into_iter().flat_map(str::chars);
        for letter in letters.flat_map(|letter| accents_of(letter).unwrap_or_default().chars().chain([letter])) {
            assert!(oxiflipper_quick::kind(letter.into()) == 0 && oxiflipper_quick::kind(capital(letter).into()) == 0, "{letter}");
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
        // What a script asks for may be longer than what the device keeps.
        let block = Keyboard::new(Alphabet::Hex, 160).with_text(&HEX.repeat(10));
        assert!(block.is_some_and(|keyboard| keyboard.text().len() == 160 && keyboard.is_full()));
        assert!(Keyboard::new(Alphabet::File, 30).with_text("gate/2.sub").is_none());
        let hex = |text| Keyboard::new(Alphabet::Hex, 14).with_text(text);
        assert!(hex("04a23F1b").is_some_and(|keyboard| keyboard.text() == "04A23F1B"));
        assert!(["04G23F1B", "04 A2 3F"].into_iter().all(|text| hex(text).is_none()));
    }

    /// However many bytes its letters take.
    #[test]
    fn a_letter_that_is_taken_away_can_be_typed_again() {
        let name = "🐬".repeat(LONGEST);
        let mut keyboard = Keyboard::new(Alphabet::Name, 30).with_text(&name).expect("it is not too long");
        let end = keyboard.commands().iter().position(|command| *command == Command::Erase).expect("it is there");
        keyboard.run(end, 0);
        assert_eq!(keyboard.text().chars().count(), LONGEST - 1);
        keyboard.put('ã', 0);
        assert!(keyboard.text().ends_with('ã') && keyboard.is_full());
    }

    #[test]
    fn a_name_is_saved_without_spaces_that_nobody_sees() {
        let mut keyboard = Keyboard::new(Alphabet::Name, 30).with_text("  My  gate ").expect("it is short");
        keyboard.place = Place::Command(4);
        assert_eq!(type_keys(&mut keyboard, ".", Turn::Landscape), Typing::Saved);
        assert_eq!(keyboard.text(), "My gate");
    }

    #[test]
    fn a_suggested_name_is_taken_with_one_key_and_cleared_with_another() {
        let typed = |keys, turn| {
            let mut keyboard = Keyboard::new(Alphabet::File, 30).with_suggestion("TV 25-12-2026 14.32");
            let end = type_keys(&mut keyboard, keys, turn);
            (String::from(keyboard.text()), end)
        };
        let saved = (String::from("TV 25-12-2026 14.32"), Typing::Saved);
        for turn in Turn::ALL {
            assert_eq!(typed("o", turn), saved);
        }
        // Erase is three over Save.
        assert_eq!(typed("uuuo", Turn::Landscape), (String::new(), Typing::Going));
        // The first letter takes its place, and the next ones go after it.
        assert_eq!(typed("rouo", Turn::Landscape).0.chars().count(), 2);
    }

    /// Who changed the beginning of a long one sees it before it is saved.
    #[test]
    fn nothing_is_saved_that_was_not_there_to_read() {
        let words = Commands { save: "Save", space: "Space", erase: "Erase", all: "All", taken: "Name in use" };
        let drawn = |alphabet, text: &str, turn, age| {
            let mut keyboard = Keyboard::new(alphabet, LONGEST).with_text(text).expect("it is not too long");
            let is_save = |command: &Command| *command == Command::Save;
            keyboard.place = Place::Command(keyboard.commands().iter().position(is_save).expect("it is there"));
            let mut frame = Frame::new();
            let moment = Moment { age, ..Moment::default() };
            let content = Content::Keyboard { keyboard: &keyboard, words };
            View::new("Name", content).draw(&mut Canvas::new(&mut frame, turn, moment));
            frame
        };
        for (turn, alphabet) in Turn::ALL.into_iter().flat_map(|turn| [(turn, Alphabet::Name), (turn, Alphabet::Hex)]) {
            for length in [9, 14, 24, 40, LONGEST] {
                let texts = ["B", "D"].map(|first| String::from(first) + &"A".repeat(length - 1));
                let mut is_told = false;
                let mut age = 0;
                loop {
                    let [one, other] = texts.each_ref().map(|text| drawn(alphabet, text, turn, age));
                    is_told |= !one.strips().eq(other.strips());
                    if one.offers(Touch::Press(Key::Ok)) {
                        break;
                    }
                    age += 100;
                    assert!(age < 10_000, "{turn:?} {length}: it never comes");
                }
                assert!(is_told, "{turn:?} {length}");
            }
        }
    }

    /// They come from a card or a file, and none of their letters may be here.
    #[test]
    fn a_name_from_elsewhere_is_seen_on_save_as_it_is_saved() {
        let drawn = |name, is_offered, turn| {
            let mut keyboard = Keyboard::new(Alphabet::Name, 30).with_text(name).expect("it is short");
            keyboard.place = Place::Command(4);
            if is_offered {
                keyboard.offer(name);
            }
            let words = Commands { save: "Save", space: "Space", erase: "Erase", all: "All", taken: "Name in use" };
            let content = Content::Keyboard { keyboard: &keyboard, words };
            let mut frame = Frame::new();
            View::new("Name", content).draw(&mut Canvas::new(&mut frame, turn, Moment::default()));
            frame.strips().flatten().copied().collect::<Vec<_>>()
        };
        for turn in Turn::ALL {
            for is_offered in [false, true] {
                assert!(drawn("東京 2", is_offered, turn) != drawn("大阪 2", is_offered, turn), "{turn:?}");
            }
            assert!(drawn("Gate  2", false, turn) == drawn("Gate 2", false, turn), "{turn:?}");
        }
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
        let of = |alphabet, pages: [Page; 3]| pages.map(|page| (alphabet, page));
        let pages = [Page::Lower, Page::Digits, Page::Symbols];
        let kinds = [Alphabet::Name, Alphabet::File].map(|alphabet| of(alphabet, pages)).concat();
        let kinds = kinds.into_iter().chain([(Alphabet::Hex, Page::Lower)]);
        let kinds = kinds.chain([(Alphabet::Plain, Page::Lower), (Alphabet::Plain, Page::Digits)]);
        for ((alphabet, page), text) in kinds.flat_map(|kind| [(kind, ""), (kind, "1")]) {
            for portrait in [false, true] {
                let mut keyboard = Keyboard::new(alphabet, 30).with_text(text).expect("it is short");
                keyboard.page = page;
                let letters = keyboard.letters().len();
                let index = |place: Place, columns: usize| match place {
                    Place::Letter { row, column } => row * columns + column,
                    Place::Command(at) => letters + at,
                    Place::Field => 39,
                };
                let there = keyboard.letters().chars().filter(|letter| alphabet.takes(*letter)).count();
                let places = there + keyboard.commands().len() - usize::from(text.is_empty()) + 1;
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
