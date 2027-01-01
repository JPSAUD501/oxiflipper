// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::poll_fn,
    pin::pin,
    task::{Context, Poll},
};

use embassy_time::{Duration, Instant, Timer};

use crate::{
    Control, End, Event, GAP, Line, Wires,
    desk::{Desk, LONGEST_REQUEST},
    page::Page,
    wires::CONTROL_PACKET,
};

/// Nobody may wake a computer before 5 ms of silence, and after 3 of them it counts as asleep.
const REST_OF_SILENCE: Duration = Duration::from_millis(3);
/// How long the signal lasts that wakes it.
const SIGNAL: Duration = Duration::from_millis(10);
/// A computer that starts over asks what the device is at once. Momentum gives it half a second five times, and then
/// comes back as if the cable had been out. Why it needs to is not said there.
const ASKS_WITHIN: Duration = Duration::from_millis(2500);
/// How long an app has to answer the computer. Most of them wait for a second and longer, and until then nothing else that
/// they ask the device gets an answer.
const APP_ANSWERS_WITHIN: Duration = Duration::from_secs(1);
/// By this number Windows asks which of its drivers the device wants. Any would do.
const WINDOWS: u8 = 0x20;

/// USB 2.0, table 9-4.
const GET_STATUS: u8 = 0;
const CLEAR_FEATURE: u8 = 1;
const SET_FEATURE: u8 = 3;
const SET_ADDRESS: u8 = 5;
pub(crate) const GET_DESCRIPTOR: u8 = 6;
const GET_CONFIGURATION: u8 = 8;
const SET_CONFIGURATION: u8 = 9;
const GET_INTERFACE: u8 = 10;
const SET_INTERFACE: u8 = 11;

/// The kinds of descriptor, as in table 9-5.
const DEVICE: u8 = 1;
const CONFIGURATION: u8 = 2;
const TEXT: u8 = 3;
/// What else the device can do, which only newer computers ask.
const ABILITIES: u8 = 15;

const ENGLISH: u16 = 0x0409;
/// The longest text that its length, which is one byte, can say.
const LONGEST_TEXT: usize = 126;

/// What a request and its answer have in common, for a part of the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Request {
    /// The way, whose rules it follows, and what it is for.
    pub kind: u8,
    pub request: u8,
    pub value: u16,
    pub index: u16,
    pub length: u16,
}

/// What a role is to the computer, and what it answers to questions that are not of every device. None refuses one.
pub trait Role {
    fn looks(&self) -> Looks<'_>;
    /// Writes the interfaces and endpoints.
    fn parts(&self, page: &mut Page<'_>);
    /// The computer starts over.
    fn reset(&self) {}
    /// The computer set the device up, or woke, and is there from now on.
    fn begins(&self) {}
    fn told(&self, _: &Line<'_>, _: Request, _: &[u8]) -> Option<()> {
        None
    }
    /// What goes to the computer has to be the same when it is asked again, if it is longer than [`KEPT`] bytes.
    fn asked(&self, _: Request, _: &mut Page<'_>) -> Option<()> {
        None
    }
    /// A name that is only of this role, by its number.
    fn text(&self, _: u8) -> Option<&str> {
        None
    }
    /// What it says to Windows, for a role that [needs](Looks::is_for_windows) that.
    fn windows(&self, _: &mut Page<'_>) {}
    /// Somebody who answers later what only they know.
    fn desk(&self) -> Option<&Desk> {
        None
    }
}

/// How the computer knows the device.
pub struct Looks<'r> {
    pub vendor: u16,
    pub product: u16,
    pub release: u16,
    /// All 0 for a device whose class is the one of its interface.
    pub class: [u8; 3],
    /// The maker, the name and the number. An empty one is not there.
    pub texts: [&'r str; 3],
    /// In milliamperes.
    pub power: u16,
    pub can_wake: bool,
    pub is_for_windows: bool,
}

impl Looks<'_> {
    /// The class of a device whose interfaces belong together in groups.
    pub(crate) const IN_GROUPS: [u8; 3] = [0xEF, 0x02, 0x01];
    /// Windows 8.1, which is the first that asks.
    pub(crate) const ASKING_WINDOWS: [u8; 4] = [0, 0, 3, 6];
}

/// Where a role lives for as long as the computer sees it.
pub struct Room<'d, R: ?Sized> {
    pub(crate) line: Line<'d>,
    pub(crate) role: R,
}

