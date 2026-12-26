// SPDX-License-Identifier: GPL-3.0-only

use std::{cell::Cell, rc::Rc};

use oxiflipper_ui::{Area, Door, Loads, Memory, Own, PartId, Stays};

/// The memory of a computer, for the areas that are open: there is always room for one more, and all of the code is in the
/// program. A test may have the code come from a [slow](Heap::is_slow) card. Its clones are the same memory.
#[derive(Clone, Default)]
pub struct Heap(Rc<Cell<Codes>>);

#[derive(Clone, Copy, Default)]
enum Codes {
    #[default]
    All,
    /// There is room for one part.
    One(Option<PartId>),
}

impl Heap {
    /// From now on the code of a part is only there once it [came](Heap::comes).
    pub fn is_slow(&self) {
        self.0.set(Codes::One(None));
    }

    /// In the place of the one before.
    pub fn comes(&self, part: PartId) {
        self.0.set(Codes::One(Some(part)));
    }
}

impl Memory for Heap {
    type Place<T: Stays> = Box<T>;
    type Away<T: Stays> = Box<T>;
    type Code<A: Area> = &'static dyn Door<A>;
    type Extra<T: Stays + Default> = Own<T>;

    fn place<T: Stays + Default>(&mut self) -> Option<Box<T>> {
        Some(Box::default())
    }

    fn code<A: Area>(&mut self, part: PartId) -> Loads<&'static dyn Door<A>> {
        match self.0.get() {
            Codes::One(there) if there != Some(part) => Loads::Waits,
            _ => Loads::Here(A::code(part.part)),
        }
    }

    fn put_away<T: Stays, U: Stays>(
        &mut self,
        room: Box<T>,
        held: Box<U>,
    ) -> Result<(Box<T>, Box<U>), (Box<T>, Box<U>)> {
        Ok((room, held))
    }

    fn bring_back<T: Stays, U: Stays>(&mut self, room: Box<T>, held: Box<U>) -> Option<(Box<T>, Box<U>)> {
        Some((room, held))
    }
}
