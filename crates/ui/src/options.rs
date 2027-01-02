// SPDX-License-Identifier: GPL-3.0-only

//! The settings, of the device and of each area. The screen, a program and the file where they are kept all go through the
//! same definition: what a setting is called, what can be said for it, when it counts, and who may change it.

use core::iter;

use oxiflipper_design::Text;
use oxiflipper_packed::{Names, Pack, Rows};
use oxiflipper_stays::Stays;

use crate::{
    words::{Both, Language},
    work::By,
};

/// What the rest of the device knows about a setting, and what it is now.
#[derive(Clone, Copy, Debug)]
pub struct Setting<'a> {
    /// The same in every language, and never another one: "kind". With the name of its group it is "infrared.kind".
    pub key: &'static str,
    pub kind: Kind,
    /// Whether a program may read it and not change it, because it would let the program do more than the person did.
    pub is_only_for_person: bool,
    /// What the question to the person says for it, when only they may change it.
    pub asks: Option<&'static Words>,
    /// The screen where the person changes it, as in a [`Spot`](crate::Spot). It is empty when that is the first one of
    /// the area with the name of its group.
    pub page: &'static str,
    pub counts: Counts,
    pub now: &'a str,
    /// The same without words, for whoever keeps it.
    pub plain: Plain<'a>,
    /// What it is until somebody changes it.
    pub first: &'a str,
}

/// From when on a change counts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Counts {
    AtOnce,
    /// Whoever is connected goes on as before.
    NextConnection,
    NextStart,
}

/// What the person reads for a setting. It is apart from its [`Row`], because all of these together are large, and whoever
/// only keeps, compares or sets a value does without: see [`words`].
#[derive(Clone, Copy, Debug)]
pub struct Words {
    pub of: Both,
    /// For each that a [`Kind::Choice`] has, in the same order.
    pub values: &'static [Both],
}

impl Words {
    /// For what has no words of its own for its values.
    pub const fn of(of: Both) -> Self {
        Self { of, values: &[] }
    }

    /// What the person reads for a value, or the value as it is where it has no words.
    pub fn value<'a>(&self, kind: Kind, value: &'a str, language: Language) -> &'a str {
        let Kind::Choice(keys) = kind else { return value };
        let words = keys.place(value).and_then(|place| self.values.get(place));
        words.map_or(value, |words| words.of(language))
    }
}

/// What can be said for a setting. A program gets this, also when it said something else.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// "on" or "off".
    Switch,
    /// One of a few, by its key.
    Choice(Names),
    Number {
        least: i32,
        most: i32,
        /// From `least` on.
        step: i32,
    },
    /// From `least` to `most` bytes, all of which can be seen.
    Text { least: usize, most: usize },
    /// "#FF8000".
    Color,
}

/// A value without its type, so that one piece of code reads and says those of all settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Plain<'a> {
    /// 1 for a switch that is on, the place of a choice, the number itself, or a color as 0xRRGGBB.
    Number(i32),
    Text(&'a str),
}

impl Kind {
    /// There is none for what this does not allow.
    pub fn read(self, text: &str) -> Option<Plain<'_>> {
        Some(Plain::Number(match self {
            Self::Switch if text == "on" => 1,
            Self::Switch if text == "off" => 0,
            Self::Switch => return None,
            Self::Choice(keys) => keys.place(text)? as i32,
            Self::Number { least, most, step } => {
                let is_one = |number: &i32| (least..=most).contains(number) && (number - least) % step == 0;
                text.parse().ok().filter(is_one)?
            }
            Self::Text { least, most } => {
                let is_one = (least..=most).contains(&text.len()) && !text.contains(char::is_control);
                return is_one.then_some(Plain::Text(text));
            }
            Self::Color => {
                let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
                let digits = digits.bytes().all(|digit| digit.is_ascii_hexdigit()).then_some(digits)?;
                i32::from_str_radix(digits, 16).ok()?
            }
        }))
    }

    /// A value as a text, which [`Kind::read`] takes again. What has no words of its own is written into `room`.
    pub fn say<'a>(self, value: Plain<'a>, room: &'a mut Text<12>) -> &'a str {
        let number = match value {
            Plain::Text(text) => return text,
            Plain::Number(number) => number,
        };
        *room = Text::EMPTY;
        match self {
            Self::Switch => return if number == 0 { "off" } else { "on" },
            Self::Choice(keys) => return keys.get(number as usize).unwrap_or_default(),
            Self::Color => {
                room.push('#');
                digits(number.cast_unsigned(), 16, 6, room);
            }
            Self::Number { .. } | Self::Text { .. } => {
                if number < 0 {
                    room.push('-');
                }
                digits(number.unsigned_abs(), 10, 1, room);
            }
        }
        room.as_str()
    }
}

