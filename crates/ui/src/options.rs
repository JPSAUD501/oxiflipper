// SPDX-License-Identifier: GPL-3.0-only

//! The settings, of the device and of each area. The screen, a program and the file where they are kept all go through the
//! same definition: what a setting is called, what can be said for it, when it counts, and who may change it.

use oxiflipper_design::Text;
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
        let words = keys.iter().zip(self.values).find(|(key, _)| **key == value);
        words.map_or(value, |(_, words)| words.of(language))
    }
}

/// What can be said for a setting. A program gets this, also when it said something else.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// "on" or "off".
    Switch,
    /// One of a few, by its key.
    Choice(&'static [&'static str]),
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
            Self::Choice(keys) => keys.iter().position(|key| *key == text)? as i32,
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

    /// Gives a value as a text, and [`Kind::read`] takes the same.
    pub fn say(self, value: Plain<'_>, give: &mut dyn FnMut(&str)) {
        match (self, value) {
            (_, Plain::Text(text)) => give(text),
            (Self::Switch, Plain::Number(number)) => give(if number == 0 { "off" } else { "on" }),
            (Self::Choice(keys), Plain::Number(at)) => give(keys.get(at as usize).copied().unwrap_or_default()),
            (Self::Color, Plain::Number(color)) => give(Text::<12>::from_format(format_args!("#{color:06X}")).as_str()),
            (_, Plain::Number(number)) => give(Text::<12>::from_format(format_args!("{number}")).as_str()),
        }
    }
}

/// What a setting is, as a type that cannot be anything that makes no sense.
pub trait Value: Sized {
    const KIND: Kind;

    /// See [`Words::values`].
    const WORDS: &'static [Both] = &[];

    fn plain(&self) -> Plain<'_>;

    /// From what its [`Kind`] allows. There is none for what is still wrong with that.
    fn from_plain(value: Plain<'_>) -> Option<Self>;

    /// Gives it as a text, and [`Value::read`] takes the same.
    fn say(&self, give: &mut dyn FnMut(&str)) {
        Self::KIND.say(self.plain(), give);
    }

    /// There is none for what its [`Kind`] does not allow.
    fn read(text: &str) -> Option<Self> {
        Self::KIND.read(text).and_then(Self::from_plain)
    }
}

/// A [`Value`] in its place, whatever its type. So each type has its code once, however many settings are of it.
#[doc(hidden)]
pub trait Field {
    fn as_plain(&self) -> Plain<'_>;

    /// Says whether it is that now.
    fn take(&mut self, to: Plain<'_>) -> bool;
}

impl<V: Value> Field for V {
    fn as_plain(&self) -> Plain<'_> {
        self.plain()
    }

    fn take(&mut self, to: Plain<'_>) -> bool {
        V::from_plain(to).map(|to| *self = to).is_some()
    }
}

/// One of a few ways to have something. [`choice!`](crate::choice) makes one of an enum.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    /// The key of each, in the order of [`Choice::ALL`].
    const KEYS: &'static [&'static str];

    /// What the person reads for each, in the same order.
    const WORDS: &'static [Both];

    /// Its place among [`Choice::ALL`].
    fn place(self) -> usize {
        Self::ALL.iter().position(|one| *one == self).unwrap_or(0)
    }

    /// The same in every language: "as_heard".
    fn key(self) -> &'static str {
        Self::KEYS.get(self.place()).copied().unwrap_or_default()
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
            const KEYS: &'static [&'static str] = &[$($key),*];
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
        }
    };
}

impl<C: Choice> Value for C {
    const KIND: Kind = {
        assert!(C::ALL.len() == C::KEYS.len() && C::ALL.len() == <C as Choice>::WORDS.len(), "each has a name");
        Kind::Choice(C::KEYS)
    };

    const WORDS: &'static [Both] = <C as Choice>::WORDS;

    fn plain(&self) -> Plain<'_> {
        Plain::Number(self.place() as i32)
    }

    fn from_plain(value: Plain<'_>) -> Option<Self> {
        let Plain::Number(at) = value else { return None };
        Self::ALL.get(at as usize).copied()
    }
}

