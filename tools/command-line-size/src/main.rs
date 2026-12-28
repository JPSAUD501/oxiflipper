// SPDX-License-Identifier: GPL-3.0-only

//! Calls the command line and the old messages as the firmware will, so that the linker keeps all of it. It is only
//! measured, and never runs. Without a feature it has what they stand on, the files and the link, so the difference is
//! what each of them adds. When the firmware has both, the firmware is what to measure, and this can go.
//!
//! ```sh
//! export RUSTFLAGS="-C link-arg=--entry=_start -C target-cpu=cortex-m4"
//! cargo build --locked --release --manifest-path tools/command-line-size/Cargo.toml \
//!     --target-dir target/command-line-size --target thumbv7em-none-eabihf --features shell,messages    # or card,messages
//! size -A target/command-line-size/thumbv7em-none-eabihf/release/command-line-size    # .text and .rodata
//! nm target/command-line-size/thumbv7em-none-eabihf/release/command-line-size | grep BYTES    # and read it there
//! ```

#![no_std]
#![no_main]

#[macro_use]
mod doors;

use core::{
    cell::{RefCell, RefMut},
    future::Future,
    hint::black_box,
    mem::MaybeUninit,
    ops::ControlFlow,
    panic::PanicInfo,
    pin::pin,
    task::{Context, Waker},
};

#[cfg(feature = "shell")]
use oxiflipper_console::{Greeting, Shell, Trust, Work};
use oxiflipper_design::Text;
#[cfg(feature = "messages")]
use oxiflipper_device::Messages;
#[cfg(feature = "shell")]
use oxiflipper_device::{
    AboutCommands, DeviceCommands, FileCommands, apps::AppCommands, scripts::ScriptCommands, secrets::SecretCommands,
    updates::UpdateCommands,
};
use oxiflipper_device::{
    Card, Device, End, Facts, Light, LogLevel, Memory, Moment, NotOpen, Power, PowerDebug, Rail, Setting, Still, Task,
    Unpacked,
};
#[cfg(all(feature = "shell", not(feature = "card")))]
use oxiflipper_device::{
    bluetooth::BluetoothCommands, buzzer::BuzzerCommands, contacts::ContactCommands, infrared::InfraredCommands,
    nfc::NfcCommands, pins::PinCommands, rfid::RfidCommands, subghz::SubGhzCommands,
};
#[cfg(feature = "messages")]
use oxiflipper_link::Asked;
use oxiflipper_link::{Area, Areas, Link, MOST_PAIRINGS, Manners, Order, Room};
#[cfg(feature = "card")]
use oxiflipper_operations::{Caller, Calls};
use oxiflipper_protocol::{
    gui::{InputKey, InputType},
    oxi::ActorWay,
};
use oxiflipper_storage::{Block, Blocks, Entry, Fault, Format, Place, Storage, sd};

/// It answers with whatever is there. The compiler does not know what.
struct Chip;

/// One task has it, as in the firmware.
#[cfg(feature = "card")]
struct Shared<T>(T);
// SAFETY: this program has one task and no interrupt.
#[cfg(feature = "card")]
unsafe impl<T> Sync for Shared<T> {}

fn some<T: Copy>(value: T) -> T {
    black_box(value)
}

impl Blocks for Chip {
    async fn start(&mut self) -> Result<(), Fault> {
        some(Ok(()))
    }

    fn count(&self) -> u32 {
        some(1)
    }

    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        black_box((first, into));
        some(Ok(()))
    }

    async fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        black_box((first, from));
        some(Ok(()))
    }

    async fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        black_box((first, count));
        some(Ok(()))
    }
}

#[derive(Clone, Copy)]
struct Files<'a>(&'a RefCell<Storage<Chip>>);

impl Card for Files<'_> {
    type Blocks = Chip;
    type Guard<'a>
        = RefMut<'a, Storage<Chip>>
    where
        Self: 'a;
    type Format = Format;

    async fn storage(&mut self) -> Result<Self::Guard<'_>, oxiflipper_storage::Error> {
        self.0.try_borrow_mut().map_err(|_| oxiflipper_storage::Error::InUse)
    }

    fn changed(&mut self) {
        some(());
    }

    fn changed_at(&self) -> u32 {
        some(1)
    }

    async fn identity(&mut self) -> Option<sd::Identity> {
        some(None)
    }

    fn device_name(&self) -> Option<Text<8>> {
        Some(Text::of(some("name")))
    }

    async fn start_format(&mut self) -> Result<Format, oxiflipper_storage::Error> {
        self.storage().await?.start_format("Flipper SD", some(1)).await
    }

    async fn go_on_formatting(&mut self, format: &mut Format) -> Result<bool, oxiflipper_storage::Error> {
        Ok(self.storage().await?.go_on_formatting(format).await?.1.is_some())
    }

    calls! {
        async fn unpack(&mut self, archive: &str, folder: &str) -> Result<(), NotOpen>;
        async fn go_on_unpacking(&mut self, name: &mut [u8]) -> Unpacked;
        async fn stop_unpacking(&mut self);
    }
}

