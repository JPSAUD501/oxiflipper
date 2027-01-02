// SPDX-License-Identifier: GPL-3.0-only

//! How this core and the one that runs ST's Bluetooth talk: a piece of memory that both see, and a mailbox (IPCC) by
//! which each says that there is something for the other. What is said is in `crates/second-core`.
//!
//! The places in the memory, and what each holds, are ST's (AN5289, and `tl.h` and `mbox_def.h`).

use core::{
    cell::UnsafeCell,
    future::poll_fn,
    mem::{MaybeUninit, offset_of},
    ptr,
    sync::atomic::{AtomicBool, Ordering, fence},
    task::{Context, Poll},
};

use cortex_m::{asm, interrupt::free};
use embassy_stm32::{
    Peri, interrupt,
    interrupt::InterruptExt,
    pac::{EXTI, FLASH, IPCC as FLAGS, RCC},
    peripherals::IPCC,
    rcc,
};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    mutex::{Mutex, MutexGuard},
    waitqueue::AtomicWaker,
};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_second_core::{
    Found, Packet, START, Sheet,
    system::{self, System, SystemEvent},
};

use crate::semaphore::{Held, Semaphore};

/// As long as for a command of Bluetooth. ST waits 33 seconds, for commands that write the flash, and there are none here.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);
/// What upstream gives it to start.
const UP_WITHIN: Duration = Duration::from_secs(1);
/// What upstream waits after it told the second core to start over.
const LEAVE_IT_ALONE: Duration = Duration::from_millis(100);

/// Why the second core cannot do what was asked.
#[derive(Clone, Copy, PartialEq, Eq, Debug, defmt::Format)]
pub enum Fault {
    /// It does not answer, and only turning the whole chip off and on brings it back.
    Silent,
    /// It is not running. A role that changes starts it again.
    Off,
    /// What is installed there keeps so much memory that nothing is left to talk through.
    NoRoom,
    /// ST's number for why not.
    Refused(u8),
}

/// Each channel has a flag for each way. Who has something for the other core puts theirs up, and the other takes it down.
mod flags {
    use super::{AtomicWaker, FLAGS, Ordering, fence, free};

    /// Bluetooth: commands there, and events back.
    pub const RADIO: u32 = 1 << 0;
    /// What is not Bluetooth, in the same way.
    pub const SYSTEM: u32 = 1 << 1;
    /// Packets that were read go back.
    pub const FREED: u32 = 1 << 3;

    const ALL: u32 = 0x3F;
    /// From here on are the bits of what goes there.
    const THERE: u32 = 16;

    /// Who has the [`Mailbox`](super::Mailbox).
    pub static HEARS: AtomicWaker = AtomicWaker::new();
    /// Who has the [`Line`](super::Line).
    pub static ASKS: AtomicWaker = AtomicWaker::new();

    /// The second core did not take yet what it was given.
    pub fn is_up_there(channel: u32) -> bool {
        FLAGS.cpu(0).sr().read().0 & channel != 0
    }

    /// There is something from the second core.
    pub fn is_up_here(channel: u32) -> bool {
        let is_up = FLAGS.cpu(1).sr().read().0 & channel != 0;
        fence(Ordering::SeqCst);
        is_up
    }

    pub fn put_up(channel: u32) {
        fence(Ordering::SeqCst);
        FLAGS.cpu(0).scr().write(|w| w.0 = channel << THERE);
    }

    pub fn take_down(channel: u32) {
        FLAGS.cpu(0).scr().write(|w| w.0 = channel);
    }

    /// Wakes once one of the first is up here, or one of the others is down there.
    pub fn listen(here: u32, there: u32) {
        free(|_| FLAGS.cpu(0).mr().modify(|w| w.0 &= !(here | there << THERE)));
    }

    /// What happened is heard once, and then it is asked for again.
    pub fn hear() {
        let (here, there) = (FLAGS.cpu(1).sr().read().0 & ALL, !FLAGS.cpu(0).sr().read().0 & ALL);
        free(|_| FLAGS.cpu(0).mr().modify(|w| w.0 |= here | there << THERE));
        HEARS.wake();
        ASKS.wake();
    }
}

#[interrupt]
fn IPCC_C1_RX() {
    flags::hear();
}

#[interrupt]
fn IPCC_C1_TX() {
    flags::hear();
}