impl Value for bool {
    const KIND: Kind = Kind::Switch;

    fn plain(&self) -> Plain<'_> {
        Plain::Number((*self).into())
    }

    fn from_plain(value: Plain<'_>) -> Option<Self> {
        let Plain::Number(is_on) = value else { return None };
        Some(is_on != 0)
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

    fn plain(&self) -> Plain<'_> {
        Plain::Number(self.0)
    }

    fn from_plain(value: Plain<'_>) -> Option<Self> {
        let Plain::Number(number) = value else { return None };
        Some(Self::near(number))
    }
}

/// The longest text that a setting can be, in bytes. A line of the file has room for it.
pub const LONGEST: usize = 96;

impl<const MOST: usize> Value for Text<MOST> {
    const KIND: Kind = {
        assert!(MOST <= LONGEST, "a line of the file has no room for it");
        Kind::Text { least: 0, most: MOST }
    };

    fn plain(&self) -> Plain<'_> {
        Plain::Text(self.as_str())
    }

    fn from_plain(value: Plain<'_>) -> Option<Self> {
        let Plain::Text(text) = value else { return None };
        Self::whole(text)
    }
}

/// A color: red, green and blue.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Rgb(pub [u8; 3]);

impl Value for Rgb {
    const KIND: Kind = Kind::Color;

    fn plain(&self) -> Plain<'_> {
        let [red, green, blue] = self.0;
        Plain::Number(i32::from_be_bytes([0, red, green, blue]))
    }

    fn from_plain(value: Plain<'_>) -> Option<Self> {
        let Plain::Number(color) = value else { return None };
        let [_, red, green, blue] = color.to_be_bytes();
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
    pub kind: &'static Kind,
    /// Only the person may change it, and this is what a question says for it.
    pub asks: Option<&'static Words>,
    pub counts: Counts,
}

/// The settings of a group, before there is a value.
pub struct Table {
    pub page: Page,
    pub rows: &'static [Row],
    /// What each is until somebody changes it.
    pub first: &'static (dyn Options + Sync),
}

/// The [`Setting::page`] of the settings of a group.
#[derive(Clone, Copy, Debug)]
pub enum Page {
    One(&'static str),
    /// Each has its own.
    Each(&'static [&'static str]),
}

impl Page {
    fn of(self, at: usize) -> &'static str {
        match self {
            Self::One(page) => page,
            Self::Each(pages) => pages.get(at).copied().unwrap_or_default(),
        }
    }
}

/// The values of the settings of a group, by their places in its [`Table`]. [`options!`](crate::options) makes one.
pub trait Options {
    /// There is none for one that this device does not have.
    fn value(&self, at: usize) -> Option<Plain<'_>>;

    /// Changes one to what its [`Kind`] allows. Says whether it is that now.
    fn change(&mut self, at: usize, to: Plain<'_>) -> bool;
}

/// What is known of the settings of an area before there are any. It is not in [`Options`], which is used as a `dyn`.
pub trait Described {
    const TABLE: &'static Table;

    /// For each of its rows.
    const WORDS: &'static [Words];
}

/// The settings of several groups, each with a name of its own: those of an area have the name of the area.
/// [`groups!`](crate::groups) makes one from a struct with a field for each.
pub trait Groups {
    /// Gives each one with the name of its group.
    fn each(&self, give: &mut dyn FnMut(&'static str, &Setting<'_>));

