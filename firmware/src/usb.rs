// SPDX-License-Identifier: GPL-3.0-only

//! The wires of the cable, and what the device can be on them. Each function here is one role, which lasts as long as its
//! job, and what the roles are is in `oxiflipper-usb`. A job that ends or is dropped, wherever it is, takes the device away
//! from the computer. Who gets the wires is up to `platform/cable.rs`.

use core::pin::{Pin, pin};

use embassy_futures::select::{Either, Either3, select, select3};
use embassy_stm32::{
    Peri, bind_interrupts, interrupt,
    interrupt::InterruptExt,
    pac::{self, usb::vals::Stat},
    peripherals::{PA11, PA12, USB},
    usb,
};
use embassy_time::{Instant, Timer};
use oxiflipper_hid::{DiskIdentity, UsbIdentity};
use oxiflipper_usb::{Cards, Desk, Device, DiskNumber, GAP, Gone, Guest, LAST_WORDS, OwnRoom, Room, Shape, Users};

use crate::{
    held::Held,
    sleep,
    turns::{Rest, Turns, reset},
};

bind_interrupts!(struct Interrupts {
    USB_LP => usb::InterruptHandler<USB>;
});

/// The wires. Only the owner has a turn, and everybody else is one of the [`Users`].
pub type Cable = Turns<Wires>;
type Driver<'d> = usb::Driver<'d, USB>;
pub type Serial<'d> = oxiflipper_usb::Serial<'d, Driver<'d>>;
pub type Reader<'d> = oxiflipper_usb::Reader<'d, Driver<'d>>;
pub type Writer<'d> = oxiflipper_usb::Writer<'d, Driver<'d>>;
pub type Keyboard<'d> = oxiflipper_usb::Keyboard<'d, Driver<'d>>;
pub type SecurityKey<'d> = oxiflipper_usb::SecurityKey<'d, Driver<'d>>;
pub type Disk<'d> = oxiflipper_usb::Disk<'d, Driver<'d>>;
pub type CardReader<'d> = oxiflipper_usb::CardReader<'d, Driver<'d>>;

/// What a role is played with.
pub struct Stage<'s, Role: Copy> {
    pub wires: &'s mut Wires,
    pub users: &'s Users<Role>,
}

pub struct Wires {
    pub port: Peri<'static, USB>,
    pub minus: Peri<'static, PA11>,
    pub plus: Peri<'static, PA12>,
    /// Since when the computer sees nothing.
    pub quiet_since: Instant,
}

impl Rest for Wires {
    fn rest(&mut self) {
        interrupt::USB_LP.disable();
        // With the registers goes the resistor by which the computer knows that something is there.
        reset(&mut self.port);
        interrupt::USB_LP.unpend();
        self.quiet_since = Instant::now();
    }
}

/// One role's use of the wires, which leaves them at rest for another role of the same job.
struct Plugged<'w>(
    &'w mut Wires,
    #[expect(dead_code, reason = "the block needs its clock until this is dropped")] Held,
);

impl<'w> Plugged<'w> {
    async fn new(wires: &'w mut Wires) -> Self {
        let plugged = Self(wires, sleep::stay_awake());
        Timer::at(plugged.0.quiet_since + GAP).await;
        plugged
    }

    fn driver(&mut self) -> Driver<'_> {
        let Wires { port, minus, plus, .. } = &mut *self.0;
        Driver::new(port.reborrow(), plus.reborrow(), minus.reborrow(), Interrupts)
    }
}

impl Drop for Plugged<'_> {
    fn drop(&mut self) {
        self.0.rest();
    }
}

struct Running<'d, 'u, D: oxiflipper_usb::Driver<'d>, Role: Copy> {
    device: Device<'d, D>,
    users: &'u Users<Role>,
}

impl<'d, D: oxiflipper_usb::Driver<'d>, Role: Copy> Drop for Running<'d, '_, D, Role> {
    fn drop(&mut self) {
        interrupt::USB_LP.disable();
        self.device.finish();
        self.users.seen(false);
    }
}

/// Both are in the memory of whoever calls this, or they would be there twice.
async fn during<'d, D: oxiflipper_usb::Driver<'d>, R>(
    running: &mut Running<'d, '_, D, impl Copy>,
    job: Pin<&mut impl Future<Output = R>>,
) -> R {
    let users = running.users;
    let line = running.device.line();
    let look = async {
        loop {
            line.here().await;
            users.seen(true);
            line.gone().await;
            users.seen(false);
        }
    };
    match select3(running.device.run(), look, job).await {
        Either3::First(never) | Either3::Second(never) => never,
        Either3::Third(result) => result,
    }
}

