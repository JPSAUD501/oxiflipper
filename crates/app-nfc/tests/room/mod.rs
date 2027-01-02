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
use oxiflipper_app_nfc::{Desk, Reads, Tag};
use oxiflipper_calls::{NfcRequest, Wave};
use oxiflipper_kit::{
    Came, News, Part, Refusal,
    nfc::{
        Card, Frame, Front, Heard as Answered, Listen, Reader, Send, Step, Technology,
        air::{Harm, meet},
    },
};
use oxiflipper_ports::{Clock, Field, Near, NearFault, Permit, Reach};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_sandbox::{Can, Drivers as _};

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

/// One thing at a time is asked of the two sides.
struct Sides {
    desk: &'static Desk,
    tag: Tag<'static>,
    turn: Mutex<NoopRawMutex, ()>,
}

impl Sides {
    /// Whoever a firmware would have in memory for it answers.
    async fn act(&self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        let _turn = self.turn.lock().await;
        match self.desk.answers(Can::for_nfc(&request)) {
            Can::NFC_TAG => (&self.tag).nfc(request).await,
            _ => Reads::new(self.desk).nfc(request).await,
        }
    }

    async fn step(&self, step: Step<'_>, into: &mut Frame) -> Result<Came, Refusal> {
        let _turn = self.turn.lock().await;
        let ask = match step {
            Step::Send(Send { technology, frame, gap, listen: Listen { within, receive } }) => {
                let frame = Wave::new(frame).expect("it is not cut");
                NfcRequest::Send { technology, frame, gap, within, receive }
            }
            Step::Reset(time) => NfcRequest::Reset(time),
            Step::Wait(_) | Step::Over => return Ok(Came::Silence),
        };
        let mut result = Came::Silence;
        if self.desk.answers(Can::NFC_ASKS) == Can::NFC_TAG {
            (&self.tag).nfc(ask).await?;
        } else {
            let mut then = |came, frame: &Frame| {
                result = came;
                into.clone_from(frame);
            };
            Reads::new(self.desk).nfc_step(ask, &mut then).await?;
        }
        Ok(result)
    }
}

pub struct Room {
    pub device: &'static Device,
    pub radio: Radio,
    pub desk: &'static Desk,
    sides: &'static Sides,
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
        let sides: &Sides = keep(Sides { desk, tag: Tag::new(desk), turn: Mutex::new(()) });
        tasks.add(async move {
            loop {
                desk.wanted(Can::NFC).await;
                Reads::new(desk).work(&mut antenna).await;
                sides.tag.work(&mut antenna).await;
            }
        });
        Self { device, radio, desk, sides, tasks: RefCell::new(tasks) }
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
        self.run(self.sides.act(request))
    }

    pub fn keep_sending(&self) -> Result<(), Refusal> {
        let mut reads = Reads::new(self.desk);
        self.run(async move { reads.keep_sending(Part::Nfc).await })
    }

    pub fn stop(&self) {
        let mut reads = Reads::new(self.desk);
        self.run(async move { reads.stop(Part::Nfc).await });
    }

    pub fn say(&self, send: Send<'_>) -> Pending<Result<(Came, Frame), Refusal>> {
        self.start(said(self.sides, &send))
    }

    pub fn step(&self, send: Send<'_>) -> Result<(Came, Frame), Refusal> {
        self.run(said(self.sides, &send))
    }

    /// The app reads with this, as `Nfc::run` of the kit does.
    pub fn read_with<R: Reader + 'static>(&self, mut reader: R) -> Result<R, Refusal> {
        let sides = self.sides;
        self.run(async move {
            let mut into = Frame::new();
            loop {
                let step = reader.next();
                if let Step::Over = step {
                    return Ok(reader);
                }
                let is_reset = matches!(step, Step::Reset(_));
                let came = sides.step(step, &mut into).await?;
                if !is_reset {
                    reader.heard(came.heard(&into));
                }
            }
        })
    }

    /// The app is over.
    pub fn close(&self) {
        self.run(self.desk.close());
    }

    /// What the app hears next, if that comes in the next three seconds.
    pub fn hear(&self) -> Option<News<'static>> {
        self.hear_within(3_000)
    }

    pub fn hear_within(&self, milliseconds: u64) -> Option<News<'static>> {
        let (sides, clock): (_, &dyn Clock) = (self.sides, &self.device.clock);
        self.run(async move {
            let frame = keep(Frame::new());
            let said = select(sides.tag.said(frame), clock.sleep(milliseconds)).await;
            match said {
                Either::First(said) => said.news(Some(frame)),
                Either::Second(()) => None,
            }
        })
    }
}

fn said(sides: &'static Sides, send: &Send<'_>) -> impl Future<Output = Result<(Came, Frame), Refusal>> + use<> {
    let (frame, technology, gap, listen) = (send.frame.clone(), send.technology, send.gap, send.listen);
    async move {
        let mut into = Frame::new();
        let step = Step::Send(Send { technology, frame: &frame, gap, listen });
        let came = sides.step(step, &mut into).await?;
        Ok((came, into))
    }
}
