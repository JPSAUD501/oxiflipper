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
    letters::{ABOVE, Align, LINE, MORE, Name, Weight, id_of, more, number_of, started},
    line::{LONGEST, Line, Number, count_letters},
    theme::{Face, Room},
};
use oxiflipper_quick::{
    code, look,
    look::{ENDS, OURS, UNKNOWN},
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
    lengths: [u32; 4],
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

/// What is beside what was typed, or under it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hint {
    Nothing,
    /// What a held OK makes of this letter.
    Letter(char),
    /// That it takes all of it away.
    Clear,
    /// Why there is another name.
    Taken,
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
            lengths: [0; 4],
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
        let mut bits = [0; 4];
        for length in lengths {
            if let Some(bits) = bits.get_mut(length / 32) {
                *bits |= 1 << (length % 32);
            }
        }
        let lengths = bits;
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
        let (mut line, mut at) = (Line::default(), 0);
        if count_letters(text) > self.longest.max(LONGEST) {
            return None;
        }
        while let Some((letter, next)) = letter_from(text, at) {
            let letter = self.in_alphabet(letter);
            if !self.alphabet.takes(letter) || !line.push(letter) {
                return None;
            }
            at = next;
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
        let place = typed.last_command();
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

    /// Every number of letters will do.
    fn has_any_length(&self) -> bool {
        self.lengths == [0; 4]
    }

    fn may_have(&self, letters: usize) -> bool {
        self.has_any_length() || self.lengths.get(letters / 32).is_some_and(|bits| bits >> (letters % 32) & 1 == 1)
    }

    fn in_alphabet(&self, letter: char) -> char {
        if self.alphabet == Alphabet::Hex { letter.to_ascii_uppercase() } else { letter }
    }

    /// Whether there is a text that may be kept.
    pub fn can_save(&self) -> bool {
        self.saved().count() >= usize::from(self.least) && self.may_have(self.text.count())
    }

    /// As it is saved: see [`Alphabet::is_tidied`].
    #[inline(never)]
    fn saved(&self) -> Line {
        if !self.alphabet.is_tidied() {
            return self.text.clone();
        }
        let (mut line, mut at, mut is_apart) = (Line::default(), 0, false);
        while let Some((letter, next)) = letter_from(self.text(), at) {
            if letter.is_whitespace() {
                is_apart = line.count() > 0;
            } else {
                // It had room with more of them.
                let _ = (!is_apart || line.push(' ')) && line.push(letter);
                is_apart = false;
            }
            at = next;
        }
        line
    }

    /// Whether it may have letters that are not here, and look like another name.
    fn has_number(&self) -> bool {
        let is_told = matches!(self.alphabet, Alphabet::Name | Alphabet::Exact | Alphabet::File);
        is_told && look(self.text().as_bytes()) & (UNKNOWN | OURS | ENDS) != 0
    }

    /// What tells it from that one.
    fn number(&self) -> Number {
        let mut number = Number::of("#");
        number.put_hex(number_of(id_of(self.text())).into(), 4);
        number
    }

    /// What tells it from another name on Save, or how many letters there are, when that cannot be seen or the end is
    /// near. In the field, where the cursor is. Empty when there is nothing to say.
    fn count(&self, portrait: bool) -> Number {
        let (count, least) = (self.text.count(), self.least.into());
        let (at, all) = if self.is_offered {
            // Beside the words that say why the name is another one, only what tells it apart has a place. In portrait that
            // is in the field.
            return if self.has_number() && !portrait { self.number() } else { Number::EMPTY };
        } else if self.place == Place::Field && count > 0 {
            (self.cursor, count)
        } else if self.is_on(Command::Save) && self.has_number() {
            return self.number();
        } else if count > 0 && count < least {
            // What is missing until it can be saved. An empty field has the name in this place.
            (count, least)
        } else if if self.alphabet.is_of_names() { count + 5 >= self.longest } else { count > 0 } {
            let next = (count..self.longest).find(|length| !self.has_any_length() && self.may_have(*length));
            (count, next.unwrap_or(self.longest))
        } else {
            return Number::EMPTY;
        };
        Number::of_all(at, all)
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

    fn last_command(&self) -> Place {
        Place::Command(self.commands().len() - 1)
    }

    fn with_case(&self, letter: char) -> char {
        if matches!(self.page, Page::Capital | Page::Upper) { capital(letter) } else { letter }
    }

    fn selected(&self) -> Option<char> {
        let Place::Letter { row, column } = self.place else { return None };
        self.letter_at(row, column).map(|letter| self.with_case(letter))
    }

    /// There is nothing in the place of a letter that this text cannot have. All of the others keep theirs, so there is
    /// one place to learn for each, whatever is typed.
    fn letter_at(&self, row: usize, column: usize) -> Option<char> {
        let letter = char::from(*self.letters().as_bytes().get(row * self.columns() + column)?);
        self.alphabet.takes(letter).then_some(letter)
    }

    /// A number has none, whatever its digits look like.
    fn accents_of(&self, letter: char) -> &'static [u8] {
        if matches!(self.alphabet, Alphabet::Hex | Alphabet::Plain) { b"" } else { accents_of(letter) }
    }

    /// Types a letter that came some other way than by a key: from a computer, or from a program that acts for the
    /// person, as a [`Touch::Letter`]. It goes where the cursor is, and [`Touch::ERASE`] takes away the one before. OK is on "Save"
    /// after that, where there is something to save, because nobody goes there with the arrows for a text that is whole.
    /// Says whether it did: not when the text is full, or cannot have it.
    pub fn type_letter(&mut self, letter: char, now: u32) -> bool {
        let (letter, count) = (self.in_alphabet(letter), self.text.count());
        if Touch::Letter(letter) == Touch::ERASE {
            self.erase();
        } else if self.alphabet.takes(letter) && !letter.is_control() {
            self.put(letter, now);
        }
        if self.text.count() == count {
            return false;
        }
        (self.accents, self.is_offered, self.is_refused) = (None, false, false);
        self.place = if self.can_save() { self.last_command() } else { Place::Letter { row: 0, column: 0 } };
        true
    }

    /// What OK does on a command, when that is more than to go on typing.
    pub fn action<'a>(&self, words: &Commands<'a>) -> Option<Action<'a>> {
        if self.is_on(Command::Save) {
            return Some(Action::press(words.save).commits());
        }
        (self.hint() == Hint::Clear).then(|| Action::hold(words.all))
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
        let (key, is_press, is_hold) = match touch {
            Touch::Press(key) => (key, true, false),
            Touch::Repeat(key) => (key, false, false),
            Touch::Hold(key) => (key, false, true),
            _ => return Typing::Going,
        };
        if let Some((of, selected)) = self.accents {
            self.choose_accent(of, selected, key, is_press, is_hold, now);
            return Typing::Going;
        }
        match key {
            Key::Back if is_press => return Typing::Left,
            Key::Ok if is_press || is_hold => match self.place {
                Place::Command(_) if is_hold && is_ok && self.is_on(Command::Erase) => self.clear(),
                Place::Command(at) if is_ok || !self.is_on(Command::Save) => return self.run(at, now),
                Place::Command(_) => {}
                Place::Field => self.place = Place::Letter { row: 0, column: 0 },
                Place::Letter { .. } => match self.selected() {
                    Some(letter) if is_press => self.put(letter, now),
                    // One without accents gives its capital, so a slow press is never lost.
                    Some(letter) if self.accents_of(letter).is_empty() => self.put(capital(letter), now),
                    Some(letter) => self.accents = Some((letter, 0)),
                    None => {}
                },
            },
            Key::Back | Key::Ok => {}
            _ if is_hold => {}
            _ => self.go(key, turn == Turn::Portrait),
        }
        Typing::Going
    }

    fn move_cursor(&mut self, by: isize) {
        self.cursor = self.cursor.saturating_add_signed(by).min(self.text.count());
    }

    fn edit(&mut self, edit: Edit) -> Typing {
        self.accents = None;
        match edit {
            Edit::Left => self.move_cursor(-1),
            Edit::Right => self.move_cursor(1),
            Edit::Start => self.cursor = 0,
            Edit::End => self.move_cursor(isize::MAX),
            Edit::Clear => self.clear(),
            Edit::Save if self.can_save() => return self.save(),
            Edit::Save => {}
        }
        Typing::Going
    }

    fn save(&mut self) -> Typing {
        if self.alphabet.is_tidied() {
            self.text = self.saved();
            self.cursor = self.text.count();
        }
        Typing::Saved
    }

    fn choose_accent(&mut self, of: char, selected: usize, key: Key, is_press: bool, is_hold: bool, now: u32) {
        let accents = accents_of(of);
        match key {
            Key::Left | Key::Right if !is_hold => {
                let step = if key == Key::Right { 1 } else { accents.len() - 1 };
                self.accents = Some((of, (selected + step) % accents.len().max(1)));
            }
            Key::Ok if is_press || is_hold => {
                self.accents = None;
                if let Some(letter) = accents.get(selected) {
                    self.put(self.with_case(char::from(*letter)), now);
                }
            }
            Key::Back if is_press => self.accents = None,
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
        let letter = |row, column| Place::Letter { row, column };
        let end = self.columns() - 1;
        // Some pages have fewer rows with letters in them than others.
        let has_letters = |row: &usize| (0..=end).any(|column| self.letter_at(*row, column).is_some());
        let low = (0..ROWS).rev().find(has_letters).unwrap_or(0);
        // Save is the last one, and is only there when there is something to save.
        let last = self.commands().len() - 1 - usize::from(!self.can_save());
        let is_forward = matches!(key, Key::Right | Key::Down);
        self.place = match self.place {
            Place::Field => match key {
                Key::Left | Key::Right => return self.move_cursor(if is_forward { 1 } else { -1 }),
                Key::Down => letter(0, 0),
                _ if portrait => Place::Command(last),
                _ => letter(low, 0),
            },
            Place::Letter { row, column } => match key {
                Key::Up if row == 0 => Place::Field,
                Key::Up => letter(row - 1, column),
                Key::Down if row < low => letter(row + 1, column),
                Key::Down if portrait => Place::Command(usize::from(column > end / 2).min(last)),
                Key::Down => letter(0, column),
                _ if column != if is_forward { end } else { 0 } => {
                    letter(row, if is_forward { column + 1 } else { column - 1 })
                }
                _ if portrait => letter(row, end - column),
                _ => Place::Command(row * last / low.max(1)),
            },
            Place::Command(at) if portrait => match key {
                Key::Up if at < 2 => letter(low, at * end),
                Key::Up => Place::Command(at - 2),
                Key::Down if at / 2 == last / 2 => letter(0, at % 2 * end),
                Key::Down => Place::Command((at + 2).min(last)),
                _ => Place::Command((at ^ 1).min(last)),
            },
            Place::Command(at) => match key {
                Key::Up if at == 0 => Place::Field,
                Key::Up => Place::Command(at - 1),
                Key::Down => Place::Command(if at == last { 0 } else { at + 1 }),
                _ => letter(at * low / last.max(1), if is_forward { 0 } else { end }),
            },
        };
    }

    fn is_on(&self, command: Command) -> bool {
        matches!(self.place, Place::Command(at) if self.commands().get(at) == Some(&command))
    }

    /// What OK gives when it is held on what is selected.
    fn hint(&self) -> Hint {
        if self.is_on(Command::Erase) && !self.text().is_empty() {
            return Hint::Clear;
        }
        match self.selected().filter(|_| self.accents.is_none()) {
            Some(letter) if letter.is_ascii_lowercase() || !self.accents_of(letter).is_empty() => Hint::Letter(letter),
            _ => Hint::Nothing,
        }
    }

    /// `name` is what the text is for. In portrait it is in the title.
    #[inline(never)]
    pub(crate) fn draw(&self, canvas: &mut Canvas<'_>, name: &str, words: &Commands<'_>) {
        // On Save the person sees what is saved.
        let text = if self.is_on(Command::Save) { self.saved() } else { self.text.clone() };
        let cursor = if text == self.text { self.cursor } else { text.count() };
        Self { text, cursor, ..*self }.draw_as_typed(canvas, name, words);
    }

    #[inline(never)]
    fn draw_as_typed(&self, canvas: &mut Canvas<'_>, name: &str, words: &Commands<'_>) {
        let (mut area, portrait) = (canvas.area(), canvas.is_portrait());
        let field = area.take_top(12).inset(1, 0);
        let at = match self.place {
            Place::Letter { row, column } => 1 + row * 16 + column,
            Place::Command(at) => 256 + at,
            Place::Field => 512 + self.cursor,
        };
        canvas.frame.said.is_answered = true;
        let feel = &mut canvas.frame.said.feel;
        (feel.at, feel.typed) = (Some(feel::Place { at, of: 0 }), Some(self.text.count()));
        let mut hint = self.hint();
        if hint == Hint::Clear {
            canvas.frame.said.aim(self.text());
            if !canvas.offer(&Action::hold(words.all), false) {
                hint = Hint::Nothing;
            }
        }
        if self.is_offered {
            hint = Hint::Taken;
        }
        // What is typed, what is saved and what is erased are read in our letters. A theme has the keys.
        let is_whole = self.field(&mut canvas.part(field).in_theme(None), name, hint, words);
        let commands = if portrait {
            let commands = area.take_bottom((self.commands().len() as i32 + 1) / 2 * ROW);
            // As wide as the field over it.
            let place = area.take_top(12).inset(1, 0);
            self.draw_hint(&mut canvas.part(place).in_theme(None), hint, words);
            area.height = ((area.height - 1) / ROWS as i32).min(13) * ROWS as i32;
            commands
        } else {
            area.take_right(38)
        };
        self.middle(&mut canvas.part(area), is_whole, words.taken);
        if portrait {
            canvas.rule(commands.y - 1);
        } else {
            for y in (area.y + 2..area.bottom()).step_by(2) {
                canvas.dot(commands.x, y, Ink::Dark);
            }
        }
        if self.is_on(Command::Save) {
            canvas.frame.said.aim(self.text());
            canvas.offer(&Action::press(words.save).commits(), false);
        }
        self.command_keys(&mut canvas.part(commands), words);
        // Between two letters, or from them to a word beside them.
        canvas.move_cursor();
    }

    /// The letters and, on Save, all of a text that the field has no room for: nobody keeps what they could not read. A
    /// password is never there. Why it is refused comes before all of that.
    fn middle(&self, canvas: &mut Canvas<'_>, is_whole: bool, refusal: &str) {
        let room = canvas.area().inset(2, 1);
        if self.is_refused {
            canvas.write_lines(refusal, room, Align::Left, Weight::Regular);
        } else if is_whole || !self.is_on(Command::Save) || self.is_secret() {
            self.grid(canvas);
        } else {
            canvas.plain().write_target(Name(self.text()).into(), room, Align::Left, Weight::Regular);
        }
    }

    /// Whether there was room for all of the text.
    #[inline(never)]
    fn field(&self, canvas: &mut Canvas<'_>, name: &str, hint: Hint, words: &Commands<'_>) -> bool {
        canvas.outline(canvas.area());
        let (mut room, portrait) = (canvas.area().inset(3, 1), canvas.is_portrait());
        if portrait && self.is_offered && self.has_number() {
            let number = self.number();
            let place = room.take_right(Weight::Regular.width(number.as_str()) + 3);
            canvas.write(number.as_str(), place.right(), place.y + 1, Align::Right, Weight::Regular);
        } else if !portrait {
            let count = Weight::Regular.width(self.count(false).as_str());
            let taken = if count > 0 { count + 4 } else { 0 };
            let hinted = match hint {
                Hint::Nothing => 0,
                Hint::Letter(_) => 20,
                Hint::Clear => Action::hold(words.all).width() + 4,
                Hint::Taken => Weight::Regular.width(words.taken) + 4,
            };
            let place = room.take_right(taken + hinted);
            self.draw_hint(&mut canvas.part(place), hint, words);
        }
        let line = &mut canvas.part(room);
        let text = self.text.as_bytes();
        if text.is_empty() && !portrait {
            line.write_lines(name, Area::new(3, 0, room.width - 4, LINE), Align::Left, Weight::Bold);
        }

        /// How long the letter of a password that was just written is seen, in milliseconds.
        const SEEN: u32 = 1000;
        let now = line.frame.moment.now;
        let left = self.new_letter.map_or(0, |then| SEEN.saturating_sub(now.wrapping_sub(then)));
        if left > 0 && self.is_secret() {
            line.moves(left);
        }
        // The letter at this place as it is seen, how wide it is with its gap, and where the next one begins.
        let see = |at: usize, from: usize| {
            let (letter, next) = code(text, from)?;
            let is_space = |byte: Option<&u8>| byte.is_none_or(|byte| *byte == b' ');
            let is_unseen = || is_space(from.checked_sub(1).and_then(|at| text.get(at))) || is_space(text.get(next));
            let shown = match self.alphabet {
                Alphabet::Password if at + 1 != self.cursor || left == 0 => '•'.into(),
                Alphabet::Exact if letter == ' '.into() && is_unseen() => '␣'.into(),
                _ => letter,
            };
            Some((shown, Weight::Regular.width_of(shown) + 1, next))
        };
        let (mut before, mut after, mut at, mut from) = (0, 0, 0, 0);
        while let Some((_, wide, next)) = see(at, from) {
            *(if at < self.cursor { &mut before } else { &mut after }) += wide;
            (at, from) = (at + 1, next);
        }
        // The person is typing at the cursor, so it is the beginning that goes out of sight first. Dots are where there
        // is more, and never over the cursor.
        let (most, dot) = (room.width - 2, more(Weight::Regular));
        let limit = if after > 0 { most - dot } else { most };
        let dots = if before + after > most && before > limit { dot } else { 0 };
        if dots > 0 {
            line.write(MORE, 0, 1, Align::Left, Weight::Regular);
        }
        (at, from) = (0, 0);
        while dots > 0
            && before > limit - dots
            && let Some((_, wide, next)) = see(at, from)
        {
            (at, from, before) = (at + 1, next, before - wide);
        }
        let is_cut = dots + before + after > most;
        let is_whole = at == 0 && !is_cut;
        let end = room.width + 1 - if is_cut { dot } else { 0 };
        let mut x = dots;
        while let Some((letter, wide, next)) = see(at, from) {
            x += if at == self.cursor { 2 } else { 0 };
            if x + wide > end {
                break;
            }
            line.letter(letter, x, 1, Weight::Regular);
            (at, from) = (at + 1, next);
            if let Some(then) = self.new_letter.filter(|_| at == self.cursor) {
                // It comes up from the keys.
                let under = line.lands(now.wrapping_sub(then)) * LINE / 256;
                if under > 0 {
                    line.again(Area::new(x, 0, wide, LINE), |line| {
                        line.letter(letter, x, 1 + under, Weight::Regular);
                    });
                }
            }
            x += wide;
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
        is_whole
    }

    /// What a held OK gives and, at the right, how many letters there are.
    #[inline(never)]
    fn draw_hint(&self, canvas: &mut Canvas<'_>, hint: Hint, words: &Commands<'_>) {
        // In landscape it is in the field, which has no row to spare.
        let (mut width, portrait) = (canvas.width(), canvas.is_portrait());
        let y = if portrait { 2 } else { 1 };
        let count = self.count(portrait);
        let wide = Weight::Regular.width(count.as_str());
        if wide > 0 {
            canvas.write(count.as_str(), width - 1, y, Align::Right, Weight::Regular);
            if self.is_full() && self.place != Place::Field {
                canvas.select(Area::new(width - wide - 2, y - 1, wide + 2, LINE));
            }
            width -= wide + 5;
        }
        match hint {
            Hint::Nothing => {}
            Hint::Taken => {
                canvas.write_lines(words.taken, Area::new(1, y - 1, width - 1, LINE), Align::Left, Weight::Regular);
            }
            Hint::Clear => {
                let all = Action::hold(words.all);
                all.draw(canvas, 1, y - 2, true);
                all.fill(canvas, 1, y - 2, true);
            }
            Hint::Letter(letter) => {
                Action::hold("").harmless().draw(canvas, 1, y - 2, false);
                let (accents, mut letters) = (self.accents_of(letter), Number::EMPTY);
                for accent in accents.get(..if portrait { accents.len() } else { 1 }).unwrap_or_default() {
                    letters.push(self.with_case(char::from(*accent)));
                }
                if accents.is_empty() {
                    letters.push(capital(letter));
                }
                let (text, room) = (letters.as_str(), width - 14);
                if portrait && Weight::Regular.width_within(text, room).is_none() {
                    canvas.write(started(text, room, Weight::Regular).as_str(), 14, y, Align::Left, Weight::Regular);
                } else {
                    canvas.write(text, 14, y, Align::Left, Weight::Regular);
                }
            }
        }
    }

    /// The letters or, while OK was held on one, only its accents.
    #[inline(never)]
    fn grid(&self, canvas: &mut Canvas<'_>) {
        if let Some((letter, selected)) = self.accents {
            let accents = accents_of(letter);
            let panel = canvas.area().center(accents.len() as i32 * 11 + 6, ROW + 6);
            canvas.outline(panel);
            for (at, letter) in accents.iter().enumerate() {
                let key = Area::new(panel.x + 3 + at as i32 * 11, panel.y + 3, 11, ROW);
                key_cap(canvas, key, self.with_case(char::from(*letter)), at == selected);
            }
            return;
        }
        let columns = self.columns();
        let (width, height) = (canvas.width() / columns as i32, canvas.height() / ROWS as i32);
        let left = (canvas.width() - width * columns as i32) / 2;
        for at in 0..self.letters().len() {
            let (row, column) = (at / columns, at % columns);
            if let Some(letter) = self.letter_at(row, column) {
                let cell = Area::new(left + column as i32 * width, row as i32 * height, width, height);
                let is_selected = self.place == Place::Letter { row, column };
                key_cap(canvas, cell.center(width.min(11), ROW), self.with_case(letter), is_selected);
            }
        }
    }

    fn label<'a>(&self, command: Command, words: &Commands<'a>) -> &'a str {
        let is_plain = self.alphabet == Alphabet::Plain;
        match (command, self.page) {
            // Its word comes with the first letter.
            (Command::Save, _) if !self.can_save() => "",
            (Command::Save, _) => words.save,
            (Command::Space, _) => words.space,
            (Command::Erase, _) => words.erase,
            (Command::Case, Page::Capital) => "Abc",
            (Command::Case, Page::Upper | Page::Symbols) => "ABC",
            (Command::Case, Page::Digits) if is_plain => "ABC",
            (Command::Page, Page::Digits) if !is_plain => "#$%",
            (Command::Page, Page::Lower | Page::Capital | Page::Upper) => "123",
            _ => "abc",
        }
    }

    #[inline(never)]
    fn command_keys(&self, canvas: &mut Canvas<'_>, words: &Commands<'_>) {
        let (commands, portrait) = (self.commands(), canvas.is_portrait());
        let columns = if portrait { 2 } else { 1 };
        let height = if portrait { ROW } else { canvas.height() / commands.len().max(ROWS) as i32 };
        for (at, command) in commands.iter().enumerate() {
            // Alone in its row, it has all of it.
            let is_alone = at % columns == 0 && at + 1 == commands.len();
            let width = canvas.width() / if is_alone { 1 } else { columns as i32 };
            let key = Area::new((at % columns) as i32 * width, (at / columns) as i32 * height, width, height);
            let (is_save, y) = (*command == Command::Save, key.y + height / 2 - 3);
            if is_save && canvas.frame.said.name_passed.is_some() {
                draw_wait(canvas, Area::new(key.x + 4, y, width - 8, 7));
            } else {
                let label = self.label(*command, words);
                let own = Weight::Regular.width(label);
                let canvas = &mut canvas.plain_if(is_save || *command == Command::Erase);
                write_key(canvas, label, own, key.x + width / 2 - own / 2, y, width - 2);
            }
            if self.place == Place::Command(at) {
                // The rows are a dot short in landscape, and the next one starts with a dot of air.
                let key = Area { height: height.max(ROW), ..key };
                let moment = &canvas.frame.moment;
                // There is no room for the mark of OK, so it is the key that is not full yet.
                if is_save && (moment.too_early[Key::Ok as usize] || !canvas.frame.said.can_offer_hold()) {
                    canvas.outline(key);
                } else if moment.armed != Some(Key::Ok) {
                    canvas.select_cursor(key);
                }
            }
        }
    }
}

