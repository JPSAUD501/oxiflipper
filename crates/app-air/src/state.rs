// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::RefCell,
    mem,
    task::{Context, Poll},
};

use oxiflipper_calls::OnAir;
use oxiflipper_design::Text;
use oxiflipper_infrared::Message;
use oxiflipper_kit::{Buttons, Ending, Lasts, Part, Radio, Refusal, Sent, Tuning};
use oxiflipper_ports::codes::{Code, Key, Quality, Step, Strength};
use oxiflipper_ports::{Antenna, Path, WakerSlot};
use oxiflipper_sandbox::Can;
use oxiflipper_signal::Carrier;

use crate::{budget::Budget, parts::antenna};

/// How long a silence is at least, in microseconds. A shorter one is a pause inside of every signal.
const LEAST_SILENCE: u32 = 100;

pub(crate) type Name = Text<{ Path::LONGEST }>;
pub(crate) type Packet = [u8; Sent::LONGEST_PACKET];

/// All that one app has going on with the light and the radio, whichever driver is in memory. It leads to nothing in any of
/// them, and nothing of what was in it before counts for another app.
pub struct Air {
    state: RefCell<State>,
    /// Who waits: the one with the hardware, the app, its host, and whoever brings the drivers.
    pub(crate) runner: WakerSlot,
    pub(crate) hand: WakerSlot,
    pub(crate) host: WakerSlot,
    bringer: WakerSlot,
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

/// What goes out as light. The lengths are in the room of the driver, and this is how many.
#[derive(Clone, Copy)]
pub(crate) enum OnLight {
    Message(Message),
    Lengths(Carrier, usize),
    Made(Carrier),
}

/// What goes out of the radio.
pub(crate) enum OnRadio {
    Code(Code, Tuning),
    /// They are in the room of the driver, and this is how many.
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
    /// So many lengths of the room of the driver.
    Lengths(usize),
    /// So many pulses of its row.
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

/// How something ended that the app began.
#[derive(Clone, Copy)]
pub(crate) enum Over {
    Ended(Part, Ending),
    Lost(Part, Refusal),
}

/// Who has the room for a long signal.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Nobody,
    /// A signal comes from the app in pieces, and so many lengths are there.
    Gathers(usize),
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

pub(crate) struct State {
    pub order: Option<Order>,
    /// The app waits for this answer.
    pub is_asked: bool,
    pub answer: Option<Result<Answer, Refusal>>,
    /// A driver is at work for the app.
    pub is_serving: bool,
    /// What the app wants is for another driver, and nothing is in its way any more.
    pub is_passed_on: bool,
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
    pub lengths_are: Use,
    pub fresh: Option<Fresh>,
    /// How signals ended, in that order.
    pub ended: [Option<Over>; 2],
    pub hunger: Hunger,
    /// A remote changes one bit from one press to the next, so that the receiver knows them apart.
    pub is_toggled: bool,
    pub budget: Budget,
}

/// What the one with the hardware does next.
pub(crate) enum Task {
    Do(Order),
    Listen(Ears),
    /// It is for other hardware, or for none.
    Leave,
}

/// Which driver has to come.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Comes {
    /// For what the app listens to, now that nothing goes out.
    ToListen(Can),
    /// For what the app asked for, which waits for the next one.
    ToAnswer,
}

/// The part that a driver is for.
pub const fn part_of(can: Can) -> Part {
    if can.has(Can::LIGHT) { Part::Infrared } else { Part::SubGhz }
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

    /// The radio that it is for. None is that it takes no hardware.
    const fn radio(&self) -> Option<Radio> {
        Some(match self {
            Self::Light(..) => Radio::Chosen,
            Self::Listen(ears) => ears.radio(),
            Self::Buttons(_) => return None,
            Self::Radio(OnRadio::Code(_, on) | OnRadio::Pulses(_, on) | OnRadio::Made(on), _)
            | Self::Radio(OnRadio::Packet { on, .. }, _)
            | Self::Strength(on) => on.radio,
            Self::Radio(OnRadio::File { radio, .. }, _) => *radio,
            Self::HasModule => Radio::Outside,
        })
    }
}

impl Ears {
    /// None is that it asks for something else than to listen.
    pub fn of(ask: &OnAir<'_>) -> Option<Self> {
        Some(match *ask {
            OnAir::ListenInfrared => Self::Light,
            OnAir::ListenInfraredRaw { silence } => Self::RawLight { silence: silence.max(LEAST_SILENCE) },
            OnAir::Listen { on } => Self::Codes(on),
            OnAir::ListenRaw { on, silence } => Self::Raw { on, silence: silence.max(LEAST_SILENCE) },
            OnAir::ListenForPackets { on } => Self::Packets(on),
            _ => return None,
        })
    }