    /// Gives the one with this name, such as "lock.after". Only that one is made into texts, so a list can ask for each of
    /// its rows in every picture.
    fn find(&self, name: &str, give: &mut dyn FnMut(&Setting<'_>));

    /// Changes one by its name, "infrared.kind", or gives it its first value back when `to` says nothing. Whoever kept the
    /// settings brings them back as the person, who chose them.
    fn set(&mut self, name: &str, to: Option<&str>, by: By) -> Result<(), Unset>;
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
    let (group, row) = place_of(L::GROUPS, name)?;
    L::WORDS.get(group)?.get(row)
}

/// The values of each group, by its place in [`Listed::GROUPS`].
#[doc(hidden)]
pub trait Grouped {
    fn group(&self, at: usize) -> Option<&dyn Options>;

    fn group_mut(&mut self, at: usize) -> Option<&mut dyn Options>;
}

/// [`Described::TABLE`] of a field, whose type a macro does not know.
#[doc(hidden)]
pub const fn table_of<S, O: Described>(_: fn(&S) -> &O) -> &'static Table {
    O::TABLE
}

/// [`Described::WORDS`] of a field.
#[doc(hidden)]
pub const fn words_of<S, O: Described>(_: fn(&S) -> &O) -> &'static [Words] {
    assert!(O::WORDS.len() == O::TABLE.rows.len(), "each setting has its words");
    O::WORDS
}

/// [`Groups::each`] for all that has groups.
#[doc(hidden)]
pub fn each(list: &'static [Group], all: &dyn Grouped, give: &mut dyn FnMut(&'static str, &Setting<'_>)) {
    for (at, group) in list.iter().enumerate() {
        let Some(values) = all.group(at) else { continue };
        for row in 0..group.table.rows.len() {
            tell(group.table, values, row, &mut |setting| give(group.name, setting));
        }
    }
}

/// [`Groups::find`] for all that has groups.
#[doc(hidden)]
pub fn find(list: &'static [Group], all: &dyn Grouped, name: &str, give: &mut dyn FnMut(&Setting<'_>)) {
    if let Some((group, row)) = place_of(list, name)
        && let (Some(of), Some(values)) = (list.get(group), all.group(group))
    {
        tell(of.table, values, row, give);
    }
}

/// [`Groups::set`] for all that has groups.
#[doc(hidden)]
pub fn set(list: &'static [Group], all: &mut dyn Grouped, name: &str, to: Option<&str>, by: By) -> Result<(), Unset> {
    let (group, at) = place_of(list, name).ok_or(Unset::NotFound)?;
    let table = list[group].table;
    let values = all.group_mut(group).filter(|values| values.value(at).is_some()).ok_or(Unset::NotFound)?;
    let row = &table.rows[at];
    if row.asks.is_some() && by != By::Person {
        return Err(Unset::OnlyForPerson(table.page.of(at)));
    }
    let to = to.map_or_else(|| table.first.value(at), |text| row.kind.read(text));
    to.filter(|to| values.change(at, *to)).map(|_| ()).ok_or(Unset::Invalid(*row.kind))
}

/// The place of a group in the list, and that of the setting in its table.
fn place_of(list: &[Group], name: &str) -> Option<(usize, usize)> {
    let (wanted, key) = name.split_once('.')?;
    let group = list.iter().position(|group| group.name == wanted)?;
    Some((group, list[group].table.rows.iter().position(|row| row.key == key)?))
}