/// The device as the computer sees it, which is only there while this runs.
pub struct Device<'d> {
    line: &'d Line<'d>,
    role: &'d dyn Role,
    power: Power,
    waking: Option<Waking>,
    has_address: bool,
    request: Request,
    setup: [u8; 8],
    step: Step,
    /// What came with the request, or the part of the answer that is on its way.
    kept: [u8; KEPT],
    /// Where that part begins.
    kept_from: usize,
}

const KEPT: usize = 64;

#[derive(Clone, Copy)]
enum Power {
    /// The computer sees nothing until then.
    Off(Instant),
    On,
}

#[derive(Clone, Copy)]
enum Waking {
    Waits(Instant),
    Signals(Instant),
}

/// Where the control channel is in a request.
#[derive(Clone, Copy)]
enum Step {
    Idle,
    /// So much came.
    Hears(usize),
    AppAnswers(Instant),
    Says {
        length: usize,
        packet: usize,
        /// With the empty one after a last packet that is full.
        packets: usize,
    },
    /// With the address that the device has afterwards.
    Accepts(Option<u8>),
}

/// How a request that came whole goes on.
enum Outcome {
    Accepted,
    Moved(u8),
    Refused,
}

impl Request {
    const fn parse([kind, request, rest @ ..]: [u8; 8]) -> Self {
        let [v0, v1, i0, i1, l0, l1] = rest;
        let (value, index) = (u16::from_le_bytes([v0, v1]), u16::from_le_bytes([i0, i1]));
        Self { kind, request, value, index, length: u16::from_le_bytes([l0, l1]) }
    }

    const fn wants_answer(self) -> bool {
        self.kind & 0x80 != 0
    }

    /// For this interface, by the rules of its class.
    pub(crate) fn is_of_class(self, interface: u16) -> bool {
        self.kind & 0x7F == 0x21 && self.index == interface
    }

    /// What it has in the two bytes of its value.
    pub(crate) const fn pair(self) -> (u8, u8) {
        let [low, high] = self.value.to_le_bytes();
        (high, low)
    }
}

impl<'d, R> Room<'d, R> {
    pub const fn new(wires: &'d dyn Wires, role: R) -> Self {
        Self { line: Line::new(wires), role }
    }
}

impl<'d, R: ?Sized> Room<'d, R> {
    pub const fn line(&self) -> &Line<'d> {
        &self.line
    }
}

impl<'d> Device<'d> {
    /// The computer sees it from the first time that it runs.
    pub const fn new(room: &'d Room<'d, dyn Role + 'd>) -> Self {
        Self {
            line: &room.line,
            role: &room.role,
            power: Power::Off(Instant::MIN),
            waking: None,
            has_address: false,
            request: Request { kind: 0, request: 0, value: 0, index: 0, length: 0 },
            setup: [0; _],
            step: Step::Idle,
            kept: [0; _],
            kept_from: 0,
        }
    }

    pub async fn run(&mut self) -> ! {
        poll_fn(|cx| self.poll(cx)).await
    }

    /// What [`run`](Self::run) does, for whoever looks at more than this each time.
    pub fn poll(&mut self, cx: &mut Context<'_>) -> Poll<!> {
        loop {
            let next = self.next_time(cx);
            if matches!(self.power, Power::On) {
                if let Poll::Ready(event) = self.line.wires.poll_event(cx) {
                    self.hear(event);
                    continue;
                }
                if let Poll::Ready(answer) = self.poll_app(cx) {
                    self.app_answered(answer);
                    continue;
                }
            }
            match next {
                Some(at) if Instant::now() >= at => self.pass_time(Instant::now()),
                Some(at) => {
                    let _: Poll<()> = pin!(Timer::at(at)).poll(cx);
                    return Poll::Pending;
                }
                None => return Poll::Pending,
            }
        }
    }

    /// When something has to happen by itself.
    fn next_time(&mut self, cx: &mut Context<'_>) -> Option<Instant> {
        let wants_to_wake = self.line.wants_to_wake(cx);
        match (wants_to_wake, self.waking) {
            (true, None) => self.waking = Some(Waking::Waits(Instant::now() + REST_OF_SILENCE)),
            (false, Some(Waking::Waits(_))) => self.waking = None,
            _ => {}
        }
        let power = match self.power {
            Power::Off(until) => Some(until),
            Power::On => None,
        };
        let waking = self.waking.map(|(Waking::Waits(until) | Waking::Signals(until))| until);
        let asks = self.line.since_start().map(|since| since + ASKS_WITHIN);
        let app = match self.step {
            Step::AppAnswers(until) => Some(until),
            _ => None,
        };
        [power, waking, asks, app].into_iter().flatten().min()
    }