/// Writes at least so many digits.
fn digits(number: u32, base: u32, least: usize, to: &mut Text<12>) {
    let (mut digits, mut left, mut count) = ([b'0'; 10], number, 0);
    while left > 0 || count < least {
        digits[count] = b"0123456789ABCDEF"[(left % base) as usize];
        (left, count) = (left / base, count + 1);
    }
    for digit in digits[..count].iter().rev() {
        to.push(char::from(*digit));
    }
}

/// What a setting is, as a type that cannot be anything that makes no sense.
pub trait Value: Sized {
    const KIND: Kind;

    /// See [`Words::values`].
    const WORDS: &'static [Both] = &[];

    /// See [`Plain::Number`]. A text has none.
    fn number(&self) -> i32 {
        0
    }

    /// From what its [`Kind`] allows. There is none for what is still wrong with that.
    fn from_number(_: i32) -> Option<Self> {
        None
    }

    /// Empty for what is no text.
    fn text(&self) -> &str {
        ""
    }

    /// As [`Value::from_number`].
    fn from_text(_: &str) -> Option<Self> {
        None
    }

    /// There is none for what its [`Kind`] does not allow.
    fn read(text: &str) -> Option<Self> {
        match Self::KIND.read(text)? {
            Plain::Number(number) => Self::from_number(number),
            Plain::Text(text) => Self::from_text(text),
        }
    }
}

/// One of a few ways to have something. [`choice!`](crate::choice) makes one of an enum.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    /// The key of each, in the order of [`Choice::ALL`].
    const KEYS: Names;

    /// What the person reads for each, in the same order.
    const WORDS: &'static [Both];

    /// Its place among [`Choice::ALL`].
    fn place(self) -> usize {
        Self::ALL.iter().position(|one| *one == self).unwrap_or(0)
    }

    /// The one in this place.
    fn at(place: usize) -> Option<Self> {
        Self::ALL.get(place).copied()
    }

    /// The same in every language: "as_heard".
    fn key(self) -> &'static str {
        Self::KEYS.get(self.place()).unwrap_or_default()
    }

    /// What the person reads.
    fn words(self) -> Both {
        <Self as Choice>::WORDS.get(self.place()).copied().unwrap_or(Both("", ""))
    }
}

/// Makes a [`Choice`] of an enum: the key and the words of each, in the order of the enum.
///
/// ```
/// # use oxiflipper_ui::{Both, Choice as _};
/// #[derive(Clone, Copy, PartialEq)]
/// enum Order {
///     FoldersFirst,
///     ByName,
/// }
/// oxiflipper_ui::choice!(Order {
///     FoldersFirst = "folders_first" Both("Folders first", "Pastas antes"),
///     ByName = "by_name" Both("By name", "Por nome"),
/// });
/// assert_eq!(Order::ByName.key(), "by_name");
/// ```
#[macro_export]
macro_rules! choice {
    ($name:ident { $($one:ident = $key:literal $words:expr),* $(,)? }) => {
        impl $crate::Choice for $name {
            const ALL: &'static [Self] = &[$(Self::$one),*];
            const KEYS: $crate::packed::Names = $crate::packed::names![$($key),*];
            const WORDS: &'static [$crate::Both] = &[$($words),*];

            fn place(self) -> usize {
                const {
                    let mut at = 0;
                    while at < Self::ALL.len() {
                        assert!(Self::ALL[at] as usize == at, "they are not in the order of the enum");
                        at += 1;
                    }
                }
                self as usize
            }

            // The compiler sees that the place is the value, and no list has to be there for it.
            fn at(place: usize) -> Option<Self> {
                match place {
                    $(at if at == Self::$one as usize => Some(Self::$one),)*
                    _ => None,
                }
            }
        }
    };
}

impl<C: Choice> Value for C {
    const KIND: Kind = {
        assert!(C::ALL.len() == C::KEYS.len() && C::ALL.len() == <C as Choice>::WORDS.len(), "each has a name");
        Kind::Choice(C::KEYS)
    };

    const WORDS: &'static [Both] = <C as Choice>::WORDS;

    fn number(&self) -> i32 {
        self.place() as i32
    }

    fn from_number(number: i32) -> Option<Self> {
        Self::at(number as usize)
    }
}

impl Value for bool {
    const KIND: Kind = Kind::Switch;

    fn number(&self) -> i32 {
        (*self).into()
    }

    fn from_number(number: i32) -> Option<Self> {
        Some(number != 0)
    }
}

/// A number from `LEAST` to `MOST`, in steps.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Number<const LEAST: i32, const MOST: i32, const STEP: i32 = 1>(i32);

impl<const LEAST: i32, const MOST: i32, const STEP: i32> Number<LEAST, MOST, STEP> {
    /// So many steps more, or less, up to its ends.
    pub const fn step(self, steps: i32) -> Self {
        Self::near(self.0.saturating_add(steps * STEP))
    }

