// SPDX-License-Identifier: GPL-3.0-only

//! One session of a program, from its first byte to its end, as the firmware drives it. It is only measured, and never
//! runs. What is counted is what comes from the crates of the region: see `count.py`.

#![no_std]
#![no_main]

#[macro_use]
mod doors;
mod screens;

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

use doors::anything;
use oxiflipper_design::{Text, Turn};
use oxiflipper_device::{
    Card, Device, End, Facts, Light, LogLevel, Memory, Messages, Moment, NotOpen, Power, PowerDebug, Rail, Setting,
    Still, Task, Unpacked,
};
use oxiflipper_link::{Area, Areas, Link, Manners, PICTURE, Room, SessionId, Ticket, Token};
use oxiflipper_ports::Links;
use oxiflipper_programs::{Known as Peers, Programs, Ringer, Taken, Typist, World, mirror};
use oxiflipper_protocol::{
    gui::{InputKey, InputType},
    oxi::{ActorWay, StatusResult},
    pb::HeardMainContent,
};
use oxiflipper_storage::{Block, Blocks, Entry, Fault, Format, Place, Stamp, Storage, sd};
use oxiflipper_ui::{Shell, Told};
use screens::Screens;

/// It answers with whatever is there. The compiler does not know what.
struct Chip;


fn some<T: Copy>(value: T) -> T {
    black_box(value)
}

impl Blocks for Chip {
    fn start(&mut self) -> Result<(), Fault> {
        some(Ok(()))
    }

    fn count(&self) -> u32 {
        some(1)
    }

    fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        black_box((first, into));
        some(Ok(()))
    }

    fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        black_box((first, from));
        some(Ok(()))
    }

    fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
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


impl World for Chip {
    fn status(&self) -> StatusResult<'_> {
        anything()
    }
    fn token(&mut self) -> Option<Token> {
        anything()
    }
    fn now(&self) -> Stamp {
        anything()
    }
    fn links(&self) -> &dyn Links {
        anything()
    }
    fn old(&mut self, _: Ticket, asked: &HeardMainContent<'_>, _: bool) -> Taken {
        if Messages::<2>::takes(asked) { Taken::Kept } else { Taken::Not }
    }
    fn abandon(&mut self, _: Ticket) {}
    fn release(&mut self, key: InputKey) {
        some(key);
    }
    fn picture(&self, give: &mut dyn FnMut(&[u8; PICTURE], Turn)) {
        give(anything(), anything());
    }
    fn reset(&mut self) {
        some(());
    }
    fn close(&mut self, session: SessionId) {
        some(session);
    }
    fn ringer(&mut self) -> &mut Ringer {
        anything()
    }
    fn typist(&self) -> Typist {
        anything()
    }
    fn allow_typist(&mut self, is_allowed: bool) {
        some(is_allowed);
    }
    fn stop_typist(&mut self) {
        some(());
    }
    fn lock_typist(&mut self, is_locked: bool) {
        some(is_locked);
    }
}

async fn work(files: Files<'_>, shell: &mut Shell<Screens>, room: &mut Room<2>, kept: &[u8]) {
    let mut peers = Peers::read(some(Some(kept)));
    let shared = RefCell::new(Link::new(room, Areas::ALL.without(Area::Lock), peers.pairings(), some(1)));
    let mut messages = Messages::<2>::new();
    let mut programs = Programs::<Screens>::new();
    let mut packet = [0; 64];
    let now: u64 = some(1);
    loop {
        _ = black_box(use_files(files).await);
        {
            let link = &mut *shared.borrow_mut();
            let Some(id) = link.open(some(ActorWay::Usb), Manners { asks: true, works_locked: false }) else { return };
            some(link.feed(id, black_box(&packet)));
            some(programs.turn(now, link, shell, &mut Chip));
            mirror(link, &Chip, some((1, 2)));
            some(programs.back(now, link, shell, &mut Chip));
            some(programs.order(now, link, shell).is_some());
            some(programs.number_beside());
            programs.tell(some(1), anything::<Told<()>>(), now, link, shell);
            programs.drawn(link, shell);
            if peers.follow(link, anything()) {
                black_box(peers.write());
            }
            some(peers.changes());
            black_box(peers.peer(some(1)));
            black_box(peers.at_the_cable(anything()));
            some(peers.forget(link, some(Some(1))));
            some(link.take(id, black_box(&mut packet)));
            link.ask_again(some(ActorWay::Usb));
            black_box(link.acting());
            some(link.wakes_at());
            some(link.wants_picture());
            link.card_changed(some(true));
            black_box(link.program(id));
            some(link.stop(now));
            some(link.has_job(some("a")));
            let last = link.history(0).filter(|entry| entry.who.program.as_str() == some("a")).last();
            if let Some(entry) = last {
                black_box(entry);
                some(link.goes_on(entry));
            }
            link.close(id);
        }
        some(messages.work(&shared, &mut Chip, &mut { files }).await.goes_on);
    }
}

#[panic_handler]
fn panic(_: &PanicInfo) -> ! {
    loop {}
}

// SAFETY: this program has no other function with that name, and nothing calls this one.
#[unsafe(no_mangle)]
extern "C" fn _start() -> ! {
    let storage = RefCell::new(Storage::new(Chip));
    let shell: &mut Shell<Screens> = anything();
    let room: &mut Room<2> = anything();
    let mut work = pin!(work(Files(&storage), shell, room, anything()));
    while work.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending() {}
    loop {}
}
