// SPDX-License-Identifier: GPL-3.0-only

use core::{fmt, iter};

use crate::{Pack, Rows};

/// A list of names: what a machine or a person calls each of a few things. [`names!`](crate::names) makes one.
///
/// ```
/// use oxiflipper_packed::{Names, names};
///
/// const TIMES: Names = names!["10s", "30s", "never"];
///
/// assert_eq!((TIMES.get(1), TIMES.place("never"), TIMES.place("1h")), (Some("30s"), Some(2), None));
/// assert_eq!(TIMES.len(), 3);
/// ```
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Names(Rows);

impl Names {
    pub const NONE: Self = Self(Rows::NONE);

    /// Of rows in which nothing else is but the names, such as what `packed!(Names::write, LIST)` makes of a list that a
    /// constant puts together.
    pub const fn of(rows: Rows) -> Self {
        Self(rows)
    }

    pub const fn rows(self) -> Rows {
        self.0
    }

    /// One of them.
    pub const fn write<const ROOM: usize>(name: &&str, to: &mut Pack<ROOM>) {
        to.text(name);
    }

    pub const fn is_empty(self) -> bool {
        self.0.is_over()
    }

    pub const fn len(mut self) -> usize {
        let mut count = 0;
        while self.pop().is_some() {
            count += 1;
        }
        count
    }

    /// Takes the first one off the list.
    pub const fn pop(&mut self) -> Option<&'static str> {
        if self.0.is_over() { None } else { Some(self.0.text()) }
    }

    pub const fn get(mut self, place: usize) -> Option<&'static str> {
        let mut at = 0;
        while let Some(name) = self.pop() {
            if at == place {
                return Some(name);
            }
            at += 1;
        }
        None
    }

    pub fn iter(mut self) -> impl Iterator<Item = &'static str> {
        iter::from_fn(move || self.pop())
    }

    /// Where it stands in the list.
    #[inline(never)]
    pub fn place(mut self, name: &str) -> Option<usize> {
        let mut at = 0;
        while let Some(one) = self.pop() {
            if one == name {
                return Some(at);
            }
            at += 1;
        }
        None
    }
}

impl fmt::Debug for Names {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

/// Makes [`Names`] of constants.
#[macro_export]
macro_rules! names {
    ($($name:expr),+ $(,)?) => {
        $crate::Names::of($crate::packed!($crate::Names::write, [$($name),+]))
    };
}
