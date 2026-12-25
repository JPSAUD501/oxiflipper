// SPDX-License-Identifier: GPL-3.0-only

//! The contact of the iButton. It is one wire that anybody can pull low, and it is on the antenna of RFID, whose pull has
//! to be low whenever a key is heard or played there.

use core::{cell::Cell, future::pending, ptr::NonNull};

use cortex_m::peripheral::DWT;
use embassy_futures::yield_now;
use embassy_stm32::{
    Peri,
    gpio::{AfType, Flex, OutputType, Speed},
    interrupt::typelevel::{EXTI15_10, TIM1_UP_TIM16},
    pac::{self, common::Reg, exti::regs::Lines, timer::TimBasicNoCr2, timer::vals::Ocm},
    peripherals::{EXTI14, PA2, PB14, TIM1},
    timer::UpDma,
};
use embassy_sync::blocking_mutex::CriticalSectionMutex;
use oxiflipper_edges::{Action, Contact, Heard, Key, PER_MICRO, Responder, Slot, Step, Tick, Waves, Width};
use oxiflipper_signal::{Level, Source};

use super::{
    Clocked, Dma, Pull, Stopped,
    comparator::{Ear, Listener},
    player::{Feed, Registers, play},
};
use crate::interrupts::Direct;

const TIMER_1: u8 = 1;
const LINE: usize = 14;

fn open<'b>(contact: Peri<'b, PB14>) -> Flex<'b> {
    let mut contact = Flex::new(contact);
    contact.set_high();
    contact.set_as_input_output(Speed::Low);
    contact
}

/// Asks keys of 1-Wire. They get their power from the wire, and some need the 5 V for it, which somebody else turns on.
pub struct Host<'b> {
    contact: Flex<'b>,
    /// When the last slot let go or looked, as the cycle counter has it, and for how long nothing may happen after that.
    last: u32,
    rest: u32,
}

impl<'b> Host<'b> {
    pub fn new(contact: Peri<'b, PB14>) -> Self {
        Self { contact: open(contact), last: 0, rest: 0 }
    }

    /// Whether nobody pulls the wire, as it has to be before a reset.
    pub fn is_high(&self) -> bool {
        self.contact.is_high()
    }

    /// Does one of these to the wire, and says if it was high at the look.
    ///
    /// Only the part that a key counts is without interrupts. Between two slots everybody else gets their turn, and a
    /// key does not mind.
    pub async fn slot(&mut self, slot: Slot) -> bool {
        yield_now().await;
        while DWT::cycle_count().wrapping_sub(self.last) < self.rest {}

        let alone = slot.alone();
        let is_alone = |at: u32| alone.is_some_and(|start| at >= start);
        let mut at_work = AtWork { contact: &mut self.contact, from: None, is_high: true };
        for (at, step) in slot.steps().filter(|(at, _)| !is_alone(*at)) {
            at_work.step(at, step);
        }
        if let Some(start) = alone {
            at_work.wait(start);
            cortex_m::interrupt::free(|_| {
                for (at, step) in slot.steps().filter(|(at, _)| is_alone(*at)) {
                    at_work.step(at, step);
                }
            });
        }
        let is_high = at_work.is_high;
        (self.last, self.rest) = (DWT::cycle_count(), slot.rest * PER_MICRO);
        is_high
    }
}

struct AtWork<'a, 'b> {
    contact: &'a mut Flex<'b>,
    /// When the first step was, which is when the others count from.
    from: Option<u32>,
    is_high: bool,
}

impl AtWork<'_, '_> {
    fn step(&mut self, at: u32, step: Step) {
        self.wait(at);
        self.from.get_or_insert_with(DWT::cycle_count);
        match step {
            Step::Pull => self.contact.set_low(),
            Step::LetGo => self.contact.set_high(),
            Step::Look => self.is_high = self.contact.is_high(),
        }
    }

    fn wait(&self, at: u32) {
        if let Some(from) = self.from {
            while DWT::cycle_count().wrapping_sub(from) < at * PER_MICRO {}
        }
    }
}

/// What a key of 1-Wire takes.
pub struct Wire<'b> {
    pub contact: Peri<'b, PB14>,
    pub line: Peri<'b, EXTI14>,
    pub edge: &'b mut Direct<EXTI15_10>,
    pub timer: Peri<'b, TIM1>,
    pub alarm: &'b mut Direct<TIM1_UP_TIM16>,
    pub pull: Peri<'b, PA2>,
}

