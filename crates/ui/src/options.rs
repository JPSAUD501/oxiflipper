// SPDX-License-Identifier: GPL-3.0-only

//! The settings, of the device and of each area. The screen, a program and the file where they are kept all go through the
//! same definition: what a setting is called, what can be said for it, when it counts, and who may change it.

use oxiflipper_design::Text;
use oxiflipper_stays::Stays;

use crate::{words::Both, work::By};

/// What the rest of the device knows about a setting, and what it is now.
#[derive(Clone, Copy, Debug)]
pub struct Setting<'a> {
    /// The same in every language, and never another one: "kind". With the name of its group it is "infrared.kind".
    pub key: &'static str,
    /// What the person reads.
    pub words: Both,
    pub kind: Kind,
    /// Whether a program may read it and not change it, because it would let the program do more than the person did.
    pub is_only_for_person: bool,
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

/// What can be said for a setting. A program gets this, also when it said something else.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// "on" or "off".
    Switch,
    /// One of a few, by its key. It gives each one with what the person reads, and none after the last.
    Choice(fn(usize) -> Option<(&'static str, Both)>),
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

/// What a setting is, as a type that cannot be anything that makes no sense.
pub trait Value: Sized {
    const KIND: Kind;

    /// Gives it as a text, and [`Value::read`] takes the same.
    fn say(&self, give: &mut dyn FnMut(&str));

    /// There is none for what its [`Kind`] does not allow.
    fn read(text: &str) -> Option<Self>;
}

/// One of a few ways to have something.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    /// The same in every language: "as_heard".
    fn key(self) -> &'static str;

    /// What the person reads.
    fn words(self) -> Both;
}

impl<C: Choice> Value for C {
    const KIND: Kind = Kind::Choice(|at| C::ALL.get(at).map(|choice| (choice.key(), choice.words())));

    fn say(&self, give: &mut dyn FnMut(&str)) {
        give(self.key());
    }

    fn read(text: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|choice| choice.key() == text)
    }
}

impl Value for bool {
    const KIND: Kind = Kind::Switch;

    fn say(&self, give: &mut dyn FnMut(&str)) {
        give(if *self { "on" } else { "off" });
    }

    fn read(text: &str) -> Option<Self> {
        match text {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        }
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

    fn say(&self, give: &mut dyn FnMut(&str)) {
        give(Text::<12>::from_format(format_args!("{}", self.0)).as_str());
    }

    fn read(text: &str) -> Option<Self> {
        let number = text.parse().ok()?;
        Some(Self::near(number)).filter(|near| near.0 == number)
    }
}

/// The longest text that a setting can be, in bytes. A line of the file has room for it.
pub const LONGEST: usize = 96;

impl<const MOST: usize> Value for Text<MOST> {
    const KIND: Kind = {
        assert!(MOST <= LONGEST, "a line of the file has no room for it");
        Kind::Text { least: 0, most: MOST }
    };

    fn say(&self, give: &mut dyn FnMut(&str)) {
        give(self.as_str());
    }

    fn read(text: &str) -> Option<Self> {
        Self::whole(text).filter(|text| !text.as_str().contains(char::is_control))
    }
}

/// A color: red, green and blue.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Rgb(pub [u8; 3]);

impl Value for Rgb {
    const KIND: Kind = Kind::Color;

    fn say(&self, give: &mut dyn FnMut(&str)) {
        let [red, green, blue] = self.0;
        give(Text::<7>::from_format(format_args!("#{red:02X}{green:02X}{blue:02X}")).as_str());
    }

    fn read(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#').filter(|digits| digits.len() == 6)?;
        let digits = digits.bytes().all(|digit| digit.is_ascii_hexdigit()).then_some(digits)?;
        let [_, red, green, blue] = u32::from_str_radix(digits, 16).ok()?.to_be_bytes();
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

/// All the settings of an area. [`options!`](crate::options) makes one.
pub trait Options {
    fn each(&self, give: &mut dyn FnMut(&Setting<'_>));

    /// Changes one by its key, or gives it its first value back when `to` says nothing. Whoever kept the settings brings
    /// them back as the person, who chose them.
    fn set(&mut self, key: &str, to: Option<&str>, by: By) -> Result<(), Unset>;
}

/// What is known of the settings of an area before there are any. It is not in [`Options`], which is used as a `dyn`.
pub trait Described {
    /// Without a value, in the order of [`Options::each`].
    const ALL: &'static [Setting<'static>];
}

/// The settings of several groups, each with a name of its own: those of an area have the name of the area.
/// [`groups!`](crate::groups) makes one from a struct with a field for each.
pub trait Groups {
    /// Gives each one with the name of its group.
    fn each(&self, give: &mut dyn FnMut(&'static str, &Setting<'_>));

    /// The same as [`Options::set`], with the name of the group: "infrared.kind".
    fn set(&mut self, name: &str, to: Option<&str>, by: By) -> Result<(), Unset>;
}

/// The settings of a group, as [`Described::ALL`] has them.
#[derive(Clone, Copy, Debug)]
pub struct Group {
    pub name: &'static str,
    pub settings: &'static [Setting<'static>],
}

/// All that a [`Groups`] has, for whoever counts what they can take before the program runs.
pub trait Listed {
    const GROUPS: &'static [Group];
}

/// [`Described::ALL`] of a field, whose type a macro does not know.
#[doc(hidden)]
pub const fn all_of<S, O: Described>(_: fn(&S) -> &O) -> &'static [Setting<'static>] {
    O::ALL
}

/// Says that each of these fields has the settings of one group, whose name is that of the field.
#[macro_export]
macro_rules! groups {
    ($name:ident { $($field:ident)* }) => {
        impl $crate::options::Listed for $name {
            const GROUPS: &'static [$crate::options::Group] = &[$($crate::options::Group {
                name: stringify!($field),
                settings: $crate::options::all_of(|all: &$name| &all.$field),
            }),*];
        }

