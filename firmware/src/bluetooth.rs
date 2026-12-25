// SPDX-License-Identifier: GPL-3.0-only

//! Bluetooth, for whoever needs it: who the device is to others, the bytes that a phone and it exchange, and what a
//! person has to see and to answer. What to say to the second core, and when, is in `crates/second-core`. This carries it
//! there and back.
//!
//! Nothing is in the air until somebody gives it a role. To change to a role with other pairings:
//!
//! ```text
//! bluetooth.rest().await;                          // nobody hears the device any more
//! Known::take().await.load(pairings.devices);
//! bluetooth.order(Order::Be(role, pairings.keys)).await;
//! ```

use embassy_futures::select::{Either, Either4, select, select4};
use embassy_stm32::{Peri, peripherals::IPCC};
use embassy_sync::{
    blocking_mutex::{Mutex, raw::CriticalSectionRawMutex as Raw},
    channel::Channel,
    pipe::Pipe,
    signal::Signal,
    watch::{Receiver, Watch},
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_bluetooth::{Beacon, Pairings, RootKeys, serial};
use oxiflipper_hid::{Lamps, Report};
use oxiflipper_second_core::{
    Code, Device, Found, Host, Kind, News, Refusal, Role, Test, Unfit, Why, system::SystemEvent,
};

use crate::{
    random::Random,
    second_core::{self, Heard, Known, Mailbox, SecondCore},
};

/// How many bytes of the phone wait here until they are read, as upstream has it. It is the room of [`Role::Phone`].
pub const ROOM: usize = 1024;
/// How many may look at the [`State`] at once.
const LOOKERS: usize = 4;
/// How many devices one answer can hold.
const MOST_DEVICES: usize = 32;
/// How often to see if the second core still runs, as upstream does.
const LOOK_EVERY: Duration = Duration::from_secs(5);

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
    /// Nothing is installed on the second core.
    NoStack,
    /// Its installer runs, and not the Bluetooth that is there too. See `System::LeaveTheInstaller`.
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

pub enum Order {
    /// Ends the role that there is, and starts this one. The pairings stay the ones that are loaded.
    Be(Role, RootKeys),
    /// Ends the role.
    Rest,
    /// Whether both devices show the same code.
    Answer(bool),
    /// Ends the link, also when the person gave up while a code was shown.
    Disconnect,
    /// The level, and what `battery::state` says.
    Battery(u8, u8),
    /// It stays from one role to the next.
    Beacon(Option<Beacon>),
    /// Only with a stack that has them, while the device is [`Role::Alone`].
    Test(Option<Test>),
    /// Asks for [`Bluetooth::devices`].
    List,
    Forget(Device),
}

pub type Devices = [Option<Device>; MOST_DEVICES];

pub struct Bluetooth {
    orders: Channel<Raw, Order, 2>,
    state: Watch<Raw, State, LOOKERS>,
    found: Mutex<Raw, Option<Found>>,
    from_phone: Pipe<Raw, ROOM>,
    was_read: Signal<Raw, ()>,
    to_phone: Pipe<Raw, { serial::LONGEST as usize }>,
    /// What is pressed on the keyboard, in order.
    pub reports: Channel<Raw, Report, 8>,
    pub lamps: Signal<Raw, Lamps>,
    /// The computer went to sleep, or woke up.
    pub sleeps: Signal<Raw, bool>,
    /// The pairings are other ones, and this many bytes of them count. The time to keep them.
    pub pairings: Signal<Raw, usize>,
    pub devices: Signal<Raw, Devices>,
    /// What a test found.
    pub count: Signal<Raw, u32>,
    pub strength: Signal<Raw, i16>,
}

impl Bluetooth {
    pub const fn new() -> Self {
        Self {
            orders: Channel::new(),
            state: Watch::new_with(State::Starting),
            found: Mutex::new(None),
            from_phone: Pipe::new(),
            was_read: Signal::new(),
            to_phone: Pipe::new(),
            reports: Channel::new(),
            lamps: Signal::new(),
            sleeps: Signal::new(),
            pairings: Signal::new(),
            devices: Signal::new(),
            count: Signal::new(),
            strength: Signal::new(),
        }
    }

    pub async fn order(&self, order: Order) {
        self.orders.send(order).await;
    }

    /// Ends the role, until nobody hears anything of the device. False when there is no Bluetooth.
    pub async fn rest(&self) -> bool {
        let Some(mut state) = self.state() else { return false };
        // It is said once more after the order, because one from before it may still be on its way.
        state.try_get();
        self.order(Order::Rest).await;
        matches!(state.changed_and(|state| matches!(state, State::Resting | State::Broken(_))).await, State::Resting)
    }

    /// None when too many look already.
    pub fn state(&self) -> Option<Receiver<'_, Raw, State, LOOKERS>> {
        self.state.receiver()
    }

    /// What is on the second core. None until it started.
    pub fn found(&self) -> Option<Found> {
        self.found.lock(|found| *found)
    }

    /// Bytes from the phone, as soon as there are some. What was not read when the session ends is gone.
    pub async fn read(&self, bytes: &mut [u8]) -> usize {
        let length = self.from_phone.read(bytes).await;
        if self.from_phone.is_empty() {
            self.was_read.signal(());
        }
        length
    }

    /// Bytes to the phone, as many as there is room for, and it says how many. They leave while there is a session, and
    /// those that did not when it ends are gone.
    pub async fn write(&self, bytes: &[u8]) -> usize {
        self.to_phone.write(bytes).await
    }

    fn say(&self, state: State) {
        self.state.sender().send(state);
    }

    fn device(&self) -> Option<Device> {
        match self.state.try_get()? {
            State::Connected(device)
            | State::ShowsCode(device, _)
            | State::ComparesCodes(device, _)
            | State::Paired(device) => Some(device),
            State::Starting | State::Resting | State::Alone(_) | State::Broken(_) => None,
        }
    }

    fn forget_the_session(&self) {
        self.from_phone.clear();
        self.to_phone.clear();
        self.reports.clear();
        self.was_read.reset();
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
    Known::take().await.load(&[]);
    let fault = Driver { mailbox: Mailbox::new(mailbox, core), random, bluetooth, beacon: None }.go_on().await;
    defmt::error!("there is no Bluetooth: {}", fault);
    bluetooth.forget_the_session();
    // Nobody waits for an order that cannot be carried out.
    loop {
        bluetooth.say(State::Broken(fault));
        bluetooth.orders.receive().await;
    }
}

struct Driver {
    mailbox: Mailbox,
    random: &'static Random,
    bluetooth: &'static Bluetooth,
    /// The one that somebody wants, for the roles to come too.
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
            match self.bluetooth.orders.receive().await {
                Order::Be(role, keys) => return (role, keys),
                Order::Beacon(beacon) => self.beacon = beacon,
                // Said again, for who asks when it rests already.
                Order::Rest => self.bluetooth.say(State::Resting),
                Order::Answer(_)
                | Order::Disconnect
                | Order::Battery(..)
                | Order::Test(_)
                | Order::List
                | Order::Forget(_) => {}
            }
        }
    }

    /// Until the role ends. Gives the next one, when somebody already asked for it.
    async fn serve(&mut self, host: &mut Host) -> Result<Option<(Role, RootKeys)>, Fault> {
        let mut next = None;
        let mut message = [0; serial::LONGEST as usize];
        let mut look_at = Instant::now() + LOOK_EVERY;
        loop {
            while let Some(packet) = host.next(now()) {
                self.mailbox.say(&packet).await;
            }
            if let Some(Refusal { command, status }) = host.take_refusal() {
                defmt::warn!("the second core refused {=u16:#x}: {=u8:#x}", command, status);
            }
            if host.is_stopped() {
                self.bluetooth.forget_the_session();
                return Ok(next);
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
                match room.and_then(|room| message.get_mut(..room)) {
                    Some(message) => Either::First(bluetooth.to_phone.read(message).await),
                    None if can_report => Either::Second(bluetooth.reports.receive().await),
                    None => core::future::pending().await,
                }
            };
            let others = select4(bluetooth.orders.receive(), bluetooth.was_read.wait(), to_send, Timer::at(wake));
            match select(self.mailbox.hear(), others).await {
                Either::First(Heard::System(event)) => tell(bluetooth, event),
                Either::First(Heard::Radio(packet)) => {
                    if let Some(news) = host.heard(packet, now()) {
                        if news == News::CodeWanted {
                            let code = self.random.code().await;
                            host.show(code);
                            if let Some(device) = bluetooth.device() {
                                bluetooth.say(State::ShowsCode(device, code));
                            }
                        } else if let News::Broken(refusal) = news {
                            return Err(Fault::Refused(refusal));
                        } else {
                            pass_on(bluetooth, news);
                        }
                    }
                }
                Either::Second(Either4::First(order)) => match order {
                    Order::Be(role, keys) => {
                        next = Some((role, keys));
                        host.stop(now());
                    }
                    Order::Rest => {
                        next = None;
                        host.stop(now());
                    }
                    Order::Answer(is_the_same) => host.answer(is_the_same),
                    Order::Disconnect => host.disconnect(),
                    Order::Battery(level, state) => host.battery(level, state),
                    Order::Beacon(beacon) => {
                        self.beacon = beacon;
                        host.beacon(beacon);
                    }
                    Order::Test(test) => {
                        if host.test(test).is_err() {
                            defmt::warn!("this stack or this role has no tests");
                        }
                    }
                    Order::List => host.list(),
                    Order::Forget(device) => host.forget(device),
                },
                Either::Second(Either4::Second(())) => host.emptied(),
                Either::Second(Either4::Third(Either::First(length))) => {
                    host.send(message.get(..length).unwrap_or(&[]));
                }
                Either::Second(Either4::Third(Either::Second(report))) => {
                    host.report(report);
                }
                Either::Second(Either4::Fourth(())) => {}
            }
        }
    }
}

fn tell(bluetooth: &Bluetooth, event: SystemEvent) {
    match event {
        SystemEvent::PairingsChanged { address, length } => {
            // A change in the middle does not make the ones after it disappear.
            let before = bluetooth.pairings.try_take().unwrap_or(0);
            bluetooth.pairings.signal(Mailbox::known_up_to(address, length).max(before));
        }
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
        News::Received(bytes) => {
            // There is as much room as the phone was told.
            if bluetooth.from_phone.try_write_all(bytes).is_err() {
                defmt::error!("the phone was told more room than there is");
            }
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
        News::CodeWanted | News::Broken(_) => {}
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

const _: () = assert!(Pairings::MOST_DEVICE_BYTES.is_multiple_of(4) && ROOM <= u16::MAX as usize);
