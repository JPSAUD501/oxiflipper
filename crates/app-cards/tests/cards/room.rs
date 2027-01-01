// SPDX-License-Identifier: GPL-3.0-only

//! A device with a made-up antenna, contact and wire, and an app that has them.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    convert::Infallible,
    future::{pending, poll_fn},
    rc::Rc,
    task::{Context, Poll},
};

use oxiflipper_app_cards::{AppCards, Hand, Heard, Host, Master, Memory, Room as News, Served};
use oxiflipper_calls::{Piece, ROW, RfidUse};
use oxiflipper_edges::{Hold, Slot};
use oxiflipper_ibutton::{Chip, Dallas, LARGEST, Model, Rom, Slave};
use oxiflipper_kit::{
    By, Lasts, News as Told, OnCoil, Part, Pin, Refusal,
    rfid::{Card, Protocol, Waves, waves},
};
use oxiflipper_ports::{
    self as ports, Answering, Clock as _, Coil, Contact, Ear, Fault, Late, Permit, WakerSlot, contact::Pull,
};
use oxiflipper_pretend::{Clock, Device, Tasks};
use oxiflipper_sandbox::Drivers as _;
use oxiflipper_signal::{Carrier, Level, Pulse};

pub type Cards = AppCards<'static, Things>;

/// What stays the same for all who have a part of it.
#[derive(Clone)]
pub struct Things {
    pub device: Device,
    pub air: Air,
    pub touch: Touch,
    pub wire: OnWire,
    bench: Rc<(Cell<bool>, Cell<bool>, WakerSlot)>,
}

pub struct Bench(Rc<(Cell<bool>, Cell<bool>, WakerSlot)>);

impl Drop for Bench {
    fn drop(&mut self) {
        self.0.0.set(false);
    }
}

impl Things {
    pub fn is_bench_free(&self) -> bool {
        !self.bench.0.get()
    }

    /// Somebody else begins to wait for it, or has it.
    pub fn want_bench(&self, is_wanted: bool) {
        self.bench.1.set(is_wanted);
        self.bench.2.wake();
    }
}

impl Host for Things {
    type Bench = Bench;
    type Contact<'b> = Touch;
    type Master = Wired;
    type Chip = Wired;

    fn clock(&self) -> &dyn ports::Clock {
        &self.device.clock
    }

    fn try_bench(&self) -> Option<Bench> {
        let (is_taken, is_wanted, _) = &*self.bench;
        (!is_wanted.get() && !is_taken.replace(true)).then(|| Bench(self.bench.clone()))
    }

