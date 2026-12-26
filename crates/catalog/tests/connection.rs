// SPDX-License-Identifier: GPL-3.0-only

//! Who is let in, with keys and with a program. The links are pretend ones, and all else is what runs on the device.

use std::{cell::RefCell, collections::VecDeque};

use oxiflipper_area_connection::{self as connection, Coming};
use oxiflipper_catalog::{Found, System, Work};
use oxiflipper_design::{Key, Text, Turn};
use oxiflipper_ports::{Deed, DeedState, LinkWay, Links as _, Peer, PeerKind, Permit};
use oxiflipper_pretend::{Clock, Links, Tasks};
use oxiflipper_protocol::oxi::{ConnectionForget, JobFound, ProblemCode, Request};
use oxiflipper_storage::Stamp;
use oxiflipper_ui::{Ending, Language, Order, Reply, Told};

mod device;

use device::Device;

const NOW: Stamp = Stamp { year: 2027, month: 1, day: 1, hour: 14, minute: 32, second: 0 };

const fn peer(id: u32, name: Text<32>, kind: PeerKind, way: LinkWay) -> Peer {
    Peer { id, name, kind, way, is_here: true, seen: NOW }
}

struct Room {
    links: Links,
    clock: Clock,
    news: RefCell<VecDeque<(u32, Told<connection::Found>)>>,
}

struct Port<'r> {
    device: Device,
    world: World<'r>,
}

struct World<'r> {
    room: &'r Room,
    /// The work that goes on, which is dropped when nobody wants it.
    going: Option<(u32, Tasks<'r>)>,
    jobs: u32,
}

impl Room {
    fn new() -> Self {
        let oxiflipper_pretend::Device { links, clock, .. } = oxiflipper_pretend::Device::new();
        clock.set_date(NOW);
        links.change(|peers| {
            peers.push(peer(7, Text::of("Pixel"), PeerKind::Phone, LinkWay::Bluetooth));
            peers.push(peer(8, Text::of("claude"), PeerKind::Program, LinkWay::Cable));
            peers.push(peer(9, Text::default(), PeerKind::Computer, LinkWay::Cable));
        });
        for at in (0..300).rev() {
            links.did(Deed {
                who: Text::of("claude"),
                operation: Text::of("signal.send"),
                target: Text::from_format(format_args!("/ext/infrared/{at}.ir")),
                times: 1,
                at: NOW,
                state: DeedState::Done,
            });
        }
        Self { links, clock, news: RefCell::default() }
    }

    fn names(&self) -> Vec<String> {
        (0..).map_while(|at| self.links.peer(at)).map(|peer| peer.name.as_str().to_owned()).collect()
    }

    async fn work(&self, Order { number, work, permit, .. }: Order<Work>) {
        let Work::Connection(work) = work else { panic!("nothing else has any work") };
        let tell = |told| self.news.borrow_mut().push_back((number, told));
        let permit = permit.as_ref().map(|permit| permit as &dyn Permit);
        let ending =
            connection::work(&work, permit, &self.links, &self.clock, async |found| tell(Told::Found(found))).await;
        tell(Told::Over(ending));
    }
}

impl<'r> World<'r> {
    /// Does all that there is to do now, one work after the other.
    fn run(&mut self, device: &mut Device) {
        loop {
            if let Some((_, tasks)) = &mut self.going {
                tasks.settle();
            }
            while let Some((number, told)) = { self.room.news.borrow_mut().pop_front() } {
                if matches!(told, Told::Over(_)) {
                    self.going = None;
                }
                device.shell.tell(number, told.of(|found| Some(Found::Connection(found))).expect("all of them"));
            }
            if let Some((number, _)) = &self.going {
                if device.shell.wants(*number) {
                    return;
                }
                let number = *number;
                self.going = None;
                device.shell.tell(number, Told::Over(Ending::Stopped));
            }
            let begin = |_: &Work| {
                self.jobs += 1;
                Some(self.jobs)
            };
            let Some(order) = device.order(begin) else { return };
            self.begin(order);
        }
    }

    fn begin(&mut self, order: Order<Work>) {
        let mut tasks = Tasks::new();
        let number = order.number;
        tasks.add(self.room.work(order));
        self.going = Some((number, tasks));
    }
}

impl<'r> Port<'r> {
    fn new(room: &'r Room) -> Self {
        Self::on(room, System::default())
    }

    fn on(room: &'r Room, system: System) -> Self {
        let device = Device::new(system, Turn::Landscape, Language::English);
        Self { device, world: World { room, going: None, jobs: 0 } }
    }

