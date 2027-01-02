// SPDX-License-Identifier: GPL-3.0-only

//! Bluetooth, for whoever needs it: who the device is to others, the bytes that a phone and it exchange, and what a
//! person has to see and to answer. What to say to the second core, and when, is in `crates/second-core`. This carries it
//! there and back.
//!
//! Nothing is in the air until it gets a role. Only the [`Giver`] can give one, and there is one of it, which
//! `platform/roles.rs` has. Everybody else asks there.

use core::{
    cell::{Cell, RefCell, RefMut},
    convert::Infallible,
    future::poll_fn,
    mem,
    task::{Context, Poll},
};

use embassy_futures::select::select;
use embassy_stm32::{Peri, peripherals::IPCC};
use embassy_sync::{blocking_mutex::raw::NoopRawMutex, signal::Signal, waitqueue::MultiWakerRegistration};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_bluetooth::{Beacon, RootKeys, Size, serial};
use oxiflipper_hid::{Lamps, Report};
use oxiflipper_second_core::{
    Code, Device, Devices, Found, Head, Host, Kind, Layout, LocalVersion, News, Packet, Refusal, Role, Test, Unfit,
    Why, system::SystemEvent,
};

use crate::{
    arena::Arena,
    clock,
    placed::InArena,
    random::Random,
    second_core::{self, Heard, Known, Mailbox, SecondCore},
};

/// How many bytes of the phone wait here until they are read, as upstream has it. It is the room of [`Role::Phone`].
pub const ROOM: usize = 1024;
/// A message of a phone, or a value of an app with what comes before it.
const TO_PHONE: usize = Layout::LONGEST_VALUE + Head::LENGTH;
/// The second core gives no longer piece.
const LONGEST_PIECE: usize = 255;
/// The most that goes to a phone in one message.
const LONGEST: usize = serial::LONGEST as usize;
/// How many can wait for something here at once. When there are more, all of them look again.
const WAITING: usize = 6;
/// How many devices one answer can hold.
const MOST_DEVICES: usize = 32;
/// How often to see if the second core still runs, as upstream does.
const LOOK_EVERY: Duration = Duration::from_secs(5);
/// What takes the room of the arena is open for a while, so nobody has to look often.
const ROOM_AGAIN: Duration = Duration::from_millis(500);
/// Longer than the second core has for a command, so an answer that is not there by then does not come.
const LISTED_WITHIN: Duration = Duration::from_secs(6);
/// What it says of the pairings comes another way than the rest, and may be a moment behind.
const LAST_WORDS: Duration = Duration::from_millis(10);

/// How it is now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    /// The second core starts, or starts over.
    Starting,
    /// Nobody hears anything of the device, and it can get a role. The time to load the pairings.
    Resting,
    /// Others can find it, when its role has a name. The reason is why the last one left.
    Alone(Option<Why>),
    /// Somebody is there and proved nothing yet.
    Connected(Device),
    /// The person types this on the other device.
    ShowsCode(Device, Code),
    /// The person says if the other device shows the same, for [`Order::Answer`].
    ComparesCodes(Device, Code),
    /// A session with a device that the person trusts.
    Paired(Device),
    /// There is no Bluetooth until the device is turned off and on, or until something is installed.
    Broken(Fault),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fault {
    /// It only wakes in time by the slow crystal, which does not start.
    NoCrystal,
    /// Nothing is installed on the second core.
    NoStack,
    /// Its installer runs, and not the Bluetooth that is there too.
    InTheInstaller,
    /// What is installed there is not what the device needs.
    Unfit(Unfit),
    /// It does not do what upstream's does.
    Refused(Refusal),
    SecondCore(second_core::Fault),
}

impl defmt::Format for Fault {
    fn format(&self, to: defmt::Formatter) {
        match self {
            Self::NoCrystal => defmt::write!(to, "the slow crystal does not start"),
            Self::NoStack => defmt::write!(to, "nothing is installed"),
            Self::InTheInstaller => defmt::write!(to, "the installer runs"),
            Self::Unfit(_) => defmt::write!(to, "another stack is installed"),
            Self::Refused(Refusal { command, status }) => {
                defmt::write!(to, "it refused {=u16:#x} with {=u8:#x}", command, status)
            }
            Self::SecondCore(fault) => defmt::write!(to, "{}", fault),
        }
    }
}

/// What whoever has the session may ask for.
pub enum Order {
    /// Whether both devices show the same code.
    Answer(bool),
    /// Ends the link, also when the person gave up while a code was shown.
    Disconnect,
    /// Only with a stack that has them, while the device is [`Role::Alone`].
    Test(Option<Test>),
    /// What the controller is, for [`Bluetooth::version`].
    Version,
}