    /// The closest one that it can be, going down.
    pub const fn near(number: i32) -> Self {
        const { assert!(LEAST < MOST && STEP > 0 && (MOST - LEAST) % STEP == 0, "it never gets to its end") };
        match number {
            _ if number <= LEAST => Self(LEAST),
            _ if number >= MOST => Self(MOST),
            _ => Self(number - (number - LEAST) % STEP),
        }
    }

    pub const fn get(self) -> i32 {
        self.0
    }
}

impl<const LEAST: i32, const MOST: i32, const STEP: i32> Value for Number<LEAST, MOST, STEP> {
    const KIND: Kind = Kind::Number { least: LEAST, most: MOST, step: STEP };

    fn number(&self) -> i32 {
        self.0
    }

    fn from_number(number: i32) -> Option<Self> {
        Some(Self(number))
    }
}

/// The longest text that a setting can be, in bytes. A line of the file has room for it.
pub const LONGEST: usize = 96;

impl<const MOST: usize> Value for Text<MOST> {
    const KIND: Kind = {
        assert!(MOST <= LONGEST, "a line of the file has no room for it");
        Kind::Text { least: 0, most: MOST }
    };

    fn text(&self) -> &str {
        self.as_str()
    }

    fn from_text(text: &str) -> Option<Self> {
        Self::whole(text)
    }
}

/// A color: red, green and blue.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Rgb(pub [u8; 3]);

impl Value for Rgb {
    const KIND: Kind = Kind::Color;

    fn number(&self) -> i32 {
        let [red, green, blue] = self.0;
        i32::from_be_bytes([0, red, green, blue])
    }

    fn from_number(number: i32) -> Option<Self> {
        let [_, red, green, blue] = number.to_be_bytes();
        Some(Self([red, green, blue]))
    }
}

/// Why a setting stays as it was.
#[derive(Clone, Copy, Debug)]
pub enum Unset {
    /// There is no such setting.
    NotFound,
    /// It cannot be that. This is what it can be.
    Invalid(Kind),
    /// See [`Setting::is_only_for_person`]. This is its [`Setting::page`].
    OnlyForPerson(&'static str),
}

/// What is known of a setting before there is any: a row of a [`Table`]. A [`Setting`] is made from it when somebody asks.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub key: &'static str,
    pub kind: Kind,
    /// Only the person may change it, and this is what a question says for it.
    pub asks: Option<&'static Words>,
    pub counts: Counts,
    /// The [`Setting::page`], where that is not the one of its group.
    pub page: Option<&'static str>,
}

impl Row {
    /// For anybody, at once, and on the page of its group.
    pub const fn new(key: &'static str, kind: Kind) -> Self {
        Self { key, kind, asks: None, counts: Counts::AtOnce, page: None }
    }

    /// As [`Table::pop`] reads it.
    #[doc(hidden)]
    pub const fn write<const ROOM: usize>(&self, to: &mut Pack<ROOM>) {
        let marks = Marks { asks: self.asks.is_some(), has_page: self.page.is_some(), counts: self.counts };
        to.text(self.key);
        to.count(marks.count() * Kind::WAYS + self.kind.way());
        self.kind.write(to);
        if let Some(page) = self.page {
            to.text(page);
        }
    }
}

/// What a row says with one number, beside its [`Kind`].
struct Marks {
    asks: bool,
    has_page: bool,
    counts: Counts,
}

impl Marks {
    const fn count(self) -> u32 {
        (self.counts as u32) << 2 | (self.has_page as u32) << 1 | self.asks as u32
    }

    const fn of(count: u32) -> Self {
        let counts = match count >> 2 {
            0 => Counts::AtOnce,
            1 => Counts::NextConnection,
            _ => Counts::NextStart,
        };
        Self { asks: count & 1 != 0, has_page: count & 2 != 0, counts }
    }
}

impl Kind {
    const WAYS: u32 = 5;

    const fn way(&self) -> u32 {
        match self {
            Self::Switch => 0,
            Self::Choice(_) => 1,
            Self::Number { .. } => 2,
            Self::Text { .. } => 3,
            Self::Color => 4,
        }
    }

    const fn write<const ROOM: usize>(&self, to: &mut Pack<ROOM>) {
        match *self {
            Self::Switch | Self::Color => {}
            Self::Choice(keys) => to.rows(keys.rows()),
            Self::Number { least, most, step } => {
                to.number(least);
                to.number(most);
                to.number(step);
            }
            Self::Text { least, most } => {
                to.count(least as u32);
                to.count(most as u32);
            }
        }
    }

    /// What [`Kind::write`] wrote for the one with this [`Kind::way`].
    const fn of(way: u32, from: &mut Rows) -> Self {
        match way {
            0 => Self::Switch,
            1 => Self::Choice(Names::of(from.rows())),
            2 => Self::Number { least: from.number(), most: from.number(), step: from.number() },
            3 => Self::Text { least: from.count() as usize, most: from.count() as usize },
            _ => Self::Color,
        }
    }
}

