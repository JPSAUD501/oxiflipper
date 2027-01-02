// SPDX-License-Identifier: GPL-3.0-only

//! A new account, or one that is changed.

use oxiflipper_design::{Action, Content, Detail, Key, LONGEST, Line, List, Name, Row, Touch, View, step};
use oxiflipper_kit::{Answer, Ask, Change, With};
use zeroize::Zeroizing;

use crate::codes::{Algorithm, Digits, Encoding, Plain};
use crate::config::{Account, Counts, New, Plan, Secret};
use crate::words::{WORDS, Words};
use crate::{After, Authenticator, Screen, Way, Wrong, aside, count_rows, row_at};

/// How long a code lasts comes in steps of this, and any other number can be typed.
const STEP: u8 = 15;

#[derive(Default)]
pub struct Draft {
    /// None is a new one.
    index: Option<usize>,
    account: Account,
    letters: Letters,
    pub has_changed: bool,
}

/// The secret as it was typed.
struct Letters {
    bytes: Zeroizing<[u8; Ask::LONGEST]>,
    count: usize,
}

/// What the person was asked for.
#[derive(Clone, Copy)]
pub enum Asked {
    Name,
    Secret,
    Seconds,
    Counter,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Secret,
    Counts,
    Algorithm,
    Digits,
    Seconds,
    Counter,
    Enter,
    Tab,
    Slowly,
    Save,
}

impl Default for Letters {
    fn default() -> Self {
        Self { bytes: Zeroizing::new([0; Ask::LONGEST]), count: 0 }
    }
}

impl Letters {
    fn as_str(&self) -> &str {
        str::from_utf8(&self.bytes[..self.count]).unwrap_or_default()
    }

    /// What is no letter of a secret is wrong anyway, so one that takes two bytes may be cut at the end.
    fn new(text: &str) -> Self {
        let mut letters = Self { count: text.len().min(Ask::LONGEST), ..Self::default() };
        letters.bytes.iter_mut().zip(text.bytes()).for_each(|(place, byte)| *place = byte);
        letters
    }
}

impl Draft {
    /// The row with the secret.
    pub const SECRET: usize = 1;

    pub fn of(index: usize, account: &Account) -> Self {
        Self { index: Some(index), account: account.clone(), ..Self::default() }
    }

    pub fn name(&self) -> Option<&str> {
        Some(self.account.name.as_str()).filter(|name| !name.is_empty())
    }

    fn fields(&self) -> [(Field, bool); 11] {
        let is_by_time = self.account.counts == Counts::Time;
        [
            (Field::Name, true),
            (Field::Secret, true),
            (Field::Counts, true),
            (Field::Algorithm, true),
            (Field::Digits, self.account.algorithm != Algorithm::Steam),
            (Field::Seconds, is_by_time),
            (Field::Counter, !is_by_time),
            (Field::Enter, true),
            (Field::Tab, true),
            (Field::Slowly, true),
            (Field::Save, true),
        ]
    }

    pub fn take(&mut self, asked: Asked, answer: Answer<'_>) {
        let account = &mut self.account;
        match (asked, answer) {
            (Asked::Name, Answer::Text(name)) => account.name = Line::from_format(format_args!("{name}")),
            (Asked::Secret, Answer::Secret(text)) => self.letters = Letters::new(text),
            (Asked::Seconds, Answer::Number(number)) => account.seconds = number as u8,
            (Asked::Counter, Answer::Number(number)) => account.counter = number.unsigned_abs().into(),
            _ => return,
        }
        self.has_changed = true;
    }

    /// Whether the touch changed the value of this row.
    fn change(&mut self, field: Field, touch: Touch, is_ok: bool) -> bool {
        let account = &mut self.account;
        let choose = |at, count| aside(at, count, touch, is_ok);
        let turn = |value: &mut bool| {
            let next = choose(usize::from(*value), 2);
            *value = next.map_or(*value, |next| next == 1);
            next.is_some()
        };
        let has_changed = match field {
            Field::Counts => choose(account.counts as usize, 2)
                .map(|next| account.counts = if next == 0 { Counts::Time } else { Counts::Uses })
                .is_some(),
            Field::Algorithm => choose(account.algorithm as usize, Algorithm::ALL.len())
                .map(|next| {
                    account.algorithm = Algorithm::ALL[next];
                    // Theirs always have five letters.
                    account.digits = if account.algorithm == Algorithm::Steam { Digits::Five } else { Digits::Six };
                })
                .is_some(),
            Field::Digits => {
                let at = Digits::ALL.iter().position(|digits| *digits == account.digits).unwrap_or(0);
                choose(at, Digits::ALL.len()).map(|next| account.digits = Digits::ALL[next]).is_some()
            }
            Field::Seconds if !is_ok => {
                let at = usize::from(account.seconds / STEP).max(1) - 1;
                let most = usize::from(u8::MAX / STEP);
                choose(at, most).map(|next| account.seconds = (next as u8 + 1) * STEP).is_some()
            }
            Field::Enter => turn(&mut account.ends.enter),
            Field::Tab => turn(&mut account.ends.tab),
            Field::Slowly => turn(&mut account.ends.is_slow),
            _ => false,
        };
        self.has_changed |= has_changed;
        has_changed
    }

