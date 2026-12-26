// SPDX-License-Identifier: GPL-3.0-only

//! Every role on the cable, for scripts/usb-test/run.py, which plays the computer in the emulator. The command line sends
//! back what it gets. A packet of one letter asks for another role, or ends the session.

#![no_std]
#![no_main]

use core::array;

use cortex_m::asm;
use defmt_rtt as _;
use embassy_executor::InterruptExecutor;
use embassy_futures::{join::join, select::select};
use embassy_stm32::{
    interrupt,
    interrupt::{InterruptExt, Priority},
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Instant, Timer};
use oxiflipper_hid::{Key, Keyboard as Keys, Name, Report, UsbIdentity};
use oxiflipper_usb::{AsyncBlockDevice, Gone, READER, SmartCard, Unsent};
use panic_probe as _;

#[path = "../src/clock.rs"]
#[expect(dead_code, reason = "it has no date to put back")]
mod clock;
#[path = "../src/held.rs"]
#[expect(dead_code, reason = "nobody asks who holds it here")]
mod held;
#[path = "../src/semaphore.rs"]
#[expect(dead_code, reason = "nobody asks who has it here")]
mod semaphore;
/// This one never sleeps deeply.
mod sleep {
    use crate::held::{Count, Held};

    static AWAKE: Count = Count::new();

    pub fn stay_awake() -> Held {
        AWAKE.hold()
    }
}
#[path = "../src/time.rs"]
mod time;
#[path = "../src/turns.rs"]
#[expect(dead_code, reason = "the other drivers use the rest")]
mod turns;
#[path = "../src/usb.rs"]
mod usb;

use usb::{Cable, CardReader, Disk, Keyboard, Reader, SecurityKey, Serial, Wires, Writer};

const NAME: Option<&str> = Some("usbmom-1");
/// In beats of the core, 60 ms. The computer in the emulator asks something every 54.
const STILL: u32 = 64_000 * 60;
const BLOCK: usize = 512;
const BLOCKS: usize = 48;

static EXECUTOR: InterruptExecutor = InterruptExecutor::new();
static WISH: Signal<CriticalSectionRawMutex, Wish> = Signal::new();
static TAKEN_OUT: Signal<CriticalSectionRawMutex, ()> = Signal::new();

#[derive(Clone, Copy)]
enum Wish {
    Named,
    Role(Role),
    /// Every role again and again, each dropped wherever it is.
    Drops,
    Lock,
}

#[derive(Clone, Copy)]
enum Role {
    TwoPorts,
    Keyboard,
    SecurityKey,
    Disk,
    CardReader,
}

impl Wish {
    fn read(packet: &[u8]) -> Option<Self> {
        Some(match packet {
            b"2" => Self::Role(Role::TwoPorts),
            b"k" => Self::Role(Role::Keyboard),
            b"n" => Self::Named,
            b"s" => Self::Role(Role::SecurityKey),
            b"d" => Self::Role(Role::Disk),
            b"c" => Self::Role(Role::CardReader),
            b"x" => Self::Drops,
            b"l" => Self::Lock,
            _ => return None,
        })
    }
}

#[interrupt]
fn LCD() {
    // SAFETY: only this interrupt calls it, and it is masked until `start`.
    unsafe { EXECUTOR.on_interrupt() }
}

#[cortex_m_rt::entry]
fn main() -> ! {
    let (peripherals, _) = clock::start();
    time::start(peripherals.LPTIM1, |_| {});
    let wires =
        Wires { port: peripherals.USB, minus: peripherals.PA11, plus: peripherals.PA12, quiet_since: Instant::now() };
    let cable: &Cable = defmt::unwrap!(cortex_m::singleton!(: Cable = Cable::new(wires)));
    let image = defmt::unwrap!(cortex_m::singleton!(: Image = Image([0; _])));

    interrupt::USB_LP.set_priority(Priority::P8);
    interrupt::LCD.set_priority(Priority::P15);
    let tasks = EXECUTOR.start(interrupt::LCD);
    tasks.spawn(defmt::unwrap!(command_line(cable)));
    tasks.spawn(defmt::unwrap!(jobs(cable, image)));
    loop {
        asm::wfi();
    }
}

#[embassy_executor::task]
async fn command_line(cable: &'static Cable) {
    let session = async |port: &mut Serial<'_>| {
        let _: Result<(), Gone> = echo(port).await;
    };
    usb::command_line(cable, NAME, session).await
}

async fn echo(port: &mut Serial<'_>) -> Result<(), Gone> {
    let mut packet = [0; 64];
    loop {
        let length = port.reader.read(&mut packet).await?;
        let packet = &packet[..length];
        if packet == b"q" {
            return Ok(());
        }
        if let Some(wish) = Wish::read(packet) {
            // The role may change at once.
            port.writer.write(b"yes").await?;
            WISH.signal(wish);
        } else {
            port.writer.write(packet).await?;
        }
    }
}

#[embassy_executor::task]
async fn jobs(cable: &'static Cable, image: &'static mut Image) {
    loop {
        match WISH.wait().await {
            Wish::Named => {
                let (manufacturer, name) = (Name::new("Made By"), Name::new("A Keyboard"));
                let identity = UsbIdentity { vendor: 0x1234, product: 0x5678, manufacturer, name };
                usb::keyboard(&mut *cable.borrow().await, &identity, type_until_caps_lock).await;
            }
            Wish::Role(role) => play(role, &mut *cable.borrow().await, image).await,
            Wish::Drops => drop_them(&mut *cable.borrow().await, image).await,
            Wish::Lock => {
                cable.close(true);
                Timer::after_secs(3).await;
                cable.close(false);
            }
        }
    }
}

