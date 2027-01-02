// SPDX-License-Identifier: GPL-3.0-only

//! The screens that put the parts of the firmware back, with whoever does their work, on a pretend device with real files.
//! The updater runs between one start and the next, so what is checked is the whole way: from a card without the parts to
//! the area that the person wanted.

use std::{
    cell::{Cell, RefCell},
    task::{Context, Poll, Waker},
};

use common::{Flipper, ours, package};
use device::{Device, System};
use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_parts as parts;
use oxiflipper_bundle::Parts as Bundle;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_modules::Needed;
use oxiflipper_packages::{Asker, Own, Ports, screen_after};
use oxiflipper_ports::{self as ports, Desk, Slot, machine::Deed, serve};
use oxiflipper_pretend::{Device as Pretend, Parts, Tasks};
use oxiflipper_protocol::oxi::{JobFound, PartsListResult, PartsRepair, Request};
use oxiflipper_rescue::PAGE;
use oxiflipper_storage::{Fault, Storage};
use oxiflipper_ui::{Ending, Language, Order, SdCard, Ticket, Told, Work as _};

use crate::common;
use crate::device;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const ASKED: &str = "update/.asked";

/// What lives in a `static` of the firmware.
struct Room {
    pretend: Pretend,
    jobs: Runner<Order<Work>, parts::Found, 2>,
    desks: [Desk; 2],
    ending: Cell<Option<Ending>>,
}

impl Room {
    fn new(pretend: &Pretend) -> Self {
        let desks = [Desk::new(), Desk::new()];
        Self { pretend: pretend.clone(), jobs: Runner::new(), desks, ending: Cell::new(None) }
    }
}

/// The task that has the drivers.
async fn worker(room: &Room) {
    let Pretend { clock, battery, machine, parts, store, .. } = &room.pretend;
    loop {
        let (running, Order { work, permit, .. }) = room.jobs.next().await;
        // The area that opens at the end has work too, and it is not what this is about.
        let Work::Parts(work) = work else { return };
        let program = permit.as_ref().and_then(|permit| permit.program()).map(|name| name.as_str());
        let permit = permit.as_ref().map(|permit| permit as &dyn ports::Permit);
        let own = Own { store, chosen: store };
        let ports = Ports { card: &room.desks[0], clock, battery, machine, needed: Needed::NOTHING, own };
        let (stop, tell) = (running.stop(), running.tell());
        let asker = Asker { permit, program };
        room.ending.set(running.run(clock, || parts::work(&work, ports, parts, asker, stop, &tell)).await);
    }
}

struct Stage<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    device: Device,
    number: u32,
}

impl<'r> Stage<'r> {
    fn new(room: &'r Room) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.pretend.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.desks[0], &room.desks[1]],
                Box::leak(Box::default()),
                &room.pretend.clock,
            )
            .await
        });
        tasks.add(worker(room));
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        let mut stage = Self { room, tasks, device, number: 0 };
        stage.card_is_in();
        stage
    }

    fn card_is_in(&mut self) {
        let room = self.room;
        self.tasks.add(async { assert!(Slot::new(&room.desks[1]).mount().await.is_ok()) });
        self.tasks.settle();
        self.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    }

    /// Does all that there is to do in this moment.
    fn run(&mut self, device: &mut Device) {
        let Self { room, tasks, number, .. } = self;
        loop {
            if room.jobs.front().is_some_and(|number| !device.shell.wants(number)) {
                room.jobs.stop(*number, Why::Person);
            }
            let begin = |_: &Ticket| {
                room.jobs.front().is_none().then(|| {
                    *number += 1;
                    *number
                })
            };
            if let Some(order) = device.next(begin) {
                start(room, order);
            }
            tasks.settle();
            let Poll::Ready((number, news)) = room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) else {
                return;
            };
            let told = match news {
                News::Fact(found) => Told::Found(Found::Parts(found)),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(_) => Told::Over(room.ending.take().unwrap_or(Ending::Stopped)),
            };
            device.shell.tell(number, told);
        }
    }

    fn with(&mut self, act: impl FnOnce(&mut Device, &mut dyn FnMut(&mut Device))) {
        let mut device =
            std::mem::replace(&mut self.device, Device::new(System::default(), Turn::Landscape, Language::English));
        act(&mut device, &mut |device| {
            // The time of the shell goes on by itself.
            let clock = &self.room.pretend.clock;
            clock.set_time(clock.time() + 10);
            self.run(device);
        });
        self.device = device;
    }

    fn wait(&mut self, milliseconds: u32) {
        self.with(|device, meanwhile| device.wait_and(milliseconds, meanwhile));
    }

    fn press(&mut self, keys: &[Key]) {
        // It is never as fast as a double tap.
        self.wait(1_000);
        for key in keys {
            self.with(|device, meanwhile| device.press_for(*key, 50, meanwhile));
            self.wait(1_000);
        }
    }

    fn open(&mut self, name: &str) {
        self.device.shell.open(name, None).expect("it opens");
        self.wait(1_000);
    }

    /// Does what a program asks for. What it found is with the shell then.
    fn ask(&mut self, request: &Request<'_>) {
        self.number += 1;
        let order = self.device.ask(self.number, request, None).expect("it is taken");
        start(self.room, order);
        self.wait(1_000);
    }

    fn screen(&mut self) -> String {
        self.device.screen()
    }
}