    pub const fn radio(&self) -> Radio {
        match self {
            Self::Light | Self::RawLight { .. } => Radio::Chosen,
            Self::Codes(on) | Self::Raw { on, .. } | Self::Packets(on) => on.radio,
        }
    }

    /// Who hears it.
    pub const fn can(&self) -> Can {
        match self {
            Self::Light | Self::RawLight { .. } => Can::LIGHT,
            Self::Codes(_) | Self::Raw { .. } => Can::HEARS,
            Self::Packets(_) => Can::PACKETS,
        }
    }

    pub const fn part(&self) -> Part {
        part_of(self.can())
    }
}

impl State {
    const fn new() -> Self {
        Self {
            order: None,
            is_asked: false,
            answer: None,
            is_serving: false,
            is_passed_on: false,
            ears: None,
            sending: None,
            keeps_light: false,
            keeps_radio: false,
            is_down: false,
            is_locked: false,
            is_over: false,
            has_module: false,
            lengths_are: Use::Nobody,
            fresh: None,
            ended: [None; _],
            hunger: Hunger::None,
            is_toggled: false,
            budget: Budget::new(),
        }
    }

    /// Another part that the app has right now. The two share a timer, so there is only one of them at a time.
    pub fn other(&self, part: Part) -> Option<Part> {
        let sends = self.sending.as_ref().map(|out| out.part);
        let hears = self.ears.as_ref().map(Ears::part);
        [sends, hears].into_iter().flatten().find(|other| *other != part)
    }

    /// What there is to do for this driver, and the radio for it. None of the radio is that it takes the files alone.
    pub fn wish(&self, can: Can, chosen: Antenna) -> Option<Option<Antenna>> {
        let radio = match &self.order {
            Some(order) => order.radio(),
            None => Some(self.ears.as_ref().filter(|ears| !self.is_locked && ears.can() == can)?.radio()),
        };
        Some(radio.map(|radio| antenna(radio, chosen)))
    }

    /// The same for who has the hardware, with the radio `from`.
    pub fn task(&mut self, can: Can, from: Antenna, chosen: Antenna) -> Option<Task> {
        let is_here = |wanted| {
            let wanted = antenna(wanted, chosen);
            can == Can::LIGHT || wanted == from || wanted == Antenna::Inside
        };
        if let Some(order) = &self.order {
            let is_here = order.radio().is_some_and(is_here);
            return if is_here { self.order.take().map(Task::Do) } else { Some(Task::Leave) };
        }
        match self.ears {
            _ if self.is_locked => Some(Task::Leave),
            Some(ears) if ears.can() == can && is_here(ears.radio()) => Some(Task::Listen(ears)),
            Some(_) => Some(Task::Leave),
            None => None,
        }
    }

    /// The oldest one goes when there is no room, so that the app always hears how the last one ended.
    pub const fn end(&mut self, over: Over) {
        if self.ended[1].is_some() {
            self.ended[0] = self.ended[1].take();
        }
        let free = self.ended[0].is_some() as usize;
        self.ended[free] = Some(over);
    }

    /// What the app hears next of how something ended.
    pub const fn next_end(&mut self) -> Option<Over> {
        let first = self.ended[0].take();
        self.ended.swap(0, 1);
        first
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

    /// Nobody has the room for a long signal any more, when it was for this.
    pub fn free(&mut self, which: impl FnOnce(Use) -> bool) {
        if which(self.lengths_are) {
            self.lengths_are = Use::Nobody;
        }
    }

    /// The person ends all that a key began. It says whether there was anything.
    fn stop_sending(&mut self) -> bool {
        (self.is_over, self.is_down) = (true, false);
        self.free(|is| matches!(is, Use::Gathers(_)));
        let sends = self.sending.as_ref().map(|out| out.part);
        if let Some(out) = &mut self.sending {
            out.cut = Some(Cut::Person);
        }
        let mut was_any = sends.is_some();
        for part in [Part::Infrared, Part::SubGhz] {
            if self.take_kept(part) && sends != Some(part) {
                self.end(Over::Ended(part, Ending::Stopped));
                was_any = true;
            }
        }
        was_any
    }

    /// The app ends all that it does with a part.
    pub fn stop(&mut self, part: Part) {
        self.take_kept(part);
        if self.ears.as_ref().is_some_and(|ears| ears.part() == part) {
            (self.ears, self.fresh) = (None, None);
            self.free(|is| is == Use::Catches);
        }
        if let Some(out) = self.sending.as_mut().filter(|out| out.part == part) {
            out.cut.get_or_insert(Cut::App);
        }
        self.free(|is| matches!(is, Use::Gathers(_)));
    }

    /// The hardware is not to be had any more, or never was.
    fn lose(&mut self, part: Part, refusal: Refusal) {
        self.hunger = Hunger::None;
        if self.is_asked {
            (self.order, self.answer, self.sending) = (None, Some(Err(refusal)), None);
        } else if self.sending.take().is_some() || self.ears.is_some() {
            self.stop(part);
            self.end(Over::Lost(part, refusal));
        }
    }

    /// What the app listens to, when a driver that is not there has to hear it.
    fn listens(&self, there: Can) -> Option<Can> {
        let ears = self.ears.as_ref().filter(|_| self.sending.is_none() && !self.is_locked && !self.is_serving)?;
        Some(ears.can()).filter(|can| !there.has(*can))
    }
}

impl Default for Air {
    fn default() -> Self {
        Self::new()
    }
}

impl Air {
    pub const fn new() -> Self {
        Self {
            state: RefCell::new(State::new()),
            runner: WakerSlot::new(),
            hand: WakerSlot::new(),
            host: WakerSlot::new(),
            bringer: WakerSlot::new(),
        }
    }