    /// By its name, as a program does, and then the program is gone.
    fn open(&mut self, name: &str) {
        self.device.shell.open(name, None).expect("it opens");
        self.wait(3000);
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            self.device.press_for(*key, 50, &mut |device| self.world.run(device));
        }
    }

    /// The screen and its selected row.
    fn on_row(&mut self) -> (String, String) {
        (self.device.screen(), self.device.selected())
    }

    fn go_to(&mut self, row: &str) {
        for _ in 0..20 {
            if self.device.selected() == row {
                return;
            }
            self.press(&[Key::Down]);
        }
        panic!("{row} is not on {}", self.device.screen());
    }

    /// The person comes to the question for a program, which waits there.
    fn ask(&mut self, request: &ConnectionForget<'_>) -> u32 {
        let arrival = connection::question(request, "claude", &self.world.room.links).expect("it can be asked");
        let number = self.device.shell.come(arrival).expect("there is room");
        self.wait(1000);
        assert_eq!(self.device.screen(), "connection.forget.asked");
        number
    }
}

fn at(screen: &str, row: &str) -> (String, String) {
    (screen.to_owned(), row.to_owned())
}

#[test]
fn one_is_forgotten_and_the_others_stay() {
    let room = Room::new();
    let mut port = Port::new(&room);
    port.open("connection");
    let names: Vec<_> = port.device.rows().into_iter().map(|(name, _)| name).collect();
    assert!(names.starts_with(&["Bluetooth", "Pixel", "claude", "Computer"].map(str::to_owned)), "{names:?}");
    // The phone, its last row, and the answer that is not the first one.
    port.press(&[Key::Down, Key::Ok]);
    port.go_to("Forget");
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "connection.forget");
    port.press(&[Key::Ok]);
    assert_eq!((port.device.screen().as_str(), room.names().len()), ("connection.thing", 3), "the first one keeps it");
    port.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(room.names(), ["claude", ""]);
    assert_eq!((port.device.screen().as_str(), port.device.selected().as_str()), ("connection", "claude"));
}

#[test]
fn what_cannot_be_forgotten_is_still_there() {
    let room = Room::new();
    let mut port = Port::new(&room);
    room.links.fail(true);
    port.open("connection");
    port.go_to("Forget all");
    port.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!((port.device.screen().as_str(), room.names().len()), ("connection.forget.failed", 3));

    // Back stops it, and then the list is what the links say.
    room.links.fail(false);
    room.links.hang(true);
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "connection.forgetting");
    port.press(&[Key::Back]);
    assert_eq!((port.device.screen().as_str(), room.names().len()), ("connection", 3));
    room.links.hang(false);
    port.go_to("Forget all");
    port.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!((port.device.selected().as_str(), room.names().len()), ("How to pair", 0));
}

#[test]
fn a_program_forgets_only_with_the_yes_of_the_person() {
    let room = Room::new();
    let mut port = Port::new(&room);
    let request = ConnectionForget { thing: 7, name: "Pixel", all: false };
    let asked = port.ask(&request);
    port.press(&[Key::Back]);
    assert_eq!(port.device.shell.reply(|number| number == asked), Some((asked, Reply::No)));
    assert_eq!(port.device.shell.ask(1, &Request::ConnectionForget(request), None).err(), Some(ProblemCode::Refused));

    let asked = port.ask(&request);
    port.press(&[Key::Down, Key::Ok]);
    let Some((_, Reply::Yes(yes))) = port.device.shell.reply(|number| number == asked) else { panic!("it was a yes") };
    let number = port.world.jobs + 1;
    let order = port.device.shell.ask(number, &Request::ConnectionForget(request), Some(yes)).expect("it may");
    port.world.going = None;
    port.world.jobs = number;
    port.world.begin(order);
    port.wait(100);
    assert_eq!(room.names(), ["claude", ""]);
    assert_eq!(
        (port.device.screen().as_str(), port.device.shell.found()),
        ("connection.forgotten", JobFound::ConnectionForget)
    );
    port.wait(1500);
    assert_eq!(port.device.screen(), "home.favorites");

    // Its number may be of another one by now.
    let other = ConnectionForget { thing: 8, name: "Pixel", all: false };
    let answer = connection::question(&other, "claude", &room.links).map(|_| ());
    assert_eq!(answer, Err(ProblemCode::NotFound));
}

