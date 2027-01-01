// SPDX-License-Identifier: GPL-3.0-only

//! A device with an app on it, a radio that is only air, and somebody who holds cards and readers to it.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::Future,
    rc::Rc,
};

use embassy_futures::select::{Either, select};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, mutex::Mutex};
use oxiflipper_app_nfc::{Desk, Port};
use oxiflipper_calls::NfcRequest;
use oxiflipper_kit::{
    Came, News, Part, Refusal,
    nfc::{
        Card, Frame, Front, Heard as Answered, Reader, Send, Step, Technology,
        air::{Harm, meet},
    },
};
use oxiflipper_ports::{Clock, Field, Near, NearFault, Permit, Reach};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_sandbox::Drivers as _;

/// Everything lives as long as the test does.
pub fn keep<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

type Slots = Vec<(Technology, Box<dyn Card>)>;

/// The antenna. A step of a reader takes a millisecond.
#[derive(Clone)]
pub struct Radio(Rc<Air>);

struct Air {
    clock: &'static dyn Clock,
    cards: RefCell<Slots>,
    is_on: Cell<bool>,
    /// The card that the device is.
    acts: Cell<Option<Front>>,
    /// The readers that come to it, one after the other.
    visits: RefCell<VecDeque<Rc<RefCell<dyn Reader>>>>,
    other_field: Cell<bool>,
    fault: Cell<Option<NearFault>>,
    /// Nothing that is said comes to an end.
    is_slow: Cell<bool>,
}

impl Radio {
    fn new(clock: &'static dyn Clock) -> Self {
        Self(Rc::new(Air {
            clock,
            cards: RefCell::default(),
            is_on: Cell::new(false),
            acts: Cell::new(None),
            visits: RefCell::default(),
            other_field: Cell::new(false),
            fault: Cell::new(None),
            is_slow: Cell::new(false),
        }))
    }

    pub fn is_on(&self) -> bool {
        self.0.is_on.get()
    }

    pub fn acts(&self) -> Option<Front> {
        self.0.acts.get()
    }

    pub fn hold(&self, technology: Technology, card: impl Card + 'static) {
        self.0.cards.borrow_mut().push((technology, Box::new(card)));
    }

    pub fn take_cards(&self) {
        self.0.cards.borrow_mut().clear();
    }

    pub fn set_other_field(&self, is_there: bool) {
        self.0.other_field.set(is_there);
    }

    pub fn fail(&self, fault: NearFault) {
        self.0.fault.set(Some(fault));
    }

    pub fn be_slow(&self, is_slow: bool) {
        self.0.is_slow.set(is_slow);
    }

    pub fn visit(&self, reader: &Rc<RefCell<impl Reader + 'static>>) {
        self.0.visits.borrow_mut().push_back(reader.clone());
    }
}

fn field(cards: &mut Slots) -> Vec<(Technology, &mut dyn Card)> {
    cards.iter_mut().map(|(technology, card)| (*technology, &mut **card as &mut dyn Card)).collect()
}

/// Notes whether the field is on.
struct Watched<'a>(&'a Air, &'a mut dyn Reader);

impl Reader for Watched<'_> {
    fn next(&mut self) -> Step<'_> {
        let step = self.1.next();
        match step {
            Step::Send(_) | Step::Wait(_) => self.0.is_on.set(true),
            Step::Reset(_) => self.0.is_on.set(false),
            Step::Over => {}
        }
        step
    }

    fn heard(&mut self, heard: Answered<'_>) {
        self.1.heard(heard);
    }
}

pub struct Lit(Rc<Air>);

impl Drop for Lit {
    fn drop(&mut self) {
        self.0.is_on.set(false);
        self.0.cards.borrow_mut().iter_mut().for_each(|(_, card)| card.field_lost());
    }
}

impl Field for Lit {
    async fn on(&mut self, _: Technology) -> Result<(), NearFault> {
        self.0.is_on.set(true);
        Ok(())
    }

    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        let mut reader = Watched(&self.0, reader);
        loop {
            if let Some(fault) = self.0.fault.take() {
                return Err(fault);
            }
            self.0.is_on.set(true);
            if !self.0.is_slow.get() && meet(&mut reader, &mut field(&mut self.0.cards.borrow_mut()), |_| Harm::None, 1)
            {
                return Ok(());
            }
            self.0.clock.sleep(1).await;
        }
    }
}

struct Acting<'a>(&'a Air);

impl Drop for Acting<'_> {
    fn drop(&mut self) {
        self.0.acts.set(None);
    }
}

/// So that the test can still ask it afterwards.
struct Visitor(Rc<RefCell<dyn Reader>>);

impl Visitor {
    fn step(&self, technology: Technology, card: &mut dyn Card) -> bool {
        struct Lent<'a>(&'a mut dyn Reader);

        impl Reader for Lent<'_> {
            fn next(&mut self) -> Step<'_> {
                self.0.next()
            }

            fn heard(&mut self, heard: Answered<'_>) {
                self.0.heard(heard);
            }
        }

        meet(&mut Lent(&mut *self.0.borrow_mut()), &mut [(technology, card)], |_| Harm::None, 1)
    }
}

impl Near for Radio {
    async fn talk(&mut self, reader: &mut dyn Reader) -> Result<(), NearFault> {
        self.field().talk(reader).await
    }

    async fn act(&mut self, _: &impl Permit, guise: &Front, card: &mut (dyn Card + core::marker::Send)) -> NearFault {
        let air = &*self.0;
        air.acts.set(Some(*guise));
        let _acting = Acting(air);
        let technology = match guise {
            Front::A(_) => Technology::A,
            Front::F { .. } => Technology::F,
            Front::V => Technology::V,
        };
        loop {
            if let Some(fault) = air.fault.take() {
                return fault;
            }
            let visitor = air.visits.borrow_mut().pop_front();
            if let Some(reader) = visitor {
                let visitor = Visitor(reader);
                while !visitor.step(technology, &mut *card) {
                    air.clock.sleep(1).await;
                }
                card.field_lost();
            }
            air.clock.sleep(5).await;
        }
    }
}