/// The settings of a group, before there is a value. They are at most [`MOST`]. [`table!`](crate::table) makes one of a
/// list of [`Row`]s, and [`Table::pop`] gives them back one after the other.
#[derive(Clone, Copy)]
pub struct Table {
    /// The [`Setting::page`] of each that has none of its own.
    page: &'static str,
    rows: Rows,
    /// The [`Row::asks`] of those that have one.
    asks: &'static [Words],
}

impl Table {
    pub const EMPTY: Self = Self::of("", Rows::NONE, &[]);

    #[doc(hidden)]
    pub const fn of(page: &'static str, rows: Rows, asks: &'static [Words]) -> Self {
        Self { page, rows, asks }
    }

    /// How many of these only the person may change.
    #[doc(hidden)]
    pub const fn count_asks(rows: &[Row]) -> usize {
        let (mut count, mut at) = (0, 0);
        while at < rows.len() {
            count += rows[at].asks.is_some() as usize;
            at += 1;
        }
        count
    }

    #[doc(hidden)]
    pub const fn asks<const COUNT: usize>(rows: &[Row]) -> [Words; COUNT] {
        let (mut asks, mut count, mut at) = ([Words::of(Both("", "")); COUNT], 0, 0);
        while at < rows.len() {
            if let Some(words) = rows[at].asks {
                asks[count] = *words;
                count += 1;
            }
            at += 1;
        }
        asks
    }

    pub const fn len(mut self) -> usize {
        let mut count = 0;
        while self.pop().is_some() {
            count += 1;
        }
        count
    }

    pub const fn is_empty(self) -> bool {
        self.rows.is_over()
    }

    /// Takes the first row off the table.
    #[inline(never)]
    pub const fn pop(&mut self) -> Option<Row> {
        if self.rows.is_over() {
            return None;
        }
        let (key, count) = (self.rows.text(), self.rows.count());
        let kind = Kind::of(count % Kind::WAYS, &mut self.rows);
        let Marks { asks, has_page, counts } = Marks::of(count / Kind::WAYS);
        let page = if has_page { self.rows.text() } else { self.page };
        let asks = match self.asks.split_first() {
            Some((words, left)) if asks => {
                self.asks = left;
                Some(words)
            }
            _ => None,
        };
        Some(Row { key, kind, asks, counts, page: Some(page) })
    }

    pub fn rows(mut self) -> impl Iterator<Item = Row> {
        iter::from_fn(move || self.pop())
    }

    /// The row in this place.
    pub const fn row(mut self, place: usize) -> Option<Row> {
        let mut at = 0;
        while let Some(row) = self.pop() {
            if at == place {
                return Some(row);
            }
            at += 1;
        }
        None
    }
}

/// Makes the [`Table`](crate::options::Table) of a page and a constant list of [`Row`](crate::options::Row)s.
#[macro_export]
macro_rules! table {
    ($page:expr, $rows:expr) => {{
        const ROWS: &[$crate::options::Row] = &$rows;
        const ASKS: &[$crate::options::Words] =
            &$crate::options::Table::asks::<{ $crate::options::Table::count_asks(ROWS) }>(ROWS);
        $crate::options::Table::of($page, $crate::packed::packed!($crate::options::Row::write, ROWS), ASKS)
    }};
}

/// How many settings a group has at most.
pub const MOST: usize = 32;

/// What each setting of a group is, by its place in the [`Table`]: see [`Plain::Number`]. All of them go at once, so that a
/// setting needs no code of its own for being read and another one for being set.
pub type Numbers = [i32; MOST];

/// In the place of a setting that this device does not have.
pub const NOT_HERE: i32 = i32::MIN;

/// The values of the settings of a group. [`options!`](crate::options) makes one.
pub trait Options {
    fn numbers(&self, into: &mut Numbers);

    /// Each becomes what its number says, and stays as it was where no value has that one.
    fn take(&mut self, from: &Numbers);

    /// The one in this place, when it is a text.
    fn text(&self, _: usize) -> &str {
        ""
    }

    /// Says whether it is that now.
    fn put_text(&mut self, _: usize, _: &str) -> bool {
        false
    }
}

/// What is known of the settings of an area before there are any.
pub trait Described {
    const TABLE: &'static Table;

    /// For each of its rows.
    const WORDS: &'static [Words];

    /// What each is until somebody changes it.
    const NEW: &'static Self::New;
    type New: Options + 'static;
}

/// The settings of several groups, each with a name of its own: those of an area have the name of the area.
/// [`groups!`](crate::groups) makes one from a struct with a field for each.
pub trait Groups {
    /// What is known of them without their values.
    fn groups(&self) -> &'static [Group];

    /// Gives each one with the name of its group.
    fn each(&self, give: &mut dyn FnMut(&'static str, &Setting<'_>));

