// SPDX-License-Identifier: GPL-3.0-only

//! A device with a cable: the command line, the shell of the screens and who has the drivers, each a task of its own as in
//! the firmware. The hardware is a pretend one.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    future::poll_fn,
    pin::pin,
    task::{Context, Poll, Waker},
};

use oxiflipper_app::Runners;
use oxiflipper_area_ibutton::{Bench as Contacts, Shelf};
use oxiflipper_area_infrared as infrared;
use oxiflipper_area_nfc as nfc;
use oxiflipper_area_pins as pins;
use oxiflipper_area_rfid as rfid;
use oxiflipper_area_subghz as subghz;
use oxiflipper_catalog::System;
use oxiflipper_console::{self as console, Greeting, Trust};
use oxiflipper_design::{Key, Turn};
use oxiflipper_device::{
    bluetooth::BluetoothCommands, buzzer::BuzzerCommands, contacts::ContactCommands, infrared::InfraredCommands,
    nfc::NfcCommands, pins::PinCommands, rfid::RfidCommands, subghz::SubGhzCommands,
};
use oxiflipper_ears::Listener;
use oxiflipper_operations::{
    BluetoothDoor, BuzzerDoor, ContactsDoor, Due, Host, InfraredDoor, NfcDoor, PinsDoor, RfidDoor, Station, SubGhzDoor,
    Taking,
};
use oxiflipper_ports::{Clock, Desk, Files, Sender, Slot, WakerSlot, serve};
use oxiflipper_pretend::{Device, Heap, Tasks};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_storage::Storage;
use oxiflipper_subghz::Engine;
use oxiflipper_ui::{Ending, Language, NewNames, Settings, Shell, Told};

use crate::{
    bluetooth::Tester,
    subghz::{KEYS, NoKeys},
};

type Of<C> = Taking<'static, C>;
type All = (
    Of<InfraredCommands<InfraredDoor<'static>>>,
    (
        Of<RfidCommands<RfidDoor<'static>>>,
        (
            Of<ContactCommands<ContactsDoor<'static>>>,
            (
                Of<SubGhzCommands<SubGhzDoor<'static>>>,
                (
                    Of<BuzzerCommands<BuzzerDoor<'static>>>,
                    (
                        Of<PinCommands<PinsDoor<'static>>>,
                        (Of<BluetoothCommands<BluetoothDoor<'static, Tester>>>, Of<NfcCommands<NfcDoor<'static>>>),
                    ),
                ),
            ),
        ),
    ),
);