fn begin_to_listen() {
    // All flags are down after this, and nothing is listened to.
    rcc::enable_and_reset::<IPCC>();
    FLAGS.cpu(0).cr().write(|w| {
        w.set_rxoie(true);
        w.set_txfie(true);
    });
    for each in [interrupt::IPCC_C1_RX, interrupt::IPCC_C1_TX] {
        each.unpend();
        // SAFETY: the handler only touches the flags, each time with the interrupts off.
        unsafe { each.enable() };
    }
}

fn wake_at(cx: &Context<'_>, at: Instant) {
    embassy_time_driver::schedule_wake(at.as_ticks(), cx.waker());
}

/// A place that both cores read and write. What it holds is right whatever its bits are.
#[repr(transparent)]
struct Both<T>(UnsafeCell<T>);

// SAFETY: each access is one read or one write of the whole, and who may write is settled by the flags of the mailbox.
unsafe impl<T: Copy + Send> Sync for Both<T> {}

impl<T: Copy> Both<T> {
    fn get(&self) -> T {
        // SAFETY: it is inside of the shared memory, which is always there.
        unsafe { self.0.get().read_volatile() }
    }

    fn set(&self, value: T) {
        // SAFETY: as above.
        unsafe { self.0.get().write_volatile(value) }
    }

    fn address(&self) -> u32 {
        self.0.get() as u32
    }
}

/// ST's list, which goes round: the first and the last point back to its head. A packet begins with the same two words.
#[repr(C)]
struct Queue {
    next: Both<u32>,
    previous: Both<u32>,
}

/// The number of words that so many bytes take.
const fn words(bytes: usize) -> usize {
    bytes.div_ceil(4)
}

/// The two words of a [`Queue`], before each packet.
const LINKS: usize = 8;
/// Its kind, its number and its length, before what is in it.
const COMMAND: usize = LINKS + 1 + 3 + 255;
const EVENT: usize = LINKS + 1 + 2 + 255;
/// As many packets as upstream has room for.
const PACKETS: usize = 5;

/// The first words tell the second core where all the rest is, so they are where it looks.
#[repr(C)]
struct Shared {
    /// Where the others are: ST's `MB_RefTable_t`.
    places: [Both<u32>; 10],
    /// What the second core is, written by it.
    about: Both<[u32; Found::WORDS]>,
    radio: [Both<u32>; 4],
    system: [Both<u32>; 2],
    memory: [Both<u32>; 7],
    radio_events: Queue,
    system_events: Queue,
    /// Packets that were read, on their way back.
    free: Queue,
    system_command: Both<[u32; words(COMMAND)]>,
    spare_system_event: Both<[u32; words(EVENT)]>,
    radio_command: Both<[u32; words(COMMAND)]>,
    radio_status: Both<[u32; words(LINKS + 1 + 2 + 4)]>,
    spare_radio_event: Both<[u32; words(EVENT)]>,
    /// Nothing goes this way with these stacks, and it has to be there.
    radio_data: Both<[u32; words(LINKS + 5 + 251)]>,
    packets: Both<[u32; PACKETS * words(EVENT)]>,
    /// The devices that the second core knows, after what a file of them begins with. It is the last, so that starting
    /// over does not have to clear it.
    pairings: UnsafeCell<Sheet>,
}

// SAFETY: `pairings` is only touched in `Known`, which has the semaphore for it. The others are above.
unsafe impl Sync for Shared {}

#[unsafe(link_section = ".shared")]
static mut SHARED: MaybeUninit<Shared> = MaybeUninit::uninit();

fn shared() -> &'static Shared {
    // SAFETY: all of it are numbers, right whatever their bits are, and in cells, because the other core writes them.
    unsafe { &*(&raw const SHARED).cast() }
}