    /// Gives the one with this name, such as "lock.after". Only that one is made into texts, so a list can ask for each of
    /// its rows in every picture.
    fn find(&self, name: &str, give: &mut dyn FnMut(&Setting<'_>));

    /// Changes the one in this place of [`Groups::groups`], or gives it its first value back when `to` says nothing.
    /// Whoever kept the settings brings them back as the person, who chose them.
    fn put(&mut self, place: Place, to: Option<&str>, by: By) -> Result<(), Unset>;

    /// The same by its name, "infrared.kind".
    fn set(&mut self, name: &str, to: Option<&str>, by: By) -> Result<(), Unset> {
        self.put(Place::find(self.groups(), name).ok_or(Unset::NotFound)?, to, by)
    }
}

/// The settings of a group, as [`Described::TABLE`] has them.
#[derive(Clone, Copy)]
pub struct Group {
    pub name: &'static str,
    pub table: &'static Table,
}

/// All that a [`Groups`] has, for whoever counts what they can take before the program runs.
pub trait Listed {
    const GROUPS: &'static [Group];

    /// [`Described::WORDS`] of each.
    const WORDS: &'static [&'static [Words]];
}

/// What the person reads for the setting with this name. Who calls this has the words of all settings in it, so it is for
/// what comes from the card.
pub fn words<L: Listed>(name: &str) -> Option<&'static Words> {
    let Place { group, row } = Place::find(L::GROUPS, name)?;
    L::WORDS.get(usize::from(group))?.get(usize::from(row))
}

/// The [`Options`] of each group, by its place in [`Listed::GROUPS`].
#[doc(hidden)]
pub trait Grouped {
    fn numbers(&self, group: usize, into: &mut Numbers);

    /// As [`Described::NEW`] has them.
    fn new_numbers(&self, group: usize, into: &mut Numbers);

    fn take(&mut self, group: usize, from: &Numbers);

    fn text(&self, group: usize, at: usize) -> &str;

    fn new_text(&self, group: usize, at: usize) -> &'static str;

    fn put_text(&mut self, group: usize, at: usize, text: &str) -> bool;
}

/// [`Described::TABLE`] of a field, whose type a macro does not know.
#[doc(hidden)]
pub const fn table_of<S, O: Described>(_: fn(&S) -> &O) -> &'static Table {
    O::TABLE
}

/// [`Described::WORDS`] of a field.
#[doc(hidden)]
pub const fn words_of<S, O: Described>(_: fn(&S) -> &O) -> &'static [Words] {
    assert!(O::WORDS.len() == O::TABLE.len(), "each setting has its words");
    O::WORDS
}

/// [`Described::NEW`] of a field.
#[doc(hidden)]
pub const fn new_of<S, O: Described>(_: fn(&S) -> &O) -> &'static O::New {
    O::NEW
}

impl<G: Grouped + Listed> Groups for G {
    fn groups(&self) -> &'static [Group] {
        G::GROUPS
    }

    fn each(&self, give: &mut dyn FnMut(&'static str, &Setting<'_>)) {
        for (at, group) in G::GROUPS.iter().enumerate() {
            tell(group, self, at, None, give);
        }
    }

    fn find(&self, name: &str, give: &mut dyn FnMut(&Setting<'_>)) {
        if let Some(Place { group, row }) = Place::find(G::GROUPS, name) {
            let (group, row) = (usize::from(group), usize::from(row));
            tell(&G::GROUPS[group], self, group, Some(row), &mut |_, setting| give(setting));
        }
    }

    fn put(&mut self, place: Place, to: Option<&str>, by: By) -> Result<(), Unset> {
        let group = G::GROUPS.get(usize::from(place.group)).ok_or(Unset::NotFound)?;
        put(group.table, self, place, to, by)
    }
}

fn put(table: &Table, all: &mut dyn Grouped, place: Place, to: Option<&str>, by: By) -> Result<(), Unset> {
    let (group, at, mut numbers) = (usize::from(place.group), usize::from(place.row), [0; MOST]);
    all.numbers(group, &mut numbers);
    if numbers[at] == NOT_HERE {
        return Err(Unset::NotFound);
    }
    let Row { kind, asks, page, .. } = table.row(at).ok_or(Unset::NotFound)?;
    if asks.is_some() && by != By::Person {
        return Err(Unset::OnlyForPerson(page.unwrap_or_default()));
    }
    let to = match (to, kind) {
        (Some(text), kind) => kind.read(text),
        (None, Kind::Text { .. }) => Some(Plain::Text(all.new_text(group, at))),
        (None, _) => {
            let mut new = [0; MOST];
            all.new_numbers(group, &mut new);
            Some(Plain::Number(new[at]))
        }
    };
    let is_set = match to {
        None => false,
        Some(Plain::Text(text)) => all.put_text(group, at, text),
        Some(Plain::Number(number)) => {
            numbers[at] = number;
            all.take(group, &numbers);
            all.numbers(group, &mut numbers);
            numbers[at] == number
        }
    };
    if is_set { Ok(()) } else { Err(Unset::Invalid(kind)) }
}

/// Where a setting is: its group in the list, and its row in the table of that.
#[derive(Clone, Copy)]
pub struct Place {
    group: u8,
    row: u8,
}

