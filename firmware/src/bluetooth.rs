// SPDX-License-Identifier: GPL-3.0-only

//! Bluetooth, for whoever needs it: who the device is to others, the bytes that a phone and it exchange, and what a
//! person has to see and to answer. What to say to the second core, and when, is in `crates/second-core`. This carries it
//! there and back.
//!
//! Nothing is in the air until it gets a role. Only the [`Giver`] can give one, and there is one of it, which
//! `platform/roles.rs` has. Everybody else asks there.

use core::{
    future::pending,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};

use embassy_futures::select::{Either, Either4, select, select4};
use embassy_stm32::{Peri, peripherals::IPCC};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex as Raw},
    channel::Channel,
    pipe::Pipe,
    signal::Signal,
    watch::{Receiver, Watch},
};
use embassy_time::{Duration, Instant, Timer, with_timeout};
use oxiflipper_bluetooth::{Beacon, RootKeys, serial};
use oxiflipper_hid::{Lamps, Report};
use oxiflipper_second_core::{
    Code, Device, Found, Host, Kind, News, Refusal, Role, Test, Unfit, Why, system::SystemEvent,
};

use crate::{
    clock,
    random::Random,
    second_core::{self, Heard, Known, Mailbox, SecondCore},
};

/// How many bytes of the phone wait here until they are read, as upstream has it. It is the room of [`Role::Phone`].
pub const ROOM: usize = 1024;
/// The most that goes to a phone in one message.
const LONGEST: usize = serial::LONGEST as usize;
/// How many may look at the [`State`] at once.
const LOOKERS: usize = 4;
/// How many devices one answer can hold.
const MOST_DEVICES: usize = 32;
/// How often to see if the second core still runs, as upstream does.
const LOOK_EVERY: Duration = Duration::from_secs(5);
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
}

enum Ask {
    /// Ends the role that there is, and starts this one.
    Be(Role, RootKeys),
    /// Ends the role.
    Rest,
    Order(Order),
    Battery(u8, u8),
    Beacon(Option<Beacon>),
    List,
    Forget(Device),
}

/// The right to say what the device is to others. It is borrowed until each change is over, so one comes after the
/// other.
pub struct Giver {
    bluetooth: &'static Bluetooth,
    state: Looker<'static>,
}

pub type Devices = [Option<Device>; MOST_DEVICES];
/// Sees each new [`State`].
pub type Looker<'b> = Receiver<'b, Raw, State, LOOKERS>;

pub struct Bluetooth {
    asked: Channel<Raw, Ask, 2>,
    has_giver: AtomicBool,
    /// No role begins any more.
    is_over: AtomicBool,
    state: Watch<Raw, State, LOOKERS>,
    found: Mutex<Raw, Option<Found>>,
    from_phone: Pipe<Raw, ROOM>,
    /// Somebody took bytes out of `from_phone`. More may have come since.
    was_read: Signal<Raw, ()>,
    to_phone: Pipe<Raw, LONGEST>,
    /// Somebody put bytes into `to_phone`. They may be gone since.
    was_written: Signal<Raw, ()>,
    reports: Channel<Raw, Report, 1>,
    /// Whether the last of them is on its way.
    reported: Signal<Raw, bool>,
    pub lamps: Signal<Raw, Lamps>,
    /// The computer went to sleep, or woke up.
    pub sleeps: Signal<Raw, bool>,
    pairings_changed: Signal<Raw, ()>,
    devices: Signal<Raw, Devices>,
    beacon_refused: Signal<Raw, ()>,
    /// What a test found.
    pub count: Signal<Raw, u32>,
    pub strength: Signal<Raw, i16>,
}

impl Bluetooth {
    pub const fn new() -> Self {
        Self {
            asked: Channel::new(),
            has_giver: AtomicBool::new(false),
            is_over: AtomicBool::new(false),
            state: Watch::new_with(State::Starting),
            found: Mutex::new(None),
            from_phone: Pipe::new(),
            was_read: Signal::new(),
            to_phone: Pipe::new(),
            was_written: Signal::new(),
            reports: Channel::new(),
            reported: Signal::new(),
            lamps: Signal::new(),
            sleeps: Signal::new(),
            pairings_changed: Signal::new(),
            devices: Signal::new(),
            beacon_refused: Signal::new(),
            count: Signal::new(),
            strength: Signal::new(),
        }
    }

