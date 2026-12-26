// SPDX-License-Identifier: GPL-3.0-only

//! What is pressed on the keyboard that the device is. Each key keeps its place, so the bytes that a computer gets are the
//! same as without the wall.

use oxiflipper_kit::hid::{Buttons, Keyboard, Lamps, Mouse, Report, Slots};

use crate::wire::{Bad, Crosses, Reader, Writer, crosses_as, crosses_whole};

crosses_as!(Report { 0 => Keyboard(keyboard), 1 => Mouse(mouse), 2 => Media(keys) });

crosses_whole!(Keyboard { modifiers, keys });

crosses_whole!(Lamps { num_lock, caps_lock, scroll_lock });

impl Crosses<'_> for Mouse {
    fn write(&self, to: &mut Writer<'_>) {
        to.put(self.buttons.bits());
        [self.x, self.y, self.wheel].into_iter().for_each(|distance| to.put(distance.cast_unsigned()));
    }

    fn read(from: &mut Reader<'_>) -> Result<Self, Bad> {
        let buttons = Buttons::new(from.take()?);
        let mut distance = || from.take::<u8>().map(u8::cast_signed);
        Ok(Self { buttons, x: distance()?, y: distance()?, wheel: distance()? })
    }
}

impl<'a, T: Crosses<'a> + Copy + PartialEq, const N: usize> Crosses<'a> for Slots<T, N> {
    fn write(&self, to: &mut Writer<'_>) {
        self.places().iter().for_each(|place| place.write(to));
    }

    fn read(from: &mut Reader<'a>) -> Result<Self, Bad> {
        let mut places = [None; N];
        for place in &mut places {
            *place = from.take()?;
        }
        Ok(Self::of(places))
    }
}
