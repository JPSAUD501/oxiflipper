// SPDX-License-Identifier: GPL-3.0-only

//! The finder tag, from a file on the card to what goes out, with the keys of the person and with a program.

use std::cell::{Cell, RefCell};
use std::future::Future;

use oxiflipper_area_files as files;
use oxiflipper_area_find::{Keeper, Parts, Watching};
use oxiflipper_bluetooth::Address;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Line, Turn};
use oxiflipper_ports::{Desk, Slot, serve};
use oxiflipper_pretend::Tasks;
use oxiflipper_protocol::oxi::{FindSave, FindStateOwner, ProblemCode, Reply, Request, ScreenContent};
use oxiflipper_storage::{Fault, Stamp, Storage};
use oxiflipper_ui::{Ending, Language, Order, SdCard, Ticket, Told};

mod device;

use device::{Device, System};

const STATE: &str = "apps_data/findmy/findmy_state.txt";
/// Made by upstream's generate_keys.py, for nobody.
const KEY: &str = include_str!("../../../protocols/findmy/tests/keys/test_ef1dc2bdb12c.keys");
const OTHER: &str = "\nPublic key: AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHA==\n";
const ADDRESS: Address = Address([0xEF, 0x1D, 0xC2, 0xBD, 0xB1, 0x2C]);

/// All of the device that has no screen.
struct Room {
    parts: oxiflipper_pretend::Device,
    desks: [Desk; 2],
}

struct Port<'p> {
    device: Device,
    world: World<'p>,
}

/// The one who keeps the beacon, and the work that goes on.
struct World<'p> {
    room: &'p Room,
    keeper: Keeper<'p>,
    going: Option<(Order<Work>, Watching)>,
    jobs: u32,
}

impl Room {
    fn new(files: &[(&str, &str)]) -> Self {
        let parts = oxiflipper_pretend::Device::new();
        files.iter().for_each(|(path, text)| parts.card.put(path, text.as_bytes()));
        Self { parts, desks: [Desk::new(), Desk::new()] }
    }

    /// Does something with the card, to its end.
    fn run<T>(&self, work: impl Future<Output = T>) -> T {
        let done = Cell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.parts.card.clone()));
                serve(async || storage.borrow_mut(), &[&self.desks[0], &self.desks[1]], &self.parts.clock).await
            });
            tasks.add(async {
                Slot::new(&self.desks[1]).mount().await.expect("a card");
                done.set(Some(work.await));
            });
            tasks.settle();
        }
        done.take().expect("it ends")
    }

    /// As the device starts.
    fn keeper(&self) -> Keeper<'_> {
        let oxiflipper_pretend::Device { clock, battery, beacons, .. } = &self.parts;
        let mut keeper = Keeper::new(Parts { card: &self.desks[0], clock, battery, beacons });
        self.run(keeper.tend());
        keeper
    }

    fn state(&self) -> String {
        String::from_utf8(self.parts.card.file(STATE).expect("it was kept")).expect("it is text")
    }

    /// Where the beacon that goes out says that it comes from.
    fn address(&self) -> Option<Address> {
        self.parts.beacons.sent().map(|beacon| beacon.address)
    }
}

