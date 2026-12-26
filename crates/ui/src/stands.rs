// SPDX-License-Identifier: GPL-3.0-only

//! The areas that the card is in the way of. One can be under another: whoever goes from "The card is full" to the trash
//! may meet a card that lets nothing be deleted, and still has the first trouble when that is over.

use crate::{
    sdcard::{SdCard, Stand},
    work::Place,
};

/// The last one is of the area that opened last. A third takes the place of the lowest.
pub(crate) struct Stands([Option<(Place, Stand)>; 2]);

impl Stands {
    pub const NONE: Self = Self([const { None }; 2]);

    pub fn of(&self, place: Place) -> Option<&Stand> {
        self.0.iter().flatten().find(|(of, _)| *of == place).map(|(_, stand)| stand)
    }

    pub fn of_mut(&mut self, place: Place) -> Option<&mut Stand> {
        self.0.iter_mut().flatten().find(|(of, _)| *of == place).map(|(_, stand)| stand)
    }

    /// The area at this place has this trouble now. `is_open` is whether an area is still there: nobody meets the trouble of
    /// one that is not.
    pub fn put(&mut self, place: Place, stand: Stand, is_open: impl Fn(Place) -> bool) {
        for one in &mut self.0 {
            *one = one.take().filter(|(of, _)| *of != place && is_open(*of));
        }
        if self.0[1].is_some() {
            self.0[0] = self.0[1].take();
        }
        self.0[1] = Some((place, stand));
    }

    pub fn remove(&mut self, place: Place) {
        for one in &mut self.0 {
            *one = one.take().filter(|(of, _)| *of != place);
        }
    }

    pub fn clear(&mut self) {
        *self = Self::NONE;
    }

    /// The card is another now. It says whether that is another picture at this place.
    pub fn hear(&mut self, on: Place, before: Option<SdCard>, now: SdCard) -> bool {
        let mut is_other = false;
        for (place, stand) in self.0.iter_mut().flatten() {
            let looks_other = stand.hear(before, now);
            is_other |= looks_other && *place == on;
        }
        is_other
    }
}
