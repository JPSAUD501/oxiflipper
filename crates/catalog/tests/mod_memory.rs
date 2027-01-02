// SPDX-License-Identifier: GPL-3.0-only

//! The list of mods while the one that it opened has the memory that its code was in.

use std::pin::pin;
use std::task::{Context, Poll, Waker};

use oxiflipper_area_mods as mods;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_ports::mods::Mods;
use oxiflipper_pretend::{self as pretend, Small};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{App as _, Change, Ending, Language, MemoryIs, Order, Told};

use crate::device;

use device::{Device, System};

/// How long the code of a part takes from the card, in milliseconds.
const LATE: u32 = 400;

struct Port {
    device: Device,
    memory: Small,
    shelf: pretend::Mods,
    /// The one that has a mod open.
    going: Option<Order<Work>>,
    jobs: u32,
}

impl Port {
    fn new() -> Self {
        let system = System::default();
        let memory = system.memory().clone();
        memory.most_codes(1);
        memory.takes(LATE);
        let device = Device::new(system, Turn::Landscape, Language::English);
        let shelf = pretend::Mods::many(pretend::Device::new().card);
        Self { device, memory, shelf, going: None, jobs: 0 }
    }

    /// The mod that is first in the list opens, with a key.
    fn opens() -> Self {
        let mut port = Self::new();
        port.by_program("mods", None);
        port.press(Key::Down);
        port.press(Key::Ok);
        assert_eq!(port.device.selected(), "Game 00");
        port.press(Key::Ok);
        assert!(port.going.is_some(), "it opens");
        port
    }

    /// It asks again once the code is there.
    fn by_program(&mut self, screen: &str, file: Option<&str>) {
        assert_eq!(self.device.shell.open(screen, file), Err(ProblemCode::Busy));
        self.wait(LATE + 100);
        assert_eq!(self.device.shell.open(screen, file), Ok(()));
        self.wait(1000);
    }

    fn run(&mut self) {
        let Self { device, memory, shelf, going, jobs } = self;
        if let Some(how) = memory.news(device.now) {
            device.shell.arrived(how);
        }
        if let Some(order) = going.take_if(|order| !device.shell.wants(order.number)) {
            device.shell.tell(order.number, Told::Over(Ending::Stopped));
        }
        while going.is_none() {
            let next = device.order(|_| {
                *jobs += 1;
                Some(*jobs)
            });
            let Some(order) = next else { return };
            let Work::Mods(work) = &order.work else { panic!("nothing else has any work") };
            if let mods::Work::Open { .. } = work {
                *going = Some(order);
                return;
            }
            let (mut mods, mut told) = (Mods::new(&*shelf), Vec::new());
            let ended = {
                let mut tell = |one: Told<_>| told.push(one);
                pin!(work.run(&mut mods, None, &mut tell)).poll(&mut Context::from_waker(Waker::noop()))
            };
            let Poll::Ready(ending) = ended else { panic!("it is done at once") };
            for one in told {
                if let Told::Found(found) = one {
                    device.shell.tell(order.number, Told::Found(Found::Mods(found)));
                }
            }
            device.shell.tell(order.number, Told::Over(ending));
        }
    }

    fn wait(&mut self, milliseconds: u32) {
        for _ in 0..milliseconds / 10 {
            self.device.now += 10;
            self.device.shell.tick(self.device.now);
            self.run();
        }
    }

    fn press(&mut self, key: Key) {
        self.device.shell.down(key, self.device.now);
        self.wait(50);
        self.device.shell.up(key, self.device.now);
        self.wait(1000);
    }

    fn mod_takes_memory(&mut self) {
        self.device.shell.went_on(|system| {
            system.gives_memory();
            Change::Stay
        });
        self.memory.forget();
        self.memory.most_codes(0);
        self.wait(5000);
    }

    fn mod_is_gone(&mut self) {
        self.memory.most_codes(1);
        let now = self.device.now;
        self.device.shell.went_on(|system| {
            system.gets_memory_back(now);
            Change::Stay
        });
        self.device.shell.arrived(Ok(()));
    }

    fn is(&self) -> MemoryIs {
        self.device.shell.app().memory_is()
    }
}

#[test]
fn the_list_hears_how_a_mod_ended_that_had_its_memory() {
    let mut port = Port::opens();
    port.mod_takes_memory();
    assert!(port.going.is_some(), "its work goes on");
    port.mod_is_gone();
    assert_eq!(port.is(), MemoryIs::OnItsWay);
    port.wait(LATE + 100);
    assert_eq!(port.is(), MemoryIs::Here);
    let order = port.going.take().expect("nobody stopped it");
    assert!(port.device.shell.tell(order.number, Told::Over(Ending::Done)));
    port.wait(1000);
    assert_eq!((port.device.screen().as_str(), port.device.selected().as_str()), ("mods.list", "Game 00"));
    assert!(port.going.is_none(), "it does not open again");
}

#[test]
fn back_stops_a_mod_that_has_the_memory_and_shows_no_picture_yet() {
    let mut port = Port::opens();
    port.mod_takes_memory();
    port.press(Key::Back);
    assert!(port.going.is_none());
    port.mod_is_gone();
    port.wait(1000);
    assert_eq!((port.device.screen().as_str(), port.device.selected().as_str()), ("mods.list", "Game 00"));
    assert!(port.going.is_none());
}

#[test]
fn the_list_waits_for_the_card_to_come_back_and_hears_it_then() {
    let mut port = Port::opens();
    port.mod_takes_memory();
    port.memory.has_card(false);
    port.mod_is_gone();
    port.wait(1000);
    assert!(port.going.is_some(), "how it ended is not lost");
    port.memory.has_card(true);
    port.press(Key::Ok);
    assert_eq!(port.is(), MemoryIs::Here);
    let order = port.going.take().expect("nobody stopped it");
    port.device.shell.tell(order.number, Told::Over(Ending::Done));
    port.wait(1000);
    assert_eq!(port.device.screen(), "mods.list");
}

#[test]
fn a_program_takes_no_memory_from_a_mod_of_the_person() {
    let mut port = Port::opens();
    port.mod_takes_memory();
    assert_eq!(port.device.shell.open("settings", None), Err(ProblemCode::TooManyOpen));
    assert_eq!(port.is(), MemoryIs::Given);
    assert!(port.going.is_some());
}

#[test]
fn what_a_program_opened_closes_for_the_next_thing_that_it_opens() {
    let mut port = Port::new();
    let path = port.shelf.paths().into_iter().find(|path| path.contains("Game 00")).expect("it is there");
    port.by_program("mods", Some(&path));
    assert!(port.going.is_some());
    port.mod_takes_memory();
    assert_eq!(port.device.shell.open("settings", None), Err(ProblemCode::Busy));
    assert_eq!(port.is(), MemoryIs::Wanted);
    port.mod_is_gone();
    port.by_program("settings", None);
    assert!(port.device.screen().starts_with("settings"), "{}", port.device.screen());
}
