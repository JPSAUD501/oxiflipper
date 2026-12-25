// SPDX-License-Identifier: GPL-3.0-only

//! The settings of an area. The screen, a program and the file where they are kept all know one by the same key and the
//! same words, which never change.

/// One of a few ways to have something.
pub trait Choice: Copy + PartialEq + 'static {
    const ALL: &'static [Self];

    /// The same in every language: "as_heard".
    fn key(self) -> &'static str;

    fn of(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|choice| choice.key() == key)
    }
}

impl Choice for bool {
    const ALL: &'static [Self] = &[false, true];

    fn key(self) -> &'static str {
        if self { "on" } else { "off" }
    }
}

/// All the settings of an area. [`options!`](crate::options) makes one.
pub trait Options {
    /// Gives each key with the word for what it is now.
    fn each(&self, give: &mut dyn FnMut(&'static str, &'static str));

    /// Says whether there is such a setting, and such a choice for it. Nothing changes if not.
    fn set(&mut self, key: &str, to: &str) -> bool;
}

/// For an area without settings.
#[derive(Default)]
pub struct NoOptions;

impl Options for NoOptions {
    fn each(&self, _: &mut dyn FnMut(&'static str, &'static str)) {}

    fn set(&mut self, _: &str, _: &str) -> bool {
        false
    }
}

/// The settings of an area, each with what it is until somebody changes it. The name of the field is its key.
///
/// ```
/// # use oxiflipper_ui::Options as _;
/// oxiflipper_ui::options! {
///     pub struct Settings {
///         /// Whether a key that nobody knows is kept as it was heard.
///         pub keeps_unknown: bool = true,
///     }
/// }
/// let mut settings = Settings::default();
/// assert!(settings.set("keeps_unknown", "off") && !settings.keeps_unknown);
/// ```
#[macro_export]
macro_rules! options {
    ($(#[$note:meta])* $sight:vis struct $name:ident {
        $($(#[$about:meta])* $seen:vis $field:ident: $kind:ty = $default:expr),* $(,)?
    }) => {
        $(#[$note])*
        $sight struct $name {
            $($(#[$about])* $seen $field: $kind,)*
        }

        impl ::core::default::Default for $name {
            fn default() -> Self {
                Self { $($field: $default,)* }
            }
        }

        impl $crate::Options for $name {
            fn each(&self, give: &mut dyn FnMut(&'static str, &'static str)) {
                $(give(stringify!($field), $crate::Choice::key(self.$field));)*
            }

            fn set(&mut self, key: &str, to: &str) -> bool {
                match key {
                    $(stringify!($field) => <$kind as $crate::Choice>::of(to).map(|to| self.$field = to).is_some(),)*
                    _ => false,
                }
            }
        }
    };
}