impl Reach for Radio {
    type Field<'a> = Lit;

    fn field(&mut self) -> Lit {
        Lit(self.0.clone())
    }

    async fn watch(&mut self, hear: &mut dyn FnMut(bool)) -> NearFault {
        let mut before = None;
        loop {
            let now = self.0.other_field.get();
            if before.replace(now) != Some(now) {
                hear(now);
            }
            if let Some(fault) = self.0.fault.take() {
                return fault;
            }
            self.0.clock.sleep(10).await;
        }
    }
}

/// The app has its side until it is closed.
type Open = Mutex<NoopRawMutex, Option<Port<'static>>>;

pub struct Room {
    pub device: &'static Device,
    pub radio: Radio,
    pub desk: &'static Desk,
    port: &'static Open,
    tasks: RefCell<Tasks<'static>>,
}

/// What somebody waits for.
pub struct Pending<T>(Rc<RefCell<Option<T>>>);

impl<T> Pending<T> {
    pub fn get(&self) -> Option<T> {
        self.0.borrow_mut().take()
    }
}

impl Room {
    pub fn new() -> Self {
        let device: &Device = keep(Device::new());
        let desk: &Desk = keep(Desk::new());
        let radio = Radio::new(&device.clock);
        let mut tasks = Tasks::new();
        let mut antenna = radio.clone();
        tasks.add(async move {
            loop {
                desk.wanted().await;
                desk.work(&mut antenna).await;
            }
        });
        let port = keep(Mutex::new(Some(desk.port())));
        Self { device, radio, desk, port, tasks: RefCell::new(tasks) }
    }

    pub fn wait(&self, milliseconds: u64) {
        self.tasks.borrow_mut().run_for(&self.device.clock, milliseconds);
    }

    fn add<T: 'static>(&self, work: impl Future<Output = T> + 'static) -> Pending<T> {
        let done = Rc::new(RefCell::new(None));
        let place = done.clone();
        self.tasks.borrow_mut().add(async move {
            let value = work.await;
            *place.borrow_mut() = Some(value);
        });
        Pending(done)
    }

    fn start<T: 'static>(&self, work: impl Future<Output = T> + 'static) -> Pending<T> {
        let pending = self.add(work);
        self.wait(0);
        pending
    }

    fn run<T: 'static>(&self, work: impl Future<Output = T> + 'static) -> T {
        let done = self.start(work);
        for _ in 0..30_000 {
            if let Some(value) = done.get() {
                return value;
            }
            self.wait(1);
        }
        panic!("it never comes")
    }

    pub fn act(&self, request: NfcRequest<'static>) -> Result<(), Refusal> {
        let port = self.port;
        self.run(async move { port.lock().await.as_mut().expect("the app is open").nfc(request).await })
    }

    pub fn keep_sending(&self) -> Result<(), Refusal> {
        let port = self.port;
        self.run(async move { port.lock().await.as_mut().expect("the app is open").keep_sending(Part::Nfc).await })
    }

    pub fn stop(&self) {
        let port = self.port;
        self.run(async move { port.lock().await.as_mut().expect("the app is open").stop(Part::Nfc).await });
    }

    pub fn say(&self, send: Send<'_>) -> Pending<Result<(Came, Frame), Refusal>> {
        self.start(said(self.port, &send))
    }

    pub fn step(&self, send: Send<'_>) -> Result<(Came, Frame), Refusal> {
        self.run(said(self.port, &send))
    }

    /// The app reads with this, as `Nfc::run` of the kit does.
    pub fn read_with<R: Reader + 'static>(&self, mut reader: R) -> Result<R, Refusal> {
        let port = self.port;
        self.run(async move {
            let mut into = Frame::new();
            loop {
                let step = reader.next();
                if let Step::Over = step {
                    return Ok(reader);
                }
                let is_reset = matches!(step, Step::Reset(_));
                let came = port.lock().await.as_mut().expect("the app is open").nfc_step(step, &mut into).await?;
                if !is_reset {
                    reader.heard(came.heard(&into));
                }
            }
        })
    }

    /// The app is over.
    pub fn close(&self) {
        let port = self.port;
        self.run(async move { drop(port.lock().await.take()) });
    }

    pub fn rests(&self) -> Pending<()> {
        let desk = self.desk;
        self.start(desk.rests())
    }

    /// What the app hears next, if that comes in the next three seconds.
    pub fn hear(&self) -> Option<News<'static>> {
        self.hear_within(3_000)
    }

    pub fn hear_within(&self, milliseconds: u64) -> Option<News<'static>> {
        let (desk, clock): (_, &dyn Clock) = (self.desk, &self.device.clock);
        self.run(async move {
            match select(desk.news(keep(Frame::new())), clock.sleep(milliseconds)).await {
                Either::First(news) => Some(news),
                Either::Second(()) => None,
            }
        })
    }
}

fn said(port: &'static Open, send: &Send<'_>) -> impl Future<Output = Result<(Came, Frame), Refusal>> + use<> {
    let (frame, technology, gap, listen) = (send.frame.clone(), send.technology, send.gap, send.listen);
    async move {
        let mut into = Frame::new();
        let step = Step::Send(Send { technology, frame: &frame, gap, listen });
        let came = port.lock().await.as_mut().expect("the app is open").nfc_step(step, &mut into).await?;
        Ok((came, into))
    }
}