impl Shared {
    /// Empty, but for the devices that the second core knows.
    fn prepare(&self) {
        let words = offset_of!(Self, pairings) / 4;
        for word in 0..words {
            // SAFETY: it is inside of this, and the second core is not running.
            unsafe { ptr::from_ref(self).cast_mut().cast::<u32>().add(word).write_volatile(0) };
        }
        for queue in [&self.radio_events, &self.system_events, &self.free] {
            queue.clear();
        }
        let set = |table: &[Both<u32>], values: &[u32]| table.iter().zip(values).for_each(|(at, value)| at.set(*value));
        let first = |table: &[Both<u32>]| table.first().map_or(0, Both::address);
        let packets = size_of_val(&self.packets) as u32;
        set(
            &self.radio,
            &[
                self.radio_command.address(),
                self.radio_status.address(),
                self.radio_events.address(),
                self.radio_data.address(),
            ],
        );
        set(&self.system, &[self.system_command.address(), self.system_events.address()]);
        set(
            &self.memory,
            &[
                self.spare_radio_event.address(),
                self.spare_system_event.address(),
                self.packets.address(),
                packets,
                self.free.address(),
            ],
        );
        set(&self.places, &[self.about.address(), first(&self.radio), 0, first(&self.system), first(&self.memory)]);
    }

    /// The packet or the head of a queue that is there. None when the address is not one of ours, because it comes from the
    /// other core.
    fn queue_at(&self, address: u32) -> Option<&Queue> {
        let start = ptr::from_ref(self) as u32;
        let end = start + offset_of!(Self, pairings) as u32;
        let is_ours = address.is_multiple_of(4) && (start..=end - LINKS as u32).contains(&address);
        // SAFETY: two words that are inside of this.
        is_ours.then(|| unsafe { &*(address as *const Queue) })
    }

    /// An event as `crates/second-core` reads it: without the links and its kind.
    fn event_at(&self, queue: &Queue) -> &[u8] {
        let start = ptr::from_ref(queue) as usize + LINKS + 1;
        let end = ptr::from_ref(self) as usize + offset_of!(Self, pairings);
        // SAFETY: it is not after the end, by the check of `queue_at` and this one.
        let length = if start + 2 > end { 0 } else { 2 + usize::from(unsafe { *((start + 1) as *const u8) }) };
        let length = length.min(end.saturating_sub(start));
        // SAFETY: it is inside of this, and the other core does not write to a packet until it has it back.
        unsafe { core::slice::from_raw_parts(start as *const u8, length) }
    }
}

impl<const N: usize> Both<[u32; N]> {
    /// A command, after its links.
    fn write_command(&self, kind: u8, packet: &Packet) {
        let bytes = [&kind].into_iter().chain(packet.as_bytes());
        for (at, byte) in (LINKS..N * 4).zip(bytes) {
            // SAFETY: it is inside, and the second core does not look before the flag says so.
            unsafe { self.0.get().cast::<u8>().add(at).write_volatile(*byte) };
        }
    }
}

impl Queue {
    fn address(&self) -> u32 {
        self.next.address()
    }

    fn clear(&self) {
        self.next.set(self.address());
        self.previous.set(self.address());
    }

    /// Takes the first out.
    fn take(&self) -> Option<&'static Queue> {
        let first = self.next.get();
        if first == self.address() {
            return None;
        }
        let first = shared().queue_at(first)?;
        let second = first.next.get();
        self.next.set(second);
        shared().queue_at(second)?.previous.set(self.address());
        Some(first)
    }

    fn add(&self, packet: &Queue) {
        let last = self.previous.get();
        packet.next.set(self.address());
        packet.previous.set(last);
        if let Some(last) = shared().queue_at(last) {
            last.next.set(packet.address());
        }
        self.previous.set(packet.address());
    }
}

/// For whatever is not Bluetooth itself: the flash and the keys need the second core too.
pub struct SecondCore {
    line: Mutex<CriticalSectionRawMutex, Line>,
    /// Bluetooth does not answer. Whoever gets the line next hears of that.
    is_lost: AtomicBool,
}

/// The channel for ST's commands that are not Bluetooth. While somebody has it, the second core does not start over.
pub struct Line {
    runs: Runs,
    /// It was told that the flash is being erased, and not yet that it is over.
    is_erasing: bool,
}

/// What is on the second core now.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Runs {
    Nothing,
    Bluetooth,
    /// ST's, which has no radio and does not know what the flash is needed for.
    TheInstaller,
    /// Something that does not answer.
    Silent,
}

/// The radio keeps some time free for whoever erases the flash, for as long as this is there.
pub struct Erasing<'l>(&'l mut Line);

impl SecondCore {
    pub const fn new() -> Self {
        Self { line: Mutex::new(Line { runs: Runs::Nothing, is_erasing: false }), is_lost: AtomicBool::new(false) }
    }

