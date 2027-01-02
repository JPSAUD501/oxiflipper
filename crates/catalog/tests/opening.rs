// SPDX-License-Identifier: GPL-3.0-only

//! The device when the code of its areas comes from a slow card, and there is room for little of it. The card is a pretend
//! one with real files, and the radio only says that it was asked to send.

use std::{
    cell::{Cell, RefCell},
    future::Future,
};

use oxiflipper_app::{Job, Needs, News, Runner};
use oxiflipper_area_files as files;
use oxiflipper_area_home as home;
use oxiflipper_area_subghz as subghz;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Line, Turn};
use oxiflipper_ports::{Desk, Files, Slot, mods::Mods, serve};
use oxiflipper_pretend::{self as pretend, Device as Hardware, Small, Tasks};
use oxiflipper_protocol::oxi::{Effect, ProblemCode, Request, ScreenContent, SignalSend};
use oxiflipper_storage::{Stamp, Storage};
use oxiflipper_subghz::{Code, Engine, Protocol, Secret};
use oxiflipper_ui::{By, Ending, Language, Order, Target, Told, Waited};

use crate::device;

use device::{Device, Held, System};

const GATE: &str = "/ext/subghz/Gate.sub";

struct Port {
    device: Device,
    world: World,
}

struct World {
    hardware: Hardware,
    memory: Small,
    desks: [Desk; 2],
    jobs: u32,
    /// What is sent for as long as a key is down.
    going: Option<u32>,
    sent: Vec<By>,
    /// The remote that the area of infrared is to open.
    remote: Option<Line>,
}

impl World {
    fn on_card<T>(&self, work: impl Future<Output = T>) -> T {
        let done = Cell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.hardware.card.clone()));
                serve(
                    async || storage.borrow_mut(),
                    &[&self.desks[0], &self.desks[1]],
                    Box::leak(Box::default()),
                    &self.hardware.clock,
                )
                .await
            });
            tasks.add(async {
                Slot::new(&self.desks[1]).mount().await.expect("a card");
                done.set(Some(work.await));
            });
            tasks.settle();
        }
        done.take().expect("it ends")
    }

    /// What goes on after every key and every tick: code comes, and then a screen wants something.
    fn run(&mut self, device: &mut Device) {
        if let Some(how) = self.memory.news(device.now) {
            device.shell.arrived(how);
        }
        while device.shell.favorites.next().is_some() {
            device.shell.favorites.is_done();
        }
        loop {
            if let Some(number) = self.going.take_if(|number| !device.shell.wants(*number)) {
                device.shell.tell(number, Told::Over(Ending::Stopped));
            }
            if self.going.is_some() {
                return;
            }
            let next = device.next(|_| {
                self.jobs += 1;
                Some(self.jobs)
            });
            let Some(order) = next else { return };
            self.begin(&order, device);
        }
    }

    fn begin(&mut self, order: &Order<Work>, device: &mut Device) {
        let (told, ending) = match &order.work {
            Work::Home(work) => {
                let mut told = Vec::new();
                let shelf = pretend::Mods::many(self.hardware.card.clone());
                let (files, mods) = (&mut Files::new(&self.desks[0]), &mut Mods::new(&shelf));
                let done = self.on_card(home::run(files, mods, work, &System::has_screen, &mut |found| {
                    told.push(Found::Home(found))
                }));
                (told, done.map_or_else(Ending::Failed, |()| Ending::Done))
            }
            Work::Files(work) => {
                let mut held = device.shell.lend(order.place).expect("nobody else has it");
                let told = self.work_on_files(device.part, order, work, &mut held);
                device.shell.give_back(order.place, held);
                told
            }
            Work::Subghz(subghz::Work::Open { .. }) => {
                let code = Code::new(Protocol::Princeton, 24, 0x5C_3F01).expect("it fits");
                let means = subghz::Meaning::read(&Engine::default(), &code, &Secret::None);
                let kind = subghz::Kind::Code { code, means, mode: 0 };
                let modulation = Some(subghz::Modulation::Am650);
                let when = Stamp::EARLIEST;
                let opened = subghz::Opened { frequency: 433_920_000, modulation, place: None, kind, when };
                (vec![Found::Subghz(subghz::Found::Opened(opened))], Ending::Done)
            }
            Work::Subghz(subghz::Work::Send(sending)) => {
                assert!(order.permit.is_some(), "nothing is sent without it");
                self.sent.push(order.by);
                if sending.how == subghz::How::Held {
                    return self.going = Some(order.number);
                }
                (Vec::new(), Ending::Done)
            }
            Work::Infrared(oxiflipper_area_infrared::Work::Open { path }) => {
                self.remote = Some(path.clone());
                (Vec::new(), Ending::Done)
            }
            _ => (Vec::new(), Ending::Done),
        };
        for found in told {
            device.shell.tell(order.number, Told::Found(found));
        }
        device.shell.tell(order.number, Told::Over(ending));
    }

    fn work_on_files(
        &self,
        part: u8,
        order: &Order<Work>,
        work: &files::Work,
        held: &mut Held,
    ) -> (Vec<Found>, Ending) {
        let Held::Files(held) = held else { panic!("it is of the files") };
        let clock = &self.hardware.clock;
        let runner = Runner::<(), files::Found, 4>::new();
        runner
            .start(Job { number: order.number, effect: Effect::Reads, needs: Needs::NOTHING, work: () })
            .expect("nothing else goes on");
        let (told, ending) = (RefCell::new(Vec::new()), Cell::new(None));
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.hardware.card.clone()));
                serve(async || storage.borrow_mut(), &[&self.desks[0]], Box::leak(Box::default()), clock).await
            });
            tasks.add(async {
                Slot::new(&self.desks[0]).mount().await.expect("a card");
                let (running, ()) = runner.next().await;
                let tell = running.tell();
                let (card, stop) = (&self.desks[0], running.stop());
                let worker = files::Worker { card, images: None, clock, stop, tell: &tell };
                let does = async || worker.run(part, work, held, order.permit.as_ref(), None).await;
                ending.set(running.run(clock, does).await);
            });
            tasks.add(async {
                loop {
                    match runner.news().await.1 {
                        News::Fact(found) => told.borrow_mut().push(Found::Files(found)),
                        News::Progress(_) => {}
                        News::Ended(_) => return,
                    }
                }
            });
            tasks.settle();
        }
        (told.into_inner(), ending.take().expect("it ends"))
    }
}