async fn play(role: Role, wires: &mut Wires, image: &mut Image) {
    match role {
        Role::TwoPorts => usb::serial(wires, NAME, cross).await,
        Role::Keyboard => usb::keyboard(wires, &UsbIdentity::default(), type_until_caps_lock).await,
        Role::SecurityKey => usb::security_key(wires, answer).await,
        Role::Disk => {
            let serve = async |mut disk: Disk<'_>| {
                defmt::info!("the disk ended: {}", defmt::Debug2Format(&disk.serve(image, &mut [0; 4 * BLOCK]).await));
            };
            usb::disk(wires, NAME, "small", serve).await;
        }
        Role::CardReader => usb::card_reader(wires, &READER, be_a_card).await,
    }
}

/// Each lasts a little longer than the one before. At its end the tasks stand still, so that the computer asks
/// something that nobody takes any more.
async fn drop_them(wires: &mut Wires, image: &mut Image) {
    for (round, role) in [Role::TwoPorts, Role::Keyboard, Role::SecurityKey, Role::Disk].into_iter().cycle().enumerate()
    {
        if round == 40 {
            return;
        }
        let end = Duration::from_millis(400) + Duration::from_micros(37_300) * round as u32;
        let wait = async {
            Timer::after(end).await;
            asm::delay(STILL);
        };
        select(play(role, wires, image), wait).await;
    }
}

/// What comes in at one port goes out at the other, until the first is closed.
async fn cross(ports: [Serial<'_>; 2]) {
    let [mut one, mut other] = ports;
    let visit = one.signals.opened().await;
    let moves = join(pass(&mut one.reader, &mut other.writer), pass(&mut other.reader, &mut one.writer));
    select(moves, visit.closed()).await;
}

async fn pass(from: &mut Reader<'_>, to: &mut Writer<'_>) -> Result<(), Gone> {
    let mut packet = [0; 64];
    loop {
        let length = from.read(&mut packet).await?;
        to.write(&packet[..length]).await?;
    }
}

/// An A whenever the lamps change.
async fn type_until_caps_lock(mut keyboard: Keyboard<'_>) {
    keyboard.line().here().await;
    let mut lamps = keyboard.lamps();
    while !lamps.caps_lock {
        lamps = keyboard.lamps_other_than(lamps).await;
        let _: Result<(), Unsent> = press_and_release(&mut keyboard).await;
    }
}

async fn press_and_release(keyboard: &mut Keyboard<'_>) -> Result<(), Unsent> {
    let mut keys = Keys::default();
    keys.keys.press(Key::A);
    keyboard.send(Report::Keyboard(keys)).await?;
    keyboard.send(Report::Keyboard(Keys::default())).await?;
    keyboard.settle().await
}

/// Sends every packet back with its bytes turned round. One that starts with a 0 is the last.
async fn answer(mut key: SecurityKey<'_>) {
    key.line().here().await;
    while let Ok(question) = key.read().await {
        let answer = array::from_fn(|at| !question[at]);
        if key.write(&answer).await.is_err() || question[0] == 0 {
            break;
        }
    }
    let _: Result<(), Gone> = key.settle().await;
}

/// Turns each command round. After one that starts with a 0 it is taken out, and the reader goes a little later.
struct Card;

impl SmartCard for Card {
    async fn turn_on(&mut self, room: &mut [u8]) -> usize {
        room[..2].copy_from_slice(&[0x3B, 0]);
        2
    }

    async fn answer(&mut self, command: &[u8], room: &mut [u8]) -> usize {
        for (to, from) in room.iter_mut().zip(command) {
            *to = !from;
        }
        room[command.len()..][..2].copy_from_slice(&[0x90, 0]);
        if command[0] == 0 {
            TAKEN_OUT.signal(());
        }
        command.len() + 2
    }
}

async fn be_a_card(mut reader: CardReader<'_>) {
    let slot = reader.slot();
    slot.insert();
    let end = async {
        TAKEN_OUT.wait().await;
        slot.remove();
        Timer::after_secs(1).await;
    };
    select(reader.serve(&mut Card), end).await;
}

struct Image([u8; BLOCK * BLOCKS]);

impl AsyncBlockDevice for Image {
    type Error = ();

    fn block_size(&self) -> u32 {
        BLOCK as u32
    }

    fn block_count(&self) -> u32 {
        BLOCKS as u32
    }

    async fn read_blocks(&mut self, first: u32, room: &mut [u8]) -> Result<(), ()> {
        let from = first as usize * BLOCK;
        room.copy_from_slice(self.0.get(from..from + room.len()).ok_or(())?);
        Ok(())
    }

    async fn write_blocks(&mut self, first: u32, data: &[u8]) -> Result<(), ()> {
        let from = first as usize * BLOCK;
        self.0.get_mut(from..from + data.len()).ok_or(())?.copy_from_slice(data);
        Ok(())
    }

    async fn flush(&mut self) -> Result<(), ()> {
        Ok(())
    }
}