    fn pass_time(&mut self, now: Instant) {
        let wires = self.line.wires;
        if let Power::Off(until) = self.power
            && until <= now
        {
            wires.attach(true);
            self.role.parts(&mut Page::opening(wires));
            self.power = Power::On;
        }
        match self.waking {
            Some(Waking::Waits(until)) if until <= now => {
                wires.wake(true);
                self.waking = Some(Waking::Signals(now + SIGNAL));
            }
            Some(Waking::Signals(until)) if until <= now => {
                wires.wake(false);
                self.waking = None;
                self.sleeps(false);
            }
            _ => {}
        }
        if self.line.since_start().is_some_and(|since| since + ASKS_WITHIN <= now) {
            wires.attach(false);
            self.power = Power::Off(now + GAP);
            self.starts_over(None);
        }
        if let Step::AppAnswers(until) = self.step
            && until <= now
        {
            self.app_answered(None);
        }
    }

    fn hear(&mut self, event: Event) {
        match event {
            Event::Reset => {
                self.role.reset();
                self.starts_over(Some(Instant::now()));
            }
            Event::Asleep => self.sleeps(true),
            Event::Awake => self.sleeps(false),
            Event::Setup(setup) => {
                (self.setup, self.request) = (setup, Request::parse(setup));
                self.begin();
            }
            Event::Came => self.received(),
            Event::Taken => match self.step {
                Step::Says { length, packet, packets } => self.say(length, packet + 1, packets),
                Step::Accepts(address) => {
                    if let Some(address) = address {
                        self.line.wires.take_address(address);
                        self.has_address = address != 0;
                    }
                    self.step = Step::Idle;
                }
                Step::Idle | Step::Hears(_) | Step::AppAnswers(_) => {}
            },
        }
    }

    fn starts_over(&mut self, since: Option<Instant>) {
        self.forget_app();
        (self.step, self.has_address) = (Step::Idle, false);
        self.line.starts_over(since);
    }

    fn sleeps(&self, is_asleep: bool) {
        if !is_asleep && !self.line.is_here() {
            self.role.begins();
        }
        self.line.sleeps(is_asleep);
    }

    fn control(&mut self, next: Control<'_>, step: Step) {
        self.step = step;
        self.line.wires.control(next);
    }

    fn refuse(&mut self) {
        self.control(Control::Refuse, Step::Idle);
    }

    fn begin(&mut self) {
        self.forget_app();
        let length = usize::from(self.request.length);
        let room = if self.app().is_some() { LONGEST_REQUEST } else { KEPT };
        if self.request.wants_answer() || length == 0 {
            self.came(0);
        } else if length > room {
            self.refuse();
        } else {
            self.control(Control::Receive { is_last: length <= CONTROL_PACKET }, Step::Hears(0));
        }
    }

    fn received(&mut self) {
        let Step::Hears(at) = self.step else { return };
        let mut packet = [0; _];
        let count = self.line.wires.received(&mut packet).min(packet.len());
        let packet = &packet[..count];
        match self.app() {
            Some(desk) => desk.hear_request(at, packet),
            None => {
                if let Some(room) = self.kept.get_mut(at..at + count) {
                    room.copy_from_slice(packet);
                }
            }
        }
        let (at, length) = (at + count, self.request.length.into());
        if count < CONTROL_PACKET || at >= length {
            self.came(at.min(length));
        } else {
            self.control(Control::Receive { is_last: length - at <= CONTROL_PACKET }, Step::Hears(at));
        }
    }

    /// All of the request is here, with so much that came along.
    fn came(&mut self, count: usize) {
        if let Some(desk) = self.app() {
            desk.ask(self.setup, count);
            self.step = Step::AppAnswers(Instant::now() + APP_ANSWERS_WITHIN);
            return;
        }
        if self.request.wants_answer() {
            let length = self.look_up(0);
            return self.answer(length);
        }
        let sent = self.kept;
        match self.told(sent.get(..count).unwrap_or(&sent)) {
            Outcome::Accepted => self.control(Control::Accept, Step::Accepts(None)),
            Outcome::Moved(address) => self.control(Control::Accept, Step::Accepts(Some(address))),
            Outcome::Refused => self.refuse(),
        }
    }

