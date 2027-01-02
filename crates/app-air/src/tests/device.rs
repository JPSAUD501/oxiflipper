// SPDX-License-Identifier: GPL-3.0-only

//! A made-up device with an app in it: the radio and the light, somebody else who may take them, and the host.

use std::{
    boxed::Box,
    cell::{Cell, RefCell},
    collections::VecDeque,
    convert::Infallible,
    format,
    future::poll_fn,
    pin::Pin,
    rc::Rc,
    string::String,
    task::{Context, Poll},
    vec::Vec,
};

use embassy_futures::{
    join::join3,
    select::{Either, select},
};
use oxiflipper_calls::{OnAir, Reader, Writer};
use oxiflipper_kit::{By, Lasts, Part, Refusal, Tuning};
use oxiflipper_ports::codes::Preset;
use oxiflipper_ports::{
    self as ports, Air as Radios, Antenna, Barred, Clock, Ear, Emitter, Files, LONGEST_PACKET, Limits, Meter, Packet,
    Packets, Radio, RadioGone, Region, Slot, Unheard, Untuned, Used, WakerSlot, serve,
};
use oxiflipper_pretend::{Device, Play, Tasks};
use oxiflipper_sandbox::{Can, Drivers};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::Storage;

use crate::{
    Air, Comes, Desk, Hears, Light, Long, Opens, Packets as OfPackets, Parts, Rules, Sends, Short, Tools, Vault,
    desk::{Does, Hand, Next},
};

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
    desks: [ports::Desk; 2],
    turn: Cell<Turn>,
    asked: RefCell<Vec<u8>>,
    app: WakerSlot,
    driver: WakerSlot,
    pub log: RefCell<Vec<String>>,
    /// What the app gives when it is asked for pulses, and whether it says that this was all or does not answer any more.
    pub makes: RefCell<Vec<Pulse>>,
    pub hangs: Cell<bool>,
}

/// Whose turn it is with what the app asked for, as the window of an app has it.
#[derive(Clone, Copy, Default)]
enum Turn {
    #[default]
    App,
    Lacks(Can),
    Asks(Can),
    Stops(Part),
    Done(Result<(), Refusal>),
}

