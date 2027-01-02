// SPDX-License-Identifier: GPL-3.0-only

//! What goes over the wires of the display and the card, for whoever has the turn with them. Embassy's driver keeps the
//! speed and the pins of each port, and asks again before each transfer how wide its words are, which are bytes here.

use embassy_stm32::{
    dma::{self, Channel, Request, TransferOptions, word::Word},
    gpio::{AfType, Flex, OutputType, Pin, Pull, Speed},
    pac::{self, SPI2 as PORT, spi::vals::Br},
    peripherals::SPI2,
    rcc,
    spi::{RxDma, TxDma},
};

use super::DisplayAndCard;
use crate::interrupts::Interrupts;

#[path = "../rescue/src/port.rs"]
mod port;

/// The next speed of the port that is no faster than this. It runs at 64 MHz.
pub const fn no_faster_than(kilohertz: u32) -> Br {
    let mut halvings = 0;
    while halvings < 7 && 32_000 >> halvings > kilohertz {
        halvings += 1;
    }
    Br::from_bits(halvings)
}

impl DisplayAndCard {
    /// The wires rest until the port has them, so they never float while the card listens. They go back with the turn.
    pub fn open(&mut self, speed: Br) {
        rcc::enable_and_reset::<SPI2>();
        port::set_speed(speed);
        // Nothing comes of it until a channel listens.
        PORT.cr2().modify(|w| w.set_txdmaen(true));
        lend(self.spi_clock.reborrow(), AfType::output_pull(OutputType::PushPull, Speed::VeryHigh, Pull::Down));
        lend(self.spi_out.reborrow(), AfType::output(OutputType::PushPull, Speed::VeryHigh));
    }

    /// The same for who listens too.
    pub fn open_both_ways(&mut self, speed: Br) {
        self.open(speed);
        lend(self.spi_in.reborrow(), AfType::input(Pull::None));
    }

    /// Without DMA, which takes longer to set up than a few bytes take.
    pub fn send_now(&mut self, bytes: &[u8]) {
        for byte in bytes {
            port::swap(*byte);
        }
        end();
    }

    /// The same, with what comes in the place of what goes.
    pub fn swap_now(&mut self, bytes: &mut [u8]) {
        for byte in bytes {
            *byte = port::swap(*byte);
        }
        end();
    }

    pub async fn send(&mut self, bytes: &[u8]) {
        // DMA cannot count to nothing.
        if bytes.is_empty() {
            return;
        }
        let request = TxDma::<SPI2>::request(&*self.out_dma);
        let mut out = Channel::new(self.out_dma.reborrow(), Interrupts);
        // SAFETY: the bytes stay until it is over, or dropped, which stops it.
        unsafe { out.write(request, bytes, PORT.dr8().as_ptr(), TransferOptions::default()) }.await;
        end();
    }

    pub async fn swap(&mut self, bytes: &mut [u8]) {
        if bytes.is_empty() {
            return;
        }
        let requests = (RxDma::<SPI2>::request(&*self.in_dma), TxDma::<SPI2>::request(&*self.out_dma));
        let into = (Channel::new(self.in_dma.reborrow(), Interrupts), requests.0);
        let out = (Channel::new(self.out_dma.reborrow(), Interrupts), requests.1);
        // Only now, because who only sends leaves what comes where it is.
        PORT.cr2().modify(|w| w.set_rxdmaen(true));
        // SAFETY: the turn has the port and both channels, and nobody else has the bytes.
        unsafe { exchange(PORT, into, out, bytes) }.await;
        PORT.cr2().modify(|w| w.set_rxdmaen(false));
        end();
    }
}

/// The pin stays like this after the borrow ends, because nothing lets go of it.
fn lend(pin: embassy_stm32::Peri<'_, impl Pin>, how: AfType) {
    let mut pin = Flex::new(pin);
    pin.set_as_af_unchecked(port::ON_ITS_PINS, how);
    core::mem::forget(pin);
}

/// Waits for the last edge of the clock, which a chip has to see before it is let go, and throws away what nobody took.
fn end() {
    while PORT.sr().read().ftlvl().to_bits() > 0 || PORT.sr().read().bsy() {}
    while PORT.sr().read().rxne() {
        PORT.dr8().read();
    }
}

/// Sends the words, and has what came back in their place. DMA reads each word before it writes what came for it, because
/// nothing comes before something went out.
///
/// # Safety
///
/// Whoever calls it has the port and both channels, and the words, until this is over or dropped.
pub async unsafe fn exchange<W: Word>(
    port: pac::spi::Spi,
    (mut into, comes): (Channel<'_>, Request),
    (mut out, goes): (Channel<'_>, Request),
    words: *mut [W],
) {
    let data = port.dr16().as_ptr().cast::<W>();
    let mut first = TransferOptions::default();
    first.priority = dma::Priority::High;
    // SAFETY: the words stay until both are over, or dropped, which stops them.
    unsafe {
        let comes = into.read_raw(comes, data, words, first);
        let _goes = out.write_raw(goes, words.cast_const(), data, TransferOptions::default());
        comes.await;
    }
}