    pub async fn order(&self, order: Order) {
        self.asked.send(Ask::Order(order)).await;
    }

    /// Once. None after that, and when too many look at the state.
    pub fn giver(&'static self) -> Option<Giver> {
        let state = self.state()?;
        (!self.has_giver.swap(true, Relaxed)).then_some(Giver { bluetooth: self, state })
    }

    /// Ends the role that there is, and no other begins after it: the device itself ends. It is over once nobody hears
    /// anything of the device.
    pub async fn end(&self) {
        self.is_over.store(true, Relaxed);
        // With too many who look it is never over, and then the restart after its limit is what stops the radio.
        let Some(mut state) = self.state() else { return pending().await };
        state.try_get();
        self.asked.send(Ask::Rest).await;
        rests(&mut state).await;
    }

    /// How it is now.
    pub fn now(&self) -> State {
        self.state.try_get().unwrap_or(State::Starting)
    }

    /// None when too many look already.
    pub fn state(&self) -> Option<Looker<'_>> {
        self.state.receiver()
    }

    /// What is on the second core. None until it started.
    pub fn found(&self) -> Option<Found> {
        self.found.lock(|found| *found)
    }

    /// The sheet once the devices on it changed. The second core does not write to it while somebody has what this gives.
    pub async fn changed(&self) -> Known {
        loop {
            self.pairings_changed.wait().await;
            // It is not taken before the sheet is, because this can be dropped until then.
            self.pairings_changed.signal(());
            let known = Known::take().await;
            if self.pairings_changed.try_take().is_some() {
                return known;
            }
        }
    }

    /// The second core said no to the beacon that it was told last.
    pub async fn beacon_refused(&self) {
        self.beacon_refused.wait().await;
    }

    /// Bytes from the phone, as soon as there are some. What was not read when the session ends is gone.
    ///
    /// This and [`Bluetooth::write`] do not end with the session. Look at the state beside them, and before them, and drop
    /// both when it is another one:
    ///
    /// ```text
    /// state.get_and(|state| matches!(state, State::Paired(_))).await;
    /// select(state.changed(), talk(bluetooth)).await;
    /// ```
    pub async fn read(&self, bytes: &mut [u8]) -> usize {
        let length = self.from_phone.read(bytes).await;
        self.was_read.signal(());
        length
    }

    /// Bytes to the phone, as many as there is room for, and it says how many. They leave while there is a session, and
    /// those that did not when it ends are gone. One that still waits for room then would write to the next session, so
    /// it has to be dropped: see [`Bluetooth::read`].
    pub async fn write(&self, bytes: &[u8]) -> usize {
        let length = self.to_phone.write(bytes).await;
        self.was_written.signal(());
        length
    }

    /// Until there is something for the phone. It stays there, so nothing has to be kept for it here.
    async fn has_words(&self) {
        while self.to_phone.is_empty() {
            self.was_written.wait().await;
        }
    }

    /// What is pressed on the keyboard, one report at a time. It ends once the second core has it, so nothing that waits
    /// here is lost with the session. False when nobody is there. Drop it when the session ends: see
    /// [`Bluetooth::read`].
    pub async fn report(&self, report: Report) -> bool {
        self.reported.reset();
        self.reports.send(report).await;
        self.reported.wait().await
    }

    fn say(&self, state: State) {
        self.state.sender().send(state);
    }

    fn device(&self) -> Option<Device> {
        self.now().device()
    }

    fn forget_the_session(&self) {
        self.from_phone.clear();
        self.to_phone.clear();
        self.reports.clear();
        self.reported.reset();
        self.was_read.reset();
        self.lamps.reset();
        self.sleeps.reset();
    }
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

impl Giver {
    async fn ask(&self, ask: Ask) {
        self.bluetooth.asked.send(ask).await;
    }