/// Is a key for as long as this runs. It answers in the interrupts of the wire and of an alarm, because a reader looks 15
/// us after it asks. At overdrive speed that is 2 us, and then it stays in the one of the wire until the reader is done.
pub async fn be_key<K: Key + Send>(wire: Wire<'_>, key: &mut K) -> ! {
    let Wire { contact, line, edge, timer, alarm, pull } = wire;
    let _pull = Pull::off(pull);
    let _timer = Clocked::new(timer);
    pac::TIM1.psc().write_value(PER_MICRO as u16 - 1);
    pac::TIM1.cr1().write(|w| {
        w.set_opm(true);
        // Only the end of the time asks for the interrupt, and not the start.
        w.set_urs(pac::timer::vals::Urs::CounterOnly);
    });
    pac::TIM1.egr().write(|w| w.set_ug(true));
    pac::TIM1.dier().write(|w| w.set_uie(true));

    let mut device = Device { responder: Responder::new(key), contact: open(contact) };
    let device: NonNull<dyn Answers + '_> = NonNull::from(&mut device);
    // SAFETY: this only says that it lives longer than it does. `_there` takes it away before it ends, also when this is
    // dropped, and whoever forgets this instead leaves it in place for good.
    let _there = There::put(unsafe { core::mem::transmute::<NonNull<dyn Answers + '_>, Place>(device) });
    let _watched = Watched::new(line);
    let _alarm = alarm.run(|| {
        if pac::TIM1.sr().read().uif() {
            pac::TIM1.sr().write(|w| w.0 = !1);
            There::answer(|device| device.ring());
        }
    });
    let _edge = edge.run(|| {
        // The keys ask for the same interrupt.
        if pac::EXTI.pr(0).read().line(LINE) {
            There::answer(|device| device.moved());
        }
    });
    pending().await
}

/// Both edges of the wire ask for the interrupt while this is there. The keys have the other lines of the same registers.
struct Watched<'b>(#[expect(dead_code, reason = "it is off before somebody else has it")] Peri<'b, EXTI14>);

impl<'b> Watched<'b> {
    fn new(line: Peri<'b, EXTI14>) -> Self {
        const PORT_B: u8 = 1;
        cortex_m::interrupt::free(|_| {
            pac::SYSCFG.exticr(LINE / 4).modify(|w| w.set_exti(LINE % 4, PORT_B));
            pac::EXTI.rtsr(0).modify(|w| w.set_line(LINE, true));
            pac::EXTI.ftsr(0).modify(|w| w.set_line(LINE, true));
            pac::EXTI.pr(0).write_value(Lines(1 << LINE));
            pac::EXTI.cpu(0).imr(0).modify(|w| w.set_line(LINE, true));
        });
        Self(line)
    }
}

impl Drop for Watched<'_> {
    fn drop(&mut self) {
        cortex_m::interrupt::free(|_| {
            pac::EXTI.cpu(0).imr(0).modify(|w| w.set_line(LINE, false));
            pac::EXTI.rtsr(0).modify(|w| w.set_line(LINE, false));
            pac::EXTI.ftsr(0).modify(|w| w.set_line(LINE, false));
        });
        pac::EXTI.pr(0).write_value(Lines(1 << LINE));
    }
}

struct Device<'a, 'b, K> {
    responder: Responder<&'a mut K>,
    contact: Flex<'b>,
}

/// The two interrupts of a device, whatever its key is.
trait Answers {
    fn moved(&mut self);
    fn ring(&mut self);
}

impl<K: Key> Answers for Device<'_, '_, K> {
    fn moved(&mut self) {
        let mut line = Line(&mut self.contact);
        let Some(is_high) = line.moved() else { return };
        let mut action = self.responder.moved(is_high, line.now());
        if self.responder.is_fast() {
            // What rings from here on is not this timer.
            pac::TIM1.cr1().modify(|w| w.set_cen(false));
            pac::TIM1.sr().write(|w| w.0 = !1);
            action = self.responder.stay(&mut line, action);
        }
        self.act(action);
    }

    fn ring(&mut self) {
        let action = self.responder.ring();
        self.act(action);
    }
}

struct Line<'a, 'b>(&'a mut Flex<'b>);

impl Contact for Line<'_, '_> {
    fn moved(&mut self) -> Option<bool> {
        let mut is_high = None;
        // An edge between the two would count now and ask for another interrupt too, so then it looks again.
        while pac::EXTI.pr(0).read().line(LINE) {
            pac::EXTI.pr(0).write_value(Lines(1 << LINE));
            is_high = Some(self.0.is_high());
        }
        is_high
    }

