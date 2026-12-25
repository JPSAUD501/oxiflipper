// SPDX-License-Identifier: GPL-3.0-only

use embassy_futures::select::select_array;
use embassy_stm32::{exti::ExtiInput, gpio::Level, mode::Async};
use oxiflipper_parts::keys::Closed;

pub struct Keys {
    /// Each one with the level that it has while it is pressed.
    contacts: [(ExtiInput<'static, Async>, Level); 6],
}

impl Keys {
    pub fn new(contacts: [(ExtiInput<'static, Async>, Level); 6]) -> Self {
        Self { contacts }
    }

    pub fn closed(&self) -> Closed {
        let bits = self.contacts.iter().enumerate();
        bits.fold(0, |closed, (index, (input, pressed))| closed | u8::from(input.level() == *pressed) << index)
    }

    /// Wakes the chip when any of them closes, or at once when one already is.
    pub async fn close(&mut self) {
        select_array(self.contacts.each_mut().map(|(input, pressed)| async move {
            match pressed {
                Level::Low => input.wait_for_low().await,
                Level::High => input.wait_for_high().await,
            }
        }))
        .await;
    }
}