    /// Ends the role, until nobody hears anything of the device. False when there is no Bluetooth.
    pub async fn rest(&mut self) -> bool {
        // It is said once more after the question, because one from before it may still be on its way.
        self.state.try_get();
        self.ask(Ask::Rest).await;
        rests(&mut self.state).await
    }

    /// The sheet while it rests, and whether something on it changed since [`Bluetooth::changed`] gave it.
    pub async fn sheet(&mut self) -> (Known, bool) {
        let known = Known::take().await;
        (known, self.bluetooth.pairings_changed.try_take().is_some())
    }

    /// Begins a role with the pairings that are on the sheet, after [`Giver::rest`]. The keys are what they come from.
    pub async fn be(&mut self, role: Role, keys: RootKeys) {
        self.ask(Ask::Be(role, keys)).await;
        self.state.changed_and(|state| !matches!(state, State::Starting | State::Resting)).await;
    }

    /// The next [`State`].
    pub async fn changed(&mut self) -> State {
        self.state.changed().await
    }

    /// The level, and what `battery::state` says. It stays from one role to the next.
    pub async fn battery(&mut self, level: u8, state: u8) {
        self.ask(Ask::Battery(level, state)).await;
    }

    /// It stays from one role to the next.
    pub async fn beacon(&mut self, beacon: Option<Beacon>) {
        self.ask(Ask::Beacon(beacon)).await;
        // What it said of the one before does not count any more.
        self.bluetooth.beacon_refused.reset();
    }

    /// Who is on the sheet. None when the second core does not say.
    pub async fn list(&mut self) -> Option<Devices> {
        self.bluetooth.devices.reset();
        self.ask(Ask::List).await;
        with_timeout(LISTED_WITHIN, self.bluetooth.devices.wait()).await.ok()
    }

    /// Takes one from the sheet. [`Giver::list`] says if it did.
    pub async fn forget(&mut self, device: Device) {
        self.ask(Ask::Forget(device)).await;
    }
}

#[embassy_executor::task]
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
        Driver { mailbox, random, bluetooth, battery: None, beacon: None }.go_on().await
    } else {
        Fault::NoCrystal
    };
    defmt::error!("there is no Bluetooth: {}", fault);
    bluetooth.forget_the_session();
    // Nobody waits for an order that cannot be carried out.
    loop {
        bluetooth.say(State::Broken(fault));
        bluetooth.asked.receive().await;
    }
}

struct Driver {
    mailbox: Mailbox,
    random: &'static Random,
    bluetooth: &'static Bluetooth,
    /// What was ordered last, for the roles to come too.
    battery: Option<(u8, u8)>,
    beacon: Option<Beacon>,
}

impl Driver {
    /// Until something is so wrong that nothing can be done.
    async fn go_on(&mut self) -> Fault {
        let mut next = None;
        loop {
            self.bluetooth.say(State::Starting);
            let kind = match self.start().await {
                Ok(kind) => kind,
                Err(fault) => return fault,
            };
            let (role, keys) = match next.take() {
                Some(role) => role,
                None => {
                    self.bluetooth.say(State::Resting);
                    self.role().await
                }
            };
            self.bluetooth.say(State::Starting);
            if let Err(fault) = self.mailbox.start_bluetooth().await {
                return Fault::SecondCore(fault);
            }
            let mut host = Host::new(role, keys, chip(), kind);
            host.beacon(self.beacon);
            if let Some((level, state)) = self.battery {
                host.battery(level, state);
            }
            next = match self.serve(&mut host).await {
                Ok(next) => next,
                Err(fault) => return fault,
            };
            if let Err(fault) = self.mailbox.stop().await {
                return Fault::SecondCore(fault);
            }
        }
    }

    async fn start(&mut self) -> Result<Kind, Fault> {
        let started = self.mailbox.start().await.map_err(Fault::SecondCore)?;
        self.bluetooth.found.lock(|found| *found = Some(started.found));
        let stack = started.found.stack.ok_or(Fault::NoStack)?;
        if started.is_the_installer {
            return Err(Fault::InTheInstaller);
        }
        stack.check().map_err(Fault::Unfit)?;
        Ok(stack.kind)
    }

