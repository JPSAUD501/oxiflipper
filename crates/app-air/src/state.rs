// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, convert::Infallible, future::poll_fn, mem, task::Poll};

use embassy_futures::select::{Either3, select3};
use oxiflipper_design::Text;
use oxiflipper_infrared::{Message, Raw, Signal};
use oxiflipper_kit::{Buttons, Ending, Lasts, MADE, News, Part, Radio, Refusal, Sent, Tuning};
use oxiflipper_ports::codes::{Code, Key, Quality, Settings, Step, Strength};
use oxiflipper_ports::{Antenna, Clock, Path, WakerSlot};
use oxiflipper_sandbox::{Act, Window, serve};
use oxiflipper_signal::{Carrier, Pulse};

use crate::{Hand, Rules, hand::stretched, parts::antenna};

/// The receiver takes the carrier away, so nobody knows which one it was. This is what most remotes have.
const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };
/// How many pulses the app hears of at once at most, which is what one row has.
pub(crate) const ROW: usize = 128;

pub(crate) type Name = Text<{ Path::LONGEST }>;
pub(crate) type Packet = [u8; Sent::LONGEST_PACKET];

/// All that one app has of the infrared light and the radio.
pub struct AppAir<'a> {
    pub(crate) rules: &'a dyn Rules,
    pub(crate) clock: &'a dyn Clock,
    state: RefCell<State<'a>>,
    /// Who waits: the one with the hardware, the app, and its host.
    pub(crate) runner: WakerSlot,
    pub(crate) hand: WakerSlot,
    host: WakerSlot,
}

/// What is too large to be made on a stack: the room for a signal, and what there is to choose from. Whoever opens the app
/// has a place for it, and lends it to [`AppAir::new`]. Nothing of what was in it before counts.
pub struct Space {
    lengths: [u32; Raw::MOST],
    row: [Pulse; ROW],
    given: [Pulse; MADE],
    settings: Settings,
}

impl Space {
    pub const fn new() -> Self {
        Self { lengths: [0; _], row: [Pulse::low(0); _], given: [Pulse::low(0); _], settings: Settings::new() }
    }
}

impl Default for Space {
    fn default() -> Self {
        Self::new()
    }
}

/// What the host does next.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Next<'r> {
    /// Tell the app.
    Heard(News<'r>),
    /// Ask the app for so many pulses of the signal that it makes, and give them to [`AppAir::gave`].
    Pulses { part: Part, count: usize },
}

/// Where [`AppAir::next`] puts what is longer than a few bytes. The app may answer with a signal that takes all the room of
/// [`AppAir`], so what it hears of is not there.
#[expect(clippy::large_enum_variant, reason = "it is as large as the longest, and there is one")]
pub enum Room {
    Empty,
    Lengths([u32; Raw::MOST]),
    Pulses([Pulse; ROW]),
    Packet([u8; Sent::LONGEST_PACKET]),
    Code(Code),
}

impl Room {
    /// They are copied in place, as all of them on the stack in between is more than a task has.
    fn take_lengths(&mut self, from: &[u32; Raw::MOST]) {
        *self = Self::Lengths([0; _]);
        if let Self::Lengths(lengths) = self {
            lengths.copy_from_slice(from);
        }
    }
}

/// What the app waits for, and only the one with the hardware or the files can do.
pub(crate) enum Order {
    Light(OnLight, Lasts),
    Radio(OnRadio, Lasts),
    Listen(Ears),
    Strength(Tuning),
    HasModule,
    Buttons(Name),
}

/// What goes out as light. The lengths are in [`State::lengths`], and this is how many.
#[derive(Clone, Copy)]
pub(crate) enum OnLight {
    Message(Message),
    Lengths(Carrier, usize),
    Made(Carrier),
}

/// What goes out of the radio.
pub(crate) enum OnRadio {
    Code(Code, Tuning),
    /// They are in [`State::lengths`], and this is how many.
    Pulses(usize, Tuning),
    Packet {
        bytes: Packet,
        count: usize,
        on: Tuning,
    },
    Made(Tuning),
    File {
        name: Name,
        key: Key,
        step: Step,
        radio: Radio,
    },
}

/// What the app listens to, until it stops that.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ears {
    Light,
    RawLight { silence: u32 },
    Codes(Tuning),
    Raw { on: Tuning, silence: u32 },
    Packets(Tuning),
}

pub(crate) enum Answer {
    Done,
    Strength(Strength),
    Has(bool),
    Buttons(Buttons),
}