    async fn wanted(&self) {
        poll_fn(|cx| {
            self.bench.2.register(cx.waker());
            if self.bench.1.get() { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }

    async fn with_coil(&self, _: &mut Bench, work: impl AsyncFnOnce(&mut dyn Coil)) {
        work(&mut self.air.clone()).await;
    }

    fn contact<'b>(&'b self, _: &'b mut Bench) -> Touch {
        self.touch.clone()
    }

    fn is_on_bench(&self, pin: Pin) -> bool {
        pin == Pin::W1
    }

    async fn open(&self, _: Pin, bench: Option<Bench>) -> Result<Wired, Refusal> {
        Ok(Wired { on: self.wire.clone(), _bench: bench })
    }

    async fn be(&self, pin: Pin, bench: Bench, chip: &Chip) -> Result<Wired, Refusal> {
        if pin == Pin::A6 {
            return Err(Refusal::NotPossible);
        }
        self.wire.0.borrow_mut().chip = Some(chip.clone());
        Ok(Wired { on: self.wire.clone(), _bench: Some(bench) })
    }
}

/// The antenna. What is held to it is heard at the pace of the clock.
#[derive(Clone)]
pub struct Air(Rc<RefCell<InAir>>);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Does {
    Rests,
    Listens(Carrier),
    Writes(Carrier),
    Bare,
    Loads,
}

struct InAir {
    clock: Clock,
    does: Does,
    card: Option<Card>,
    /// What it takes to write a blank, and what it is then.
    blank: Option<(Vec<Pulse>, Card)>,
    said: Option<oxiflipper_rfid::Encoder>,
    /// In microseconds: up to when the card was heard, or the pulses last that were taken.
    until: u64,
    is_running: bool,
    reader: Option<u32>,
    given: VecDeque<Option<Pulse>>,
    /// All that went out since the last start.
    out: Vec<Pulse>,
    waker: WakerSlot,
}

impl Air {
    fn new(clock: Clock) -> Self {
        Self(Rc::new(RefCell::new(InAir {
            clock,
            does: Does::Rests,
            card: None,
            blank: None,
            said: None,
            until: 0,
            is_running: false,
            reader: None,
            given: VecDeque::new(),
            out: Vec::new(),
            waker: WakerSlot::new(),
        })))
    }

    pub fn does(&self) -> Does {
        self.0.borrow().does
    }

    pub fn out(&self) -> Vec<Pulse> {
        self.0.borrow().out.clone()
    }

    pub fn hold(&self, card: Option<Card>) {
        let mut air = self.0.borrow_mut();
        (air.card, air.said) = (card, None);
        air.waker.wake();
    }

    pub fn hold_blank(&self, needs: impl IntoIterator<Item = Pulse>, becomes: Card) {
        self.0.borrow_mut().blank = Some((joined(needs), becomes));
    }

    pub fn set_reader(&self, frequency: Option<u32>) {
        let mut air = self.0.borrow_mut();
        air.reader = frequency;
        air.until = air.now();
        air.waker.wake();
    }

    /// None is that something was lost.
    pub fn give(&self, pulses: impl IntoIterator<Item = Option<Pulse>>) {
        let mut air = self.0.borrow_mut();
        air.given.extend(pulses);
        air.waker.wake();
    }

    pub fn has_given(&self) -> bool {
        !self.0.borrow().given.is_empty()
    }

    fn start(&self, does: Does) {
        let mut air = self.0.borrow_mut();
        air.does = does;
        (air.until, air.is_running) = (air.now(), false);
        (air.out, air.said) = (Vec::new(), None);
    }
}

impl InAir {
    /// How far ahead a driver takes pulses, in microseconds.
    const AHEAD: u64 = 50_000;

    fn now(&self) -> u64 {
        self.clock.time() * 1000
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<ports::Heard> {
        let field = match self.does {
            Does::Listens(field) | Does::Writes(field) => field,
            other => panic!("it cannot hear while it {other:?}"),
        };
        self.waker.register(cx.waker());
        if let Some(None) = self.given.front() {
            self.given.pop_front();
            return Poll::Ready(ports::Heard::Lost);
        }
        let mut count = 0;
        while let (Some(Some(pulse)), Some(place)) = (self.given.front(), into.get_mut(count)) {
            *place = *pulse;
            count += 1;
            self.given.pop_front();
        }
        if count > 0 {
            return Poll::Ready(ports::Heard::Pulses(count));
        }
        let Some(card) = self.card.filter(|card| card.protocol().demodulation().field() == field) else {
            return Poll::Pending;
        };
        let now = self.now();
        let said = self.said.get_or_insert_with(|| card.encoder());
        while let Some(place) = into.get_mut(count) {
            let mut next = *said;
            let Some(pulse) = next.next().filter(|pulse| self.until + u64::from(pulse.length()) <= now) else { break };
            (*place, *said) = (pulse, next);
            self.until += u64::from(pulse.length());
            count += 1;
        }
        if count > 0 {
            return Poll::Ready(ports::Heard::Pulses(count));
        }
        let _ = self.clock.poll_until(cx, self.clock.time() + 5);
        Poll::Pending
    }

    /// Without a reader the pulses of a card wait for its waves.
    fn poll_send(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.waker.register(cx.waker());
        let now = self.now();
        let waits = self.does == Does::Loads && self.reader.is_none();
        let is_dry = self.is_running && !waits && now > self.until;
        if is_dry {
            self.is_running = false;
            return Poll::Ready(Err(Late));
        }
        if !self.is_running {
            (self.is_running, self.until) = (true, now);
        }
        let mut count = 0;
        for pulse in pulses {
            if self.until.saturating_sub(now) >= Self::AHEAD {
                break;
            }
            self.until += u64::from(pulse.length());
            self.out.push(*pulse);
            count += 1;
        }
        if count > 0 {
            return Poll::Ready(Ok(count));
        }
        if !waits {
            let _ = self.clock.poll_until(cx, (self.until - Self::AHEAD) / 1000 + 1);
        }
        Poll::Pending
    }
}

impl Coil for Air {
    fn listen(&mut self, field: Carrier) {
        self.start(Does::Listens(field));
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<ports::Heard> {
        self.0.borrow_mut().poll_hear(cx, into)
    }

    fn start_write(&mut self, field: Carrier) {
        self.start(Does::Writes(field));
    }

    fn poll_write(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.0.borrow_mut().poll_send(cx, pulses)
    }

    fn poll_written(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Late>> {
        let air = &mut *self.0.borrow_mut();
        let end = air.until.div_ceil(1000);
        if air.clock.poll_until(cx, end).is_pending() {
            return Poll::Pending;
        }
        air.is_running = false;
        let out = joined(air.out.iter().copied());
        if let Some((_, card)) = air.blank.take_if(|(needs, _)| *needs == out) {
            (air.card, air.said, air.until) = (Some(card), None, air.now());
        }
        Poll::Ready(Ok(()))
    }

    fn start_bare(&mut self) -> bool {
        self.start(Does::Bare);
        true
    }

    fn read_on(&mut self) {}

    fn start_load(&mut self) {
        self.start(Does::Loads);
    }

    fn poll_load(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        self.0.borrow_mut().poll_send(cx, pulses)
    }

    fn poll_reader(&mut self, cx: &mut Context<'_>, known: bool) -> Poll<bool> {
        let air = self.0.borrow();
        air.waker.register(cx.waker());
        if air.reader.is_some() == known { Poll::Pending } else { Poll::Ready(!known) }
    }

    fn frequency(&self) -> Option<u32> {
        self.0.borrow().reader
    }

    fn rest(&mut self) {
        self.0.borrow_mut().does = Does::Rests;
    }
}

/// The contact, with what is held to it.
#[derive(Clone)]
pub struct Touch(Rc<Held>);

pub struct Held {
    pub thing: RefCell<Thing>,
    pub ear: RefCell<oxiflipper_pretend::Ear>,
    /// Somebody takes the number of the key that the device is.
    asks: Cell<bool>,
    waker: WakerSlot,
    pub got: RefCell<Vec<[u8; 8]>>,
}

pub enum Thing {
    Nothing,
    Key(Slave<'static>),
}

pub fn key(number: [u8; 8], memory: &[u8]) -> Slave<'static> {
    let mut whole = vec![0; LARGEST];
    whole[..memory.len()].copy_from_slice(memory);
    Slave::new(Dallas::of(Rom(number)), whole.leak()).expect("it has room")
}

impl Touch {
    pub fn hold(&self, thing: Thing) {
        *self.0.thing.borrow_mut() = thing;
    }

    pub fn held(&self) -> &Held {
        &self.0
    }

    pub fn ask(&self) {
        self.0.asks.set(true);
        self.0.waker.wake();
    }
}

/// What the wire does in a slot, with one key on it.
fn on_the_wire(key: &mut impl oxiflipper_edges::Key, slot: Slot) -> bool {
    let Slot { low, look, .. } = slot;
    if low == 0 {
        return true;
    }
    let is_low = key.answer().unwrap_or(0).max(low);
    let hold = key.rose(is_low);
    let look = low + look.unwrap_or(0);
    let is_held = hold.is_some_and(|Hold { after, low }| (is_low + after..is_low + after + low).contains(&look));
    if let Some(hold) = hold {
        key.rose(hold.low);
    }
    look >= is_low && !is_held
}

impl Contact for Touch {
    async fn pull(&mut self, Pull { low, look, rest }: Pull) -> bool {
        let slot = Slot { low, look, rest };
        match &mut *self.0.thing.borrow_mut() {
            Thing::Nothing => true,
            Thing::Key(key) => on_the_wire(key, slot),
        }
    }

    async fn be(&mut self, _: &dyn Permit, key: &mut (dyn Answering + Send)) -> Infallible {
        loop {
            poll_fn(|cx| {
                self.0.waker.register(cx.waker());
                if self.0.asks.take() { Poll::Ready(()) } else { Poll::Pending }
            })
            .await;
            let mut slot = |low: u32| {
                let answer = key.answer();
                if let Some(Hold { low, .. }) = key.rose(answer.unwrap_or(0).max(low)) {
                    key.rose(low);
                }
                answer.is_none()
            };
            slot(480);
            for bit in 0..8 {
                slot(if 0x33 >> bit & 1 == 1 { 6 } else { 60 });
            }
            let number = std::array::from_fn(|_| (0..8).fold(0, |byte, bit| byte | u8::from(slot(6)) << bit));
            self.0.got.borrow_mut().push(number);
        }
    }

    async fn talk(&mut self, _: &dyn Permit, _: &mut dyn Iterator<Item = Pulse>) -> Result<(), Late> {
        pending().await
    }

    fn ear(&mut self) -> &mut dyn Ear {
        self
    }

    fn fault(&self) -> Option<Fault> {
        None
    }
}

impl Ear for Touch {
    fn listen(&mut self, silence: u32) {
        self.0.ear.borrow_mut().listen(silence);
    }

    fn poll_hear(&mut self, cx: &mut Context<'_>, into: &mut [Pulse]) -> Poll<ports::Heard> {
        self.0.ear.borrow_mut().poll_hear(cx, into)
    }

    fn rest(&mut self) {
        self.0.ear.borrow_mut().rest();
    }
}

/// The wire on a pin, with one chip on it, or with the one that the device is.
#[derive(Clone, Default)]
pub struct OnWire(Rc<RefCell<Line>>);

#[derive(Default)]
struct Line {
    key: Option<Slave<'static>>,
    chip: Option<Chip>,
    lost: Option<By>,
    told: WakerSlot,
    gone: WakerSlot,
}

pub struct Wired {
    on: OnWire,
    _bench: Option<Bench>,
}

impl OnWire {
    pub fn put(&self, key: Slave<'static>) {
        self.0.borrow_mut().key = Some(key);
    }

    pub fn lose(&self, by: By) {
        let mut line = self.0.borrow_mut();
        line.lost = Some(by);
        line.gone.wake();
    }

    /// What a master does to the chip that the device is.
    pub fn with_chip<R>(&self, act: impl FnOnce(&mut Chip) -> R) -> R {
        let mut line = self.0.borrow_mut();
        let result = act(line.chip.as_mut().expect("the device is a chip"));
        line.told.wake();
        result
    }

    pub fn is_chip(&self) -> bool {
        self.0.borrow().chip.is_some()
    }
}

impl Drop for Wired {
    fn drop(&mut self) {
        self.on.0.borrow_mut().chip = None;
    }
}

impl Wired {
    fn poll_gone(&mut self, cx: &mut Context<'_>) -> Poll<By> {
        let line = self.on.0.borrow();
        line.gone.register(cx.waker());
        line.lost.map_or(Poll::Pending, Poll::Ready)
    }
}

impl Master for Wired {
    async fn slot(&mut self, slot: Slot) -> bool {
        self.on.0.borrow_mut().key.as_mut().is_none_or(|key| on_the_wire(key, slot))
    }

    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<By> {
        self.poll_gone(cx)
    }
}

impl Served for Wired {
    fn say(&mut self, code: u8, says: &[u8]) -> bool {
        self.on.with_chip(|chip| chip.say(code, says))
    }

    fn poll_told(&mut self, cx: &mut Context<'_>) -> Poll<Heard> {
        let line = &mut *self.on.0.borrow_mut();
        line.told.register(cx.waker());
        let chip = line.chip.as_mut().expect("it is a chip");
        match chip.told() {
            Some(told) => Poll::Ready(Heard::Told(told)),
            None if chip.has_lost() => Poll::Ready(Heard::Lost),
            None => Poll::Pending,
        }
    }

    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<By> {
        self.poll_gone(cx)
    }
}

/// The app has all of it, and hears everything at once unless it is slow.
pub struct Room {
    pub things: Things,
    pub cards: &'static Cards,
    hand: Rc<RefCell<Option<Hand<'static, 'static, Things>>>>,
    tasks: Tasks<'static>,
    /// Without the pulses.
    news: Rc<RefCell<Vec<String>>>,
    /// None is where something was lost.
    pulses: Rc<RefCell<Vec<Option<Pulse>>>>,
    is_slow: Rc<Cell<bool>>,
}

impl Room {
    pub fn new() -> Self {
        let device = Device::new();
        let held = Held {
            thing: RefCell::new(Thing::Nothing),
            ear: RefCell::new(device.ear.clone()),
            asks: Cell::new(false),
            waker: WakerSlot::new(),
            got: RefCell::default(),
        };
        let things = Things {
            air: Air::new(device.clock.clone()),
            touch: Touch(Rc::new(held)),
            wire: OnWire::default(),
            bench: Rc::default(),
            device,
        };
        let memory: &'static mut Memory = Box::leak(Box::new([0; LARGEST]));
        let cards: &'static Cards = Box::leak(Box::new(AppCards::new(things.clone(), memory)));
        let (news, pulses, is_slow) =
            (Rc::<RefCell<Vec<String>>>::default(), Rc::default(), Rc::<Cell<bool>>::default());
        let mut room = Self {
            hand: Rc::new(RefCell::new(Some(cards.hand()))),
            tasks: Tasks::new(),
            things,
            cards,
            news,
            pulses,
            is_slow,
        };
        room.tasks.add(cards.keep());
        let (news, pulses, is_slow) = (room.news.clone(), room.pulses.clone(), room.is_slow.clone());
        let clock = room.things.device.clock.clone();
        room.tasks.add(async move {
            let mut place = News::new();
            loop {
                while is_slow.get() {
                    (&clock as &dyn ports::Clock).sleep(1).await;
                }
                match cards.next(&mut place).await {
                    Told::Pulses(_, new) => pulses.borrow_mut().extend(new.iter().copied().map(Some)),
                    Told::Broken(Part::Rfid | Part::ContactKey, _) => pulses.borrow_mut().push(None),
                    other => news.borrow_mut().push(format!("{other:?}")),
                }
            }
        });
        room.wait(0);
        room
    }

    pub fn wait(&mut self, milliseconds: u64) {
        self.tasks.run_for(&self.things.device.clock, milliseconds);
    }

    /// The app is not told of anything for a while.
    pub fn set_slow(&self, is_slow: bool) {
        self.is_slow.set(is_slow);
    }

    /// The app calls, and waits for the answer.
    pub fn call<T: 'static>(
        &mut self,
        work: impl AsyncFnOnce(&mut Hand<'static, 'static, Things>) -> T + 'static,
    ) -> T {
        let answer = Rc::new(RefCell::new(None));
        let (to, hand) = (answer.clone(), self.hand.clone());
        #[expect(clippy::await_holding_refcell_ref, reason = "the app does one thing at a time")]
        self.tasks.add(async move {
            let mut hand = hand.borrow_mut();
            let done = work(hand.as_mut().expect("the app is there")).await;
            *to.borrow_mut() = Some(done);
        });
        for _ in 0..5_000 {
            self.tasks.settle();
            if let Some(answer) = answer.borrow_mut().take() {
                return answer;
            }
            self.wait(1);
        }
        panic!("it gets no answer")
    }

    /// The app calls, and is over after so many steps of all who are there.
    pub fn cut<T>(&mut self, steps: usize, work: impl AsyncFnOnce(&mut Hand<'static, 'static, Things>) -> T + 'static) {
        let hand = self.hand.borrow_mut().take();
        let task = self.tasks.add(async move {
            let mut hand = hand.expect("the app is there");
            work(&mut hand).await;
            pending::<()>().await;
        });
        for _ in 0..steps {
            if !self.tasks.step() {
                self.wait(3);
            }
        }
        self.tasks.drop(task);
        self.tasks.settle();
    }

    /// What the app was told since the last time.
    pub fn news(&self) -> Vec<String> {
        self.news.take()
    }

    pub fn pulses(&self) -> Vec<Option<Pulse>> {
        self.pulses.take()
    }

    pub fn is_at_rest(&self) -> bool {
        self.things.air.does() == Does::Rests && self.things.is_bench_free() && !self.things.wire.is_chip()
    }
}

/// Two of the same level are one, and one that takes no time is none.
fn joined(pulses: impl IntoIterator<Item = Pulse>) -> Vec<Pulse> {
    let mut all: Vec<Pulse> = Vec::new();
    for pulse in pulses.into_iter().filter(|pulse| pulse.length() > 0) {
        match all.last_mut().filter(|last| last.level() == pulse.level()) {
            Some(last) => *last = Pulse::new(pulse.level(), last.length() + pulse.length()),
            None => all.push(pulse),
        }
    }
    all
}

/// What goes out, in pieces as they cross. Nothing is one piece too.
pub fn pieces(bytes: &[u8]) -> impl Iterator<Item = Piece<'_>> {
    const MOST: usize = ROW / Waves::SIZE * Waves::SIZE;

    let count = bytes.len().div_ceil(MOST).max(1);
    (0..count).map(move |at| {
        let bytes = &bytes[at * MOST..bytes.len().min((at + 1) * MOST)];
        Piece { bytes, is_first: at == 0, is_last: at + 1 == count }
    })
}

pub fn bytes_of(pulses: impl IntoIterator<Item = Pulse>) -> Vec<u8> {
    waves(pulses).flat_map(Waves::to_bytes).collect()
}

/// Sends the pulses of an app.
pub async fn give(hand: &mut Hand<'_, '_, Things>, how: OnCoil, pulses: &[Pulse]) -> Result<(), Refusal> {
    for piece in pieces(&bytes_of(pulses.iter().copied())) {
        hand.rfid(RfidUse::Send { how, piece }).await?;
    }
    Ok(())
}

/// Is a card until somebody ends it.
pub async fn be(hand: &mut Hand<'_, '_, Things>, card: Card) -> Result<(), Refusal> {
    let bytes: Vec<u8> = card.waves().flat_map(Waves::to_bytes).collect();
    for piece in pieces(&bytes) {
        hand.rfid(RfidUse::Send { how: OnCoil::Load(Lasts::UntilStopped), piece }).await?;
    }
    Ok(())
}

pub fn tag(at: u8) -> Card {
    Card::new(Protocol::Em4100, &[1, 2, 3, 4, at]).expect("it has five bytes")
}

pub fn number(at: u8) -> [u8; 8] {
    number_of(Model::Ds1990, at)
}

pub fn number_of(model: Model, at: u8) -> [u8; 8] {
    Dallas::by_hand(model, [0, at, 2, 3, 4, 5, 6, 0]).rom.0
}

pub fn pair(high: u32, low: u32) -> [Pulse; 2] {
    [Pulse::new(Level::High, high), Pulse::new(Level::Low, low)]
}