/// The usual role: one serial port for the command line and for agents, with a session for each program that opens it, as
/// [`Serial::serve`] says. The computer goes on seeing the device between two sessions.
///
/// When it is recalled, the session hears of it from its [`Guest`] and is dropped soon after. What it had written still
/// arrives, so it can answer and then start a job that wants the cable.
pub async fn command_line<Role: Copy>(
    Stage { wires, users }: Stage<'_, Role>,
    name: Option<&str>,
    session: impl AsyncFn(&mut Serial<'_>, &Guest<'_, Role>),
) {
    let mut room = Room::default();
    let mut plugged = Plugged::new(wires).await;
    let (device, [mut port]) = Serial::start(plugged.driver(), &mut room, name);
    let sessions = async {
        let session = async |port: &mut Serial<'_>| session(port, &users.guest()).await;
        select(port.serve(session), users.dismissed()).await;
        select(port.writer.settle(), Timer::after(LAST_WORDS)).await;
    };
    during(&mut Running { device, users }, pin!(sessions)).await;
}

/// The command line on the first of two ports, until the role is recalled. It is not there while the device is locked, if
/// the person did not allow it then. The rest is as at [`command_line`].
pub async fn beside<Role: Copy>(
    users: &Users<Role>,
    port: &mut Serial<'_>,
    session: impl AsyncFn(&mut Serial<'_>, &Guest<'_, Role>),
) {
    loop {
        let session = async |port: &mut Serial<'_>| session(port, &users.guest()).await;
        select(port.serve(session), users.dismissed()).await;
        // What is said to it meanwhile is not there any more when it opens.
        let refuse = async {
            let mut packet = [0; _];
            loop {
                if let Err(Gone) = port.reader.read(&mut packet).await {
                    port.signals.here().await;
                }
            }
        };
        if let Either3::First(()) = select3(users.recalled(), users.opened(), refuse).await {
            break;
        }
    }
    select(port.writer.settle(), Timer::after(LAST_WORDS)).await;
}

/// One port, or two, of which the first is the command line. That one has to go when the cable is
/// [closed](Users::closed).
pub async fn serial<const PORTS: usize, R>(
    stage: &mut Stage<'_, impl Copy>,
    name: Option<&str>,
    job: impl for<'d> AsyncFnOnce([Serial<'d>; PORTS]) -> R,
) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(stage.wires).await;
    let (device, ports) = Serial::start(plugged.driver(), &mut room, name);
    during(&mut Running { device, users: stage.users }, pin!(job(ports))).await
}

pub async fn keyboard<R>(
    stage: &mut Stage<'_, impl Copy>,
    identity: &UsbIdentity,
    job: impl for<'d> AsyncFnOnce(Keyboard<'d>) -> R,
) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(stage.wires).await;
    let (device, keyboard) = Keyboard::start(plugged.driver(), &mut room, identity);
    during(&mut Running { device, users: stage.users }, pin!(job(keyboard))).await
}

pub async fn security_key<R>(
    stage: &mut Stage<'_, impl Copy>,
    job: impl for<'d> AsyncFnOnce(SecurityKey<'d>) -> R,
) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(stage.wires).await;
    let (device, key) = SecurityKey::start(plugged.driver(), &mut room);
    during(&mut Running { device, users: stage.users }, pin!(job(key))).await
}

pub async fn disk<R>(
    stage: &mut Stage<'_, impl Copy>,
    identity: &DiskIdentity,
    number: &DiskNumber,
    job: impl for<'d> AsyncFnOnce(Disk<'d>) -> R,
) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(stage.wires).await;
    let (device, disk) = Disk::start(plugged.driver(), &mut room, identity, number);
    during(&mut Running { device, users: stage.users }, pin!(job(disk))).await
}

pub async fn card_reader<R>(
    stage: &mut Stage<'_, impl Copy>,
    identity: &UsbIdentity,
    cards: &Cards,
    job: impl for<'d> AsyncFnOnce(CardReader<'d>) -> R,
) -> R {
    let mut room = Room::default();
    let mut plugged = Plugged::new(stage.wires).await;
    let (device, reader) = CardReader::start(plugged.driver(), &mut room, identity, cards);
    during(&mut Running { device, users: stage.users }, pin!(job(reader))).await
}

/// Whatever an app says. The app is at the desk.
pub async fn own<R>(stage: &mut Stage<'_, impl Copy>, shape: &Shape, desk: &Desk, job: impl Future<Output = R>) -> R {
    let mut room = OwnRoom::default();
    let mut plugged = Plugged::new(stage.wires).await;
    let (device, mut own) = oxiflipper_usb::Own::start(plugged.driver(), &mut room, shape, desk);
    let job = async {
        match select(own.serve(), job).await {
            Either::First(never) => never,
            Either::Second(result) => result,
        }
    };
    during(&mut Running { device, users: stage.users }, pin!(job)).await
}

/// Whether the computer took what was in this endpoint, for one that keeps a single packet.
pub fn is_empty(endpoint: usize) -> bool {
    pac::USB.epr(endpoint).read().stat_tx() != Stat::Valid
}