impl Place {
    /// Of the setting with this name, such as "lock.after".
    fn find(list: &[Group], name: &str) -> Option<Self> {
        let (wanted, key) = name.split_once('.')?;
        let group = list.iter().position(|group| group.name == wanted)?;
        let row = list[group].table.rows().position(|row| row.key == key)?;
        Some(Self { group: group as u8, row: row as u8 })
    }

    /// For a program that names the setting itself, such as "lock.after". A name that there is not does not compile.
    pub const fn of<L: Listed>(name: &str) -> Self {
        let mut group = 0;
        while group < L::GROUPS.len() {
            let (of, mut table, mut row) = (L::GROUPS[group].name, *L::GROUPS[group].table, 0);
            while let Some(Row { key, .. }) = table.pop() {
                if is_called(name.as_bytes(), of.as_bytes(), key.as_bytes()) {
                    return Self { group: group as u8, row };
                }
                row += 1;
            }
            group += 1;
        }
        panic!("there is no such setting")
    }

    pub const fn kind<L: Listed>(self) -> Kind {
        match L::GROUPS[self.group as usize].table.row(self.row as usize) {
            Some(row) => row.kind,
            None => panic!("there is no such setting"),
        }
    }

    /// What it is now, where it is no text: see [`Plain::Number`].
    pub fn number(self, all: &dyn Grouped) -> i32 {
        let mut numbers = [0; MOST];
        all.numbers(self.group.into(), &mut numbers);
        numbers[usize::from(self.row)]
    }

    /// Makes it what comes so many after it. A choice goes round, and a number stops at its ends.
    pub fn step<G: Grouped + Listed>(self, all: &mut G, steps: i32) {
        let (group, mut numbers) = (usize::from(self.group), [0; MOST]);
        all.numbers(group, &mut numbers);
        let number = &mut numbers[usize::from(self.row)];
        *number = match self.kind::<G>() {
            Kind::Switch => i32::from(*number == 0),
            Kind::Choice(keys) => (*number + steps).rem_euclid(keys.len() as i32),
            Kind::Number { least, most, step } => number.saturating_add(steps * step).clamp(least, most),
            Kind::Color | Kind::Text { .. } => *number,
        };
        all.take(group, &numbers);
    }
}

/// Whether the name is that of the group and then, after a dot, the key.
const fn is_called(name: &[u8], group: &[u8], key: &[u8]) -> bool {
    let mut at = 0;
    while at < name.len() {
        let wanted = match at {
            at if at < group.len() => group[at],
            at if at == group.len() => b'.',
            at if at - group.len() <= key.len() => key[at - group.len() - 1],
            _ => return false,
        };
        if name[at] != wanted {
            return false;
        }
        at += 1;
    }
    name.len() == group.len() + 1 + key.len()
}

/// Goes over all settings of one or two [`Groups`] without asking what they are now, which is quick: one after the other in
/// the order of [`Groups::each`], and then from the first one again.
pub struct Walk {
    lists: [&'static [Group]; 2],
    /// How many there were since the first one.
    passed: usize,
    list: usize,
    /// Of the next one.
    place: Place,
    /// From the next one on.
    table: Table,
}

/// A setting that a [`Walk`] came to.
pub struct Known {
    /// How many there are before it.
    pub at: usize,
    /// Which of the two [`Groups`] has it.
    pub list: usize,
    pub place: Place,
    pub group: &'static str,
    pub row: Row,
}

impl Walk {
    pub const fn new(lists: [&'static [Group]; 2]) -> Self {
        let place = Place { group: 0, row: 0 };
        let mut walk = Self { lists, passed: 0, list: 0, place, table: Table::EMPTY };
        walk.begin(0, 0);
        walk
    }

    /// How many there are before the next one.
    pub const fn passed(&self) -> usize {
        self.passed
    }

    const fn begin(&mut self, list: usize, group: u8) {
        (self.list, self.place) = (list, Place { group, row: 0 });
        self.table = match self.lists[list].split_at_checked(group as usize) {
            Some((_, [group, ..])) => *group.table,
            _ => Table::EMPTY,
        };
    }
}

impl Iterator for Walk {
    type Item = Known;