        impl $crate::Groups for $name {
            fn each(&self, give: &mut dyn FnMut(&'static str, &$crate::options::Setting<'_>)) {
                $($crate::Options::each(&self.$field, &mut |setting| give(stringify!($field), setting));)*
            }

            fn set(
                &mut self,
                name: &str,
                to: Option<&str>,
                by: $crate::By,
            ) -> Result<(), $crate::options::Unset> {
                match name.split_once('.') {
                    $(Some((stringify!($field), key)) => $crate::Options::set(&mut self.$field, key, to, by),)*
                    _ => Err($crate::options::Unset::NotFound),
                }
            }
        }
    };
}

/// For an area without settings.
#[derive(Default, Stays)]
pub struct NoOptions;

impl Described for NoOptions {
    const ALL: &'static [Setting<'static>] = &[];
}

impl Options for NoOptions {
    fn each(&self, _: &mut dyn FnMut(&Setting<'_>)) {}

    fn set(&mut self, _: &str, _: Option<&str>, _: By) -> Result<(), Unset> {
        Err(Unset::NotFound)
    }
}

impl Groups for NoOptions {
    fn each(&self, _: &mut dyn FnMut(&'static str, &Setting<'_>)) {}

    fn set(&mut self, _: &str, _: Option<&str>, _: By) -> Result<(), Unset> {
        Err(Unset::NotFound)
    }
}

/// What was said for a setting, or its first value.
pub fn read<V: Value>(to: Option<&str>, first: V) -> Result<V, Unset> {
    to.map_or(Some(first), V::read).ok_or(Unset::Invalid(V::KIND))
}

/// Gives a setting with both of its values as texts. It is there once for each kind of value: inside of each group it
/// takes 5 KB more.
#[doc(hidden)]
#[inline(never)]
pub fn give<V: Value>(setting: &Setting<'_>, now: &V, first: &V, give: &mut dyn FnMut(&Setting<'_>)) {
    now.say(&mut |now| first.say(&mut |first| give(&Setting { now, first, ..*setting })));
}

/// The settings of a group, each with what it is until somebody changes it, and what the person reads. The name of the
/// field is its key.
///
/// - `on "settings.lock"`, after the name of the type, is the screen where the person changes them. Without it, it is the
///   first screen of the area.
/// - `@person` is for one that only the person may change.
/// - `@next_connection` and `@next_start` are for one that does not count at once.
///
/// ```
/// # use oxiflipper_ui::{Both, By, Options as _, options::Number};
/// oxiflipper_ui::options! {
///     pub struct Settings {
///         /// Whether a key that nobody knows is kept as it was heard.
///         pub keeps_unknown: bool = true => Both("Keep unknown", "Guardar tudo"),
///         pub times: Number<1, 9> = Number::near(3) => @person Both("Send", "Enviar"),
///     }
/// }
/// let mut settings = Settings::default();
/// assert!(settings.set("keeps_unknown", Some("off"), By::Agent).is_ok() && !settings.keeps_unknown);
/// assert!(settings.set("times", Some("4"), By::Agent).is_err() && settings.times.get() == 3);
/// ```
#[macro_export]
macro_rules! options {
    (@is_person) => { false };
    (@is_person person $($mark:ident)*) => { true };
    (@is_person $other:ident $($mark:ident)*) => { $crate::options!(@is_person $($mark)*) };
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
        }

        impl ::core::default::Default for $name {
            fn default() -> Self {
                Self { $($field: $first,)* }
            }
        }

        impl $crate::options::Described for $name {
            const ALL: &'static [$crate::options::Setting<'static>] = &[$($crate::options::Setting {
                key: stringify!($field),
                words: $words,
                kind: <$kind as $crate::options::Value>::KIND,
                is_only_for_person: $crate::options!(@is_person $($mark)*),
                page: Self::PAGE,
                counts: $crate::options!(@counts $($mark)*),
                now: "",
                first: "",
            }),*];
        }

        impl $crate::Options for $name {
            fn each(&self, give: &mut dyn FnMut(&$crate::options::Setting<'_>)) {
                let mut all = <Self as $crate::options::Described>::ALL.iter();
                $(if let Some(setting) = all.next() {
                    $crate::options::give::<$kind>(setting, &self.$field, &$first, give);
                })*
            }

            fn set(&mut self, key: &str, to: Option<&str>, by: $crate::By) -> Result<(), $crate::options::Unset> {
                match key {
                    $(stringify!($field) => {
                        if $crate::options!(@is_person $($mark)*) && by != $crate::By::Person {
                            return Err($crate::options::Unset::OnlyForPerson(Self::PAGE));
                        }
                        self.$field = $crate::options::read::<$kind>(to, $first)?;
                        Ok(())
                    })*
                    _ => Err($crate::options::Unset::NotFound),
                }
            }
        }
    };
}