/// The letter that starts at this byte, and where the next one does.
fn letter_from(text: &str, at: usize) -> Option<(char, usize)> {
    let (letter, next) = code(text.as_bytes(), at)?;
    Some((char::from_u32(letter)?, next))
}

/// What is on a key, with how wide it is in our letters. It is alone in the middle of it, where a theme has this much room.
fn write_key(canvas: &mut Canvas<'_>, text: &str, own: i32, left: i32, y: i32, most: i32) {
    let room = Room { x: left + own / 2, align: Align::Center, top: y - ABOVE, own, most };
    if !canvas.write_in_theme([text.as_bytes(), b""], Face::Keys, room) {
        canvas.write_ours(text, left, y, Align::Left, Weight::Regular);
    }
}

fn key_cap(canvas: &mut Canvas<'_>, area: Area, letter: char, selected: bool) {
    let own = Weight::Regular.width_of(letter.into());
    let left = area.x + (area.width - own) / 2;
    write_key(canvas, letter.encode_utf8(&mut [0; 4]), own, left, area.y + 2, area.width - 2);
    if selected {
        canvas.select_cursor(area);
    }
}

/// The letters here and their accents all have the capital in the same place, 32 codes before.
pub(crate) fn capital(letter: char) -> char {
    match letter {
        'a'..='z' | 'à'..='ü' => char::from(letter as u8 - 32),
        _ => letter,
    }
}

/// The commonest first. Each is one byte, which is also its code.
const fn accents_of(letter: char) -> &'static [u8] {
    match letter.to_ascii_lowercase() {
        'a' => b"\xe3\xe1\xe2\xe0\xe4",
        'c' => b"\xe7",
        'e' => b"\xe9\xea\xe8\xeb",
        'i' => b"\xed\xee\xec\xef",
        'n' => b"\xf1",
        'o' => b"\xf5\xf3\xf4\xf2\xf6",
        'u' => b"\xfa\xfc\xf9\xfb",
        _ => b"",
    }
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
        let accents = |letter| accents_of(letter).iter().map(|accent| char::from(*accent));
        for letter in letters.flat_map(|letter| accents(letter).chain([letter])) {
            assert!(
                oxiflipper_quick::kind(letter.into()) == 0 && oxiflipper_quick::kind(capital(letter).into()) == 0,
                "{letter}"
            );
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