    /// Who answers when the app asks for something of `wanted`, while the driver `there` is in memory, or none. What the app
    /// does now may be in the way, and who does it says so.
    pub fn answers(&self, wanted: Can, there: Can) -> Can {
        self.with(|state| {
            let hears = state.ears.as_ref().filter(|ears| ears.part() != part_of(wanted)).map(Ears::can);
            match (state.sending.is_some(), hears) {
                (true, _) if there != Can::NOTHING => there,
                (false, Some(hears)) => {
                    if there == Can::NOTHING {
                        hears
                    } else {
                        there
                    }
                }
                _ => wanted,
            }
        })
    }

    /// Ready when another driver has to be there than this one, for a reason that is not a new wish of the app.
    pub fn poll_comes(&self, cx: &Context<'_>, there: Can) -> Poll<Comes> {
        self.bringer.register(cx.waker());
        self.with(|state| match state.listens(there) {
            _ if mem::take(&mut state.is_passed_on) => Poll::Ready(Comes::ToAnswer),
            Some(can) => Poll::Ready(Comes::ToListen(can)),
            None => Poll::Pending,
        })
    }

    /// How something ended, for an app that hears of it from nobody, as no driver is there.
    pub fn take_end(&self) -> Option<(Part, Result<Ending, Refusal>)> {
        self.with(|state| state.next_end()).map(|over| match over {
            Over::Ended(part, ending) => (part, Ok(ending)),
            Over::Lost(part, refusal) => (part, Err(refusal)),
        })
    }

    /// The driver that was there is gone, and with it what was in its room.
    pub fn is_gone(&self) {
        self.with(|state| {
            (state.order, state.answer, state.is_asked, state.is_serving) = (None, None, false, false);
            (state.hunger, state.lengths_are) = (Hunger::None, Use::Nobody);
            let broken = match state.fresh {
                Some(Fresh::Pulses(part, _)) => part,
                Some(Fresh::Lengths(_)) => Part::Infrared,
                _ => return,
            };
            state.fresh = Some(Fresh::Broken(broken));
        });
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
                state.free(|is| is == Use::Catches);
            }
        });
        self.runner.wake();
        self.host.wake();
        self.bringer.wake();
    }

    /// Whether a signal goes out, or is about to.
    pub fn is_sending(&self) -> bool {
        self.with(|state| state.sending.is_some())
    }

    pub(crate) fn with<R>(&self, act: impl FnOnce(&mut State) -> R) -> R {
        act(&mut self.state.borrow_mut())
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

    /// The hardware for it is not to be had any more, or never was, or its driver is not.
    pub fn lose(&self, part: Part, refusal: Refusal) {
        self.with(|state| state.lose(part, refusal));
        self.hand.wake();
        self.host.wake();
        self.bringer.wake();
    }

    /// The signal is over. None is that the app knows it.
    pub(crate) fn finish(&self, end: Option<Over>) {
        self.with(|state| {
            (state.sending, state.hunger) = (None, Hunger::None);
            state.free(|is| is == Use::Sends);
            if let Some(end) = end {
                state.end(end);
            }
        });
        self.hand.wake();
        self.host.wake();
        self.bringer.wake();
    }

    /// The app asked for something else before the last piece of its signal.
    pub(crate) fn forget_pieces(&self) {
        self.with(|state| state.free(|is| matches!(is, Use::Gathers(_))));
    }

    /// A driver begins to do something for the app, or did it.
    pub(crate) fn serves(&self, is_serving: bool) {
        self.with(|state| state.is_serving = is_serving);
        self.bringer.wake();
    }

    pub(crate) fn pass_on(&self) {
        self.with(|state| state.is_passed_on = true);
        self.bringer.wake();
    }
}