    /// There is none once after the last one.
    fn next(&mut self) -> Option<Known> {
        loop {
            let Place { group, .. } = self.place;
            if let (Some(of), Some(row)) = (self.lists[self.list].get(usize::from(group)), self.table.pop()) {
                let known = Known { at: self.passed, list: self.list, place: self.place, group: of.name, row };
                (self.passed, self.place.row) = (self.passed + 1, self.place.row + 1);
                return Some(known);
            }
            if usize::from(group) + 1 < self.lists[self.list].len() {
                self.begin(self.list, group + 1);
            } else if self.list + 1 < self.lists.len() {
                self.begin(self.list + 1, 0);
            } else {
                self.passed = 0;
                self.begin(0, 0);
                return None;
            }
        }
    }
}

/// Gives the settings of a group that the device has, or only this one.
fn tell(
    of: &Group,
    all: &dyn Grouped,
    group: usize,
    only: Option<usize>,
    give: &mut dyn FnMut(&'static str, &Setting<'_>),
) {
    let (mut numbers, mut new) = ([0; MOST], [0; MOST]);
    all.numbers(group, &mut numbers);
    all.new_numbers(group, &mut new);
    for (at, Row { key, kind, asks, counts, page }) in of.table.rows().enumerate() {
        if numbers[at] == NOT_HERE || only.is_some_and(|only| only != at) {
            continue;
        }
        let (plain, first) = match kind {
            Kind::Text { .. } => (Plain::Text(all.text(group, at)), Plain::Text(all.new_text(group, at))),
            _ => (Plain::Number(numbers[at]), Plain::Number(new[at])),
        };
        let (mut room, mut first_room) = (Text::EMPTY, Text::EMPTY);
        let (now, first) = (kind.say(plain, &mut room), kind.say(first, &mut first_room));
        let (page, is_only_for_person) = (page.unwrap_or_default(), asks.is_some());
        give(of.name, &Setting { key, kind, is_only_for_person, asks, page, counts, now, plain, first });
    }
}

/// Says that each of these fields has the settings of one group, whose name is that of the field. With `own "device"` after
/// the name of the type, that is the first group, and the type has the settings of it itself.
#[macro_export]
macro_rules! groups {
    ($name:ident $(own $own:literal)? { $($field:ident)* }) => {
        $crate::groups! { @all $name { $(own_group $own ())? $($field (stringify!($field)) (.$field))* } }
    };
    (@all $name:ident { $($group:ident $called:tt ($($path:tt)*))* }) => {
        impl $crate::options::Listed for $name {
            const GROUPS: &'static [$crate::options::Group] = &[$($crate::options::Group {
                name: $called,
                table: $crate::options::table_of(|all: &$name| &(*all) $($path)*),
            }),*];

            const WORDS: &'static [&'static [$crate::options::Words]] =
                &[$($crate::options::words_of(|all: &$name| &(*all) $($path)*)),*];
        }

        impl $crate::options::Grouped for $name {
            fn numbers(&self, group: usize, into: &mut $crate::options::Numbers) {
                $crate::by_place!(group { $($group => $crate::Options::numbers(&(*self) $($path)*, into),)* } else {})
            }

            fn new_numbers(&self, group: usize, into: &mut $crate::options::Numbers) {
                $crate::by_place!(group { $($group => $crate::Options::numbers(
                    const { $crate::options::new_of(|all: &$name| &(*all) $($path)*) },
                    into,
                ),)* } else {})
            }

            fn take(&mut self, group: usize, from: &$crate::options::Numbers) {
                $crate::by_place!(group { $($group => $crate::Options::take(&mut (*self) $($path)*, from),)* } else {})
            }

            fn text(&self, group: usize, at: usize) -> &str {
                $crate::by_place!(group { $($group => $crate::Options::text(&(*self) $($path)*, at),)* } else { "" })
            }

            fn new_text(&self, group: usize, at: usize) -> &'static str {
                $crate::by_place!(group { $($group => $crate::Options::text(
                    const { $crate::options::new_of(|all: &$name| &(*all) $($path)*) },
                    at,
                ),)* } else { "" })
            }

            fn put_text(&mut self, group: usize, at: usize, text: &str) -> bool {
                $crate::by_place!(group {
                    $($group => $crate::Options::put_text(&mut (*self) $($path)*, at, text),)*
                } else { false })
            }
        }
    };
}

/// What stands at this place in the list, or the last one after its end.
#[doc(hidden)]
#[macro_export]
macro_rules! by_place {
    ($at:ident { $($field:ident => $what:expr,)* } else $none:block) => {{
        #[allow(non_camel_case_types, dead_code)]
        enum Place {
            $($field,)*
        }
        match $at {
            $(at if at == Place::$field as usize => $what,)*
            _ => $none,
        }
    }};
}

/// For an area without settings.
#[derive(Default, Stays)]
pub struct NoOptions;

impl NoOptions {
    /// For whatever is kept in the place of the settings of an area that has none.
    pub const TABLE: &'static Table = &Table::EMPTY;
}

impl Described for NoOptions {
    const TABLE: &'static Table = Self::TABLE;
    const WORDS: &'static [Words] = &[];
    const NEW: &'static Self = &Self;
    type New = Self;
}

impl Listed for NoOptions {
    const GROUPS: &'static [Group] = &[];
    const WORDS: &'static [&'static [Words]] = &[];
}

impl Options for NoOptions {
    fn numbers(&self, _: &mut Numbers) {}

    fn take(&mut self, _: &Numbers) {}
}