/// Gives a setting with both of its values as texts, when the device has it.
fn tell(table: &Table, values: &dyn Options, at: usize, give: &mut dyn FnMut(&Setting<'_>)) {
    let &Row { key, kind, asks, counts } = &table.rows[at];
    let (Some(now), Some(first)) = (values.value(at), table.first.value(at)) else { return };
    let page = table.page.of(at);
    kind.say(first, &mut |first| {
        kind.say(now, &mut |now| {
            give(&Setting { key, kind: *kind, is_only_for_person: asks.is_some(), asks, page, counts, now, first });
        });
    });
}

/// Says that each of these fields has the settings of one group, whose name is that of the field.
#[macro_export]
macro_rules! groups {
    ($name:ident { $($field:ident)* }) => {
        impl $crate::options::Listed for $name {
            const GROUPS: &'static [$crate::options::Group] = &[$($crate::options::Group {
                name: stringify!($field),
                table: $crate::options::table_of(|all: &$name| &all.$field),
            }),*];

            const WORDS: &'static [&'static [$crate::options::Words]] =
                &[$($crate::options::words_of(|all: &$name| &all.$field)),*];
        }

        impl $crate::options::Grouped for $name {
            fn group(&self, at: usize) -> ::core::option::Option<&dyn $crate::Options> {
                $crate::by_place!(at { $($field => &self.$field,)* })
            }

            fn group_mut(&mut self, at: usize) -> ::core::option::Option<&mut dyn $crate::Options> {
                $crate::by_place!(at { $($field => &mut self.$field,)* })
            }
        }

        impl $crate::Groups for $name {
            fn each(&self, give: &mut dyn FnMut(&'static str, &$crate::options::Setting<'_>)) {
                $crate::options::each(<Self as $crate::options::Listed>::GROUPS, self, give);
            }

            fn find(&self, name: &str, give: &mut dyn FnMut(&$crate::options::Setting<'_>)) {
                $crate::options::find(<Self as $crate::options::Listed>::GROUPS, self, name, give);
            }

            fn set(
                &mut self,
                name: &str,
                to: Option<&str>,
                by: $crate::By,
            ) -> Result<(), $crate::options::Unset> {
                $crate::options::set(<Self as $crate::options::Listed>::GROUPS, self, name, to, by)
            }
        }
    };
}

/// What stands at this place in the list, or none after its end.
#[doc(hidden)]
#[macro_export]
macro_rules! by_place {
    ($at:ident { $($field:ident => $what:expr,)* }) => {{
        #[allow(non_camel_case_types, dead_code)]
        enum Place {
            $($field,)*
        }
        match $at {
            $(at if at == Place::$field as usize => Some($what),)*
            _ => None,
        }
    }};
}

/// For an area without settings.
#[derive(Default, Stays)]
pub struct NoOptions;

impl NoOptions {
    /// For whatever is kept in the place of the settings of an area that has none.
    pub const TABLE: &'static Table = &Table { page: Page::One(""), rows: &[], first: &Self };
}

impl Described for NoOptions {
    const TABLE: &'static Table = Self::TABLE;
    const WORDS: &'static [Words] = &[];
}

impl Listed for NoOptions {
    const GROUPS: &'static [Group] = &[];
    const WORDS: &'static [&'static [Words]] = &[];
}

impl Options for NoOptions {
    fn value(&self, _: usize) -> Option<Plain<'_>> {
        None
    }

    fn change(&mut self, _: usize, _: Plain<'_>) -> bool {
        false
    }
}

impl Groups for NoOptions {
    fn each(&self, _: &mut dyn FnMut(&'static str, &Setting<'_>)) {}

    fn find(&self, _: &str, _: &mut dyn FnMut(&Setting<'_>)) {}

    fn set(&mut self, _: &str, _: Option<&str>, _: By) -> Result<(), Unset> {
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
            const TABLE: &'static $crate::options::Table = &$crate::options::Table {
                page: $crate::options::Page::One(Self::PAGE),
                rows: &[$($crate::options::Row {
                    key: stringify!($field),
                    kind: &<$kind as $crate::options::Value>::KIND,
                    asks: $crate::options!(@asks $kind, $words, $($mark)*),
                    counts: $crate::options!(@counts $($mark)*),
                }),*],
                first: &Self::FIRST,
            };

            const WORDS: &'static [$crate::options::Words] = &[$($crate::options!(@words $kind, $words)),*];
        }

        impl $crate::Options for $name {
            fn value(&self, at: usize) -> Option<$crate::options::Plain<'_>> {
                let field: Option<&dyn $crate::options::Field> = $crate::by_place!(at { $($field => &self.$field,)* });
                field.map($crate::options::Field::as_plain)
            }

            fn change(&mut self, at: usize, to: $crate::options::Plain<'_>) -> bool {
                let field: Option<&mut dyn $crate::options::Field> =
                    $crate::by_place!(at { $($field => &mut self.$field,)* });
                field.is_some_and(|field| field.take(to))
            }
        }
    };
}