    /// Once whoever has it is done.
    pub async fn line(&self) -> MutexGuard<'_, CriticalSectionRawMutex, Line> {
        let mut line = self.line.lock().await;
        if self.is_lost.load(Ordering::Relaxed) {
            line.runs = Runs::Silent;
        }
        if line.is_erasing {
            // Whoever wanted to erase was dropped before the second core had answered.
            _ = line.ask(System::Erasing(false)).await;
            line.is_erasing = false;
        }
        line
    }
}

impl Line {
    /// Before the first page of the flash is erased.
    pub async fn erasing(&mut self) -> Result<Erasing<'_>, Fault> {
        let erasing = Erasing(self);
        if erasing.0.runs == Runs::Bluetooth {
            erasing.0.is_erasing = true;
            erasing.0.ask(System::Erasing(true)).await?;
        }
        Ok(erasing)
    }

    pub async fn ask(&mut self, command: System) -> Result<(), Fault> {
        let until = Instant::now() + ANSWER_WITHIN;
        let mut said = None;
        poll_fn(|cx| self.poll_answer(cx, command, &mut said, until)).await
    }

    /// Says it once the line is free, and then `said` is its number.
    #[inline(never)]
    fn poll_answer(
        &mut self,
        cx: &Context<'_>,
        command: System,
        said: &mut Option<u16>,
        until: Instant,
    ) -> Poll<Result<(), Fault>> {
        match self.runs {
            Runs::Nothing => return Poll::Ready(Err(Fault::Off)),
            Runs::Silent => return Poll::Ready(Err(Fault::Silent)),
            Runs::Bluetooth | Runs::TheInstaller => {}
        }
        flags::ASKS.register(cx.waker());
        if said.is_none() && !flags::is_up_there(flags::SYSTEM) {
            *said = Some(say_to_the_system(command));
        }
        // The answer is where the command was, and the flag goes down when it is there.
        let is_waiting = said.is_none() || flags::is_up_there(flags::SYSTEM);
        let is_lost = has_crashed() || is_waiting && Instant::now() >= until;
        if is_waiting && !is_lost {
            wake_at(cx, until);
            flags::listen(0, flags::SYSTEM);
            return Poll::Pending;
        }
        let [first, second, ..] = shared().system_command.get();
        let ([_, a, b, c], [d, e, f, g]) = (first.to_le_bytes(), second.to_le_bytes());
        Poll::Ready(match system::answer(&[a, b, c, d, e, f, g]) {
            Some((number, status)) if !is_lost && Some(number) == *said => {
                if status == 0 {
                    Ok(())
                } else {
                    Err(Fault::Refused(status))
                }
            }
            _ => {
                self.lose();
                Err(Fault::Silent)
            }
        })
    }

    fn lose(&mut self) {
        defmt::error!("the second core does not answer");
        self.runs = Runs::Silent;
    }
}

/// Only while the flag is down there. Gives the number of the command.
fn say_to_the_system(command: System) -> u16 {
    const COMMAND: u8 = 0x10;
    let mut packet = Packet::EMPTY;
    command.write(&mut packet);
    shared().system_command.write_command(COMMAND, &packet);
    flags::put_up(flags::SYSTEM);
    packet.number()
}

impl Drop for Erasing<'_> {
    /// Says that it is over. The next command waits for the answer, so nobody does here.
    fn drop(&mut self) {
        let line = &mut *self.0;
        if line.is_erasing && line.runs == Runs::Bluetooth && !flags::is_up_there(flags::SYSTEM) {
            say_to_the_system(System::Erasing(false));
            line.is_erasing = false;
        }
    }
}

/// Whether ST's core stopped by a mistake of its own. It leaves this in the first word, and does nothing any more.
pub fn has_crashed() -> bool {
    const MARK: u32 = 0x1170_FD0F;
    shared().places.first().is_some_and(|first| first.get() == MARK)
}

/// What the second core says.
pub enum Heard<'h> {
    /// For [`Host::heard`](oxiflipper_second_core::Host::heard).
    Radio(&'h [u8]),
    System(SystemEvent),
}

/// The channels that Bluetooth has for itself, and the right to start the second core.
pub struct Mailbox {
    #[expect(dead_code, reason = "who has it has the flags")]
    mailbox: Peri<'static, IPCC>,
    core: &'static SecondCore,
    /// Nothing is said or heard while it is not running.
    is_on: bool,
    /// What was heard last, until it is on its way back.
    read: Option<&'static Queue>,
}

