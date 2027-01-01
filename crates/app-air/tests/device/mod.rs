// SPDX-License-Identifier: GPL-3.0-only

//! A made-up device with an app in it: the radio and the light, somebody else who may take them, and the host.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::poll_fn;
use std::rc::Rc;
use std::task::{Context, Poll};

use embassy_futures::select::{Either, select};
use oxiflipper_app_air::{Air, AppAir, Hand, Next, Opens, Parts, Room, Rules, Space, Vault};
use oxiflipper_calls::OnAir;
use oxiflipper_kit::{By, Lasts, Refusal, Tuning};
use oxiflipper_ports::codes::Preset;
use oxiflipper_ports::{
    self as ports, Antenna, Barred, Clock, Desk, Ear, Emitter, Files, LONGEST_PACKET, Limits, Meter, Packet, Packets,
    Radio, RadioGone, Region, Slot, Unheard, Untuned, Used, WakerSlot, serve,
};
use oxiflipper_pretend::{Device, Play, Tasks};
use oxiflipper_sandbox::Drivers as _;
use oxiflipper_signal::Pulse;
use oxiflipper_storage::Storage;

pub const ON: Tuning = Tuning { frequency: 433_920_000, preset: Preset::Am650, radio: oxiflipper_kit::Radio::Chosen };

/// The two parts, which somebody else may need.
#[derive(Clone, Default)]
pub struct Bench {
    device: Device,
    pub packets: Rc<RefCell<VecDeque<Vec<u8>>>>,
    pub is_wanted: Rc<Cell<bool>>,
    other: Rc<WakerSlot>,
}

struct Chip {
    bench: Bench,
    meter: Loud,
}

struct Loud;

pub struct World {
    pub bench: Bench,
    desks: [Desk; 2],
    pub log: RefCell<Vec<String>>,
    /// What the app gives when it is asked for pulses, and whether it says that this was all or does not answer any more.
    pub makes: RefCell<Vec<Pulse>>,
    pub hangs: Cell<bool>,
}

struct Open;

impl Rules for Open {
    fn limits(&self) -> Limits {
        Limits::Region
    }

    fn may_send(&self, _: u32) -> Result<(), Barred> {
        Ok(())
    }

    fn region(&self) -> Option<Region> {
        None
    }
}

pub struct NoKey;

impl Opens for NoKey {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }
}

impl Vault for NoKey {
    type Opened<'v> = Self;

    async fn open(&self) -> Option<Self> {
        None
    }
}

impl Bench {
    /// Somebody who needs the parts more takes them, or gives them back.
    pub fn want(&self, is_wanted: bool) {
        self.is_wanted.set(is_wanted);
        self.other.wake();
    }

    async fn lend(&self, work: impl Future<Output = ()>) -> Result<(), Refusal> {
        let taken = poll_fn(|cx| {
            self.other.register(cx.waker());
            if self.is_wanted.get() { Poll::Ready(()) } else { Poll::Pending }
        });
        match select(taken, work).await {
            Either::First(()) => Err(Refusal::InUse(By::Other)),
            Either::Second(()) => Ok(()),
        }
    }
}

impl Parts for Bench {
    async fn light(&mut self, work: impl AsyncFnOnce(&mut dyn Ear, &mut dyn Emitter)) -> Result<(), Refusal> {
        let (mut ear, mut emitter) = (self.device.ear.clone(), self.device.emitter.clone());
        self.lend(work(&mut ear, &mut emitter)).await
    }

    async fn radio(&mut self, _: Antenna, work: impl AsyncFnOnce(&mut dyn Air)) -> Result<(), Refusal> {
        let mut chip = Chip { bench: self.clone(), meter: Loud };
        self.lend(work(&mut chip)).await
    }

    fn chosen(&self) -> Antenna {
        Antenna::Inside
    }
}

impl Meter for Loud {
    fn strength(&mut self) -> Option<i16> {
        Some(-600)
    }
}

impl Radio for Chip {
    fn tune(&mut self, _: &ports::Tuning<'_>) -> Result<Used, Untuned> {
        Ok(Used::Inside)
    }

    fn may_send(&self, _: u32, _: Limits) -> Result<(), Barred> {
        Ok(())
    }

    fn region(&self) -> Option<Region> {
        None
    }

    fn listen(&mut self) -> (&mut dyn Ear, &mut dyn Meter) {
        (&mut self.bench.device.radio.ear, &mut self.meter)
    }

    fn has_module(&mut self) -> bool {
        false
    }