/// What the app does.
pub struct App<'w>(&'w World);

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

    async fn radio(&mut self, _: Antenna, work: impl AsyncFnOnce(&mut dyn Radios)) -> Result<(), Refusal> {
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
            desks: [ports::Desk::new(), ports::Desk::new()],
            turn: Cell::default(),
            asked: RefCell::default(),
            app: WakerSlot::new(),
            driver: WakerSlot::new(),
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
        script: impl AsyncFnOnce(&App<'_>, &World) + 'w,
        person: impl FnOnce(&Air, &mut dyn FnMut(u64)),
    ) {
        let air = Air::new();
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
            self.bring(&air).await
        });
        tasks.add(async {
            script(&App(self), self).await;
            std::future::pending::<()>().await;
        });
        tasks.settle();
        person(&air, &mut |milliseconds| tasks.run_for(&self.device().clock, milliseconds));
    }

    /// Has one driver there at a time, as the firmware does.
    async fn bring(&self, air: &Air) {
        let mut there = Can::NOTHING;
        let mut driver: Option<Pin<Box<dyn Future<Output = Infallible> + '_>>> = None;
        loop {
            let comes = poll_fn(|cx| {
                if let Some(driver) = &mut driver {
                    let _ = driver.as_mut().poll(cx);
                }
                self.driver.register(cx.waker());
                match self.turn.get() {
                    Turn::Lacks(wanted) => Poll::Ready((air.answers(wanted, there), true)),
                    _ => air.poll_comes(cx, there).map(|comes| match comes {
                        Comes::ToAnswer => (Can::NOTHING, false),
                        Comes::ToListen(can) => (can, false),
                    }),
                }
            });
            let (can, is_asked) = comes.await;
            if can != there {
                drop(driver.take());
                air.is_gone();
                there = can;
                driver = (can != Can::NOTHING).then(|| Box::pin(self.driver(can, air)) as Pin<Box<_>>);
            }
            match self.turn.get() {
                Turn::Lacks(_) if is_asked => self.turn.set(Turn::Asks(can)),
                Turn::Asks(_) if can == Can::NOTHING => {
                    self.turn.set(Turn::Lacks(self.wanted()));
                }
                _ => {}
            }
        }
    }

    fn wanted(&self) -> Can {
        Can::for_air(&Reader::new(&self.asked.borrow()).take().expect("the app said it"))
    }

    async fn driver(&self, can: Can, air: &Air) -> Infallible {
        let (mut long, mut short) = (Box::new(Long::EMPTY), Short::EMPTY);
        let desk = &Desk::new(air, &self.device().clock, Some(&mut long), Some(&mut short));
        let (parts, codes) = (&mut self.bench.clone(), &mut oxiflipper_subghz::Engine::default());
        let files = Files::new(&self.desks[0]);
        match can {
            Can::LIGHT => self.beside::<Light>(desk, Light::run(desk, parts)).await,
            Can::HEARS => self.beside::<Hears>(desk, Hears::run(desk, parts, codes)).await,
            Can::PACKETS => self.beside::<OfPackets>(desk, OfPackets::run(desk, parts, &Open)).await,
            Can::SENDS => {
                let tools = Tools { files, vault: NoKey, codes, rules: &Open };
                self.beside::<Sends>(desk, Sends::run(desk, parts, tools)).await
            }
            _ => std::future::pending().await,
        }
    }

    async fn beside<D: Does>(&self, desk: &Desk<'_>, run: impl Future<Output = Infallible>) -> Infallible {
        let news = async {
            loop {
                match desk.next().await {
                    Next::News => desk.tell_next(&mut |news| self.log.borrow_mut().push(format!("{news:?}"))),
                    Next::Gives(part, count) => {
                        let mut makes = self.makes.borrow_mut();
                        let count = count.min(makes.len());
                        if count > 0 || !self.hangs.get() {
                            desk.gave(part, &makes.drain(..count).collect::<Vec<_>>());
                        }
                    }
                }
            }
        };
        join3(run, self.work(&mut Hand::<D>::new(desk)), news).await.0
    }

    async fn work<D: Drivers>(&self, driver: &mut D) -> Infallible {
        loop {
            let asked = poll_fn(|cx| {
                self.driver.register(cx.waker());
                match self.turn.get() {
                    Turn::Asks(can) if can == D::CAN => Poll::Ready(None),
                    Turn::Stops(part) => Poll::Ready(Some(part)),
                    _ => Poll::Pending,
                }
            });
            let done = match asked.await {
                Some(part) => {
                    driver.stop(part).await;
                    Ok(())
                }
                None => {
                    let asked = self.asked.borrow().clone();
                    let ask = Reader::new(&asked).take().expect("the app said it");
                    driver.air(ask, &mut Writer::new(&mut [0; 512])).await
                }
            };
            self.turn.set(Turn::Done(done));
            self.app.wake();
        }
    }
}

impl App<'_> {
    /// Asks for something that has no answer but yes or no.
    pub async fn ask(&self, what: OnAir<'_>) -> Result<(), Refusal> {
        let mut bytes = [0; 1024];
        let mut to = Writer::new(&mut bytes);
        to.put(what);
        let length = to.finish().expect("it is short");
        self.0.asked.replace(bytes[..length].to_vec());
        self.waits(Turn::Lacks(Can::for_air(&what))).await
    }

    pub async fn stop(&self, part: Part) {
        self.waits(Turn::Stops(part)).await.expect("it never fails");
    }

    async fn waits(&self, turn: Turn) -> Result<(), Refusal> {
        let Self(World { turn: now, app, driver, .. }) = self;
        now.set(turn);
        driver.wake();
        poll_fn(|cx| {
            app.register(cx.waker());
            let Turn::Done(done) = now.get() else { return Poll::Pending };
            now.set(Turn::App);
            Poll::Ready(done)
        })
        .await
    }
}

/// Something that only ends when somebody ends it, in pulses of a millisecond.
pub fn endless() -> OnAir<'static> {
    const LONG: Pulse = Pulse::high(1_000);
    let pulses = oxiflipper_calls::Row::new(&[LONG, LONG]).expect("it is short");
    OnAir::SendPulses { pulses, on: ON, lasts: Lasts::UntilStopped, goes_on: false }
}