/// What the device says of itself is in memory, wherever the firmware keeps it.
struct Known {
    facts: Facts<'static>,
    power: Power,
    debug: PowerDebug,
    memory: Memory,
    task: Task<'static>,
}

static KNOWN: MaybeUninit<Known> = MaybeUninit::uninit();

impl Device for Chip {
    fn facts(&self) -> Facts<'_> {
        known().facts.clone()
    }

    async fn power(&mut self) -> Power {
        known().power
    }

    async fn power_debug(&mut self) -> PowerDebug {
        known().debug
    }

    async fn set_rail(&mut self, rail: Rail, is_on: bool) {
        some((rail, is_on));
    }

    fn uptime(&self) -> u64 {
        some(1)
    }

    fn clock(&self) -> Moment {
        some(Moment { year: 2026, month: 1, day: 1, weekday: 1, hour: 1, minute: 1, second: 1 })
    }

    fn set_clock(&mut self, now: Moment) {
        some(now);
    }

    fn set(&mut self, setting: Setting) {
        some(setting);
    }

    fn end(&mut self, end: End) -> bool {
        some(end);
        some(true)
    }

    fn light(&mut self, light: Light, level: u8) {
        some((light, level));
    }

    async fn vibrate(&mut self, is_on: bool) -> Result<(), Still> {
        some(is_on);
        some(Ok(()))
    }

    fn alert(&mut self) {
        some(());
    }

    fn press(&mut self, key: InputKey, r#type: InputType) {
        some((key, r#type));
    }

    fn letter(&mut self, letter: u8) {
        some(letter);
    }

    fn unlock(&mut self) {
        some(());
    }

    fn follow_keys(&mut self, follows: bool) {
        some(follows);
    }

    fn next_key(&mut self) -> Option<(InputKey, InputType)> {
        some(None)
    }

    fn follow_log(&mut self, level: Option<LogLevel>) {
        some(level);
    }

    fn read_log(&mut self, into: &mut [u8]) -> usize {
        black_box(into);
        some(0)
    }

    fn memory(&self) -> Memory {
        known().memory
    }

    fn free_block(&self, number: usize) -> Option<(u32, u32)> {
        some(number);
        some(None)
    }

    fn look_at_tasks(&mut self) -> (usize, u16) {
        some((1, 1))
    }

    fn task(&self, number: usize) -> Option<Task<'_>> {
        some(number);
        Some(known().task)
    }
}

fn known() -> &'static Known {
    // SAFETY: this program is only measured, so nobody reads it.
    unsafe { black_box(&KNOWN).assume_init_ref() }
}

/// The files as an area uses them, so that what the storage takes counts for it and not for who comes here.
async fn use_files(files: Files<'_>) -> Result<(), oxiflipper_storage::Error> {
    let mut storage = files.0.borrow_mut();
    storage.mount().await?;
    storage.format("", 1, &mut |part| _ = black_box(part)).await?;
    black_box(storage.stat("a").await?);
    black_box(storage.space().await?);
    black_box(storage.label().await?);
    let mut save = storage.save("a").await?;
    save.write(black_box(&[0; 16])).await?;
    save.finish().await?;
    let mut file = storage.create("b").await?;
    storage.write(&mut file, 0, black_box(&[0; 16])).await?;
    let mut file = storage.open("b").await?;
    storage.read(&mut file, 0, black_box(&mut [0; 16])).await?;
    storage.make_folder("c").await?;
    storage.rename("b", "c").await?;
    storage.replace("b", "c").await?;
    storage.delete("c").await?;
    let each = &mut |entry: Entry<'_>| {
        black_box(entry);
        some(ControlFlow::Continue(()))
    };
    black_box(storage.list("c", some(Place::START), each).await?);
    Ok(())
}

async fn work(files: Files<'_>) {
    let areas = Areas::NONE
        .with(Area::Device)
        .with(Area::Clock)
        .with(Area::Alert)
        .with(Area::Power)
        .with(Area::FactoryReset)
        .with(Area::Storage)
        .with(Area::Keys)
        .with(Area::Lock);
    let mut room = Room::<2>::new();
    let shared = RefCell::new(Link::new(&mut room, areas, [None; MOST_PAIRINGS], some(1)));
    #[cfg(feature = "messages")]
    let mut messages = Messages::<2>::new();
    #[cfg(feature = "shell")]
    let (mut shell, mut commands) = (Shell::new(), commands(files));
    #[cfg(feature = "shell")]
    shell.open(some(Greeting { drawing: "", firmware: "" }), some(Trust::Asks), some(0));
    let mut packet = [0; 64];
    loop {
        _ = black_box(use_files(files).await);
        #[cfg(feature = "shell")]
        {
            shell.feed(black_box(&packet));
            if shell.work(&mut commands, some(1)).await == Work::OpenSession {
                shell.refuse_session(some("no"));
            }
            shell.take(black_box(&mut packet));
            shell.set_app(some(true));
            shell.decide(some(Trust::Yes));
            some(shell.acts());
            shell.stop(some(1));
            shell.left(black_box(&mut packet));
            shell.session_ended();
            shell.close(&mut commands, some(1), &mut || _ = some(1)).await;
        }
        let mut link = shared.borrow_mut();
        let Some(id) = link.open(some(ActorWay::Usb), some(Manners { asks: false, works_locked: false })) else {
            return;
        };
        link.feed(id, black_box(&packet));
        while let Some(order) = link.next(some(1)) {
            match order {
                #[cfg(feature = "messages")]
                Order::Do { ticket, asked: Asked::Old(asked), has_more, .. } => {
                    some(Messages::<2>::takes(&asked));
                    link.keep(ticket, has_more);
                }
                Order::Close(id) => link.close(id),
                other => _ = black_box(other),
            }
        }
        drop(link);
        #[cfg(feature = "messages")]
        some(messages.work(&shared, &mut Chip, &mut { files }).await);
        shared.borrow_mut().take(id, black_box(&mut packet));
    }
}