/// What others want. It is looked at each time that the bell rings, and of each thing only what was said last counts.
struct Wanted {
    role: Wish,
    /// No role begins any more.
    is_over: bool,
    /// The level and the state, for the roles to come too.
    battery: Option<(u8, u8)>,
    /// The same.
    beacon: Option<Beacon>,
    is_new_beacon: bool,
    once: Once,
    /// For whoever is there.
    report: Option<Report>,
}

enum Wish {
    /// That it goes on.
    Nothing,
    /// The role ends.
    Rest,
    /// It ends, and this one begins.
    Be(Role, RootKeys),
}

/// What is done one time, by the role that there is.
struct Once {
    answer: Option<bool>,
    disconnects: bool,
    test: Option<Option<Test>>,
    asks_version: bool,
    lists: bool,
    forgets: Option<Device>,
}

impl Once {
    const NOTHING: Self =
        Self { answer: None, disconnects: false, test: None, asks_version: false, lists: false, forgets: None };
}

/// What was heard, for whoever wants to know. [`Bluetooth::poll_news`] waits for what is there once.
pub struct Said {
    state: State,
    /// How often the state was said.
    times: u32,
    found: Option<Found>,
    /// Goes up with each session.
    sessions: u32,
    /// A value of an app is out of `to_phone`.
    was_taken: bool,
    /// Whether the last report is on its way.
    reported: Option<bool>,
    pub lamps: Option<Lamps>,
    /// A bit for each channel of an app where something is missing.
    lost: u16,
    /// The sheet is another one. See [`Giver::sheet`].
    pub are_pairings_new: bool,
    is_listed: bool,
    /// The second core said no to the beacon that it was told last.
    pub is_beacon_refused: bool,
    /// The second core has no room for an app's services.
    is_refused: bool,
    /// What a test found.
    pub count: Option<u32>,
    pub strength: Option<i16>,
    /// The test that somebody ordered does not go on.
    pub is_test_refused: bool,
    pub version: Option<LocalVersion>,
}

/// The right to say what the device is to others. It is borrowed until each change is over, so one comes after the
/// other.
pub struct Giver {
    bluetooth: &'static Bluetooth,
    /// Which state it saw last.
    seen: u32,
}

/// Everybody who has a reference to it runs on one executor.
pub struct Bluetooth {
    has_giver: Cell<bool>,
    wanted: RefCell<Wanted>,
    /// Something is wanted, or one of the two lines is another way than it was.
    bell: Signal<NoopRawMutex, ()>,
    said: RefCell<Said>,
    waiting: RefCell<MultiWakerRegistration<WAITING>>,
    /// There while there is a role.
    pipes: RefCell<Option<InArena<Pipes>>>,
    /// What is in the next [`Role::Own`], while an app wants one.
    layout: RefCell<Option<InArena<Layout>>>,
}

/// What a role needs room for, next to its [`Host`].
struct Pipes {
    from_phone: Line<[u8; ROOM]>,
    to_phone: Line<[u8; TO_PHONE]>,
    /// The devices that the second core said last.
    devices: Line<[u8; MOST_DEVICES * Devices::EACH]>,
}

impl Pipes {
    const EMPTY: Self = Self { from_phone: Line::EMPTY, to_phone: Line::EMPTY, devices: Line::EMPTY };
}

/// Bytes that wait, the oldest first.
struct Line<B: ?Sized> {
    first: u16,
    length: u16,
    bytes: B,
}

impl<const N: usize> Line<[u8; N]> {
    const EMPTY: Self = Self { first: 0, length: 0, bytes: [0; N] };
}

impl Line<[u8]> {
    const fn has(&self) -> bool {
        self.length > 0
    }

    fn clear(&mut self) {
        (self.first, self.length) = (0, 0);
    }

    /// As many as there is room for, and says how many.
    fn put(&mut self, more: &[u8]) -> usize {
        let count = more.len().min(self.bytes.len() - usize::from(self.length));
        let start = usize::from(self.first + self.length);
        self.turn(start, count, &mut |place, at| *place = more[at]);
        self.length += count as u16;
        count
    }

    /// As many as there are, and says how many.
    fn take(&mut self, into: &mut [u8]) -> usize {
        let count = into.len().min(self.length.into());
        let start = usize::from(self.first);
        self.turn(start, count, &mut |place, at| into[at] = *place);
        self.first = ((start + count) % self.bytes.len()) as u16;
        self.length -= count as u16;
        count
    }

    fn turn(&mut self, start: usize, count: usize, each: &mut dyn FnMut(&mut u8, usize)) {
        let size = self.bytes.len();
        for at in 0..count {
            each(&mut self.bytes[(start + at) % size], at);
        }
    }