    /// With an answer that is so long, or none.
    fn answer(&mut self, length: Option<usize>) {
        let Some(length) = length else { return self.refuse() };
        let mut wanted = usize::from(self.request.length);
        if !self.request.wants_answer() || wanted == 0 {
            return self.control(Control::Accept, Step::Accepts(None));
        }
        if !self.has_address {
            // The computer does not know yet how long a packet is here, and may take a longer answer for two.
            wanted = wanted.min(CONTROL_PACKET);
        }
        let length = length.min(wanted);
        let is_open = length < wanted && length.is_multiple_of(CONTROL_PACKET);
        self.say(length, 0, length.div_ceil(CONTROL_PACKET) + usize::from(is_open));
    }

    fn say(&mut self, length: usize, packet: usize, packets: usize) {
        if packet >= packets {
            self.step = Step::Idle;
            return;
        }
        let at = packet * CONTROL_PACKET;
        if at >= self.kept_from + KEPT {
            self.look_up(at);
        }
        let kept = self.kept;
        let (start, end) = (at - self.kept_from, length.min(at + CONTROL_PACKET) - self.kept_from);
        let packet_now = kept.get(start..end).unwrap_or_default();
        let next = Control::Send { packet: packet_now, is_last: packet + 1 == packets };
        self.control(next, Step::Says { length, packet, packets });
    }

    /// Keeps the part of the answer that begins there, and says how long the whole is. None when there is none.
    fn look_up(&mut self, from: usize) -> Option<usize> {
        let mut kept = [0; KEPT];
        let length = match self.app() {
            Some(desk) => desk.read_answer(from, &mut kept),
            None => {
                let mut page = Page::new(&mut kept, from);
                self.asked(&mut page)?;
                page.length()
            }
        };
        (self.kept, self.kept_from) = (kept, from);
        Some(length)
    }
}

/// What only an app knows.
impl<'d> Device<'d> {
    /// Who answers the request. Standard ones are answered here.
    fn app(&self) -> Option<&'d Desk> {
        let desk = self.role.desk()?;
        let is_standard = self.request.kind >> 5 & 3 == 0;
        (!is_standard && !self.is_of_windows()).then_some(desk)
    }

    fn is_of_windows(&self) -> bool {
        let Request { kind, request, index, .. } = self.request;
        (kind, request, index) == (0xC0, WINDOWS, 7) && self.role.looks().is_for_windows
    }

    fn forget_app(&self) {
        if let Some(desk) = self.role.desk() {
            desk.forget_request();
        }
    }

    fn poll_app(&self, cx: &mut Context<'_>) -> Poll<Option<usize>> {
        match (self.step, self.app()) {
            (Step::AppAnswers(_), Some(desk)) => desk.poll_answer(cx),
            _ => Poll::Pending,
        }
    }

    fn app_answered(&mut self, length: Option<usize>) {
        if length.is_none() {
            self.forget_app();
        }
        if let Some(length) = length
            && self.request.wants_answer()
        {
            self.look_up(0);
            return self.answer(Some(length));
        }
        self.answer(length);
    }
}