    async fn role(&mut self) -> (Role, RootKeys) {
        loop {
            match self.bluetooth.asked.receive().await {
                Ask::Be(..) if self.bluetooth.is_over.load(Relaxed) => {}
                Ask::Be(role, keys) => return (role, keys),
                Ask::Battery(level, state) => self.battery = Some((level, state)),
                Ask::Beacon(beacon) => self.beacon = beacon,
                // Said again, for who asks when it rests already.
                Ask::Rest => self.bluetooth.say(State::Resting),
                Ask::Order(_) | Ask::List | Ask::Forget(_) => {}
            }
        }
    }

    /// Until the role ends. Gives the next one, when somebody already asked for it.
    async fn serve(&mut self, host: &mut Host) -> Result<Option<(Role, RootKeys)>, Fault> {
        let mut next = None;
        let mut look_at = Instant::now() + LOOK_EVERY;
        let mut is_reporting = false;
        loop {
            while let Some(packet) = host.next(now()) {
                self.mailbox.say(&packet).await;
            }
            if let Some(Refusal { command, status }) = host.take_refusal() {
                defmt::warn!("the second core refused {=u16:#x}: {=u8:#x}", command, status);
            }
            if host.is_stopped() {
                while let Ok(heard) = with_timeout(LAST_WORDS, self.mailbox.hear()).await {
                    if let Heard::System(event) = heard {
                        tell(self.bluetooth, event);
                    }
                }
                self.bluetooth.forget_the_session();
                return Ok(next);
            }
            if is_reporting && host.is_free() {
                is_reporting = false;
                self.bluetooth.reported.signal(true);
            }
            if host.is_dead(now()) {
                self.mailbox.lose().await;
                return Err(Fault::SecondCore(second_core::Fault::Silent));
            }
            if Instant::now() >= look_at {
                look_at = Instant::now() + LOOK_EVERY;
                if self.mailbox.is_lost().await {
                    return Err(Fault::SecondCore(second_core::Fault::Silent));
                }
            }

            let wake = host.deadline().map_or(look_at, |at| Instant::from_millis(at).min(look_at));
            let room = host.longest().filter(|_| host.is_free()).map(usize::from);
            let can_report = host.is_free();
            let bluetooth = self.bluetooth;
            let to_send = async {
                match room {
                    Some(room) => {
                        bluetooth.has_words().await;
                        Either::First(room)
                    }
                    None if can_report => Either::Second(bluetooth.reports.receive().await),
                    None => pending().await,
                }
            };
            let others = select4(bluetooth.asked.receive(), bluetooth.was_read.wait(), to_send, Timer::at(wake));
            match select(self.mailbox.hear(), others).await {
                Either::First(Heard::System(event)) => tell(bluetooth, event),
                Either::First(Heard::Radio(packet)) => {
                    if let Some(news) = host.heard(packet, now()) {
                        if news == News::CodeWanted {
                            let Ok(code) = self.random.code().await else {
                                // A code that somebody could guess proves nothing, so nobody pairs.
                                host.disconnect();
                                continue;
                            };
                            host.show(code);
                            if let Some(device) = bluetooth.device() {
                                bluetooth.say(State::ShowsCode(device, code));
                            }
                        } else if let News::Broken(refusal) = news {
                            return Err(Fault::Refused(refusal));
                        } else if let News::Received(bytes) = news {
                            if bluetooth.from_phone.try_write_all(bytes).is_err() {
                                host.overrun();
                            }
                        } else {
                            pass_on(bluetooth, news);
                        }
                    }
                }
                Either::Second(Either4::First(ask)) => match ask {
                    Ask::Be(..) if bluetooth.is_over.load(Relaxed) => {}
                    Ask::Be(role, keys) => {
                        next = Some((role, keys));
                        host.stop(now());
                    }
                    Ask::Rest => {
                        next = None;
                        host.stop(now());
                    }
                    Ask::Order(Order::Answer(is_the_same)) => host.answer(is_the_same),
                    Ask::Order(Order::Disconnect) => host.disconnect(),
                    Ask::Battery(level, state) => {
                        self.battery = Some((level, state));
                        host.battery(level, state);
                    }
                    Ask::Beacon(beacon) => {
                        self.beacon = beacon;
                        host.beacon(beacon);
                    }
                    Ask::Order(Order::Test(test)) => {
                        if host.test(test).is_err() {
                            defmt::warn!("this stack or this role has no tests");
                        }
                    }
                    Ask::List => host.list(),
                    Ask::Forget(device) => host.forget(device),
                },
                Either::Second(Either4::Second(())) => {
                    if bluetooth.from_phone.is_empty() {
                        host.emptied();
                    }
                }
                Either::Second(Either4::Third(Either::First(room))) => pass_words(bluetooth, host, room),
                Either::Second(Either4::Third(Either::Second(report))) => {
                    is_reporting = host.report(report);
                    if !is_reporting {
                        bluetooth.reported.signal(false);
                    }
                }
                Either::Second(Either4::Fourth(())) => {}
            }
        }
    }
}