    /// Lets a packet wait whole, or not at all.
    fn put_packet(&mut self, head: Head, bytes: &[u8]) -> bool {
        let has_room = self.bytes.len() - usize::from(self.length) >= Head::LENGTH + bytes.len();
        if has_room {
            self.put(&head.bytes());
            self.put(bytes);
        }
        has_room
    }

    /// The next packet that waits. Its bytes are at the start of `into`.
    fn take_packet(&mut self, into: &mut [u8]) -> Option<Head> {
        let mut head = [0; Head::LENGTH];
        if self.take(&mut head) == 0 {
            return None;
        }
        let head = Head::read(head);
        self.take(into.get_mut(..head.length.into()).unwrap_or_default());
        Some(head)
    }
}

impl Bluetooth {
    pub const fn new() -> Self {
        Self {
            has_giver: Cell::new(false),
            wanted: RefCell::new(Wanted {
                role: Wish::Nothing,
                is_over: false,
                battery: None,
                beacon: None,
                is_new_beacon: false,
                once: Once::NOTHING,
                report: None,
            }),
            bell: Signal::new(),
            said: RefCell::new(Said {
                state: State::Starting,
                times: 0,
                found: None,
                sessions: 0,
                was_taken: false,
                reported: None,
                lamps: None,
                lost: 0,
                are_pairings_new: false,
                is_listed: false,
                is_beacon_refused: false,
                is_refused: false,
                count: None,
                strength: None,
                is_test_refused: false,
                version: None,
            }),
            waiting: RefCell::new(MultiWakerRegistration::new()),
            pipes: RefCell::new(None),
            layout: RefCell::new(None),
        }
    }