/// What every device answers.
impl Device<'_> {
    fn told(&self, sent: &[u8]) -> Outcome {
        let Request { kind, request, value, index, length } = self.request;
        let wires = self.line.wires;
        let is_set_up = self.line.is_set_up();
        let is_done = match (kind, request) {
            (0x00, SET_ADDRESS) => match u8::try_from(value) {
                Ok(address @ 0..=127) if !(address == 0 && is_set_up) => return Outcome::Moved(address),
                _ => false,
            },
            (0x00, SET_CONFIGURATION) if value <= 1 => {
                wires.turn_on(value == 1);
                if value == 1 {
                    self.role.begins();
                }
                self.line.set_up(value == 1);
                true
            }
            // To wake the computer is the only one that a device has.
            (0x00, SET_FEATURE | CLEAR_FEATURE) if value == 1 && self.role.looks().can_wake => {
                self.line.allows_waking(request == SET_FEATURE);
                true
            }
            (0x01, SET_INTERFACE) if value == 0 && self.has_interface(index) => {
                self.role.parts(&mut Page::restarting(wires, index as u8));
                true
            }
            // To refuse everything is the only one that an endpoint has.
            (0x02, SET_FEATURE | CLEAR_FEATURE) if value == 0 && length == 0 => match self.end(index) {
                Some(end) if wires.is_halted(end).is_some() => {
                    wires.halt(end, request == SET_FEATURE);
                    true
                }
                _ => false,
            },
            (0x00..=0x02, _) => false,
            _ => self.role.told(self.line, self.request, sent).is_some(),
        };
        if is_done { Outcome::Accepted } else { Outcome::Refused }
    }

    fn asked(&self, page: &mut Page<'_>) -> Option<()> {
        let Request { kind, request, value, index, .. } = self.request;
        match (kind, request) {
            // It has power of its own.
            (0x80, GET_STATUS) => page.put_pair(1 | u16::from(self.line.may_wake()) << 1),
            (0x80, GET_DESCRIPTOR) => self.describe(page)?,
            (0x80, GET_CONFIGURATION) => page.put(&[u8::from(self.line.is_set_up())]),
            (0x81, GET_STATUS) if self.has_interface(index) => page.put_pair(0),
            (0x81, GET_INTERFACE) if self.has_interface(index) => page.put(&[0]),
            (0x82, GET_STATUS) if value == 0 => {
                let is_halted = match self.end(index) {
                    Some(end) => self.line.wires.is_halted(end)?,
                    // The control channel never is.
                    None if index & !0x80 == 0 && self.has_address => false,
                    None => return None,
                };
                page.put_pair(is_halted.into());
            }
            (0x80 | 0x82, _) | (0x81, GET_STATUS | GET_INTERFACE) => return None,
            _ if self.is_of_windows() => self.role.windows(page),
            _ => self.role.asked(self.request, page)?,
        }
        Some(())
    }

    fn has_interface(&self, index: u16) -> bool {
        let mut page = Page::new(&mut [], 0);
        self.role.parts(&mut page);
        self.line.is_set_up() && index < page.interfaces().into()
    }

    /// The endpoint of a request, but for the control channel.
    fn end(&self, index: u16) -> Option<End> {
        (index & !0x8F == 0 && index & 0xF != 0 && self.line.is_set_up()).then_some(End(index as u8))
    }

    fn describe(&self, page: &mut Page<'_>) -> Option<()> {
        let looks = self.role.looks();
        let Looks { class: [class, subclass, protocol], texts, .. } = looks;
        match self.request.pair() {
            (DEVICE, 0) => {
                self.line.was_asked();
                // Only a device of version 2.1 is asked for its abilities.
                page.put(&[18, DEVICE, if looks.is_for_windows { 0x10 } else { 0 }, 2, class, subclass, protocol]);
                page.put(&[CONTROL_PACKET as u8]);
                for number in [looks.vendor, looks.product, looks.release] {
                    page.put_pair(number);
                }
                for (number, text) in (1..).zip(texts) {
                    page.put(&[if text.is_empty() { 0 } else { number }]);
                }
                page.put(&[1]);
            }
            (CONFIGURATION, 0) => {
                let mut parts = Page::new(&mut [], 0);
                self.role.parts(&mut parts);
                page.put(&[9, CONFIGURATION]);
                page.put_pair(9 + parts.length() as u16);
                let can = 0xC0 | u8::from(looks.can_wake) << 5;
                page.put(&[parts.interfaces(), 1, 0, can, (looks.power / 2) as u8]);
                self.role.parts(page);
            }
            (TEXT, 0) => {
                page.put(&[4, TEXT]);
                page.put_pair(ENGLISH);
            }
            (TEXT, number) => {
                let common = texts.get(usize::from(number) - 1).copied();
                let text =
                    common.map_or_else(|| self.role.text(number), |text| Some(text).filter(|it| !it.is_empty()))?;
                let length = text.encode_utf16().count().min(LONGEST_TEXT);
                page.put(&[2 + 2 * length as u8, TEXT]);
                text.encode_utf16().take(LONGEST_TEXT).for_each(|letter| page.put_pair(letter));
            }
            (ABILITIES, _) => {
                /// The one that says by which number Windows asks.
                const PLATFORM: [u8; 20] = [
                    28, 16, 5, 0, 0xDF, 0x60, 0xDD, 0xD8, 0x89, 0x45, 0xC7, 0x4C, 0x9C, 0xD2, 0x65, 0x9D, 0x9E, 0x64,
                    0x8A, 0x9F,
                ];
                let (length, count) = if looks.is_for_windows { (40, 2) } else { (12, 1) };
                page.put(&[5, ABILITIES, length, 0, count, 7, 16, 2, 0, 0, 0, 0]);
                if looks.is_for_windows {
                    let mut all = Page::new(&mut [], 0);
                    self.role.windows(&mut all);
                    page.put(&PLATFORM);
                    page.put(&Looks::ASKING_WINDOWS);
                    page.put_pair(all.length() as u16);
                    page.put(&[WINDOWS, 0]);
                }
            }
            _ => return None,
        }
        Some(())
    }
}

impl Drop for Device<'_> {
    fn drop(&mut self) {
        self.line.wires.attach(false);
    }
}