pub struct Room {
    pub device: Device,
    pub station: Station,
    pub tester: Tester,
    /// The jobs of the screens, which are none here.
    pub runners: Runners<(), (), 1, 1>,
    pub shell: RefCell<Shell<System<Heap>>>,
    desks: [Desk; 2],
    light: Cell<infrared::Light>,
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
            station: Station::new(),
            tester: Tester::default(),
            runners: Runners::new(),
            shell: RefCell::new(Shell::of_scene(System::default(), settings)),
            desks: [Desk::new(), Desk::new()],
            light: Cell::default(),
            typed: RefCell::default(),
            is_in: Cell::new(true),
            news: WakerSlot::new(),
            printed: RefCell::default(),
            is_mounted: Cell::new(false),
        }));
        let mut tasks = Tasks::new();
        tasks.add(async move {
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.desks[0], &room.desks[1]],
                Box::leak(Box::default()),
                &room.device.clock,
            )
            .await
        });
        tasks.add(work(room));
        tasks.add(async move {
            let mut hands = [(); HANDS].map(|()| room.device.header.pins.another());
            room.station.keep_pins(&mut hands, &room.device.header.power, &room.device.clock).await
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

/// How many pins there can be at once.
const HANDS: usize = 3;

/// The task that has the drivers.
async fn work(room: &Room) {
    let mut held = infrared::Held::default();
    let mut shelf = Box::<Shelf>::default();
    let mut signals = Box::<subghz::Held>::default();
    let mut card = Box::<nfc::Held>::default();
    let (mut codes, mut ears) = (Engine::default(), Listener::default());
    let clock = &room.device.clock;
    loop {
        match room.station.next().await {
            Due::Infrared(doing) => {
                let mut ear = room.device.ear.clone();
                let mut emitter = room.device.emitter.clone();
                let oxiflipper_pretend::Header { mut pins, mut power, .. } = room.device.header.clone();
                let out = doing.permit().map(|permit| infrared::Out {
                    sender: Sender::new(&mut emitter, permit, doing.stop()),
                    light: &room.light,
                    power: &mut power,
                    permit,
                });
                let ports = infrared::Ports {
                    files: Files::new(&room.desks[0]),
                    ear: Some(&mut ear),
                    out,
                    pins: &mut pins,
                    clock,
                };
                doing.run(ports, &mut held, clock).await;
            }
            Due::Ibutton(doing) => {
                let mut contact = room.device.contacts.clone();
                let files = Files::new(&room.desks[0]);
                let bench = Contacts { contact: &mut contact, files, clock, shelf: &mut shelf };
                doing.run(bench, &mut room.device.header.power.clone(), clock).await;
            }
            Due::Subghz(doing) => {
                let tools = subghz::Tools {
                    files: Files::new(&room.desks[0]),
                    clock,
                    radio: &mut room.device.radio.clone(),
                    gps: &mut room.device.gps.clone(),
                    cipher: &mut NoKeys,
                    codes: &mut codes,
                    ears: &mut ears,
                    random: &room.device.random,
                    permit: doing.permit(),
                    names: NewNames::START,
                    change: &|| None,
                };
                doing.run(tools, &mut signals).await;
            }
            Due::Talk(doing) => doing.run(&mut room.device.radio.clone(), clock).await,
            Due::Pins(doing) => {
                let oxiflipper_pretend::Header { power, wires, bridge, ear, reader, .. } =
                    &mut room.device.header.clone();
                let files = Files::new(&room.desks[0]);
                let change = &|| None;
                let parts = pins::WiredParts { power, wires, bridge, ear, reader, files, clock, change };
                doing.run(parts, &mut pins::Held::default(), clock).await;
            }
            Due::Tone(doing) => doing.run(&mut room.device.speaker.clone(), clock).await,
            Due::Nfc(doing) => {
                let files = Files::new(&room.desks[0]);
                let near = &mut room.device.near.clone();
                let ports = nfc::Ports { files, near, clock, ticks: clock.ticks(), random: &room.device.random };
                doing.run(ports, &mut card, clock).await;
            }
            Due::Rfid(doing) => {
                let mut coil = room.device.coil.clone();
                let files = Files::new(&room.desks[0]);
                let random = &room.device.random;
                let ports = rfid::Ports { files, coil: &mut coil, clock, random, permit: doing.permit() };
                doing.run(ports, clock).await;
            }
        }
    }
}

async fn screens(room: &Room) {
    let host = Host::new(&room.station, &room.runners);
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
    let station = &room.station;
    let mut commands: All = (
        Taking::new(station, InfraredCommands::new(InfraredDoor::new(station))),
        (
            Taking::new(station, RfidCommands::new(RfidDoor::new(station))),
            (
                Taking::new(station, ContactCommands::new(ContactsDoor::new(station))),
                (
                    Taking::new(station, SubGhzCommands::new(SubGhzDoor::new(station, "Lontra"))),
                    (
                        Taking::new(station, BuzzerCommands::new(BuzzerDoor::new(station))),
                        (
                            Taking::new(station, PinCommands::new(PinsDoor::open(station).expect("the first one"))),
                            (
                                Taking::new(
                                    station,
                                    BluetoothCommands::new(BluetoothDoor::new(station, room.tester.clone())),
                                ),
                                Taking::new(station, NfcCommands::new(NfcDoor::new(station, &room.device.clock))),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    );
    let mut shell = console::Shell::new();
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
            let mut back = pin!(room.station.back());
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
        let mut back = pin!(room.station.back());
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