impl Mailbox {
    pub const fn new(mailbox: Peri<'static, IPCC>, core: &'static SecondCore) -> Self {
        Self { mailbox, core, is_on: false, read: None }
    }

    /// Starts the second core, for the first time or after [`Mailbox::stop`]. It says whether ST's installer runs, and not
    /// the Bluetooth that may be there too.
    pub async fn start(&mut self) -> Result<bool, Fault> {
        let mut line = self.core.line().await;
        if line.runs == Runs::Silent {
            return Err(Fault::Silent);
        }
        if !has_room() {
            return Err(Fault::NoRoom);
        }
        shared().prepare();
        begin_to_listen();
        (self.is_on, self.read) = (true, None);
        fence(Ordering::SeqCst);
        let_it_run();

        let until = Instant::now() + UP_WITHIN;
        let Some(is_the_installer) = poll_fn(|cx| self.poll_up(cx, until)).await else {
            line.lose();
            self.is_on = false;
            return Err(Fault::Silent);
        };
        if is_the_installer {
            // It wants to keep this one (ST's `shci_tl.h`).
            self.read = None;
        }
        line.runs = if is_the_installer { Runs::TheInstaller } else { Runs::Bluetooth };
        line.is_erasing = false;
        Ok(is_the_installer)
    }

    /// Whether it is ST's installer that came up. None when nothing did.
    fn poll_up(&mut self, cx: &Context<'_>, until: Instant) -> Poll<Option<bool>> {
        while let Poll::Ready(heard) = self.poll_hear(cx) {
            if let Heard::System(SystemEvent::Up { with_the_installer }) = heard {
                return Poll::Ready(Some(with_the_installer));
            }
        }
        wake_at(cx, until);
        if Instant::now() < until { Poll::Pending } else { Poll::Ready(None) }
    }

    /// What is there, after it started.
    pub fn found() -> Found {
        Found::read(&shared().about.get())
    }

    /// Ends all that the second core does, whatever it is. It forgets everything but the pairings.
    pub fn stop(&mut self) -> impl Future<Output = Result<(), Fault>> {
        self.tell([System::Restart; 3])
    }

    /// Starts Bluetooth, with the pairings that somebody left in [`Known::sheet`].
    pub fn start_bluetooth(&mut self) -> impl Future<Output = Result<(), Fault>> {
        self.tell([System::Pairings { address: devices_address() }, System::Start, System::AskForTheFlash])
    }

    /// One after another, up to the one after which it is off.
    async fn tell(&mut self, commands: [System; 3]) -> Result<(), Fault> {
        let mut line = self.core.line().await;
        for command in commands {
            line.ask(command).await?;
            if let System::Restart = command {
                line.runs = Runs::Nothing;
                self.is_on = false;
                // Nobody else gets the line meanwhile.
                Timer::after(LEAVE_IT_ALONE).await;
                break;
            }
        }
        Ok(())
    }

    /// Whether the second core took the command from before. [`Mailbox::poll_hear`] wakes once it did.
    pub fn can_say(&self) -> bool {
        self.is_on && !flags::is_up_there(flags::RADIO)
    }

    /// Once [`Mailbox::can_say`] says so, and the one before was answered.
    pub fn say(&mut self, packet: &Packet) {
        const COMMAND: u8 = 0x01;
        shared().radio_command.write_command(COMMAND, packet);
        flags::put_up(flags::RADIO);
    }