/// Waits for the next time that it is said. False when there is no Bluetooth.
async fn rests(state: &mut Looker<'_>) -> bool {
    let is_over = |state: &State| matches!(state, State::Resting | State::Broken(_));
    matches!(state.changed_and(is_over).await, State::Resting)
}

/// Apart, because the message is only there while it goes from one to the other.
#[inline(never)]
fn pass_words(bluetooth: &Bluetooth, host: &mut Host, room: usize) {
    let mut message = [0; LONGEST];
    let message = &mut message[..room.min(LONGEST)];
    if let Ok(length) = bluetooth.to_phone.try_read(message) {
        host.send(&message[..length]);
    }
}

fn tell(bluetooth: &Bluetooth, event: SystemEvent) {
    match event {
        SystemEvent::PairingsChanged => bluetooth.pairings_changed.signal(()),
        SystemEvent::Trouble(why) => defmt::error!("the second core has trouble: {=u8:#x}", why),
        SystemEvent::Up { .. } | SystemEvent::Other => {}
    }
}

fn pass_on(bluetooth: &Bluetooth, news: News<'_>) {
    match news {
        News::Ready => bluetooth.say(State::Alone(None)),
        News::Connected(device) => bluetooth.say(State::Connected(device)),
        News::CodesToCompare(code) => {
            if let Some(device) = bluetooth.device() {
                bluetooth.say(State::ComparesCodes(device, code));
            }
        }
        News::Paired => {
            bluetooth.forget_the_session();
            if let Some(device) = bluetooth.device() {
                bluetooth.say(State::Paired(device));
            }
        }
        News::Closed(why) => {
            bluetooth.forget_the_session();
            bluetooth.say(State::Alone(Some(why)));
        }
        News::Lamps(lamps) => bluetooth.lamps.signal(lamps),
        News::Sleeps(is_asleep) => bluetooth.sleeps.signal(is_asleep),
        News::Known(known) => {
            let mut devices = [None; MOST_DEVICES];
            devices.iter_mut().zip(known).for_each(|(to, device)| *to = Some(device));
            bluetooth.devices.signal(devices);
        }
        News::Counted(count) => bluetooth.count.signal(count),
        News::Strength(dbm) => bluetooth.strength.signal(dbm),
        News::BeaconRefused => bluetooth.beacon_refused.signal(()),
        News::CodeWanted | News::Broken(_) | News::Received(_) => {}
    }
}

fn now() -> u64 {
    Instant::now().as_millis()
}

/// The number of the chip, which ST calls UDN. The address that the phone apps look for is made of it.
pub fn chip() -> u32 {
    const NUMBER: *const u32 = 0x1FFF_7580 as _;
    // SAFETY: the factory wrote it, and it is always there to read.
    unsafe { NUMBER.read_volatile() }
}

const _: () = assert!(ROOM <= u16::MAX as usize);