/// A signal, from the moment that the app asks for it.
pub(crate) struct Out {
    pub part: Part,
    pub cut: Option<Cut>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cut {
    /// It does not have to be told.
    App,
    Person,
}

/// What is told as soon as the host asks. Only one waits, and until it is taken nothing more is heard: what comes stays
/// with the driver, which says when it was too much.
pub(crate) enum Fresh {
    Message(Message),
    /// So many of [`State::lengths`].
    Lengths(usize),
    /// So many of [`State::row`].
    Pulses(Part, usize),
    Silence(Part),
    Code(Code, Strength),
    Packet {
        bytes: Packet,
        count: usize,
        strength: Strength,
        quality: Quality,
    },
    Broken(Part),
}

/// Who has the room for a long signal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Nobody,
    /// A signal comes from the app in pieces, and so many are there.
    Gathers(Part, usize),
    /// All of it is there, and goes out.
    Sends,
    /// Light that maybe nobody knows.
    Catches,
}

/// The app makes a signal, and more of it is needed.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Hunger {
    None,
    Wants(Part, usize),
    /// The app was asked.
    Waits(Part),
    Given(usize),
}

pub(crate) struct State<'a> {
    /// What there is to choose from. None until it was read.
    pub settings: Option<&'a mut Settings>,
    /// Where it is read to.
    pub unread: Option<&'a mut Settings>,
    pub order: Option<Order>,
    /// The app waits for this answer.
    pub is_asked: bool,
    pub answer: Option<Result<Answer, Refusal>>,
    pub ears: Option<Ears>,
    pub sending: Option<Out>,
    /// Which part goes on from one signal to the next without a key.
    keeps_light: bool,
    keeps_radio: bool,
    /// The key that the app last heard of is down.
    pub is_down: bool,
    pub is_locked: bool,
    /// The person ended all that sends, and pressed no key for more since.
    pub is_over: bool,
    /// Whether the radio outside answered when it was last looked for.
    pub has_module: bool,
    pub lengths: &'a mut [u32; Raw::MOST],
    pub lengths_are: Use,
    pub fresh: Option<Fresh>,
    pub row: &'a mut [Pulse; ROW],
    /// How signals ended, in that order.
    ended: [Option<News<'static>>; 2],
    pub hunger: Hunger,
    /// A remote changes one bit from one press to the next, so that the receiver knows them apart.
    pub is_toggled: bool,
    pub given: &'a mut [Pulse; MADE],
}

/// What the one with the hardware does next.
pub(crate) enum Task {
    Do(Order),
    Listen(Ears),
    /// It is for other hardware, or for none.
    Leave,
}

/// What the one with the hardware needs for it.
#[expect(clippy::large_enum_variant, reason = "there is one of it")]
pub(crate) enum Wish {
    Files(Name),
    Open(Part, Antenna),
}

impl Order {
    /// The part that it sends with.
    pub const fn sends(&self) -> Option<Part> {
        match self {
            Self::Light(..) => Some(Part::Infrared),
            Self::Radio(..) => Some(Part::SubGhz),
            Self::Listen(_) | Self::Strength(_) | Self::HasModule | Self::Buttons(_) => None,
        }
    }

    /// None is that it takes no hardware.
    const fn place(&self) -> Option<(Part, Radio)> {
        let radio = match self {
            Self::Light(..) => return Some((Part::Infrared, Radio::Chosen)),
            Self::Listen(ears) => return Some(ears.place()),
            Self::Buttons(_) => return None,
            Self::Radio(OnRadio::Code(_, on) | OnRadio::Pulses(_, on) | OnRadio::Made(on), _)
            | Self::Radio(OnRadio::Packet { on, .. }, _)
            | Self::Strength(on) => on.radio,
            Self::Radio(OnRadio::File { radio, .. }, _) => *radio,
            Self::HasModule => Radio::Outside,
        };
        Some((Part::SubGhz, radio))
    }
}

impl Ears {
    pub const fn place(&self) -> (Part, Radio) {
        match self {
            Self::Light | Self::RawLight { .. } => (Part::Infrared, Radio::Chosen),
            Self::Codes(on) | Self::Raw { on, .. } | Self::Packets(on) => (Part::SubGhz, on.radio),
        }
    }
}

