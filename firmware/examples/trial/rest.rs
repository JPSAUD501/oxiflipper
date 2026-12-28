// SPDX-License-Identifier: GPL-3.0-only

//! Whether pins, timers and channels are as if nobody had used the bench.

use embassy_stm32::pac;

/// Names each part that is not.
pub fn not_at_rest(mut say: impl FnMut(&str)) {
    let (dma, rcc) = (pac::DMA2, pac::RCC);
    let mut say_if = |is_wrong: bool, what: &str| {
        if is_wrong {
            say(what);
        }
    };
    say_if((0..7).any(|channel| dma.ch(channel).cr().read().en()), "DMA");
    say_if(rcc.apb2enr().read().tim1en() || rcc.apb1enr1().read().tim2en(), "a timer");
    say_if(pac::COMP1.csr().read().en(), "the comparator");
    let is_held = |port: pac::gpio::Gpio, pin: usize, is_high: bool| {
        port.moder().read().moder(pin) == pac::gpio::vals::Moder::Output
            && (port.odr().read().odr(pin) == pac::gpio::vals::Odr::High) == is_high
    };
    say_if(!is_held(pac::GPIOB, 9, false), "the infrared light");
    say_if(!is_held(pac::GPIOB, 13, false), "the field");
    say_if(!is_held(pac::GPIOA, 2, true), "the pull of the antenna");
    let is_let_go = |port: pac::gpio::Gpio, pin: usize| {
        port.moder().read().moder(pin) == pac::gpio::vals::Moder::Analog
            || port.moder().read().moder(pin) == pac::gpio::vals::Moder::Input
    };
    say_if(!is_let_go(pac::GPIOB, 14), "the contact");
    say_if(!is_let_go(pac::GPIOA, 7), "A7");
    say_if(!is_let_go(pac::GPIOA, 1), "the data pin");
    say_if(pac::EXTI.cpu(0).imr(0).read().line(14), "the line of the contact");
}
