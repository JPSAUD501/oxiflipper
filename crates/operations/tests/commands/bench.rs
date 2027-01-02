// SPDX-License-Identifier: GPL-3.0-only

//! A device with a cable: the command line, the shell of the screens and who has the drivers, each a task of its own as in
//! the firmware. The hardware is a pretend one.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::poll_fn,
    pin::pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use oxiflipper_app::Runners;
use oxiflipper_area_infrared::Light;
use oxiflipper_area_nfc::{self as nfc};
use oxiflipper_catalog::System;
use oxiflipper_console::{self as console, Greeting, Trust};
use oxiflipper_design::{Key, Turn};
use oxiflipper_modules::Needed;
use oxiflipper_operations::{
    Absent, BuzzerDrivers, Caller, Calls, CardDesk, CardWork, ContactsDrivers, Family, Host, InfraredDrivers,
    InfraredLight, NfcDrivers, NfcFileDrivers, PinsDrivers, RfidDrivers, SubGhzDrivers, UnpackDrivers, Unpacking,
    UpdateDrivers, Wanted, serve_bluetooth, serve_buzzer, serve_contacts, serve_copies, serve_device, serve_files,
    serve_infrared, serve_infrared_files, serve_infrared_universal, serve_nfc, serve_nfc_files, serve_nfc_pages,
    serve_pins, serve_rfid, serve_rfid_acts, serve_rfid_raw, serve_rfid_writes, serve_subghz, serve_subghz_chat,
    serve_subghz_files, serve_subghz_keys, serve_subghz_sends, serve_unpacking, serve_updates,
};
use oxiflipper_packages::{Own, Ports};
use oxiflipper_ports::{self as ports, Clock, Desk, Slot, WakerSlot, serve};
use oxiflipper_pretend::{Device, Heap, Served, Tasks};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Storage;
use oxiflipper_subghz::Engine;
use oxiflipper_ui::{Ending, Language, Settings, Shell, Told};
use oxiflipper_update::Workspace;

use crate::{
    bluetooth::Tester,
    card::Image,
    fake::{Fake, Files},
    subghz::{KEYS, NoKeys},
    updates::Offer,
};

pub struct Room {
    pub device: Device,
    /// What the commands about the device and its files have.
    own: Fake,
    files: Files,
    /// How often commands came.
    pub brought: Cell<usize>,
    pub calls: Calls,
    pub tester: Tester,
    pub offer: Offer,
    pub unpacking: Unpacking,
    /// The code that takes archives apart is on the card.
    pub has_unpacking: Cell<bool>,
    /// The jobs of the screens, which are none here.
    pub runners: Runners<(), (), 1, 1>,
    pub shell: RefCell<Shell<System<Heap>>>,
    desks: [Desk; 3],
    light: Cell<Light>,
    typed: RefCell<VecDeque<u8>>,
    is_in: Cell<bool>,
    news: WakerSlot,
    printed: RefCell<Vec<u8>>,
    is_mounted: Cell<bool>,
}

pub struct Bench {
    pub room: &'static Room,
    tasks: Tasks<'static>,
    read: usize,
}

