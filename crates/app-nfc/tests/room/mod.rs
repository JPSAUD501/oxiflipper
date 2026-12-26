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
use oxiflipper_app_nfc::{Desk, Held, LONGEST_NEWS, Port, Worker};
use oxiflipper_calls::{NfcNews, NfcRequest};
use oxiflipper_kit::{
    Came, LONGEST_COMMAND, Layer, Refusal, Rights,
    nfc::{
        Card, Frame, Front, Heard, Reader, Send, Step, Technology,
        air::{Harm, meet},
        file::{Stored, save},
    },
};
use oxiflipper_ports::{Clock, Field, Files, Near, NearFault, Permit, Reach, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_sandbox::{Home, Nfc as _};
use oxiflipper_storage::Storage;

/// Everything lives as long as the test does.
pub fn keep<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

/// A key whose action says that it sends.
pub struct Pressed;

impl Permit for Pressed {}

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

    /// The last one.
    pub fn take_card(&self) {
        self.0.cards.borrow_mut().pop();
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

    pub fn visit(&self, reader: &Rc<RefCell<impl Reader + 'static>>) {
        self.0.visits.borrow_mut().push_back(reader.clone());
    }

    /// Another reader looks at the cards that lie there.
    pub fn look(&self, reader: &mut impl Reader) {
        let mut cards = self.0.cards.borrow_mut();
        cards.iter_mut().for_each(|(_, card)| card.field_lost());
        assert!(meet(reader, &mut field(&mut cards), |_| Harm::None, 20_000), "it never ends");
        cards.iter_mut().for_each(|(_, card)| card.field_lost());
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
            Step::Send(_) => self.0.is_on.set(true),
            Step::Reset(_) => self.0.is_on.set(false),
            Step::Over => {}
        }
        step
    }

    fn heard(&mut self, heard: Heard<'_>) {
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
            if meet(&mut reader, &mut field(&mut self.0.cards.borrow_mut()), |_| Harm::None, 1) {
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

            fn heard(&mut self, heard: Heard<'_>) {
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
        let desks: &[oxiflipper_ports::Desk; 2] = keep([const { oxiflipper_ports::Desk::new() }; 2]);
        let desk: &Desk = keep(Desk::new());
        let radio = Radio::new(&device.clock);
        let mut tasks = Tasks::new();
        tasks.add(async move {
            let storage = RefCell::new(Storage::new(device.card.clone()));
            serve(async || storage.borrow_mut(), &[&desks[0], &desks[1]], &device.clock).await
        });
        let mut antenna = radio.clone();
        tasks.add(async move {
            Slot::new(&desks[1]).mount().await.expect("a card");
            let home = Home::new(Files::new(&desks[0]), "mine", Rights::NONE, None).expect("the name is short");
            let mut worker = Worker::new(desk, keep(Held::new()), home, &device.clock, &device.random);
            loop {
                worker.rest().await;
                worker.work(&mut antenna).await;
            }
        });
        let port = keep(Mutex::new(Some(desk.port())));
        Self { device, radio, desk, port, tasks: RefCell::new(tasks) }
    }

    pub fn put(&self, name: &str, card: &impl Stored) {
        self.device.card.put(&format!("apps_data/mine/{name}"), &text(card));
    }

    pub fn file(&self, name: &str) -> String {
        let bytes = self.device.card.file(&format!("apps_data/mine/{name}")).expect("the file");
        String::from_utf8(bytes).expect("a text")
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

    pub fn start<T: 'static>(&self, work: impl Future<Output = T> + 'static) -> Pending<T> {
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

    /// Goes on until the desk has it, and no further.
    pub fn begin(&self, request: NfcRequest<'static>) -> Pending<Result<(), Refusal>> {
        let port = self.port;
        let pending =
            self.add(async move { port.lock().await.as_mut().expect("the app is open").act(request).await });
        while !self.desk.is_sending() {
            assert!(self.tasks.borrow_mut().step(), "it never begins");
        }
        pending
    }

    pub fn act(&self, request: NfcRequest<'static>) -> Result<(), Refusal> {
        let port = self.port;
        self.run(async move { port.lock().await.as_mut().expect("the app is open").act(request).await })
    }

    /// The same, while the app hears of a key that sends.
    pub fn press(&self, request: NfcRequest<'static>) -> Result<(), Refusal> {
        let _key = self.desk.key(&Pressed);
        self.act(request)
    }

    pub fn say(&self, layer: Layer, say: &'static [u8]) -> Pending<Result<Vec<u8>, Refusal>> {
        self.start(exchange(self.port, layer, say))
    }

    pub fn exchange(&self, layer: Layer, say: &'static [u8]) -> Result<Vec<u8>, Refusal> {
        self.run(exchange(self.port, layer, say))
    }

    pub fn step(&self, send: Send<'_>) -> Result<(Came, Frame), Refusal> {
        let (port, frame) = (self.port, send.frame.clone());
        let Send { technology, gap, listen, .. } = send;
        self.run(async move {
            let mut into = Frame::new();
            let step = Step::Send(Send { technology, frame: &frame, gap, listen });
            let came = port.lock().await.as_mut().expect("the app is open").step(step, &mut into).await?;
            Ok((came, into))
        })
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
                let came = port.lock().await.as_mut().expect("the app is open").step(step, &mut into).await?;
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
    pub fn hear(&self) -> Option<NfcNews<'static>> {
        self.hear_within(3_000)
    }

    pub fn hear_within(&self, milliseconds: u64) -> Option<NfcNews<'static>> {
        let (desk, clock): (_, &dyn Clock) = (self.desk, &self.device.clock);
        self.run(async move {
            match select(desk.news(keep([0; LONGEST_NEWS])), clock.sleep(milliseconds)).await {
                Either::First(news) => Some(news),
                Either::Second(()) => None,
            }
        })
    }

    /// The same without how far something is.
    pub fn hear_result(&self) -> Option<NfcNews<'static>> {
        loop {
            match self.hear() {
                Some(NfcNews::Progress(_)) => {}
                news => return news,
            }
        }
    }
}

async fn exchange(port: &Open, layer: Layer, say: &[u8]) -> Result<Vec<u8>, Refusal> {
    let mut into = [0; LONGEST_COMMAND];
    let count = port.lock().await.as_mut().expect("the app is open").exchange(layer, say, &mut into).await?;
    Ok(into[..count].to_vec())
}

pub fn text(card: &impl Stored) -> Vec<u8> {
    let mut writer = save(card);
    let (mut text, mut piece) = (Vec::new(), [0; 100]);
    loop {
        match writer.fill(&mut piece) {
            0 => return text,
            count => text.extend(&piece[..count]),
        }
    }
}
