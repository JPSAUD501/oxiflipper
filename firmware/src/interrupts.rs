// SPDX-License-Identifier: GPL-3.0-only

//! The interrupts of the parts that change hands and of the keys, and how urgent each interrupt is. The others are bound
//! in the file of their driver. Embassy wants all the ones of a transfer in one type, so these are together.

use core::marker::PhantomData;

use cortex_m::peripheral::NVIC;
use embassy_stm32::{
    bind_interrupts, dma, exti, i2c,
    interrupt::{
        Priority,
        typelevel::{EXTI2, EXTI15_10, Handler, Interrupt, TIM1_CC, TIM1_TRG_COM_TIM17, TIM1_UP_TIM16, TIM2},
    },
    pac::EXTI,
    peripherals, usart,
};
use embassy_sync::blocking_mutex::CriticalSectionMutex;

bind_interrupts!(pub struct Interrupts {
    DMA1_CHANNEL1 => dma::InterruptHandler<peripherals::DMA1_CH1>;
    DMA1_CHANNEL2 => dma::InterruptHandler<peripherals::DMA1_CH2>;
    DMA1_CHANNEL3 => dma::InterruptHandler<peripherals::DMA1_CH3>;
    DMA1_CHANNEL4 => dma::InterruptHandler<peripherals::DMA1_CH4>;
    DMA1_CHANNEL6 => dma::InterruptHandler<peripherals::DMA1_CH6>;
    DMA1_CHANNEL7 => dma::InterruptHandler<peripherals::DMA1_CH7>;
    DMA2_CHANNEL1 => dma::InterruptHandler<peripherals::DMA2_CH1>;
    DMA2_CHANNEL2 => dma::InterruptHandler<peripherals::DMA2_CH2>;
    DMA2_CHANNEL3 => dma::InterruptHandler<peripherals::DMA2_CH3>;
    DMA2_CHANNEL4 => dma::InterruptHandler<peripherals::DMA2_CH4>;
    DMA2_CHANNEL5 => dma::InterruptHandler<peripherals::DMA2_CH5>;
    DMA2_CHANNEL6 => dma::InterruptHandler<peripherals::DMA2_CH6>;
    DMA2_CHANNEL7 => dma::InterruptHandler<peripherals::DMA2_CH7>;

    TIM1_UP_TIM16 => Direct<TIM1_UP_TIM16>;
    TIM1_TRG_COM_TIM17 => Direct<TIM1_TRG_COM_TIM17>;
    TIM1_CC => Direct<TIM1_CC>;
    TIM2 => Direct<TIM2>;

    EXTI0 => exti::InterruptHandler<peripherals::EXTI0>;
    EXTI1 => exti::InterruptHandler<peripherals::EXTI1>;
    EXTI2 => Direct<EXTI2>;
    EXTI3 => exti::InterruptHandler<peripherals::EXTI3>;
    EXTI4 => exti::InterruptHandler<peripherals::EXTI4>;
    EXTI9_5 => exti::InterruptHandler<peripherals::EXTI6>, exti::InterruptHandler<peripherals::EXTI7>;
    EXTI15_10 => Direct<EXTI15_10>, exti::InterruptHandler<peripherals::EXTI10>,
        exti::InterruptHandler<peripherals::EXTI11>, exti::InterruptHandler<peripherals::EXTI12>,
        exti::InterruptHandler<peripherals::EXTI13>;

    USART1 => usart::InterruptHandler<peripherals::USART1>;
    LPUART1 => usart::InterruptHandler<peripherals::LPUART1>;
    I2C3_EV => i2c::EventInterruptHandler<peripherals::I2C3>;
    I2C3_ER => i2c::ErrorInterruptHandler<peripherals::I2C3>;
});

/// For a radio that has to answer within microseconds, so its code runs right there.
const SIGNALS: Priority = Priority::P4;
/// For all the others, which wake a task and are done.
const DRIVERS: Priority = Priority::P8;
/// For the tasks, so that none keeps a driver waiting.
pub const TASKS: Priority = Priority::P15;

/// How many interrupts the chip has, apart from the ones of the core.
const COUNT: usize = 63;

/// Embassy leaves them all at the highest, above which nothing can go.
pub fn rank(all: &NVIC) {
    for priority in &all.ipr[..COUNT] {
        // SAFETY: what two interrupts share is in critical sections, so none counts on keeping another out.
        unsafe { priority.write(DRIVERS as u8) };
    }
    TIM1_UP_TIM16::set_priority(SIGNALS);
    TIM1_TRG_COM_TIM17::set_priority(SIGNALS);
    TIM1_CC::set_priority(SIGNALS);
    TIM2::set_priority(SIGNALS);
    EXTI2::set_priority(SIGNALS);
    EXTI15_10::set_priority(SIGNALS);
}

type Code = CriticalSectionMutex<Option<fn()>>;

/// An interrupt in which whoever has the part runs code of its own. Embassy's handler for the same part is not there
/// too: it turns off what it finds, which may be what just came for that code.
pub trait Lent: Interrupt {
    fn code() -> &'static Code;
    fn turn_off();
}

macro_rules! lend {
    ($($interrupt:ident),* => $turn_off:expr) => {$(
        impl Lent for $interrupt {
            fn code() -> &'static Code {
                static CODE: Code = Code::new(None);
                &CODE
            }

            fn turn_off() {
                $turn_off
            }
        }
    )*};
}

lend!(TIM1_UP_TIM16, TIM1_TRG_COM_TIM17, TIM1_CC, TIM2, EXTI2 => Self::disable());
// The keys are here too, so only the line of the iButton goes.
lend!(EXTI15_10 => EXTI.cpu(0).imr(0).modify(|w| w.set_line(14, false)));

/// The right to run code straight in this interrupt, for what cannot wait for a task.
pub struct Direct<I: Lent>(PhantomData<I>);

impl<I: Lent> Direct<I> {
    /// Only for who takes the chip apart.
    pub const fn new() -> Self {
        Self(PhantomData)
    }

    /// The code clears the flag that it runs for, or it never stops running.
    #[expect(dead_code, reason = "no radio has a driver yet")]
    pub fn run(&mut self, code: fn()) -> Running<'_, I> {
        I::code().lock(|slot| *slot = Some(code));
        // SAFETY: its handlers are bound above, and share nothing outside of a critical section.
        unsafe { I::enable() };
        Running(PhantomData)
    }
}

impl<I: Lent> Handler<I> for Direct<I> {
    unsafe fn on_interrupt() {
        if let Some(code) = I::code().lock(|slot| *slot) {
            code();
        }
    }
}

/// The code does not run any more once this is dropped.
pub struct Running<'d, I: Lent>(PhantomData<&'d mut I>);

impl<I: Lent> Drop for Running<'_, I> {
    fn drop(&mut self) {
        I::code().lock(|slot| {
            I::turn_off();
            *slot = None;
        });
    }
}