impl World<'_> {
    /// Does all that there is to do now.
    fn run(&mut self, device: &mut Device) {
        loop {
            if let Some((order, _)) = self.going.take_if(|(order, _)| !device.shell.wants(order.number)) {
                device.shell.tell(order.number, Told::Over(Ending::Stopped));
            }
            let (order, mut watching) = match self.going.take() {
                Some(going) => going,
                None => {
                    let begin = |_: &Ticket| {
                        self.jobs += 1;
                        Some(self.jobs)
                    };
                    let Some(order) = device.order(begin) else { return };
                    (order, Watching::default())
                }
            };
            let mut found = Vec::new();
            let ending = match &order.work {
                Work::Files(files::Work::List { folder, show, .. }) => {
                    let folder = folder.as_str().trim_start_matches("/ext").trim_start_matches('/');
                    let mut names = self.room.parts.card.names(folder);
                    names.retain(|name| show.files.have(name));
                    names.sort();
                    let rows =
                        names.iter().map(|name| files::Found::Row { name: Line::of(name), is_folder: false, id: 0 });
                    let window = files::Found::Window { first: 0, total: names.len(), at: 0 };
                    found.extend([window].into_iter().chain(rows).map(Found::Files));
                    Some(Ending::Done)
                }
                Work::Find(work) => {
                    let mut tell = |one| found.push(Found::Find(one));
                    let ending = self.room.run(self.keeper.work(work, order.permit.as_ref(), "claude", &mut tell));
                    if ending.is_none() {
                        found.extend(
                            watching.look(&self.keeper).map(oxiflipper_area_find::Found::Standing).map(Found::Find),
                        );
                    }
                    ending
                }
                _ => panic!("nothing else has any work"),
            };
            for one in found {
                device.shell.tell(order.number, Told::Found(one));
            }
            match ending {
                Some(ending) => _ = device.shell.tell(order.number, Told::Over(ending)),
                None => return self.going = Some((order, watching)),
            }
        }
    }
}

impl<'p> Port<'p> {
    /// On the screen of the finder tag.
    fn new(room: &'p Room) -> Self {
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        let mut port = Self { device, world: World { room, keeper: room.keeper(), going: None, jobs: 0 } };
        port.device.shell.open("find", None).expect("there is such a screen");
        port.wait(1000);
        port
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            self.device.press_for(*key, 50, &mut |device| self.world.run(device));
        }
    }

    /// A program does what OK does on this row.
    fn choose(&mut self, row: &str) -> Result<(), ProblemCode> {
        let look = self.device.shell.look(0);
        let node = look.lend(|screen| {
            let ScreenContent::Rows(rows) = screen.content else { panic!("these are rows") };
            rows.rows.iter().find(|other| other.text.is_some_and(|text| text.text == row)).map(|row| row.node)
        });
        self.device.shell.choose(look.revision(), node.expect("it is there"))?;
        self.world.run(&mut self.device);
        Ok(())
    }

    /// The value of the first row.
    fn active(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows[0].value.to_owned(),
            _ => panic!("these are rows"),
        })
    }
}

/// With the tag of [`KEY`] kept on the card, and off.
fn with_a_tag() -> Room {
    let room = Room::new(&[("apps_data/findmy/test.keys", KEY)]);
    add(&mut Port::new(&room));
    room
}

/// Adds the only file that there is.
fn add(port: &mut Port<'_>) {
    port.press(&[Key::Ok, Key::Ok]);
    port.wait(500);
    assert_eq!(port.device.screen(), "files.pick");
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "find.file");
    port.press(&[Key::Ok]);
    port.wait(1500);
    assert_eq!(port.device.screen(), "find");
}

/// What a program is told that asks with no yes.
fn owner(port: &mut Port<'_>, request: &Request<'_>) -> Result<FindStateOwner, ProblemCode> {
    let mut owner = FindStateOwner::Nobody;
    let mut give = |reply: Reply<'_>| {
        if let Reply::FindRead(state) = reply {
            owner = state.owner;
        }
    };
    port.world.room.run(port.world.keeper.answer(request, None, "claude", &mut give))?;
    Ok(owner)
}

#[test]
fn what_the_person_turned_on_goes_on_after_a_restart() {
    let room = Room::new(&[("apps_data/findmy/test.keys", KEY)]);
    let mut port = Port::new(&room);
    add(&mut port);
    assert_eq!(room.address(), None, "to add it sends nothing");
    port.press(&[Key::Ok]);
    let full = room.parts.beacons.sent().expect("it goes out");
    assert_eq!((full.address, port.active().as_str()), (ADDRESS, "on"));
    // To leave is not to turn it off.
    port.press(&[Key::Back]);
    assert_eq!((port.device.screen().as_str(), room.address()), ("home.favorites", Some(ADDRESS)));
    room.run(port.world.keeper.tend());

    let again = Room::new(&[(STATE, &room.state())]);
    let mut keeper = again.keeper();
    assert!(again.parts.beacons.sent() == Some(full), "it goes on as it was");
    // The network is told how the battery is now.
    again.parts.battery.set(oxiflipper_ports::Charge { percent: Some(10), is_charging: false });
    again.run(keeper.tend());
    let low = again.parts.beacons.sent().expect("it goes on");
    assert!(low.address == ADDRESS && low.data() != full.data());
}