#[test]
fn what_uses_it_is_stopped_only_by_the_second_answer() {
    let room = Room::new();
    let mut scene = None;
    System::scenes(&mut |words, system| {
        let mut port = Port::on(&room, system);
        if port.device.screen() == "connection.in-use" && words.is_empty() {
            scene = Some(port);
        }
    });
    let mut port = scene.expect("it is there");
    port.wait(1000);
    assert!(room.links.freed().is_empty());
    port.press(&[Key::Down, Key::Ok]);
    assert_eq!(room.links.freed(), ["claude-pc"]);
}

#[test]
fn the_record_is_whole_however_the_person_goes_through_it() {
    let room = Room::new();
    let mut port = Port::new(&room);
    port.open("connection.record");
    assert_eq!(port.device.selected(), "0");
    let mut at = 0;
    for key in [Key::Right, Key::Right, Key::Right, Key::Down, Key::Up, Key::Up, Key::Left, Key::Right, Key::Right] {
        port.press(&[key]);
        at = oxiflipper_design::leap(at, 300, oxiflipper_design::Touch::Press(key));
        assert_eq!(port.device.selected(), at.to_string());
    }
    // Round to the oldest one, and all about it.
    port.press(&[Key::Down; 6]);
    port.open("connection.record");
    port.press(&[Key::Up]);
    assert_eq!(port.device.selected(), "299");
    port.press(&[Key::Ok, Key::Back]);
    assert_eq!(port.device.selected(), "299");
}

#[test]
fn after_a_program_is_stopped_the_way_to_forget_it_is_one_key() {
    for (name, screen, selected) in [("claude", "connection.forget", "Keep"), ("unknown", "connection", "By cable")] {
        let room = Room::new();
        let mut port = Port::new(&room);
        port.device.shell.come(Coming::Stopped { name }.arrival().expect("it fits")).expect("there is room");
        port.wait(1000);
        port.press(&[Key::Down]);
        port.wait(500);
        assert_eq!((port.device.screen().as_str(), port.device.selected().as_str()), (screen, selected));
        port.press(&[Key::Back]);
        assert_eq!(port.device.screen(), "home.favorites");
    }
}

#[test]
fn a_bluetooth_that_does_not_work_is_not_turned_on() {
    let room = Room::new();
    let mut port = Port::new(&room);
    room.links.lose_stack();
    port.open("connection");
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "connection.radio");
    port.press(&[Key::Down, Key::Back, Key::Back]);
    assert_eq!(port.device.screen(), "connection");
    assert!(!port.device.shell.settings.connection.bluetooth);
}

#[test]
fn a_program_reads_all_who_are_let_in() {
    let room = Room::new();
    let mut found = Vec::new();
    for first in 0..=3 {
        let next = connection::list(&room.links, first, |answer| {
            assert_eq!((answer.count, answer.found), (3, "1.20.0 light"));
            answer.things.first().map(|thing| (thing.thing, thing.is_by_bluetooth))
        });
        found.extend(next);
    }
    assert_eq!(found, [(7, true), (8, false), (9, false)]);
}

#[test]
fn a_list_that_is_open_follows_who_comes_and_goes() {
    let room = Room::new();
    let mut port = Port::new(&room);
    port.open("connection");
    port.press(&[Key::Down, Key::Down]);
    assert_eq!(port.on_row(), at("connection", "claude"));
    room.links.change(|peers| peers.insert(1, peer(10, Text::of("codex"), PeerKind::Program, LinkWay::Bluetooth)));
    port.wait(100);
    let names: Vec<_> = port.device.rows().into_iter().map(|(name, _)| name).collect();
    assert!(names.starts_with(&["Bluetooth", "Pixel", "codex", "claude", "Computer"].map(str::to_owned)), "{names:?}");
    assert_eq!(port.on_row(), at("connection", "claude"));

    // Even in front of the question it is still the same one, and its name is what it calls itself now.
    port.press(&[Key::Ok]);
    port.go_to("Forget");
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "connection.forget");
    room.links.change(|peers| {
        peers.remove(0);
        peers[1].name = Text::of("claude 2");
    });
    port.wait(100);
    port.press(&[Key::Down, Key::Ok]);
    assert_eq!(room.names(), ["codex", ""]);
    port.wait(100);
    assert_eq!(port.on_row(), at("connection", "Computer"));

    // The one that is open leaves by itself.
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "connection.thing");
    room.links.change(Vec::clear);
    port.wait(100);
    assert_eq!(port.on_row(), at("connection", "How to pair"));
}
