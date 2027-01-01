// SPDX-License-Identifier: GPL-3.0-only

//! The interrupts that more than one driver needs, and how urgent each interrupt is. The others are bound in the file of
//! their driver. Embassy wants all the ones of a transfer in one type, so these are together.

use core::{
    marker::PhantomData,
    mem::transmute,
    ptr::{self, NonNull, null_mut},
    sync::atomic::{AtomicPtr, Ordering::Relaxed},
};

use cortex_m::{interrupt::free, peripheral::NVIC};
use embassy_stm32::{
    bind_interrupts, dma, exti,
    interrupt::{
        Interrupt as Any, InterruptExt, Priority,
        typelevel::{EXTI2, EXTI15_10, Handler, Interrupt, TIM1_CC, TIM1_TRG_COM_TIM17, TIM1_UP_TIM16, TIM2, TSC},
    },
    peripherals,
};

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

/// What runs in an interrupt, and what it works on. Both can be in memory that code from the card has, so this is all that
/// the flash has of it. Whoever put it here takes it back before either of the two goes.
///
/// The two change together, with the interrupts off. The interrupt itself looks without that, because a reader of a contact
/// key gives it no time.
pub struct Slot {
    run: AtomicPtr<()>,
    on: AtomicPtr<()>,
}

impl Slot {
    const fn empty() -> Self {
        Self { run: AtomicPtr::new(null_mut()), on: AtomicPtr::new(null_mut()) }
    }

    fn set(&self, run: *mut (), on: *mut ()) {
        self.run.store(run, Relaxed);
        self.on.store(on, Relaxed);
    }
}

/// An interrupt in which whoever has the part runs code of its own. Embassy's handler for the same part is not there
/// too: it turns off what it finds, which may be what just came for that code.
pub trait Lent: Interrupt {
    fn slot() -> &'static Slot;
    fn turn_off();
}

macro_rules! lend {
    ($($interrupt:ident),* => $turn_off:expr) => {$(
        impl Lent for $interrupt {
            fn slot() -> &'static Slot {
                static SLOT: Slot = Slot::empty();
                &SLOT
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
    ///
    /// # Safety
    /// What this gives is dropped and never forgotten, or the interrupt goes on with what is no longer there.
    #[allow(dead_code, reason = "no radio has a driver yet")]
    pub unsafe fn run<'d, T: Sync>(&'d mut self, on: &'d T, code: fn(&T)) -> Running<'d, I> {
        // SAFETY: the same.
        unsafe { Self::new().run_alone(on, code) }
    }

    /// The same for who has the right itself.
    ///
    /// # Safety
    /// As for [`run`](Self::run).
    pub unsafe fn run_alone<'d, T: Sync>(self, on: &'d T, code: fn(&T)) -> Running<'d, I> {
        free(|_| I::slot().set(code as *mut (), ptr::from_ref(on).cast_mut().cast()));
        // A key that was just pressed stays, because its line still asks.
        I::unpend();
        // SAFETY: its handlers are bound above, and share nothing outside of a critical section.
        unsafe { I::enable() };
        Running(PhantomData)
    }
}

impl<I: Lent> Handler<I> for Direct<I> {
    unsafe fn on_interrupt() {
        let Slot { run, on } = I::slot();
        // SAFETY: it is from `run_alone`, which knows that this works on what it was given with it, and that both are there. A
        // reference and a pointer that is not null are the same for a call.
        let run = unsafe { transmute::<*mut (), Option<fn(NonNull<()>)>>(run.load(Relaxed)) };
        if let Some((run, on)) = run.zip(NonNull::new(on.load(Relaxed))) {
            run(on);
        }
    }
}

/// The code does not run any more once this is dropped.
pub struct Running<'d, I: Lent>(PhantomData<&'d mut I>);

impl<I: Lent> Drop for Running<'_, I> {
    fn drop(&mut self) {
        free(|_| {
            I::turn_off();
            I::slot().set(null_mut(), null_mut());
        });
    }
}