    /// What somebody is about to want.
    fn want(&self) -> RefMut<'_, Wanted> {
        self.bell.signal(());
        self.wanted.borrow_mut()
    }

    /// What is about to be known.
    fn tell(&self) -> RefMut<'_, Said> {
        self.waiting.borrow_mut().wake();
        self.said.borrow_mut()
    }

    /// Forgets or takes what was heard once, without waiting for it.
    pub fn news(&self) -> RefMut<'_, Said> {
        self.said.borrow_mut()
    }

    /// Ready once `look` finds something.
    pub fn poll_news<T>(&self, cx: &Context<'_>, look: impl FnOnce(&mut Said) -> Option<T>) -> Poll<T> {
        if let Some(found) = look(&mut self.said.borrow_mut()) {
            return Poll::Ready(found);
        }
        self.wake_me(cx);
        Poll::Pending
    }

    /// The same for who waits for nothing else.
    pub async fn hear<T>(&self, mut look: impl FnMut(&mut Said) -> Option<T>) -> T {
        poll_fn(|cx| self.poll_news(cx, &mut look)).await
    }

    fn wake_me(&self, cx: &Context<'_>) {
        self.waiting.borrow_mut().register(cx.waker());
    }

    pub fn order(&self, order: Order) {
        let once = &mut self.want().once;
        match order {
            Order::Answer(is_the_same) => once.answer = Some(is_the_same),
            Order::Disconnect => once.disconnects = true,
            Order::Test(test) => once.test = Some(test),
            Order::Version => once.asks_version = true,
        }
    }

    /// Once. None after that.
    pub fn giver(&'static self) -> Option<Giver> {
        (!self.has_giver.replace(true)).then_some(Giver { bluetooth: self, seen: 0 })
    }

    /// Ends the role that there is, and no other begins after it: the device itself ends. It is over once nobody hears
    /// anything of the device.
    pub async fn end(&self) {
        let mut seen = self.news().times;
        {
            let mut wanted = self.want();
            (wanted.role, wanted.is_over) = (Wish::Rest, true);
        }
        poll_fn(|cx| self.poll_told(cx, &mut seen, Told::Rests)).await;
    }

    /// How it is now.
    pub fn now(&self) -> State {
        self.said.borrow().state
    }

    /// The next [`State`]. `seen` is the number of the one that was seen last, from 0 on.
    pub fn poll_state(&self, cx: &Context<'_>, seen: &mut u32) -> Poll<State> {
        self.poll_news(cx, |said| (mem::replace(seen, said.times) != said.times).then_some(said.state))
    }

    /// What is on the second core. None until it started.
    pub fn found(&self) -> Option<Found> {
        self.said.borrow().found
    }

    /// Bytes from the phone, as many as there are. What was not read when the session ends is gone.
    pub fn read(&self, bytes: &mut [u8]) -> usize {
        let length = self.line_from_phone().map_or(0, |mut line| line.take(bytes));
        if length > 0 {
            self.bell.signal(());
        }
        length
    }

    /// Bytes to the phone, as many as there is room for, which may be none. They leave while there is a session, and those
    /// that did not when it ends are gone.
    pub fn try_write(&self, bytes: &[u8]) -> usize {
        self.bell.signal(());
        self.line_to_phone().map_or(0, |mut line| line.put(bytes))
    }

    fn pipes(&self) -> Option<RefMut<'_, Pipes>> {
        RefMut::filter_map(self.pipes.borrow_mut(), |pipes| pipes.as_deref_mut()).ok()
    }

    fn line_from_phone(&self) -> Option<RefMut<'_, Line<[u8]>>> {
        self.pipes().map(|pipes| RefMut::map(pipes, |pipes| &mut pipes.from_phone as _))
    }

    fn line_to_phone(&self) -> Option<RefMut<'_, Line<[u8]>>> {
        self.pipes().map(|pipes| RefMut::map(pipes, |pipes| &mut pipes.to_phone as _))
    }

    /// What is pressed on the keyboard, one report at a time. False when another one still waits.
    /// [`Bluetooth::poll_reported`] says when it is on its way.
    pub fn try_report(&self, report: Report) -> bool {
        let mut wanted = self.want();
        let is_free = wanted.report.is_none();
        if is_free {
            wanted.report = Some(report);
            self.news().reported = None;
        }
        is_free
    }

    /// Ready once the second core has the report, so nothing that waits here is lost with the session. False when nobody
    /// is there.
    pub fn poll_reported(&self, cx: &Context<'_>) -> Poll<bool> {
        self.poll_news(cx, |said| said.reported.take())
    }

    /// What is in the next [`Role::Own`], for as long as somebody wants that. False when there is no room for it.
    pub fn set_layout(&self, layout: Option<&Layout>) -> bool {
        // First, so that this leaves room for the other.
        *self.layout.borrow_mut() = None;
        let Some(layout) = layout else { return true };
        let kept = Arena::shared().and_then(|arena| InArena::new(arena, || *layout));
        let is_there = kept.is_some();
        *self.layout.borrow_mut() = kept;
        is_there
    }

    /// What was [set](Bluetooth::set_layout) for this channel.
    pub fn size(&self, channel: u8) -> Option<Size> {
        self.layout.borrow().as_ref()?.size(channel)
    }

    /// The value of a channel of [`Role::Own`] from now on, whoever is there. False when there is no room for it yet.
    pub fn try_set(&self, channel: u8, value: &[u8]) -> bool {
        self.bell.signal(());
        let head = Head { channel, length: value.len() as u16, starts: true, goes_on: false };
        self.line_to_phone().is_some_and(|mut line| line.put_packet(head, value))
    }

    /// Something left since [`Bluetooth::try_set`] had no room.
    pub fn poll_room(&self, cx: &Context<'_>) -> Poll<()> {
        self.poll_news(cx, |said| mem::take(&mut said.was_taken).then_some(()))
    }

    /// A piece of what the other device wrote to an app. What it wrote just before it left is still here after that.
    pub fn poll_written(&self, cx: &Context<'_>, piece: &mut [u8; LONGEST_PIECE]) -> Poll<Head> {
        let Some(head) = self.line_from_phone().and_then(|mut line| line.take_packet(piece)) else {
            self.wake_me(cx);
            return Poll::Pending;
        };
        self.bell.signal(());
        Poll::Ready(head)
    }

    /// The channels of an app where something is missing, a bit for each.
    pub fn poll_lost(&self, cx: &Context<'_>) -> Poll<u16> {
        self.poll_news(cx, |said| Some(mem::take(&mut said.lost)).filter(|lost| *lost != 0))
    }

    /// Another number is another session, also when nobody saw the one before end.
    pub fn sessions(&self) -> u32 {
        self.said.borrow().sessions
    }

    fn lose(&self, channel: u8) {
        self.tell().lost |= 1 << (channel & 0xF);
    }

    fn say(&self, state: State) {
        let mut said = self.tell();
        said.state = state;
        said.times = said.times.wrapping_add(1);
    }

    /// The role that is wanted, from its start, which is none when nobody wants one any more. None when there is no room
    /// yet for what it needs.
    #[inline(never)]
    fn begin(&self, kind: Kind) -> Option<Option<InArena<Host>>> {
        let wanted = &mut *self.wanted.borrow_mut();
        let Wish::Be(role, keys) = wanted.role else {
            wanted.role = Wish::Nothing;
            return Some(None);
        };
        let layout = self.layout.borrow();
        let arena = Arena::shared()?;
        // An app that closed meanwhile took its layout along.
        let is_whole = layout.is_some() || !matches!(role, Role::Own { .. });
        let make = || Host::new(role, layout.as_deref(), keys, chip(), kind);
        let host = if is_whole { InArena::new(arena, make) } else { None };
        let pipes = InArena::new(arena, || Pipes::EMPTY);
        if host.is_none() || pipes.is_none() {
            // The app that is open is what takes the room, so it hears that there is none.
            if !matches!(role, Role::Own { .. } | Role::Serial { .. }) {
                return None;
            }
            wanted.role = Wish::Nothing;
            self.tell().is_refused = true;
            return Some(None);
        }
        *self.pipes.borrow_mut() = pipes;
        (wanted.role, wanted.is_new_beacon) = (Wish::Nothing, true);
        self.tell().was_taken = true;
        Some(host)
    }

    /// The values of an app are not of a session: whoever comes next can read them.
    fn forget_the_session(&self, role: &Role) {
        if !matches!(role, Role::Own { .. })
            && let Some(mut line) = self.line_to_phone()
        {
            line.clear();
        }
        self.wanted.borrow_mut().report = None;
        let mut said = self.news();
        (said.reported, said.lamps) = (None, None);
    }

    fn forget_the_role(&self) {
        self.forget_the_session(&Role::Alone);
        *self.pipes.borrow_mut() = None;
        self.news().lost = 0;
    }

    /// Whether what somebody waits for is so. The state counts when it was said after the one that was `seen`.
    fn poll_told(&self, cx: &Context<'_>, seen: &mut u32, what: Told) -> Poll<bool> {
        self.poll_news(cx, |said| {
            if what == Told::Listed {
                return said.is_listed.then_some(true);
            }
            let is_new = mem::replace(seen, said.times) != said.times;
            match (what, said.state) {
                (Told::IsOn, _) if said.is_refused => Some(true),
                _ if !is_new => None,
                (Told::Rests, State::Resting) => Some(true),
                (Told::Rests, State::Broken(_)) => Some(false),
                (Told::Rests, _) | (_, State::Starting | State::Resting) => None,
                _ => Some(true),
            }
        })
    }
}