#[test]
fn a_program_has_it_until_its_link_is_over_or_the_person_keeps_it() {
    let room = with_a_tag();
    let mut port = Port::new(&room);
    port.choose("Active").expect("it can");
    assert_eq!((room.address(), port.active().as_str()), (Some(ADDRESS), "claude"));
    assert_eq!(owner(&mut port, &Request::FindRead), Ok(FindStateOwner::Agent));
    room.run(port.world.keeper.tend());
    assert!(room.state().contains("beacon_active: false"), "it does not outlive the link");
    port.world.keeper.stopped_by_person();
    port.wait(1500);
    assert_eq!((room.address(), port.active().as_str()), (None, "off"));
    // It asks again at once, and gets a no.
    port.choose("Active").expect("the screen takes it");
    assert_eq!(room.address(), None);

    room.parts.clock.set_time(60_000);
    port.wait(1500);
    port.choose("Active").expect("it can");
    port.wait(1500);
    port.press(&[Key::Ok]);
    assert_eq!(owner(&mut port, &Request::FindRead), Ok(FindStateOwner::Person));
    port.world.keeper.let_go();
    assert_eq!(room.address(), Some(ADDRESS), "the person kept it");
    // Without a yes it only reads.
    let save = Request::FindSave(FindSave { path: "/ext/apps_data/findmy/test.keys", ..FindSave::default() });
    assert_eq!(owner(&mut port, &save), Err(ProblemCode::Refused));
}

#[test]
fn the_keys_of_one_file_take_turns() {
    let room = Room::new(&[("apps_data/findmy/both.keys", &(KEY.to_owned() + OTHER))]);
    let mut port = Port::new(&room);
    add(&mut port);
    port.press(&[Key::Ok]);
    let heard = [30, 44, 45, 59].map(|minute| {
        room.parts.clock.set_date(Stamp { year: 2026, month: 12, day: 25, hour: 12, minute, second: 0 });
        room.run(port.world.keeper.tend());
        room.address()
    });
    assert!(heard[0] == heard[1] && heard[1] != heard[2] && heard[2] == heard[3], "{heard:?}");
}

#[test]
fn a_card_that_fails_leaves_the_old_one_and_a_new_one_leaves_it_in_a_file() {
    let room = with_a_tag();
    let card = &room.parts.card;
    card.put("apps_data/findmy/a.keys", OTHER.as_bytes());
    let mut port = Port::new(&room);
    port.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    port.press(&[Key::Ok]);
    // Up from the first row is the last one, and over it is the one that changes the tag.
    port.press(&[Key::Up, Key::Up, Key::Ok, Key::Ok]);
    port.wait(500);
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "find.file");
    card.fail_after(0, Fault::Damaged);
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "sdcard.bad");
    assert_eq!(room.address(), Some(ADDRESS));
    card.heal();

    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "find.source");
    port.press(&[Key::Ok]);
    port.wait(500);
    port.press(&[Key::Ok, Key::Ok]);
    port.wait(1500);
    assert_eq!((port.device.screen().as_str(), port.active().as_str()), ("find", "on"));
    assert_ne!(room.address(), Some(ADDRESS));
    // The old one can be added again, from a file such as those of nRF Connect.
    let old = "/ext/apps_data/findmy/EF-1D-C2-BD-B1-2C_old.txt";
    let mut found = None;
    let work = oxiflipper_area_find::Work::Read { path: Line::of(old) };
    room.run(port.world.keeper.work(&work, None, "", &mut |one| found = Some(one)));
    let Some(oxiflipper_area_find::Found::New(new)) = found else { panic!("{found:?}") };
    assert_eq!(new.tag().address(), ADDRESS);
}