impl Bench {
    pub fn new() -> Self {
        let settings = Settings::new(Language::English, Turn::Landscape);
        let room: &'static Room = Box::leak(Box::new(Room {
            device: Device::new(),
            own: Fake::default(),
            files: Files::new(Image::load(FAT32)),
            brought: Cell::new(0),
            calls: Calls::new(),
            tester: Tester::default(),
            offer: Offer::default(),
            unpacking: Unpacking::new(),
            has_unpacking: Cell::new(true),
            runners: Runners::new(),
            shell: RefCell::new(Shell::of_scene(System::default(), settings)),
            desks: [const { Desk::new() }; 3],
            light: Cell::default(),
            typed: RefCell::default(),
            is_in: Cell::new(true),
            news: WakerSlot::new(),
            printed: RefCell::default(),
            is_mounted: Cell::new(false),
        }));
        let mut tasks = Tasks::new();
        let served = Rc::new(Served::new(async move {
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(async || storage.borrow_mut(), &room.desks.each_ref(), Box::leak(Box::default()), &room.device.clock)
                .await
        }));
        let stack = served.clone();
        tasks.add(async move { stack.task().await });
        let stack = served.clone();
        tasks.add(async move { bring(room, &stack).await });
        tasks.add(async move {
            let mut hands = [(); HANDS].map(|()| room.device.header.pins.another());
            room.calls.turns.keep_pins(&mut hands, &room.device.header.power, &room.device.clock).await
        });
        tasks.add(async move {
            let take_apart = async || {
                if !room.has_unpacking.get() {
                    return Absent::NoFile;
                }
                let (unpacking, card) = (&room.unpacking, &room.desks[2]);
                serve_unpacking(UnpackDrivers { unpacking, card, space: &mut Box::new(Workspace::new()) }, &*served)
                    .await
            };
            room.unpacking.keep(take_apart).await
        });
        tasks.add(screens(room));
        tasks.add(cable(room));
        let mut bench = Self { room, tasks, read: 0 };
        bench.put("keep.txt", b"not a remote");
        bench.put("subghz/assets/keeloq_mfcodes", KEYS.as_bytes());
        bench.wait(200);
        bench.says();
        bench
    }

    /// A computer puts a file on the card.
    pub fn put(&mut self, path: &str, bytes: &[u8]) {
        let room = self.room;
        room.device.card.put(path, bytes);
        room.is_mounted.set(false);
        self.tasks.add(async move {
            room.is_mounted.set(Slot::new(&room.desks[1]).mount().await.is_ok());
        });
        self.tasks.settle();
        assert!(room.is_mounted.get());
    }

    pub fn wait(&mut self, milliseconds: u64) {
        self.tasks.run_for(&self.room.device.clock, milliseconds);
    }

    pub fn send(&mut self, bytes: &[u8]) {
        self.room.typed.borrow_mut().extend(bytes);
        self.room.news.wake();
        self.wait(1);
    }

    /// What came since the last time.
    pub fn says(&mut self) -> String {
        let printed = self.room.printed.borrow();
        let new = String::from_utf8(printed[self.read..].to_vec()).expect("text");
        self.read = printed.len();
        new
    }

    /// Whether this is in what came since the last time.
    pub fn has_said(&self, text: &str) -> bool {
        String::from_utf8_lossy(&self.room.printed.borrow()[self.read..]).contains(text)
    }

    /// The answer to a line within a second, without its echo.
    pub fn ask(&mut self, line: &str) -> String {
        self.send(format!("{line}\r").as_bytes());
        self.wait(1_000);
        let seen = self.says();
        seen.strip_prefix(&format!("{line}\r\n")).unwrap_or_else(|| panic!("{seen:?}")).into()
    }

    /// Waits for what a program asked for.
    pub fn wait_for<T>(&mut self, work: impl Future<Output = T>) -> T {
        let mut work = pin!(work);
        for _ in 0..1_000 {
            if let Poll::Ready(value) = work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                return value;
            }
            self.wait(1);
        }
        panic!("it never comes");
    }

    pub fn pull_the_cable(&mut self) {
        self.room.is_in.set(false);
        self.room.news.wake();
        self.wait(1);
    }

    pub fn press(&mut self, key: Key) {
        let now = self.room.device.clock.time() as u32;
        self.room.shell.borrow_mut().down(key, now);
        self.wait(20);
        self.room.shell.borrow_mut().up(key, now + 20);
        self.wait(20);
    }

    /// The name of the screen that is on.
    pub fn screen(&self) -> String {
        self.room.shell.borrow_mut().look(0).name().to_owned()
    }

    /// Whether the person sees that a program acts, by the dashes on the left edge.
    pub fn is_marked(&self) -> bool {
        let picture = self.room.shell.borrow().draw();
        let edge: Vec<_> = (0..64).map(|y| picture.is_dark(0, y)).collect();
        edge.windows(2).filter(|two| two[0] != two[1]).count() > 4
    }

    /// Whether something sends or sounds, or may do it at any time.
    pub fn is_sending(&self) -> bool {
        let device = &self.room.device;
        device.emitter.is_sending()
            || device.coil.is_loading()
            || device.contacts.is_key()
            || device.radio.emitter.is_sending()
            || device.radio.hears_packets()
            || device.speaker.is_sounding()
            || self.room.tester.is_testing()
            || device.near.is_acting()
            || device.near.is_field_on()
    }

    /// How many signals went out.
    pub fn plays(&self) -> usize {
        self.room.device.emitter.plays().len()
    }
}

/// As a computer wrote it.
const FAT32: &[u8] = include_bytes!("../../../storage/tests/files/cards/fat32.card");
/// How many pins there can be at once.
const HANDS: usize = 3;