/// What the owner waits for.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Told {
    Rests,
    /// Or it cannot be.
    IsOn,
    Listed,
}

impl State {
    /// Who is there.
    pub const fn device(&self) -> Option<Device> {
        match self {
            Self::Connected(device)
            | Self::ShowsCode(device, _)
            | Self::ComparesCodes(device, _)
            | Self::Paired(device) => Some(*device),
            Self::Starting | Self::Resting | Self::Alone(_) | Self::Broken(_) => None,
        }
    }
}

/// What a [`Giver`] does that takes a while.
pub enum Gives {
    /// Ends the role, until nobody hears anything of the device. False when there is no Bluetooth.
    Rest,
    /// Begins a role with the pairings that are on the sheet, after [`Gives::Rest`]. The keys are what they come from. What
    /// is in [`Role::Own`] was [set](Bluetooth::set_layout) before. When the second core has no room for that, this ends
    /// all the same, and then it rests again.
    Be(Role, RootKeys),
    /// Asks who is on the sheet, for [`Giver::look_at_the_list`]. False when the second core does not say.
    List,
}

impl Giver {
    pub async fn give(&mut self, gives: Gives) -> bool {
        let bluetooth = self.bluetooth;
        // What was said before does not count.
        {
            let mut said = bluetooth.news();
            (said.is_listed, said.is_refused) = (false, false);
            if let Gives::Rest = gives {
                self.seen = said.times;
            }
        }
        let mut until = Instant::MAX;
        let what = {
            let mut wanted = bluetooth.want();
            match gives {
                Gives::Rest => {
                    wanted.role = Wish::Rest;
                    Told::Rests
                }
                Gives::Be(role, keys) => {
                    if !wanted.is_over {
                        wanted.role = Wish::Be(role, keys);
                    }
                    Told::IsOn
                }
                Gives::List => {
                    wanted.once.lists = true;
                    until = Instant::now() + LISTED_WITHIN;
                    Told::Listed
                }
            }
        };
        poll_fn(|cx| {
            let told = bluetooth.poll_told(cx, &mut self.seen, what);
            if told.is_pending() && what == Told::Listed {
                if Instant::now() >= until {
                    return Poll::Ready(false);
                }
                embassy_time_driver::schedule_wake(until.as_ticks(), cx.waker());
            }
            told
        })
        .await
    }

    /// The next [`State`].
    pub fn poll_changed(&mut self, cx: &Context<'_>) -> Poll<State> {
        self.bluetooth.poll_state(cx, &mut self.seen)
    }

    /// The level, and what `battery::state` says. It stays from one role to the next.
    pub fn battery(&self, battery: Option<(u8, u8)>) {
        self.bluetooth.want().battery = battery;
    }

    /// It stays from one role to the next.
    pub fn beacon(&self, beacon: Option<Beacon>) {
        let mut wanted = self.bluetooth.want();
        (wanted.beacon, wanted.is_new_beacon) = (beacon, true);
        // What it said of the one before does not count any more.
        self.bluetooth.news().is_beacon_refused = false;
    }