impl Port {
    /// The first screen, with a gate and a remote on the card, and the gate as the only favorite.
    fn new() -> Self {
        let hardware = Hardware::new();
        ["subghz/Gate.sub", "infrared/TV.ir"].iter().for_each(|path| hardware.card.put(path, b"something"));
        hardware.card.put("favorites.txt", format!("{GATE}\n").as_bytes());
        let memory = Small::default();
        let desks = [Desk::new(), Desk::new()];
        let world =
            World { hardware, memory: memory.clone(), desks, jobs: 0, going: None, sent: Vec::new(), remote: None };
        let mut device = Device::new(System::new(memory), Turn::Landscape, Language::English);
        device.shell.favorites.fill([Target::Thing(Line::of(GATE))].into_iter());
        let mut port = Self { device, world };
        port.wait(500);
        port
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, key: Key) {
        self.device.press_for(key, 50, &mut |device| self.world.run(device));
        // What comes from the card is there by then, and there was time to read it.
        self.wait(1000);
    }

    fn down(&mut self, key: Key) {
        self.device.shell.down(key, self.device.now);
        self.world.run(&mut self.device);
    }

    fn up(&mut self, key: Key) {
        self.device.shell.up(key, self.device.now);
        self.world.run(&mut self.device);
    }

    /// Holds OK on the favorite for so long.
    fn hold(&mut self, milliseconds: u32) {
        self.down(Key::Ok);
        self.wait(milliseconds);
        self.up(Key::Ok);
    }

    fn selected(&mut self) -> String {
        (0..4)
            .find_map(|part| {
                self.device.shell.look(part * 5).lend(|screen| {
                    let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
                    let row = rows.rows.iter().find(|row| row.is_selected)?;
                    Some(row.text.map_or("", |text| text.text).to_owned())
                })
            })
            .expect("one is selected")
    }

    /// Goes down to this row, and presses OK there.
    fn choose(&mut self, words: &str) {
        let first = self.selected();
        let mut row = first.clone();
        while row != words {
            self.press(Key::Down);
            row = self.selected();
            assert_ne!(row, first, "there is no {words}");
        }
        self.press(Key::Ok);
    }
}

#[test]
fn a_favorite_goes_out_for_as_long_as_it_is_held() {
    let mut port = Port::new();
    port.world.memory.takes(1500);
    port.down(Key::Ok);
    port.wait(1000);
    assert_eq!((port.device.screen().as_str(), port.world.sent.len()), ("opening", 0));
    port.wait(1500);
    assert_eq!((port.world.sent.as_slice(), port.world.going.is_some()), (&[By::Person][..], true));
    port.up(Key::Ok);
    assert!(port.world.going.is_none(), "it ends with the key");
    port.wait(1000);
    assert_eq!(port.world.sent.len(), 1);
}

/// It is sent once when the code is there within a second of the press, and waits for a key when it is not.
#[test]
fn a_favorite_that_is_let_go_early_still_goes_out() {
    for (takes, count) in [(300, 1), (900, 0)] {
        let mut port = Port::new();
        port.world.memory.takes(takes);
        port.hold(600);
        port.wait(3000);
        assert_eq!(port.world.sent.len(), count, "after {takes}");
        assert!(port.world.going.is_none() && port.device.screen().starts_with("subghz"));
    }
}

#[test]
fn nothing_goes_out_after_back_or_behind_the_lock() {
    let mut port = Port::new();
    port.world.memory.takes(300);
    port.hold(600);
    port.press(Key::Back);
    assert_eq!((port.device.screen().as_str(), port.world.sent.len()), ("home.favorites", 0));

    let mut port = Port::new();
    port.world.memory.takes(300);
    port.hold(600);
    port.device.shell.lock();
    port.wait(1000);
    port.device.press_for(Key::Back, 1000, &mut |device| port.world.run(device));
    port.wait(1000);
    assert_eq!((port.device.screen().as_str(), port.world.sent.len()), ("subghz.gate", 0));
}