    fn emitter(&mut self) -> &mut dyn Emitter {
        &mut self.bench.device.radio.emitter
    }
}

impl Packets for Chip {
    fn listen(&mut self, _: &ports::Tuning<'_>) -> Result<Used, Untuned> {
        Ok(Used::Inside)
    }

    fn poll_hear(&mut self, _: &mut Context<'_>, into: &mut [u8; LONGEST_PACKET]) -> Poll<Result<Packet, RadioGone>> {
        let Some(packet) = self.bench.packets.borrow_mut().pop_front() else { return Poll::Pending };
        into[..packet.len()].copy_from_slice(&packet);
        Poll::Ready(Ok(Packet { length: packet.len(), strength: -600, quality: 3 }))
    }

    fn is_hearing(&mut self) -> bool {
        !self.bench.packets.borrow().is_empty()
    }

    fn send(&mut self, _: &[u8], _: Limits) -> Result<(), Unheard> {
        Ok(())
    }

    fn poll_gone(&mut self, _: &mut Context<'_>) -> Poll<Result<(), RadioGone>> {
        Poll::Ready(Ok(()))
    }

    fn rest(&mut self) {}
}

impl World {
    pub fn new() -> Self {
        Self {
            bench: Bench::default(),
            desks: [Desk::new(), Desk::new()],
            log: RefCell::default(),
            makes: RefCell::default(),
            hangs: Cell::default(),
        }
    }

    pub fn device(&self) -> &Device {
        &self.bench.device
    }

    pub async fn sleep(&self, milliseconds: u64) {
        let clock: &dyn Clock = &self.device().clock;
        clock.sleep(milliseconds).await;
    }

    /// What went out by the radio and by the light. No test uses both.
    pub fn plays(&self) -> Vec<Play> {
        let Device { emitter, radio, .. } = self.device();
        [radio.emitter.plays(), emitter.plays()].concat()
    }

    /// Whether anything that the app began is still on.
    pub fn is_at_rest(&self) -> bool {
        let Device { emitter, ear, radio, .. } = self.device();
        let is_sending = emitter.is_sending() || radio.emitter.is_sending();
        !is_sending && !ear.is_listening() && !radio.ear.is_listening()
    }

    /// The app is there, does `script`, and stays. `person` moves the time and touches things meanwhile.
    pub fn app<'w>(
        &'w self,
        script: impl AsyncFnOnce(&mut Hand<'_, '_>, &World) + 'w,
        person: impl FnOnce(&AppAir<'_>, &mut dyn FnMut(u64)),
    ) {
        let mut space = Space::new();
        let air = AppAir::new(&Open, &self.device().clock, &mut space);
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(self.device().card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&self.desks[0], &self.desks[1]],
                Box::leak(Box::default()),
                &self.device().clock,
            )
            .await
        });
        tasks.add(async {
            Slot::new(&self.desks[1]).mount().await.expect("a card");
            let mut bench = self.bench.clone();
            air.run(&mut bench, Files::new(&self.desks[0]), &NoKey, &mut oxiflipper_subghz::Engine::default()).await
        });
        tasks.add(async {
            loop {
                let mut room = Room::Empty;
                match air.next(&mut room).await {
                    Next::Heard(heard) => self.log.borrow_mut().push(format!("{heard:?}")),
                    Next::Pulses { part, count } => {
                        let mut makes = self.makes.borrow_mut();
                        let count = count.min(makes.len());
                        if count > 0 || !self.hangs.get() {
                            air.gave(part, &makes.drain(..count).collect::<Vec<_>>());
                        }
                    }
                }
            }
        });
        tasks.add(async {
            let mut hand = air.hand();
            script(&mut hand, self).await;
            std::future::pending::<()>().await;
        });
        tasks.settle();
        person(&air, &mut |milliseconds| tasks.run_for(&self.device().clock, milliseconds));
    }
}

/// Asks for something that has no answer but yes or no.
pub async fn ask(hand: &mut Hand<'_, '_>, what: OnAir<'_>) -> Result<(), Refusal> {
    let mut bytes = [0; 512];
    hand.air(what, &mut oxiflipper_calls::Writer::new(&mut bytes)).await
}

/// Something that only ends when somebody ends it, in pulses of a millisecond.
pub fn endless() -> OnAir<'static> {
    const LONG: Pulse = Pulse::high(1_000);
    let pulses = oxiflipper_calls::Row::new(&[LONG, LONG]).expect("it is short");
    OnAir::SendPulses { pulses, on: ON, lasts: Lasts::UntilStopped, goes_on: false }
}
