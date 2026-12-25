// SPDX-License-Identifier: GPL-3.0-only

use embassy_futures::select::select_array;
use embassy_stm32::{
    Peri,
    exti::ExtiInput,
    gpio::{Level, Pull},
    mode::Async,
    peripherals::*,
};
use oxiflipper_parts::keys::Closed;

use crate::interrupts::Interrupts;

/// Each with its interrupt.
pub struct Wires {
    pub up: (Peri<'static, PB10>, Peri<'static, EXTI10>),
    pub down: (Peri<'static, PC6>, Peri<'static, EXTI6>),
    pub left: (Peri<'static, PB11>, Peri<'static, EXTI11>),
    pub right: (Peri<'static, PB12>, Peri<'static, EXTI12>),
    pub ok: (Peri<'static, PH3>, Peri<'static, EXTI3>),
    pub back: (Peri<'static, PC13>, Peri<'static, EXTI13>),
}

pub struct Keys {
    /// Each one with the level that it has while it is pressed.
    contacts: [(ExtiInput<'static, Async>, Level); 6],
}

impl Keys {
    pub fn new(wires: Wires) -> Self {
        let Wires { up, down, left, right, ok, back } = wires;
        // In the order of `oxiflipper_parts::keys::KEYS`.
        Self {
            contacts: [
                (ExtiInput::new_async(up.0, up.1, Pull::Up, Interrupts), Level::Low),
                (ExtiInput::new_async(down.0, down.1, Pull::Up, Interrupts), Level::Low),
                (ExtiInput::new_async(left.0, left.1, Pull::Up, Interrupts), Level::Low),
                (ExtiInput::new_async(right.0, right.1, Pull::Up, Interrupts), Level::Low),
                (ExtiInput::new_async(ok.0, ok.1, Pull::Down, Interrupts), Level::High),
                (ExtiInput::new_async(back.0, back.1, Pull::Up, Interrupts), Level::Low),
            ],
        }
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
