// SPDX-License-Identifier: GPL-3.0-only

use embassy_stm32::{
    Peri,
    dma::{Channel, Priority, Request, Transfer, TransferOptions},
    gpio::{Flex, Speed},
    pac,
    peripherals::{DMA2_CH3, DMA2_CH4, PB14},
};

use crate::interrupts::Interrupts;

/// Pin 17 of the header, and the two channels that move it.
pub struct Pin17<'b> {
    pub pin: Peri<'b, PB14>,
    pub high: Peri<'b, DMA2_CH3>,
    pub low: Peri<'b, DMA2_CH4>,
}

/// Has pin 17 do what the data pin does, for whoever looks at it with an instrument. Whatever asks DMA for the edges of the
/// one asks it for those of the other too, so the core has no part in it. Nobody drives the pin when this is dropped.
pub(super) struct Mirror<'b> {
    /// They go before the pin. None when whoever moves the data pin moves this one with the same word.
    _edges: Option<[Transfer<'b>; 2]>,
    _pin: Flex<'b>,
}

impl<'b> Mirror<'b> {
    /// `up` and `down` are the requests of the edges.
    pub fn new(parts: Pin17<'b>, [up, down]: [Request; 2]) -> Self {
        static UP: u32 = PIN_17;
        static DOWN: u32 = PIN_17 << 16;
        let Pin17 { pin, high, low } = parts;
        let pin = output(pin);
        // SAFETY: each writes one word for ever that never changes, to a register where it moves this pin and no other.
        let edges = unsafe {
            [transfer(Channel::new(high, Interrupts), up, &UP), transfer(Channel::new(low, Interrupts), down, &DOWN)]
        };
        Self { _edges: Some(edges), _pin: pin }
    }

    /// For a data pin of the same port, whose words have [`PIN_17`] in them too.
    pub fn of_port(Pin17 { pin, .. }: Pin17<'b>) -> Self {
        Self { _edges: None, _pin: output(pin) }
    }
}

/// In a word for port B.
pub(super) const PIN_17: u32 = 1 << 14;

fn output(pin: Peri<'_, PB14>) -> Flex<'_> {
    let mut pin = Flex::new(pin);
    pin.set_low();
    pin.set_as_output(Speed::Low);
    pin
}

/// # Safety
///
/// Only for a word that does no harm in the register that moves the pins of port B, whenever it is written.
unsafe fn transfer<'b>(mut channel: Channel<'b>, request: Request, word: &'static u32) -> Transfer<'b> {
    let mut options = TransferOptions::default();
    options.circular = true;
    options.complete_transfer_ir = false;
    options.priority = Priority::VeryHigh;
    // SAFETY: the caller sees to it. The transfer has the channel itself and no reference to the variable, which ends here.
    unsafe {
        let transfer =
            channel.write_raw(request, core::slice::from_ref(word), pac::GPIOB.bsrr().as_ptr().cast::<u32>(), options);
        core::mem::transmute::<Transfer<'_>, Transfer<'b>>(transfer)
    }
}