impl<'a> State<'a> {
    const fn new(space: &'a mut Space) -> Self {
        let Space { lengths, row, given, settings } = space;
        Self {
            settings: None,
            unread: Some(settings),
            order: None,
            is_asked: false,
            answer: None,
            ears: None,
            sending: None,
            keeps_light: false,
            keeps_radio: false,
            is_down: false,
            is_locked: false,
            is_over: false,
            has_module: false,
            lengths,
            lengths_are: Use::Nobody,
            fresh: None,
            row,
            ended: [None; _],
            hunger: Hunger::None,
            is_toggled: false,
            given,
        }
    }

    /// Another part that the app has right now. The two share a timer, so there is only one of them at a time.
    pub fn other(&self, part: Part) -> Option<Part> {
        let sends = self.sending.as_ref().map(|out| out.part);
        let hears = self.ears.as_ref().map(|ears| ears.place().0);
        [sends, hears].into_iter().flatten().find(|other| *other != part)
    }

    pub fn wish(&self, chosen: Antenna) -> Option<Wish> {
        let place = match &self.order {
            Some(Order::Buttons(name)) => return Some(Wish::Files(name.clone())),
            Some(order) => order.place(),
            None => self.ears.as_ref().filter(|_| !self.is_locked).map(Ears::place),
        };
        place.map(|(part, radio)| Wish::Open(part, antenna(radio, chosen)))
    }

    /// What there is to do for who has the hardware for `part`, and the radio `from`.
    pub fn task(&mut self, part: Part, from: Antenna, chosen: Antenna) -> Option<Task> {
        let is_here = |(other, radio)| {
            let wanted = antenna(radio, chosen);
            other == part && (part == Part::Infrared || wanted == from || wanted == Antenna::Inside)
        };
        if let Some(order) = &self.order {
            let is_here = order.place().is_some_and(is_here);
            return if is_here { self.order.take().map(Task::Do) } else { Some(Task::Leave) };
        }
        match self.ears {
            _ if self.is_locked => Some(Task::Leave),
            Some(ears) if is_here(ears.place()) => Some(Task::Listen(ears)),
            Some(_) => Some(Task::Leave),
            None => None,
        }
    }

    /// The oldest one goes when there is no room, so that the app always hears how the last one ended.
    pub fn end(&mut self, heard: News<'static>) {
        if self.ended[1].is_some() {
            self.ended.rotate_left(1);
            self.ended[1] = None;
        }
        self.ended[usize::from(self.ended[0].is_some())] = Some(heard);
    }

    pub const fn keep(&mut self, part: Part) {
        match part {
            Part::Infrared => self.keeps_light = true,
            Part::SubGhz => self.keeps_radio = true,
            _ => {}
        }
    }

    const fn take_kept(&mut self, part: Part) -> bool {
        match part {
            Part::Infrared => mem::replace(&mut self.keeps_light, false),
            Part::SubGhz => mem::replace(&mut self.keeps_radio, false),
            _ => false,
        }
    }

    /// The person ends all that a key began. It says whether there was anything.
    fn stop_sending(&mut self) -> bool {
        (self.is_over, self.is_down) = (true, false);
        if let Use::Gathers(..) = self.lengths_are {
            self.lengths_are = Use::Nobody;
        }
        let sends = self.sending.as_ref().map(|out| out.part);
        if let Some(out) = &mut self.sending {
            out.cut = Some(Cut::Person);
        }
        let mut was_any = sends.is_some();
        for part in [Part::Infrared, Part::SubGhz] {
            if self.take_kept(part) && sends != Some(part) {
                self.end(News::Ended(part, Ending::Stopped));
                was_any = true;
            }
        }
        was_any
    }

    /// The app ends all that it does with a part.
    pub fn stop(&mut self, part: Part) {
        self.take_kept(part);
        if self.ears.as_ref().is_some_and(|ears| ears.place().0 == part) {
            (self.ears, self.fresh) = (None, None);
            if self.lengths_are == Use::Catches {
                self.lengths_are = Use::Nobody;
            }
        }
        if let Some(out) = self.sending.as_mut().filter(|out| out.part == part) {
            out.cut.get_or_insert(Cut::App);
        }
        if matches!(self.lengths_are, Use::Gathers(gathers, _) if gathers == part) {
            self.lengths_are = Use::Nobody;
        }
    }

    /// The hardware is not to be had any more, or never was.
    fn lose(&mut self, part: Part, refusal: Refusal) {
        if self.is_asked {
            (self.order, self.answer, self.sending) = (None, Some(Err(refusal)), None);
        } else if self.sending.take().is_some() || self.ears.is_some() {
            self.stop(part);
            self.end(News::Lost(part, refusal));
        }
    }

