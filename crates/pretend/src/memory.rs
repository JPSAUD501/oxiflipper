// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ui::{Area, Door, Loads, Memory, PartId, Stays};

/// The memory of a computer, for the areas that are open: there is always room for one more, and all of the code is in the
/// program.
#[derive(Clone, Copy, Default, Debug)]
pub struct Heap;

impl Memory for Heap {
    type Place<T: Stays> = Box<T>;
    type Away<T: Stays> = Box<T>;
    type Code<A: Area> = &'static dyn Door<A>;

    fn place<T: Stays + Default>(&mut self) -> Option<Box<T>> {
        Some(Box::default())
    }

    fn first<T: Stays + Default>(&mut self) -> Box<T> {
        Box::default()
    }

    fn code<A: Area>(&mut self, part: PartId) -> Loads<&'static dyn Door<A>> {
        Loads::Here(A::code(part.part))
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