    /// What OK asks for on this row.
    fn question(&self, field: Field, words: &'static Words) -> Option<(Asked, Ask)> {
        let account = &self.account;
        let text =
            |title, text: &str| Ask::Text { title, longest: LONGEST, text: Line::from_format(format_args!("{text}")) };
        Some(match field {
            Field::Name => (Asked::Name, text(words.name, account.name.as_str())),
            Field::Secret => (Asked::Secret, Ask::Secret { title: words.secret, longest: Ask::LONGEST }),
            Field::Seconds => {
                let number = account.seconds.into();
                (Asked::Seconds, Ask::Number { title: words.lasts, least: STEP.into(), most: 255, number, unit: "s" })
            }
            Field::Counter => {
                let number = i32::try_from(account.counter).unwrap_or(i32::MAX);
                let ask = Ask::Number { title: words.counter, least: 0, most: i32::MAX, number, unit: "" };
                (Asked::Counter, ask)
            }
            _ => return None,
        })
    }

    pub fn show(&self, selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let fields = self.fields();
        let account = &self.account;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(field) = row_at(&fields, at) else { return };
            let change = Action::press(words.change);
            let choice = |name, value: &str, show: &mut dyn FnMut(Row<'_>)| {
                show(Row::new(name, change).detail(Detail::Choice(value.into())));
            };
            let text =
                |name, value: Detail<'_>, show: &mut dyn FnMut(Row<'_>)| show(Row::new(name, change).detail(value));
            let switch = |name, is_on| Row::new(name, change).detail(Detail::Switch(is_on));
            match field {
                Field::Name => text(words.name, Detail::Text(Name(account.name.as_str()).into()), show),
                Field::Secret => {
                    let count = Line::from_format(format_args!("{} {}", self.letters.count, words.letters));
                    let value = match (self.letters.count, self.index) {
                        (0, None) => words.none,
                        (0, Some(_)) => words.saved,
                        _ => count.as_str(),
                    };
                    text(words.secret, Detail::Text(value.into()), show);
                }
                Field::Counts => {
                    let value = if account.counts == Counts::Time { words.with_time } else { words.with_use };
                    choice(words.changes, value, show);
                }
                Field::Algorithm => choice(words.algorithm, name_of(account.algorithm), show),
                Field::Digits => {
                    let digits = Line::from_format(format_args!("{}", account.digits as u8));
                    choice(words.digits, digits.as_str(), show);
                }
                Field::Seconds => {
                    let seconds = Line::from_format(format_args!("{} {}", account.seconds, words.left));
                    choice(words.lasts, seconds.as_str(), show);
                }
                Field::Counter => {
                    let counter = Line::from_format(format_args!("{}", account.counter));
                    text(words.counter, Detail::Text(counter.as_str().into()), show);
                }
                Field::Enter => show(switch(words.enter, account.ends.enter)),
                Field::Tab => show(switch(words.tab, account.ends.tab)),
                Field::Slowly => show(switch(words.slowly, account.ends.is_slow)),
                Field::Save => show(Row::of(Action::press(words.save).commits())),
            }
        };
        let title = if self.index.is_some() { words.edit } else { words.new_account };
        let list = List { count: count_rows(&fields), selected, row: &row, empty: None };
        show(&View::new(title, Content::List(list)));
    }
}

const fn name_of(algorithm: Algorithm) -> &'static str {
    match algorithm {
        Algorithm::Sha1 => "SHA-1",
        Algorithm::Sha256 => "SHA-256",
        Algorithm::Sha512 => "SHA-512",
        Algorithm::Steam => "Steam",
    }
}

impl Authenticator {
    pub(crate) fn touch_editor(
        &mut self,
        selected: usize,
        touch: Touch,
        is_ok: bool,
        with: &mut With<'_>,
    ) -> Result<Change, Wrong> {
        let words = WORDS.of(with.language);
        let fields = self.draft.fields();
        if let Some(field) = row_at(&fields, selected) {
            if self.draft.change(field, touch, is_ok) {
                return Ok(Change::Moved);
            }
            if is_ok && field == Field::Save {
                return self.save_draft(with);
            }
            if is_ok {
                return Ok(self.ask(field, words));
            }
        }
        if !matches!(touch, Touch::Press(Key::Left | Key::Right) | Touch::Repeat(Key::Left | Key::Right)) {
            self.screen = Screen::Editor(step(selected, count_rows(&fields), touch));
        }
        Ok(Change::Moved)
    }

    fn ask(&mut self, field: Field, words: &'static Words) -> Change {
        let Some((asked, ask)) = self.draft.question(field, words) else { return Change::Stay };
        self.asked = Some(asked);
        Change::Ask(ask)
    }

    #[inline(never)]
    fn save_draft(&mut self, with: &mut With<'_>) -> Result<Change, Wrong> {
        let words = WORDS.of(with.language);
        let (Some(book), Some(lock)) = (&self.book, &self.lock) else { return Ok(Change::Stay) };
        let draft = &self.draft;
        // What is missing is asked for, and then Save is pressed again.
        if draft.name().is_none() {
            return Ok(self.ask(Field::Name, words));
        }
        let mut account = draft.account.clone();
        if draft.letters.count > 0 {
            let plain = Plain::read(draft.letters.as_str(), Encoding::Base32).ok_or(Wrong::BadSecret)?;
            account.secret = Secret::new(&plain, lock, with.device)?;
        } else if draft.index.is_none() {
            return Ok(self.ask(Field::Secret, words));
        }
        let (plan, index) = match draft.index {
            Some(index) => (Plan::replace(with.files, book, index)?, index),
            None => (Plan::add(book), book.count),
        };
        Ok(self.run(plan, &New::Account(&account), After::Show(index), Way::Editor))
    }
}