    /// Keeps one more length of light, while nobody else has the room.
    pub fn catch(&mut self, at: usize, length: u32) {
        if at == 0 && self.lengths_are == Use::Nobody {
            self.lengths_are = Use::Catches;
        }
        if self.lengths_are == Use::Catches
            && let Some(place) = self.lengths.get_mut(at)
        {
            *place = length;
        }
    }

    /// The first piece of a long signal comes from the app.
    pub fn gather(&mut self, part: Part) {
        if let Some(Fresh::Lengths(_)) = self.fresh {
            // There is one room, and the app did not hear of what was in it yet.
            self.fresh = Some(Fresh::Broken(Part::Infrared));
        }
        self.lengths_are = Use::Gathers(part, 0);
    }

    fn poll_next(&mut self, room: &mut Room) -> Poll<Found> {
        if let Hunger::Wants(part, count) = self.hunger {
            self.hunger = Hunger::Waits(part);
            return Poll::Ready(Found::Hunger(part, count));
        }
        if let Some(heard) = self.ended[0].take() {
            self.ended.rotate_left(1);
            return Poll::Ready(Found::Small(heard));
        }
        let Some(fresh) = self.fresh.take() else { return Poll::Pending };
        Poll::Ready(match fresh {
            Fresh::Message(message) => Found::Small(News::Infrared(Signal::Known(message))),
            Fresh::Lengths(count) => {
                room.take_lengths(self.lengths);
                self.lengths_are = Use::Nobody;
                Found::Lengths(count)
            }
            Fresh::Pulses(part, count) => {
                *room = Room::Pulses(*self.row);
                Found::Pulses(part, count)
            }
            Fresh::Silence(part) => Found::Small(News::Silence(part)),
            Fresh::Code(code, strength) => {
                *room = Room::Code(code);
                Found::Code(strength)
            }
            Fresh::Packet { bytes, count, strength, quality } => {
                *room = Room::Packet(bytes);
                Found::Packet(count, strength, quality)
            }
            Fresh::Broken(part) => Found::Small(News::Broken(part, 0)),
        })
    }
}

/// What is next, with how much of it is in the [`Room`].
enum Found {
    Hunger(Part, usize),
    Small(News<'static>),
    Lengths(usize),
    Pulses(Part, usize),
    Packet(usize, Strength, Quality),
    Code(Strength),
}

impl<'a> AppAir<'a> {
    pub const fn new(rules: &'a dyn Rules, clock: &'a dyn Clock, space: &'a mut Space) -> Self {
        Self {
            rules,
            clock,
            state: RefCell::new(State::new(space)),
            runner: WakerSlot::new(),
            hand: WakerSlot::new(),
            host: WakerSlot::new(),
        }
    }

    /// Does what the app behind this window asks for, and tells it what comes of it. It goes on beside [`run`](Self::run),
    /// for as long as the app is open.
    pub async fn serve(&self, window: &Window, room: &mut Room) -> Infallible {
        let mut person = |act| match act {
            Act::Locks(is_locked) => self.lock(is_locked),
            Act::Leaves(_) => _ = self.leave(),
            Act::Key(true) => self.key_down(),
            Act::Key(false) => self.key_up(),
        };
        let news = async {
            loop {
                match window.idle(self.next(room)).await {
                    Some(Next::Heard(news)) => _ = window.tell(&news),
                    Some(Next::Pulses { part, count }) => {
                        let mut pulses = [Pulse::low(0); MADE];
                        if let Some(pulses) = window.pulses(part, &mut pulses[..count.min(MADE)]).await {
                            self.gave(part, pulses);
                        }
                    }
                    None => {}
                }
            }
        };
        let mut hand = self.hand();
        match select3(window.watch(&mut person), serve(window, &mut hand), news).await {
            Either3::First(never) | Either3::Second(never) | Either3::Third(never) => never,
        }
    }

    /// There is one.
    pub const fn hand(&self) -> Hand<'_, 'a> {
        Hand(self)
    }

