// SPDX-License-Identifier: GPL-3.0-only

//! The interrupts that more than one driver needs, and how urgent each interrupt is. The others are bound in the file of
//! their driver. Embassy wants all the ones of a transfer in one type, so these are together.

use core::marker::PhantomData;

use cortex_m::peripheral::NVIC;
use embassy_stm32::{
    bind_interrupts, dma, exti,
    interrupt::{
        Interrupt as Any, InterruptExt, Priority,
        typelevel::{EXTI2, EXTI15_10, Handler, Interrupt, TIM1_CC, TIM1_TRG_COM_TIM17, TIM1_UP_TIM16, TIM2, TSC},
    },
    peripherals,
};
use embassy_sync::blocking_mutex::CriticalSectionMutex;

use crate::{
    header::{edges::Told, heard::Look, row::Fills},
    turns::close,
};

bind_interrupts!(pub struct Interrupts {
    DMA1_CHANNEL3 => dma::InterruptHandler<peripherals::DMA1_CH3>;
    DMA1_CHANNEL4 => dma::InterruptHandler<peripherals::DMA1_CH4>;
    DMA2_CHANNEL1 => dma::InterruptHandler<peripherals::DMA2_CH1>;
    DMA2_CHANNEL2 => dma::InterruptHandler<peripherals::DMA2_CH2>, Fills;
    DMA2_CHANNEL3 => dma::InterruptHandler<peripherals::DMA2_CH3>;
    DMA2_CHANNEL4 => dma::InterruptHandler<peripherals::DMA2_CH4>;
    DMA2_CHANNEL5 => dma::InterruptHandler<peripherals::DMA2_CH5>;
    DMA2_CHANNEL6 => dma::InterruptHandler<peripherals::DMA2_CH6>;
    DMA2_CHANNEL7 => dma::InterruptHandler<peripherals::DMA2_CH7>;

    TIM1_UP_TIM16 => Direct<TIM1_UP_TIM16>;
    TIM1_TRG_COM_TIM17 => Direct<TIM1_TRG_COM_TIM17>, Look;
    TIM1_CC => Direct<TIM1_CC>;
    TIM2 => Direct<TIM2>;

    EXTI0 => Told;
    EXTI1 => Told;
    EXTI2 => Direct<EXTI2>, Told;
    EXTI3 => exti::InterruptHandler<peripherals::EXTI3>;
    EXTI4 => Told;
    EXTI9_5 => exti::InterruptHandler<peripherals::EXTI6>, Told;
    EXTI15_10 => Direct<EXTI15_10>, Told, exti::InterruptHandler<peripherals::EXTI10>,
        exti::InterruptHandler<peripherals::EXTI11>, exti::InterruptHandler<peripherals::EXTI12>,
        exti::InterruptHandler<peripherals::EXTI13>;
});

/// For a radio that has to answer within microseconds, so its code runs right there.
const SIGNALS: Priority = Priority::P4;
/// For the Flipper as a card, in `urgent.rs`. It takes longer than those, and has to answer before any driver.
const URGENT: Priority = Priority::P6;
/// For all the others, which wake a task and are done.
const DRIVERS: Priority = Priority::P8;
/// For what sends a picture to the display, so that no task tears it apart.
pub const PICTURES: Priority = Priority::P12;
/// For the tasks, so that none keeps a driver waiting.
pub const TASKS: Priority = Priority::P15;

/// Has this one as urgent as those that [`rank`] made so, or as it was. It is for a line of the header, whose code cannot
/// wait while something there answers somebody who asks. What shares the interrupt is as urgent meanwhile.
pub fn hurry(interrupt: Any, is_urgent: bool) {
    let is_always = matches!(interrupt, Any::EXTI2 | Any::EXTI15_10);
    interrupt.set_priority(if is_urgent || is_always { SIGNALS } else { DRIVERS });
}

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
    TSC::set_priority(URGENT);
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

lend!(TIM1_UP_TIM16, TIM1_TRG_COM_TIM17, TIM1_CC, TIM2 => Self::disable());
lend!(EXTI2 => close([2]));
// The line of the iButton. The keys are here too, and theirs stay.
lend!(EXTI15_10 => close([14]));

/// The right to run code straight in this interrupt, for what cannot wait for a task.
pub struct Direct<I: Lent>(PhantomData<I>);

impl<I: Lent> Direct<I> {
    /// Only for who takes the chip apart, and for the header, which knows by itself who has the part.
    pub const fn new() -> Self {
        Self(PhantomData)
    }

    /// Set the part up first, and then what came before is forgotten. The code looks at the flag that it runs for, because
    /// this interrupt can have others, and clears it, or it never stops running.
    #[allow(dead_code, reason = "no radio has a driver yet")]
    pub fn run(&mut self, code: fn()) -> Running<'_, I> {
        Self::new().run_alone(code)
    }

    /// The same for who has the right itself.
    pub fn run_alone<'d>(self, code: fn()) -> Running<'d, I> {
        I::code().lock(|slot| *slot = Some(code));
        // A key that was just pressed stays, because its line still asks.
        I::unpend();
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