impl Groups for NoOptions {
    fn groups(&self) -> &'static [Group] {
        &[]
    }

    fn each(&self, _: &mut dyn FnMut(&'static str, &Setting<'_>)) {}

    fn find(&self, _: &str, _: &mut dyn FnMut(&Setting<'_>)) {}

    fn put(&mut self, _: Place, _: Option<&str>, _: By) -> Result<(), Unset> {
        Err(Unset::NotFound)
    }
}

/// The settings of a group, each with what it is until somebody changes it, which is a constant, and what the person
/// reads. The name of the field is its key.
///
/// - `on "settings.lock"`, after the name of the type, is the screen where the person changes them. Without it, it is the
///   first screen of the area.
/// - `@person` is for one that only the person may change.
/// - `@next_connection` and `@next_start` are for one that does not count at once.
///
/// ```
/// # use oxiflipper_ui::{Both, By, Groups as _, options::Number};
/// oxiflipper_ui::options! {
///     pub struct Times {
///         /// Whether a key that nobody knows is kept as it was heard.
///         pub keeps_unknown: bool = true => Both("Keep unknown", "Guardar tudo"),
///         pub times: Number<1, 9> = Number::near(3) => @person Both("Send", "Enviar"),
///     }
/// }
/// #[derive(Default)]
/// struct All {
///     sent: Times,
/// }
/// oxiflipper_ui::groups! { All { sent } }
///
/// let mut all = All::default();
/// assert!(all.set("sent.keeps_unknown", Some("off"), By::Agent).is_ok() && !all.sent.keeps_unknown);
/// assert!(all.set("sent.times", Some("4"), By::Agent).is_err() && all.sent.times.get() == 3);
/// ```
#[macro_export]
macro_rules! options {
    (@words $kind:ty, $words:expr) => {
        $crate::options::Words { of: $words, values: <$kind as $crate::options::Value>::WORDS }
    };
    (@asks $kind:ty, $words:expr,) => { ::core::option::Option::None };
    (@asks $kind:ty, $words:expr, person $($mark:ident)*) => {
        ::core::option::Option::Some(&$crate::options!(@words $kind, $words))
    };
    (@asks $kind:ty, $words:expr, $other:ident $($mark:ident)*) => { $crate::options!(@asks $kind, $words, $($mark)*) };
    (@counts) => { $crate::options::Counts::AtOnce };
    (@counts next_connection $($mark:ident)*) => { $crate::options::Counts::NextConnection };
    (@counts next_start $($mark:ident)*) => { $crate::options::Counts::NextStart };
    (@counts person $($mark:ident)*) => { $crate::options!(@counts $($mark)*) };
    ($(#[$note:meta])* $sight:vis struct $name:ident $(on $page:literal)? {
        $($(#[$about:meta])* $seen:vis $field:ident: $kind:ty = $first:expr => $(@$mark:ident)* $words:expr),* $(,)?
    }) => {
        $(#[$note])*
        #[derive($crate::Stays)]
        #[stays($crate::Stays)]
        $sight struct $name {
            $($(#[$about])* $seen $field: $kind,)*
        }

        impl $name {
            /// Where the person changes them.
            pub const PAGE: &'static str = concat!($($page)?);

            /// Until somebody changes them.
            pub const FIRST: Self = Self { $($field: $first,)* };
        }

        impl ::core::default::Default for $name {
            fn default() -> Self {
                Self::FIRST
            }
        }

        impl $crate::options::Described for $name {
            const TABLE: &'static $crate::options::Table = &$crate::table!($name::PAGE, [$($crate::options::Row {
                key: stringify!($field),
                kind: <$kind as $crate::options::Value>::KIND,
                asks: $crate::options!(@asks $kind, $words, $($mark)*),
                counts: $crate::options!(@counts $($mark)*),
                page: None,
            }),*]);

            const WORDS: &'static [$crate::options::Words] = &[$($crate::options!(@words $kind, $words)),*];

            const NEW: &'static Self = &Self::FIRST;
            type New = Self;
        }

        const _: () = {
            #[allow(non_camel_case_types)]
            enum Place {
                $($field,)*
            }

            impl $crate::Options for $name {
                fn numbers(&self, into: &mut $crate::options::Numbers) {
                    $(into[Place::$field as usize] = $crate::options::Value::number(&self.$field);)*
                }

                fn take(&mut self, from: &$crate::options::Numbers) {
                    $(if let Some(value) = $crate::options::Value::from_number(from[Place::$field as usize]) {
                        self.$field = value;
                    })*
                }

                fn text(&self, at: usize) -> &str {
                    match at {
                        $(at if at == Place::$field as usize => $crate::options::Value::text(&self.$field),)*
                        _ => "",
                    }
                }

                fn put_text(&mut self, at: usize, text: &str) -> bool {
                    match at {
                        $(at if at == Place::$field as usize => {
                            $crate::options::Value::from_text(text).map(|value| self.$field = value).is_some()
                        })*
                        _ => false,
                    }
                }
            }
        };
    };
}