/// The task that has the drivers, and gives them to the commands that somebody wants.
async fn bring(room: &Room, stack: &Served<'_>) {
    let Room { calls, device, desks, .. } = room;
    let (card, clock, random) = (&desks[0], &device.clock, &device.random);
    let mut codes = Engine::default();
    calls
        .keep(async |Wanted { family, needs, begins }| -> Absent {
            room.brought.set(room.brought.get() + 1);
            match family {
                Family::Files => serve_files(calls, room.files.clone()).await,
                Family::Device => serve_device(calls, room.own.clone(), room.files.clone()).await,
                Family::Infrared | Family::InfraredUniversal | Family::InfraredFiles => {
                    let (mut ear, mut emitter) = (device.ear.clone(), device.emitter.clone());
                    let oxiflipper_pretend::Header { mut pins, mut power, .. } = device.header.clone();
                    let light =
                        InfraredLight { ear: &mut ear, emitter: &mut emitter, light: &room.light, power: &mut power };
                    let drivers = InfraredDrivers { card, light: Some(light), pins: &mut pins, clock };
                    let drivers = begins.map(|_| drivers);
                    match family {
                        Family::InfraredUniversal => serve_infrared_universal(calls, drivers).await,
                        Family::InfraredFiles => serve_infrared_files(calls, drivers).await,
                        _ => serve_infrared(calls, drivers).await,
                    }
                }
                Family::Ibutton => {
                    let (contact, mut power) = (device.contacts.clone(), device.header.power.clone());
                    let drivers = ContactsDrivers { card, contact, power: &mut power, clock };
                    serve_contacts(calls, begins.map(|_| drivers)).await
                }
                Family::Subghz
                | Family::SubghzSends
                | Family::SubghzFiles
                | Family::SubghzChat
                | Family::SubghzKeys => {
                    let mut radio = device.radio.clone();
                    let drivers = SubGhzDrivers {
                        card,
                        radio: needs.map(|_| &mut radio as _),
                        cipher: &mut NoKeys,
                        codes: &mut codes,
                        random,
                        clock,
                        name: "Lontra",
                    };
                    let drivers = begins.map(|_| drivers);
                    match family {
                        Family::SubghzSends => serve_subghz_sends(calls, drivers).await,
                        Family::SubghzFiles => serve_subghz_files(calls, drivers).await,
                        Family::SubghzChat => serve_subghz_chat(calls, drivers).await,
                        Family::SubghzKeys => serve_subghz_keys(calls, drivers).await,
                        _ => serve_subghz(calls, drivers).await,
                    }
                }
                Family::Pins => {
                    let drivers = PinsDrivers { wires: &mut device.header.wires.clone(), clock };
                    serve_pins(calls, begins.map(|_| drivers)).await
                }
                Family::Buzzer => {
                    let drivers = BuzzerDrivers { speaker: &mut device.speaker.clone(), clock };
                    serve_buzzer(calls, begins.map(|_| drivers)).await
                }
                Family::NfcFiles => {
                    // The firmware brings a part for each of them, and each time the commands as they came from the card.
                    let mut desk = CardDesk::default();
                    loop {
                        serve_nfc_files(calls, NfcFileDrivers { card, clock, desk: &mut desk }).await;
                        let Some(part) = desk.wants() else { return Absent::Unread };
                        let does = async |one: CardWork<'_>| {
                            let (files, near) = (ports::Files::new(card), &mut device.near.clone());
                            let ports = nfc::Ports { files, near, clock, ticks: clock.ticks(), random };
                            let tell = one.found.tell();
                            Ok::<_, Absent>(part.perform(one.work, one.permit, ports, one.held, one.stop, &tell).await)
                        };
                        if let Err(absent) = desk.work(calls, clock, does).await {
                            return absent;
                        }
                    }
                }
                Family::Nfc | Family::NfcPages => {
                    let near = device.near.clone();
                    let drivers = NfcDrivers { card, near, random, clock, ticks: clock.ticks() };
                    let drivers = begins.map(|_| drivers);
                    match family {
                        Family::NfcPages => serve_nfc_pages(calls, drivers).await,
                        _ => serve_nfc(calls, drivers).await,
                    }
                }
                Family::Rfid | Family::RfidWrites | Family::RfidActs | Family::RfidRaw => {
                    let drivers = RfidDrivers { card, coil: &mut device.coil.clone(), random, clock };
                    let drivers = begins.map(|_| drivers);
                    match family {
                        Family::RfidWrites => serve_rfid_writes(calls, drivers).await,
                        Family::RfidActs => serve_rfid_acts(calls, drivers).await,
                        Family::RfidRaw => serve_rfid_raw(calls, drivers).await,
                        _ => serve_rfid(calls, drivers).await,
                    }
                }
                Family::Bluetooth => serve_bluetooth(calls, room.tester.clone()).await,
                Family::Updates | Family::Copies => {
                    let mut space = Box::new(Workspace::new());
                    let Device { battery, machine, store, .. } = device;
                    let own = Own { store, chosen: store };
                    let device = Ports { card, clock, battery, machine, needed: Needed::NOTHING, own };
                    let drivers = UpdateDrivers { device, offers: &room.offer, space: &mut space };
                    let drivers = begins.map(|_| drivers);
                    match family {
                        Family::Copies => serve_copies(calls, drivers, stack).await,
                        _ => serve_updates(calls, drivers, stack).await,
                    }
                }
            }
        })
        .await
}