    /// What the second core said of who is on the sheet.
    pub fn look_at_the_list<T>(&self, look: impl FnOnce(Devices<'_>) -> T) -> T {
        let pipes = self.bluetooth.pipes();
        let said = pipes.as_ref().and_then(|pipes| pipes.devices.bytes.get(..pipes.devices.length.into()));
        look(Devices(said.unwrap_or_default()))
    }

    /// Takes one from the sheet. [`Gives::List`] says if it did.
    pub fn forget(&self, device: Device) {
        self.bluetooth.want().once.forgets = Some(device);
    }
}

#[embassy_executor::task(name = "bluetooth")]
pub async fn run(
    mailbox: Peri<'static, IPCC>,
    core: &'static SecondCore,
    random: &'static Random,
    bluetooth: &'static Bluetooth,
) {
    // What is in this memory after the power came is anything.
    if let Some(sheet) = Known::take().await.sheet() {
        sheet.fill(0);
    }
    let fault = if clock::is_exact() {
        let mailbox = Mailbox::new(mailbox, core);
        let Err(fault) =
            Driver { mailbox, random, bluetooth, is_broken: false, is_reporting: false, over_at: None }.go_on().await;
        fault
    } else {
        Fault::NoCrystal
    };
    defmt::error!("there is no Bluetooth: {}", fault);
    bluetooth.forget_the_role();
    // Nobody waits for a role that cannot begin.
    loop {
        bluetooth.say(State::Broken(fault));
        while matches!(mem::replace(&mut bluetooth.wanted.borrow_mut().role, Wish::Nothing), Wish::Nothing) {
            bluetooth.bell.wait().await;
        }
    }
}

struct Driver {
    mailbox: Mailbox,
    random: &'static Random,
    bluetooth: &'static Bluetooth,
    /// The rest of what somebody writes has no start any more.
    is_broken: bool,
    /// Whoever pressed something waits to hear that it is on its way.
    is_reporting: bool,
    /// After the end of a role, until the last words were heard.
    over_at: Option<Instant>,
}

/// What a role stops for.
enum Stop {
    /// It is over.
    Over,
    CodeWanted,
    Broken(Fault),
}

const SILENT: Fault = Fault::SecondCore(second_core::Fault::Silent);

impl From<second_core::Fault> for Fault {
    fn from(fault: second_core::Fault) -> Self {
        Self::SecondCore(fault)
    }
}

impl Driver {
    /// One role after another, until something is so wrong that nothing can be done.
    async fn go_on(&mut self) -> Result<Infallible, Fault> {
        loop {
            self.bluetooth.say(State::Starting);
            let is_the_installer = self.mailbox.start().await?;
            let kind = self.check(is_the_installer)?;
            self.rest().await;
            self.bluetooth.say(State::Starting);
            self.mailbox.start_bluetooth().await?;
            // Somebody may have changed their mind meanwhile.
            if let Some(mut host) = self.begin(kind).await {
                (self.is_broken, self.is_reporting, self.over_at) = (false, false, None);
                loop {
                    match poll_fn(|cx| self.poll_role(cx, &mut host)).await {
                        Stop::Over => break,
                        Stop::Broken(fault) => return Err(fault),
                        Stop::CodeWanted => match self.random.code().await {
                            Ok(code) => {
                                host.show(code);
                                self.say_of_who_is_there(|device| State::ShowsCode(device, code));
                            }
                            // A code that somebody could guess proves nothing, so nobody pairs.
                            Err(_) => host.disconnect(),
                        },
                    }
                }
                self.bluetooth.forget_the_role();
            }
            self.mailbox.stop().await?;
        }
    }

    async fn begin(&self, kind: Kind) -> Option<InArena<Host>> {
        loop {
            if let Some(begun) = self.bluetooth.begin(kind) {
                return begun;
            }
            select(Timer::after(ROOM_AGAIN), self.bluetooth.bell.wait()).await;
        }
    }

    fn check(&self, is_the_installer: bool) -> Result<Kind, Fault> {
        let found = Mailbox::found();
        self.bluetooth.news().found = Some(found);
        let stack = found.stack.ok_or(Fault::NoStack)?;
        if is_the_installer {
            return Err(Fault::InTheInstaller);
        }
        stack.check().map_err(Fault::Unfit)?;
        Ok(stack.kind)
    }

