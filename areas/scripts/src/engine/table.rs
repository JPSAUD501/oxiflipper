// SPDX-License-Identifier: GPL-3.0-only

//! What a script has several of, each with a place of its own for as long as it is there.

use core::ops::{Deref, DerefMut};

use oxiflipper_script::Fault;

use crate::work::Refusal;

/// So many places, and nothing in any of them at first.
pub struct Table<T, const MOST: usize>([Option<T>; MOST]);

impl<T, const MOST: usize> Default for Table<T, MOST> {
    /// What the library does for a list is to write out each of its places, one after the other.
    fn default() -> Self {
        Self([const { None }; MOST])
    }
}

impl<T, const MOST: usize> Table<T, MOST> {
    /// A place that is free, and its number.
    pub fn room(&mut self) -> Result<(u8, &mut Option<T>), Fault> {
        let free = self.0.iter_mut().enumerate().find(|(_, one)| one.is_none());
        free.map(|(at, one)| (at as u8, one)).ok_or(Refusal::TooMany.fault())
    }
}

impl<T, const MOST: usize> Deref for Table<T, MOST> {
    type Target = [Option<T>];

    fn deref(&self) -> &[Option<T>] {
        &self.0
    }
}

impl<T, const MOST: usize> DerefMut for Table<T, MOST> {
    fn deref_mut(&mut self) -> &mut [Option<T>] {
        &mut self.0
    }
}
