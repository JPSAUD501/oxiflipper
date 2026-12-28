// SPDX-License-Identifier: GPL-3.0-only

//! How this core and the one that runs ST's Bluetooth talk: a piece of memory that both see, and a mailbox (IPCC) by
//! which each says that there is something for the other. What is said is in `crates/second-core`.
//!
//! The places in the memory, and what each holds, are ST's (AN5289, and `tl.h` and `mbox_def.h`).

use core::{
    cell::UnsafeCell,
    mem::{MaybeUninit, offset_of},
    ptr,
    sync::atomic::{Ordering, fence},
};

use cortex_m::asm;
use embassy_futures::{
    poll_once,
    select::{Either, select},
};
use embassy_stm32::{
    Peri, bind_interrupts,
    ipcc::{self, Ipcc, IpccRxChannel, IpccTxChannel},
    pac::{EXTI, FLASH, RCC},
    peripherals::IPCC,
};
use embassy_sync::{
    blocking_mutex::raw::CriticalSectionRawMutex,
    mutex::{Mutex, MutexGuard},
};
use embassy_time::{Duration, Timer, with_timeout};
use oxiflipper_second_core::{
    Found, Packet, START, Sheet,
    system::{self, System, SystemEvent},
};

use crate::semaphore::{Held, Semaphore};

bind_interrupts!(struct Interrupts {
    IPCC_C1_RX => ipcc::ReceiveInterruptHandler;
    IPCC_C1_TX => ipcc::TransmitInterruptHandler;
});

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
        let bytes = [kind].into_iter().chain(packet.as_bytes().iter().copied());
        for (at, byte) in (LINKS..N * 4).zip(bytes) {
            // SAFETY: it is inside, and the second core does not look before the flag says so.
            unsafe { self.0.get().cast::<u8>().add(at).write_volatile(byte) };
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
}

/// The channel for ST's commands that are not Bluetooth. While somebody has it, the second core does not start over.
pub struct Line {
    /// None while it is not running.
    channel: Option<IpccTxChannel<'static>>,
    is_silent: bool,
    /// It is ST's installer, which has no radio and does not know what the flash is needed for.
    is_the_installer: bool,
    /// It was told that the flash is being erased, and not yet that it is over.
    is_erasing: bool,
}

/// The kind of all that is asked on that channel.
const SYSTEM_COMMAND: u8 = 0x10;

/// The radio keeps some time free for whoever erases the flash, for as long as this is there.
pub struct Erasing<'l>(&'l mut Line);

impl SecondCore {
    pub const fn new() -> Self {
        Self { line: Mutex::new(Line { channel: None, is_silent: false, is_the_installer: false, is_erasing: false }) }
    }

    /// Once whoever has it is done.
    pub async fn line(&self) -> MutexGuard<'_, CriticalSectionRawMutex, Line> {
        let mut line = self.line.lock().await;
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
        let has_a_radio = erasing.0.channel.is_some() && !erasing.0.is_the_installer;
        if has_a_radio {
            erasing.0.is_erasing = true;
            erasing.0.ask(System::Erasing(true)).await?;
        }
        Ok(erasing)
    }

    pub async fn ask(&mut self, command: System) -> Result<(), Fault> {
        let channel = self.channel.as_mut().ok_or(if self.is_silent { Fault::Silent } else { Fault::Off })?;
        let packet = command.packet();
        let asked = async {
            channel.send(|| shared().system_command.write_command(SYSTEM_COMMAND, &packet)).await;
            // The answer is where the command was, and the flag goes down when it is there.
            channel.flush().await;
        };
        if with_timeout(ANSWER_WITHIN, asked).await.is_err() || has_crashed() {
            self.lose();
            return Err(Fault::Silent);
        }
        let [first, second, ..] = shared().system_command.get();
        let [_, answer @ ..] = first.to_le_bytes();
        let mut bytes = [0; 7];
        bytes.iter_mut().zip(answer.into_iter().chain(second.to_le_bytes())).for_each(|(to, from)| *to = from);
        match system::answer(&bytes) {
            Some((number, 0)) if number == packet.number() => Ok(()),
            Some((number, status)) if number == packet.number() => Err(Fault::Refused(status)),
            _ => {
                defmt::error!("the second core answered something else");
                self.lose();
                Err(Fault::Silent)
            }
        }
    }

    fn lose(&mut self) {
        defmt::error!("the second core does not answer");
        (self.channel, self.is_silent) = (None, true);
    }
}

impl Drop for Erasing<'_> {
    /// Says that it is over. The next command waits for the answer, so nobody does here.
    fn drop(&mut self) {
        let Line { channel: Some(channel), is_erasing: is_erasing @ true, .. } = &mut *self.0 else { return };
        let packet = System::Erasing(false).packet();
        let said = poll_once(channel.send(|| shared().system_command.write_command(SYSTEM_COMMAND, &packet)));
        *is_erasing = said.is_pending();
    }
}