    /// Until somebody wants a role.
    async fn rest(&self) {
        let mut is_told = false;
        poll_fn(|cx| {
            loop {
                {
                    let mut wanted = self.bluetooth.wanted.borrow_mut();
                    if let Wish::Be(..) = wanted.role {
                        return Poll::Ready(());
                    }
                    // There is nobody to do any of it with.
                    wanted.once = Once::NOTHING;
                    // Said again, for who asks when it rests already.
                    is_told &= !matches!(mem::replace(&mut wanted.role, Wish::Nothing), Wish::Rest);
                }
                if !mem::replace(&mut is_told, true) {
                    self.bluetooth.say(State::Resting);
                }
                if self.bluetooth.bell.poll_wait(cx).is_pending() {
                    return Poll::Pending;
                }
            }
        })
        .await;
    }

    /// Does all that there is to do now, and waits for what comes next.
    #[inline(never)]
    fn poll_role(&mut self, cx: &mut Context<'_>, host: &mut Host) -> Poll<Stop> {
        loop {
            // All of it is looked at each time, so it does not matter for what the bell rang.
            let has_rung = self.bluetooth.bell.poll_wait(cx).is_ready();
            if !host.is_stopped() {
                self.do_what_is_wanted(host);
            }
            let mut packet = Packet::EMPTY;
            while self.mailbox.can_say() && host.next(now(), &mut packet) {
                self.mailbox.say(&packet);
            }
            if let Some(Refusal { command, status }) = host.take_refusal() {
                defmt::warn!("the second core refused {=u16:#x}: {=u8:#x}", command, status);
            }
            if self.is_reporting && host.is_free() {
                self.is_reporting = false;
                self.bluetooth.tell().reported = Some(true);
            }
            if host.is_dead(now()) || second_core::has_crashed() {
                self.mailbox.lose();
                return Poll::Ready(Stop::Broken(SILENT));
            }
            match self.mailbox.poll_hear(cx) {
                Poll::Ready(heard) => {
                    self.over_at = None;
                    match heard {
                        Heard::System(event) => match event {
                            SystemEvent::PairingsChanged => self.bluetooth.tell().are_pairings_new = true,
                            SystemEvent::Trouble(why) => {
                                defmt::error!("the second core has trouble: {=u8:#x}", why);
                            }
                            SystemEvent::Up { .. } | SystemEvent::Other => {}
                        },
                        Heard::Radio(_) if host.is_stopped() => {}
                        Heard::Radio(packet) => {
                            if let Some(stop) = hear(self.bluetooth, host, packet, &mut self.is_broken) {
                                return Poll::Ready(stop);
                            }
                        }
                    }
                }
                Poll::Pending if has_rung => {}
                Poll::Pending => {
                    let mut wake = Instant::now() + LOOK_EVERY;
                    if host.is_stopped() {
                        wake = *self.over_at.get_or_insert(Instant::now() + LAST_WORDS);
                        if Instant::now() >= wake {
                            return Poll::Ready(Stop::Over);
                        }
                    } else if let Some(at) = host.deadline() {
                        let left = at.wrapping_sub(now());
                        wake = wake.min(Instant::now() + Duration::from_millis(left.into()));
                    }
                    embassy_time_driver::schedule_wake(wake.as_ticks(), cx.waker());
                    return Poll::Pending;
                }
            }
        }
    }

    fn do_what_is_wanted(&mut self, host: &mut Host) {
        let bluetooth = self.bluetooth;
        let wanted = &mut *bluetooth.wanted.borrow_mut();
        if let Some((level, state)) = wanted.battery {
            host.battery(level, state);
        }
        if mem::take(&mut wanted.is_new_beacon) {
            host.beacon(wanted.beacon);
        }
        let once = mem::replace(&mut wanted.once, Once::NOTHING);
        if let Some(is_the_same) = once.answer {
            host.answer(is_the_same);
        }
        if once.disconnects {
            host.disconnect();
        }
        if let Some(test) = once.test
            && host.test(test).is_err()
        {
            defmt::warn!("this stack or this role has no tests");
            bluetooth.tell().is_test_refused = true;
        }
        if once.asks_version {
            host.ask_version();
        }
        if once.lists {
            host.list();
        }
        if let Some(device) = once.forgets {
            host.forget(device);
        }
        // The wish stays for after that.
        if !matches!(wanted.role, Wish::Nothing) {
            host.stop(now());
        }

        if !bluetooth.line_from_phone().is_some_and(|line| line.has()) {
            host.emptied();
        }
        if !host.is_free() {
            return;
        }
        if let Some(room) = host.longest() {
            pass_words(bluetooth, host, room.into());
        } else if let Role::Own { .. } = host.role() {
            pass_value(bluetooth, host);
        } else if let Some(report) = wanted.report.take() {
            self.is_reporting = host.report(report);
            if !self.is_reporting {
                bluetooth.tell().reported = Some(false);
            }
        }
    }