    /// Waits for what the app hears next, while it is idle. Nothing is lost when this is dropped before.
    ///
    /// An app that is asked for pulses has 40 ms, so that comes before anything else.
    pub async fn next<'r>(&self, room: &'r mut Room) -> Next<'r> {
        let found = poll_fn(|cx| {
            self.host.register(cx.waker());
            self.with(|state| state.poll_next(room))
        })
        .await;
        // There is room for the next one.
        self.runner.wake();
        let heard = match (found, &*room) {
            (Found::Hunger(part, count), _) => return Next::Pulses { part, count },
            (Found::Small(heard), _) => Some(heard),
            (Found::Lengths(count), Room::Lengths(lengths)) => {
                let raw = lengths.get(..count).and_then(|lengths| Raw::new(CARRIER, lengths));
                raw.map(|raw| News::Infrared(Signal::Raw(raw)))
            }
            (Found::Pulses(part, count), Room::Pulses(pulses)) => {
                pulses.get(..count).map(|pulses| News::Pulses(part, pulses))
            }
            (Found::Packet(count, strength, quality), Room::Packet(bytes)) => {
                bytes.get(..count).map(|bytes| News::Packet(bytes, strength, quality))
            }
            (Found::Code(strength), Room::Code(code)) => Some(News::Code(code, strength)),
            _ => None,
        };
        // No more than there is room for ever gets there.
        Next::Heard(heard.unwrap_or(News::Broken(Part::SubGhz, 0)))
    }

    /// What the app gave when it was asked. None of them is the end of its signal.
    pub fn gave(&self, part: Part, pulses: &[Pulse]) {
        self.with(|state| {
            // It may be over by now.
            if state.hunger == Hunger::Waits(part) {
                let count = state.given.iter_mut().zip(pulses).map(|(place, pulse)| *place = stretched(*pulse)).count();
                state.hunger = Hunger::Given(count);
            }
        });
        self.runner.wake();
    }

    /// The next thing that the app hears is a key that is down. Whether it may send with it is for the sandbox to say.
    pub fn key_down(&self) {
        self.with(|state| (state.is_down, state.is_over) = (true, false));
    }

    /// The key came up. A signal that is only for as long as it is down ends where the code does.
    pub fn key_up(&self) {
        self.with(|state| state.is_down = false);
        self.runner.wake();
    }

    /// The person went back, or opened the panel. All that the app sends is over at once, also in the middle of a pulse,
    /// and nothing more goes out before the next key that sends. The app goes on to listen. It says whether anything was
    /// over, which is when Back did its work here.
    pub fn leave(&self) -> bool {
        let was_any = self.with(State::stop_sending);
        self.runner.wake();
        self.host.wake();
        was_any
    }

    /// The same, and under the lock nothing is heard either. What the app listened to goes on after it.
    pub fn lock(&self, is_locked: bool) {
        self.with(|state| {
            state.is_locked = is_locked;
            if is_locked {
                state.stop_sending();
                state.fresh = None;
                if state.lengths_are == Use::Catches {
                    state.lengths_are = Use::Nobody;
                }
            }
        });
        self.runner.wake();
        self.host.wake();
    }

    /// Whether a signal of the app goes out, or is about to, for whoever shows that the device sends.
    pub fn is_sending(&self) -> bool {
        self.with(|state| state.sending.is_some())
    }

    pub(crate) fn with<R>(&self, act: impl FnOnce(&mut State<'a>) -> R) -> R {
        act(&mut self.state.borrow_mut())
    }

    /// Looks each time that this one is woken, until there is something.
    pub(crate) async fn wait<T>(&self, slot: &WakerSlot, mut look: impl FnMut(&mut State<'a>) -> Option<T>) -> T {
        poll_fn(|cx| {
            slot.register(cx.waker());
            self.with(&mut look).map_or(Poll::Pending, Poll::Ready)
        })
        .await
    }

    pub(crate) fn answer(&self, answer: Result<Answer, Refusal>) {
        self.with(|state| {
            if state.is_asked {
                state.answer = Some(answer);
            }
        });
        self.hand.wake();
    }

    pub(crate) fn tell(&self, fresh: Fresh) {
        self.with(|state| state.fresh = Some(fresh));
        self.host.wake();
    }

    /// Asks the app for so many pulses.
    pub(crate) fn hunger(&self, part: Part, count: usize) {
        self.with(|state| state.hunger = Hunger::Wants(part, count));
        self.host.wake();
    }

    pub(crate) fn lose(&self, part: Part, refusal: Refusal) {
        self.with(|state| {
            state.hunger = Hunger::None;
            state.lose(part, refusal);
        });
        self.hand.wake();
        self.host.wake();
    }

    /// The signal is over. None is that the app knows it.
    pub(crate) fn finish(&self, end: Option<News<'static>>) {
        self.with(|state| {
            (state.sending, state.hunger) = (None, Hunger::None);
            if state.lengths_are == Use::Sends {
                state.lengths_are = Use::Nobody;
            }
            end.into_iter().for_each(|end| state.end(end));
        });
        self.hand.wake();
        self.host.wake();
    }
}