/// Whether ST's core stopped by a mistake of its own. It leaves this in the first word, and does nothing any more.
fn has_crashed() -> bool {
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
    mailbox: Peri<'static, IPCC>,
    core: &'static SecondCore,
    channels: Option<Channels>,
}

struct Channels {
    commands: IpccTxChannel<'static>,
    events: IpccRxChannel<'static>,
    system_events: IpccRxChannel<'static>,
    freed: IpccTxChannel<'static>,
    /// What was heard last, until it is on its way back.
    read: Option<&'static Queue>,
}

/// What runs on the second core after it started.
pub struct Started {
    pub found: Found,
    /// ST's installer runs, and not the Bluetooth that may be there too.
    pub is_the_installer: bool,
}

impl Mailbox {
    pub const fn new(mailbox: Peri<'static, IPCC>, core: &'static SecondCore) -> Self {
        Self { mailbox, core, channels: None }
    }

    /// Starts the second core, for the first time or after [`Mailbox::stop`].
    pub async fn start(&mut self) -> Result<Started, Fault> {
        let mut line = self.core.line().await;
        if line.is_silent {
            return Err(Fault::Silent);
        }
        if !has_room() {
            return Err(Fault::NoRoom);
        }
        shared().prepare();
        let mut config = ipcc::Config::default();
        config.c2_boot = false;
        let [(commands, events), (system, system_events), _, (freed, _), ..] =
            Ipcc::new(self.mailbox.reborrow(), Interrupts, config).split();
        let channels = self.channels.insert(Channels { commands, events, system_events, freed, read: None });
        fence(Ordering::SeqCst);
        let_it_run();

        let up = async {
            loop {
                if let Heard::System(SystemEvent::Up { with_the_installer }) = channels.hear().await {
                    return with_the_installer;
                }
            }
        };
        let Ok(is_the_installer) = with_timeout(UP_WITHIN, up).await else {
            line.lose();
            self.channels = None;
            return Err(Fault::Silent);
        };
        if is_the_installer {
            // It wants to keep this one (ST's `shci_tl.h`).
            channels.read = None;
        }
        line.channel = Some(system);
        (line.is_the_installer, line.is_erasing) = (is_the_installer, false);
        Ok(Started { found: Found::read(&shared().about.get()), is_the_installer })
    }

    /// Ends all that the second core does, whatever it is. It forgets everything but the pairings.
    pub async fn stop(&mut self) -> Result<(), Fault> {
        let mut line = self.core.line().await;
        line.ask(System::Restart).await?;
        line.channel = None;
        self.channels = None;
        // Nobody else gets the line meanwhile.
        Timer::after(LEAVE_IT_ALONE).await;
        Ok(())
    }

    /// Starts Bluetooth, with the pairings that somebody left in [`Known::sheet`].
    pub async fn start_bluetooth(&mut self) -> Result<(), Fault> {
        let mut line = self.core.line().await;
        for command in [System::Pairings { address: devices_address() }, System::Start, System::AskForTheFlash] {
            line.ask(command).await?;
        }
        Ok(())
    }

    /// Once the one before was answered.
    pub async fn say(&mut self, packet: &Packet) {
        const COMMAND: u8 = 0x01;
        if let Some(channels) = &mut self.channels {
            channels.commands.send(|| shared().radio_command.write_command(COMMAND, packet)).await;
        }
    }

    /// The next thing that the second core says. What was heard before is gone by then.
    pub async fn hear(&mut self) -> Heard<'_> {
        match &mut self.channels {
            Some(channels) => channels.hear().await,
            None => core::future::pending().await,
        }
    }

    /// Whether it stopped by a mistake of its own, and then nothing else can be asked of it.
    pub async fn is_lost(&mut self) -> bool {
        let is_lost = has_crashed();
        if is_lost {
            self.lose().await;
        }
        is_lost
    }

    /// It owes an answer for too long.
    pub async fn lose(&mut self) {
        self.core.line().await.lose();
        self.channels = None;
    }
}

impl Channels {
    async fn hear(&mut self) -> Heard<'_> {
        if let Some(read) = self.read {
            self.freed.send(|| shared().free.add(read)).await;
            self.read = None;
        }
        // A flag stays up until its queue is empty, so nothing is lost when this is dropped halfway.
        let radio = self.events.receive(|| shared().radio_events.take());
        let system = self.system_events.receive(|| shared().system_events.take());
        let heard = select(radio, system).await;
        let (Either::First(packet) | Either::Second(packet)) = heard;
        let event = shared().event_at(packet);
        // An answer to a command has a place of its own, and is not one that goes back.
        let is_answer = matches!(event, [0x0E | 0x0F, ..]);
        self.read = (!is_answer).then_some(packet);
        match heard {
            Either::First(_) => Heard::Radio(event),
            Either::Second(_) => Heard::System(SystemEvent::read(event)),
        }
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
            if let Some(held) = Semaphore::BluetoothStorage.try_take() {
                return Self(held);
            }
            Timer::after_ticks(1).await;
        }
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