    fn now(&mut self) -> u32 {
        DWT::cycle_count()
    }

    fn pull(&mut self) {
        self.0.set_low();
    }

    fn let_go(&mut self) {
        self.0.set_high();
    }
}

impl<K> Device<'_, '_, K> {
    fn act(&mut self, action: Action) {
        let time = match action {
            Action::None => return,
            Action::LetGo => return self.contact.set_high(),
            Action::Pull(time) => {
                self.contact.set_low();
                time
            }
            Action::Wait(time) => time,
        };
        let timer = pac::TIM1;
        timer.cr1().modify(|w| w.set_cen(false));
        timer.cnt().write(|w| w.set_cnt(0));
        timer.arr().write(|w| w.set_arr((time as u16).max(2) - 1));
        timer.cr1().modify(|w| w.set_cen(true));
    }
}

type Place = NonNull<dyn Answers + 'static>;

/// The device that the interrupts answer for.
struct There;

struct Shared(Cell<Option<Place>>);

// SAFETY: what goes in there can be sent, because its key can.
unsafe impl Send for Shared {}

static DEVICE: CriticalSectionMutex<Shared> = CriticalSectionMutex::new(Shared(Cell::new(None)));

impl There {
    fn put(device: Place) -> Self {
        DEVICE.lock(|shared| shared.0.set(Some(device)));
        Self
    }

    fn answer(act: impl FnOnce(&mut dyn Answers)) {
        if let Some(mut device) = DEVICE.lock(|shared| shared.0.get()) {
            // SAFETY: both interrupts are as urgent as each other, so only one is here at a time, and the task does not
            // look at it. It is there while they are on.
            act(unsafe { device.as_mut() });
        }
    }
}

impl Drop for There {
    fn drop(&mut self) {
        DEVICE.lock(|shared| shared.0.set(None));
    }
}

/// Hears a key that talks by itself, as Cyfral and Metakom do. The antenna of RFID tells what it does to the wire.
pub struct Talker<'b> {
    listener: Listener<'b>,
    _contact: Flex<'b>,
    _pull: Pull<'b>,
}

impl<'b> Talker<'b> {
    pub async fn new(ear: Ear<'b>, contact: Peri<'b, PB14>, pull: Peri<'b, PA2>) -> Self {
        // Nobody pulls it, and it is not left open to what is around.
        let contact = open(contact);
        let pull = Pull::off(pull);
        Self { listener: ear.listen().await, _contact: contact, _pull: pull }
    }

    pub async fn hear(&mut self) -> Heard {
        self.listener.hear().await
    }
}

/// Is such a key. The wire is let go while a pulse is high.
pub async fn talk<S: Source>(
    timer: Peri<'_, TIM1>,
    dma: Dma<'_>,
    contact: Peri<'_, PB14>,
    pull: Peri<'_, PA2>,
    source: &mut S,
) -> Result<(), Stopped<S::Error>> {
    let _pull = Pull::off(pull);
    let mut contact = open(contact);
    let _timer = Clocked::new(timer);
    let request = UpDma::<TIM1>::request(&*dma.first);
    let feed = Feed { dma, request, to: levels() };
    let plan = Waves::new(Tick::Microsecond, Width::Sixteen, Level::High);
    let connect = || contact.set_as_af_unchecked(TIMER_1, AfType::output(OutputType::OpenDrain, Speed::Low));
    play(feed, plan, source, connect).await
}

/// Has TIM1 ready to make levels on the complementary output of its second channel. It is high before the comparison and
/// low after it, so its polarity is turned around.
fn levels() -> Registers {
    let timer = pac::TIM1;
    timer.psc().write_value(PER_MICRO as u16 - 1);
    timer.ccr(1).write(|w| w.set_ccr(u16::MAX));
    timer.ccmr_output(0).write(|w| w.set_ocm(1, Ocm::PwmMode2));
    timer.ccer().write(|w| {
        w.set_ccne(1, true);
        w.set_ccnp(1, true);
    });
    timer.bdtr().write(|w| w.set_moe(true));
    // SAFETY: all of these are registers of this timer, and take 32 bits at once. The first ones are the same in every
    // timer.
    unsafe {
        Registers {
            timer: TimBasicNoCr2::from_ptr(timer.as_ptr()),
            time: Reg::from_ptr(timer.arr().as_ptr().cast()),
            pin: Reg::from_ptr(timer.ccr(1).as_ptr().cast()),
        }
    }
}