#[test]
fn a_part_that_does_not_come_is_said_and_tried_again() {
    let mut port = Port::new();
    port.world.memory.takes(300);
    port.world.memory.breaks(Some(ProblemCode::Failed));
    port.hold(1000);
    port.wait(1000);
    assert_eq!(port.device.screen(), "opening.failed");
    port.world.memory.breaks(None);
    port.press(Key::Ok);
    assert_eq!((port.device.screen().as_str(), port.world.sent.len()), ("subghz.gate", 0), "this key only opens it");
    port.press(Key::Back);
    assert_eq!(port.device.screen(), "home.favorites");
}

#[test]
fn an_operation_waits_for_its_part() {
    let request = Request::SignalSend(SignalSend { path: GATE, button: "", times: 2, is_held: false });
    let mut port = Port::new();
    port.world.memory.takes(400);
    let number = 1000;
    assert_eq!(port.device.ask(number, &request, None).map(|_| ()), Err(ProblemCode::Busy));
    assert_eq!(port.device.shell.waited(), Some(Waited::Still));
    port.wait(500);
    assert_eq!(port.device.shell.waited(), Some(Waited::There));
    let order = port.device.ask(number, &request, None).expect("its code is there");
    port.world.begin(&order, &mut port.device);
    assert_eq!(port.world.sent, [By::Agent]);
}

/// The file that it named is there, so it may not hear that something was not found.
#[test]
fn a_program_hears_that_a_part_of_the_firmware_is_missing() {
    let request = Request::SignalSend(SignalSend { path: GATE, button: "", times: 2, is_held: false });
    let mut port = Port::new();
    port.world.memory.takes(400);
    port.world.memory.breaks(Some(ProblemCode::NotFound));
    assert_eq!(port.device.ask(1000, &request, None).map(|_| ()), Err(ProblemCode::Busy));
    port.wait(500);
    assert_eq!(port.device.shell.waited(), Some(Waited::Not(ProblemCode::PartMissing)));
}

/// There is room for the code of one area, so whoever asked has none when the answer comes, and gets it back for that.
#[test]
fn an_errand_comes_back_to_who_asked() {
    let mut port = Port::new();
    port.world.memory.most_codes(1);
    port.world.memory.takes(200);
    port.press(Key::Ok);
    assert_eq!(port.device.screen(), "subghz.gate");
    [Key::Down, Key::Ok].into_iter().for_each(|key| port.press(key));
    port.choose("Rename");
    assert_eq!(port.device.screen(), "files.name");
    // One more letter, and then the last of the commands beside the keyboard.
    [Key::Ok, Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok]
        .into_iter()
        .for_each(|key| port.press(key));
    port.wait(2000);
    assert_eq!(port.world.hardware.card.names("subghz"), ["Gatea.sub"]);
    assert!(port.device.screen().starts_with("subghz"));
    let title = port.device.shell.look(0).lend(|screen| screen.title.map(|title| title.text.to_owned()));
    assert_eq!(title.as_deref(), Some("Gatea"));

    let mut port = Port::new();
    port.world.memory.most_codes(1);
    port.world.memory.takes(200);
    port.device.shell.open("infrared", None).expect_err("it is on its way");
    port.wait(300);
    port.device.shell.open("infrared", None).expect("it is there");
    port.wait(3000);
    port.choose("Saved");
    assert_eq!(port.device.screen(), "files.pick");
    port.choose("TV.ir");
    assert_eq!(port.world.remote.as_ref().map(Line::as_str), Some("/ext/infrared/TV.ir"));
}

/// Who opens what, and who does what a program asks for, is known without the code of anybody.
#[test]
fn one_question_loads_at_most_one_part() {
    let opens = |name: &str, file: Option<&str>| {
        let mut port = Port::new();
        port.world.memory.takes(100);
        let opened = port.device.shell.open(name, file);
        port.wait(200);
        if opened == Err(ProblemCode::Busy) {
            assert_eq!(port.device.shell.waited(), Some(Waited::There), "{name} {file:?}");
            // It may have a no of its own.
            assert_ne!(port.device.shell.open(name, file), Err(ProblemCode::Busy), "{name} {file:?}");
        }
        let asked = port.world.memory.asked();
        assert!(asked.len() <= 1, "{name} {file:?} loads {asked:?}");
    };
    for card in System::cards() {
        opens(card.name, None);
        card.entries.iter().for_each(|entry| opens(&format!("{}.{}", card.name, entry.name), None));
        card.files.iter().for_each(|files| {
            let (folder, ending) = files.split_once('*').unwrap_or(("apps/", files));
            opens("", Some(&format!("/ext/{folder}A{ending}")));
        });
    }
    // What nobody has is nobody's.
    let mut port = Port::new();
    assert!(port.device.shell.open("nothing", None).is_err() && port.world.memory.asked().is_empty());
}