    fn say_of_who_is_there(&self, state: impl FnOnce(Device) -> State) {
        say_of_who_is_there(self.bluetooth, state);
    }
}

fn say_of_who_is_there(bluetooth: &Bluetooth, state: impl FnOnce(Device) -> State) {
    if let Some(device) = bluetooth.now().device() {
        bluetooth.say(state(device));
    }
}

/// What the radio says, for the role that is on.
#[inline(never)]
fn hear(bluetooth: &Bluetooth, host: &mut Host, packet: &[u8], is_broken: &mut bool) -> Option<Stop> {
    let news = host.heard(packet, now());
    if let Some(version) = host.take_version() {
        bluetooth.tell().version = Some(version);
    }
    match news? {
        News::CodeWanted => return Some(Stop::CodeWanted),
        News::Broken(refusal) => return Some(Stop::Broken(Fault::Refused(refusal))),
        News::Received(bytes) => {
            if bluetooth.line_from_phone().map_or(0, |mut line| line.put(bytes)) < bytes.len() {
                host.overrun();
            }
            bluetooth.tell();
        }
        News::Written { channel, starts, goes_on, bytes } => {
            let head = Head { channel, length: bytes.len() as u16, starts, goes_on };
            *is_broken &= !starts;
            if !*is_broken && !bluetooth.line_from_phone().is_some_and(|mut line| line.put_packet(head, bytes)) {
                *is_broken = true;
                bluetooth.lose(channel);
            }
            bluetooth.tell();
        }
        News::Ready => bluetooth.say(State::Alone(None)),
        News::Connected(device) => bluetooth.say(State::Connected(device)),
        News::CodesToCompare(code) => say_of_who_is_there(bluetooth, |device| State::ComparesCodes(device, code)),
        News::Paired => {
            bluetooth.forget_the_session(host.role());
            if let Some(mut line) = bluetooth.line_from_phone() {
                line.clear();
            }
            bluetooth.news().sessions += 1;
            say_of_who_is_there(bluetooth, State::Paired);
        }
        News::Closed(why) => {
            bluetooth.forget_the_session(host.role());
            if !matches!(host.role(), Role::Own { .. } | Role::Serial { .. })
                && let Some(mut line) = bluetooth.line_from_phone()
            {
                line.clear();
            }
            bluetooth.say(State::Alone(Some(why)));
        }
        News::Lamps(lamps) => bluetooth.tell().lamps = Some(lamps),
        // Nobody has to know.
        News::Sleeps(_) => {}
        News::Known(Devices(said)) => {
            if let Some(mut pipes) = bluetooth.pipes() {
                let devices: &mut Line<[u8]> = &mut pipes.devices;
                devices.clear();
                devices.put(said);
            }
            bluetooth.tell().is_listed = true;
        }
        News::Counted(count) => bluetooth.tell().count = Some(count),
        News::Strength(dbm) => bluetooth.tell().strength = Some(dbm),
        News::TestRefused => bluetooth.tell().is_test_refused = true,
        News::BeaconRefused => bluetooth.tell().is_beacon_refused = true,
        News::Impossible(Refusal { command, status }) => {
            defmt::warn!("no room for the services of an app: {=u16:#x} gave {=u8:#x}", command, status);
            bluetooth.tell().is_refused = true;
        }
        News::Missed(channel) => bluetooth.lose(channel),
    }
    None
}

/// Apart, because the message is only there while it goes from one to the other.
#[inline(never)]
fn pass_words(bluetooth: &Bluetooth, host: &mut Host, room: usize) {
    let mut message = [0; LONGEST];
    let length = bluetooth.line_to_phone().map_or(0, |mut line| line.take(&mut message[..room.min(LONGEST)]));
    // None is no message.
    if host.send(&message[..length]) {
        bluetooth.tell();
    }
}

/// The same for the next value of an app.
#[inline(never)]
fn pass_value(bluetooth: &Bluetooth, host: &mut Host) {
    let mut value = [0; Layout::LONGEST_VALUE];
    let Some(head) = bluetooth.line_to_phone().and_then(|mut line| line.take_packet(&mut value)) else { return };
    bluetooth.tell().was_taken = true;
    if !host.set(head.channel, value.get(..head.length.into()).unwrap_or_default()) {
        bluetooth.lose(head.channel);
    }
}

/// In milliseconds, which go round.
fn now() -> u32 {
    Instant::now().as_millis() as u32
}

/// The number of the chip, which ST calls UDN. The address that the phone apps look for is made of it.
pub fn chip() -> u32 {
    const NUMBER: *const u32 = 0x1FFF_7580 as _;
    // SAFETY: the factory wrote it, and it is always there to read.
    unsafe { NUMBER.read_volatile() }
}

const _: () = assert!(ROOM <= u16::MAX as usize && TO_PHONE >= LONGEST);