/// The commands that have a part of their own on the card, as the program has them.
#[cfg(all(feature = "shell", not(feature = "card")))]
type OnCard = (
    BuzzerCommands<Chip>,
    (
        ((PinCommands<Chip, Chip>, ContactCommands<Chip>), (RfidCommands<Chip>, InfraredCommands<Chip>)),
        (BluetoothCommands<Chip>, (SubGhzCommands<Chip>, NfcCommands<Chip>)),
    ),
);
#[cfg(all(feature = "shell", not(feature = "card")))]
const fn on_card() -> OnCard {
    (
        BuzzerCommands::new(Chip),
        (
            (
                (PinCommands::new(Chip, Chip), ContactCommands::new(Chip)),
                (RfidCommands::new(Chip), InfraredCommands::new(Chip)),
            ),
            (BluetoothCommands::new(Chip), (SubGhzCommands::new(Chip), NfcCommands::new(Chip))),
        ),
    )
}

#[cfg(feature = "card")]
type OnCard = Caller<'static>;
#[cfg(feature = "card")]
fn on_card() -> OnCard {
    static CALLS: Shared<Calls> = Shared(Calls::new());
    // The one who brings them is another task of the firmware, and does it with what the parts of the screens have too.
    Caller::new(&CALLS.0)
}

/// What a session has all the time. On top of it comes the largest of the `WAIT_BYTES`, what the driver of the card needs
/// while it waits, which is not here, and the link.
#[cfg(feature = "shell")]
#[unsafe(no_mangle)]
static SHELL_BYTES: usize = size_of::<(Shell<Commands<'static>>, Commands<'static>)>();
#[cfg(feature = "shell")]
type Commands<'f> = (
    ((FileCommands<Files<'f>>, DeviceCommands<Chip>), (AboutCommands<Chip, Files<'f>>, ScriptCommands<Chip>)),
    ((AppCommands<Chip>, UpdateCommands<Chip>), (SecretCommands<Chip>, OnCard)),
);

#[cfg(feature = "shell")]
fn commands(files: Files<'_>) -> Commands<'_> {
    (
        (
            (FileCommands::new(files), DeviceCommands::new(Chip)),
            (AboutCommands::new(Chip, files), ScriptCommands::new(Chip)),
        ),
        ((AppCommands::new(Chip), UpdateCommands::new(Chip)), (SecretCommands::new(Chip), on_card())),
    )
}
#[cfg(feature = "messages")]
#[unsafe(no_mangle)]
static MESSAGES_BYTES: usize = size_of::<Messages<2>>();

/// The future of the last thing that a shell does, which has the one of any command in it.
#[cfg(feature = "shell")]
#[unsafe(no_mangle)]
static SHELL_WAIT_BYTES: usize = size_of_result(&|(shell, commands, acts): (
    &'static mut Shell<_>,
    &'static mut Commands<'static>,
    &'static mut _,
)| { shell.close(commands, 0, acts) });
#[cfg(feature = "messages")]
#[unsafe(no_mangle)]
static WORK_WAIT_BYTES: usize =
    size_of_result(&|(link, to): (&'static RefCell<Link<'static, 2>>, &'static mut Session)| {
        to.messages.work(link, &mut to.device, &mut to.files)
    });
/// What the messages are called with.
#[cfg(feature = "messages")]
struct Session {
    messages: Messages<2>,
    device: Chip,
    files: Files<'static>,
}

#[cfg(any(feature = "shell", feature = "messages"))]
const fn size_of_result<A, F>(_: &(impl Fn(A) -> F + Copy)) -> usize {
    size_of::<F>()
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    #[cfg(feature = "shell")]
    black_box((&SHELL_BYTES, &SHELL_WAIT_BYTES));
    #[cfg(feature = "messages")]
    black_box((&MESSAGES_BYTES, &WORK_WAIT_BYTES));
    let storage = RefCell::new(Storage::new(Chip));
    let mut work = pin!(work(Files(&storage)));
    while work.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending() {}
    loop {}
}