fn start(room: &Room, order: Order<Work>) {
    let (number, effect) = (order.number, order.work.effect());
    room.jobs.start(Job { number, effect, needs: Needs::NOTHING, work: order }).expect("nothing else runs");
}

/// A Flipper whose card has the package of its version and none of its parts, and the same card in a device for the
/// screens.
fn flipper() -> (Flipper, Pretend) {
    let flipper = Flipper::new(&ours(2, PAGE));
    let (paths, file) = (Parts::AREAS.map(Parts::path), Parts::file([0, 1, 0]));
    let file = str::from_utf8(&file).expect("a text");
    let files = paths.each_ref().map(|path| (path.as_str(), file));
    let bundle = Bundle { info: format!("Oxiflipper {VERSION}"), ..package(Some(&ours(2, PAGE)), &files) };
    flipper.put("mine", &bundle.files());
    let card = flipper.card.clone();
    let pretend = Pretend { parts: Parts::new(card.clone()), card, ..Pretend::new() };
    (flipper, pretend)
}

/// The person came from infrared. No entry leads to these screens yet, so the test writes that down.
fn is_for_infrared(pretend: &Pretend) {
    let asked = String::from_utf8(pretend.card.file(ASKED).expect("who asked")).expect("a text");
    let changed = asked.replace("For: parts", "For: infrared");
    assert_ne!(asked, changed, "{asked}");
    pretend.card.put(ASKED, changed.as_bytes());
}

/// What the first start after a repair opens.
fn screen_after_start(pretend: &Pretend) -> &'static str {
    let (desk, storage) = (Desk::new(), RefCell::new(Storage::new(pretend.card.clone())));
    let screen = Cell::new(None);
    let mut tasks = Tasks::new();
    tasks
        .add(async { serve(async || storage.borrow_mut(), &[&desk], Box::leak(Box::default()), &pretend.clock).await });
    tasks.add(async {
        Slot::new(&desk).mount().await.expect("a card");
        screen.set(screen_after(&mut oxiflipper_packages::OnCard::new(&desk, None)).await.ok());
    });
    tasks.settle();
    drop(tasks);
    screen.get().expect("a card that is read")
}

#[test]
fn the_parts_are_put_back_over_a_restart_and_the_person_gets_to_where_they_wanted_to_go() {
    let (mut flipper, pretend) = flipper();
    let room = Room::new(&pretend);
    let mut stage = Stage::new(&room);
    stage.open("parts");
    assert_eq!(stage.screen(), "parts.found");
    // Put back, and that it may be of somebody that nobody knows.
    stage.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(stage.screen(), "parts.restart");
    assert_eq!(pretend.machine.deeds(), [Deed::Install]);

    drop(stage);
    is_for_infrared(&pretend);
    flipper.update().expect("it is installed");
    assert_eq!(screen_after_start(&pretend), "parts.done");
    let room = Room::new(&pretend);
    let mut stage = Stage::new(&room);
    stage.open("parts.done");
    assert_eq!(stage.screen(), "parts.all");
    stage.press(&[Key::Ok]);
    assert!(stage.screen().starts_with("infrared"), "{}", stage.screen());
}

#[test]
fn a_card_that_is_pulled_out_halfway_changes_nothing_and_the_repair_is_offered_again() {
    let (_, pretend) = flipper();
    let room = Room::new(&pretend);
    let mut stage = Stage::new(&room);
    stage.open("parts");
    pretend.card.fail_after(6, Fault::Gone);
    stage.press(&[Key::Ok, Key::Down, Key::Ok]);
    pretend.card.pull_out();
    stage.device.shell.sd_card(SdCard::Missing);
    stage.wait(1_000);
    assert_eq!(stage.screen(), "sdcard.gone");
    assert_eq!(pretend.machine.deeds(), []);

    pretend.card.heal();
    pretend.card.put_in();
    assert_eq!(pretend.card.file(".fupdate"), None);
    stage.card_is_in();
    stage.wait(1_000);
    assert_eq!(stage.screen(), "parts.found");
    stage.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(pretend.machine.deeds(), [Deed::Install]);
}

#[test]
fn a_part_that_is_damaged_after_the_repair_is_said_and_can_be_put_back_again() {
    let (mut flipper, pretend) = flipper();
    let room = Room::new(&pretend);
    let mut stage = Stage::new(&room);
    stage.ask(&Request::PartsRepair(PartsRepair { may_be_unsigned: true }));
    assert_eq!(pretend.machine.deeds(), [Deed::Install]);
    drop(stage);
    is_for_infrared(&pretend);
    flipper.update().expect("it is installed");
    pretend.card.put(&Parts::path("nfc"), b"half of it");

    let room = Room::new(&pretend);
    let mut stage = Stage::new(&room);
    stage.open("parts.done");
    assert_eq!(stage.screen(), "parts.failed");
    stage.ask(&Request::PartsList);
    let list = PartsListResult {
        version: VERSION,
        parts: 4,
        here: 3,
        not_here: "nfc\tdamaged\n",
        card_version: "",
        package: "/ext/update/mine/update.fuf",
        problem: None,
    };
    assert_eq!(stage.device.shell.found().message, JobFound::PartsList(list));
    stage.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(stage.screen(), "parts.restart");
    drop(stage);
    flipper.update().expect("it is installed again");
    let room = Room::new(&pretend);
    let mut stage = Stage::new(&room);
    stage.open("parts.done");
    assert_eq!(stage.screen(), "parts.all");
}