    /// The next thing that the second core says. What was heard before is gone by then.
    #[inline(never)]
    pub fn poll_hear(&mut self, cx: &Context<'_>) -> Poll<Heard<'_>> {
        flags::HEARS.register(cx.waker());
        if !self.is_on {
            return Poll::Pending;
        }
        if self.read.is_some() && !flags::is_up_there(flags::FREED) {
            self.read.take().inspect(|read| shared().free.add(read));
            flags::put_up(flags::FREED);
        }
        // A flag stays up until its queue is empty.
        let queues = [(flags::RADIO, &shared().radio_events), (flags::SYSTEM, &shared().system_events)];
        for (channel, queue) in queues.into_iter().filter(|_| self.read.is_none()) {
            while flags::is_up_here(channel) {
                let Some(packet) = queue.take() else {
                    flags::take_down(channel);
                    continue;
                };
                let event = shared().event_at(packet);
                // An answer to a command has a place of its own, and is not one that goes back.
                let is_answer = matches!(event, [0x0E | 0x0F, ..]);
                self.read = (!is_answer).then_some(packet);
                let is_of_the_radio = channel == flags::RADIO;
                return Poll::Ready(match is_of_the_radio {
                    true => Heard::Radio(event),
                    false => Heard::System(SystemEvent::read(event)),
                });
            }
        }
        let back = if self.read.is_some() { flags::FREED } else { 0 };
        let said = if self.can_say() { 0 } else { flags::RADIO };
        flags::listen(if back == 0 { flags::RADIO | flags::SYSTEM } else { 0 }, back | said);
        Poll::Pending
    }

    /// It owes an answer for too long, or it has crashed.
    pub fn lose(&mut self) {
        defmt::error!("the second core does not answer");
        self.core.is_lost.store(true, Ordering::Relaxed);
        self.is_on = false;
    }
}

/// Whether what is installed leaves us the memory that we talk through. The chip stops us when we touch what it does not.
fn has_room() -> bool {
    // Where the second core looks for the first words. The factory leaves it at the start of this memory.
    let is_at_the_start = FLASH.ipccbr().read().ipccdba() == 0;
    is_at_the_start && leaves((&raw const SHARED).addr() as u32 + size_of::<Shared>() as u32)
}

/// Whether the memory that both see is ours up to this address, from where its half starts. What is installed on the second
/// core says that, and it only changes when something else is installed, which starts the device again.
pub fn leaves(end: u32) -> bool {
    const FIRST: u32 = 0x2003_0000;
    const SECOND: u32 = 0x2003_8000;
    const KILOBYTE: u32 = 1024;
    /// The most that a radio stack leaves of the second half. Some versions say 13 and take two of them (**Read** in
    /// upstream's `furi_hal_memory.c`).
    const MOST: u8 = 11;
    let secure = FLASH.srrvr().read();
    let (start, is_all_ours, ours) = if end <= SECOND {
        (FIRST, secure.brsd(), secure.sbrsa())
    } else {
        let said = secure.snbrsa();
        (SECOND, secure.nbrsd(), if said > MOST { said - 2 } else { said })
    };
    is_all_ours || end <= start + u32::from(ours) * KILOBYTE
}

/// It looks at a switch when the chip was off, and waits for an event when it was told to start over. So it gets both.
fn let_it_run() {
    /// The line of that event.
    const LINE: usize = 41 - 32;
    // What it takes for pairing. Upstream turns these on for it, and ST does not say if it does so by itself.
    RCC.ahb1enr().modify(|w| w.set_crcen(true));
    RCC.ahb3enr().modify(|w| {
        w.set_aes2en(true);
        w.set_pkaen(true);
    });
    EXTI.rtsr(1).modify(|w| w.set_line(LINE, true));
    EXTI.cpu(1).emr(1).modify(|w| w.set_line(LINE, true));
    asm::sev();
    asm::wfe();
    embassy_stm32::pac::PWR.cr4().modify(|w| w.set_c2boot(true));
}

/// The devices that the second core knows, as only it can read them. The second core waits while somebody has this.
pub struct Known(#[expect(dead_code, reason = "it is given back when this is dropped")] Held);

impl Known {
    pub async fn take() -> Self {
        loop {
            match Self::try_take() {
                Some(known) => return known,
                None => Timer::after_ticks(1).await,
            }
        }
    }

    pub fn try_take() -> Option<Self> {
        Semaphore::BluetoothStorage.try_take().map(Self)
    }

    /// The open book. The second core reads it when Bluetooth starts, and only then. None when what is installed leaves us
    /// no room.
    pub fn sheet(&mut self) -> Option<&mut Sheet> {
        // SAFETY: it is ours. The semaphore keeps the other core out, and there is one of this at a time.
        has_room().then(|| unsafe { &mut *shared().pairings.get() })
    }
}

/// Where the second core has the devices.
fn devices_address() -> u32 {
    shared().pairings.get() as u32 + START as u32
}

const _: () = assert!((offset_of!(Shared, pairings) + START).is_multiple_of(4), "the second core reads words there");