async fn screens(room: &Room) {
    let host = Host::new(&room.calls.turns, &room.runners);
    let mut has_power = false;
    loop {
        let now = room.device.clock.time();
        {
            let mut shell = room.shell.borrow_mut();
            shell.tick(now as u32);
            host.look(&mut shell);
            turn_the_power(room, &mut shell, &mut has_power);
        }
        poll_fn(|cx| {
            if host.poll_called(cx).is_ready() { Poll::Ready(()) } else { room.device.clock.poll_until(cx, now + 10) }
        })
        .await;
    }
}

/// Nobody does the jobs of the screens here, but the 5 V go on and off as the shell wants them.
fn turn_the_power(room: &Room, shell: &mut Shell<System<Heap>>, is_on: &mut bool) {
    let power: &mut dyn oxiflipper_ports::Power = &mut room.device.header.power.clone();
    if let Some(order) = shell.order_beside(|_, _| Some(1)) {
        let mut cx = Context::from_waker(Waker::noop());
        *is_on = power.poll_on(&mut cx) == Poll::Ready(Ok(()));
        if !*is_on {
            shell.tell(order.number, Told::Over(Ending::Failed(ProblemCode::Failed)));
        }
    } else if *is_on && !shell.wants(1) {
        *is_on = false;
        power.turn_off();
        shell.tell(1, Told::Over(Ending::Stopped));
    }
}

async fn cable(room: &'static Room) {
    let mut commands = Caller::new(&room.calls);
    let mut shell = console::Shell::new(&const { Caller::LIST.with_ours() }, Box::leak(Box::new([0; _])));
    shell.open(Greeting { drawing: "", firmware: "" }, Trust::Yes, room.device.clock.time());
    loop {
        let now = room.device.clock.time();
        if !room.is_in.get() {
            let clock: &dyn Clock = &room.device.clock;
            while let Some(at) = shell.close(&mut commands, room.device.clock.time(), &mut || {}).await {
                clock.until(at).await;
            }
            return;
        }
        let first: Vec<u8> = room.typed.borrow().iter().copied().collect();
        let taken = shell.feed(&first);
        room.typed.borrow_mut().drain(..taken);
        let work = {
            let mut work = pin!(shell.work(&mut commands, now));
            let mut back = pin!(poll_fn(|cx| room.calls.turns.poll_back(cx)));
            poll_fn(|cx| {
                room.news.register(cx.waker());
                if !room.is_in.get() || back.as_mut().poll(cx).is_ready() {
                    return Poll::Ready(None);
                }
                work.as_mut().poll(cx).map(Some)
            })
            .await
        };
        let mut packet = [0; 64];
        while let count @ 1.. = shell.take(&mut packet) {
            room.printed.borrow_mut().extend(&packet[..count]);
        }
        let until = match work {
            None if room.is_in.get() => {
                shell.stop(now);
                continue;
            }
            None | Some(console::Work::Again) => continue,
            Some(console::Work::Wait(until)) => until,
            Some(_) => panic!("nobody asks here"),
        };
        let mut back = pin!(poll_fn(|cx| room.calls.turns.poll_back(cx)));
        let is_back = poll_fn(|cx| {
            room.news.register(cx.waker());
            if back.as_mut().poll(cx).is_ready() {
                return Poll::Ready(true);
            }
            if !room.typed.borrow().is_empty() || !room.is_in.get() {
                return Poll::Ready(false);
            }
            until.map_or(Poll::Pending, |until| room.device.clock.poll_until(cx, until)).map(|()| false)
        })
        .await;
        if is_back {
            shell.stop(room.device.clock.time());
        }
    }
}
