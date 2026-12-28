// SPDX-License-Identifier: GPL-3.0-only

//! The finder tag, from a file on the card to what goes out, with the keys of the person and with a program.

use std::cell::{Cell, RefCell};
use std::future::Future;

use oxiflipper_area_files as files;
use oxiflipper_area_find::{Keeper, Parts, Watching};
use oxiflipper_bluetooth::{Address, Beacon};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Line, Turn};
use oxiflipper_ports::{
    Battery as _, Desk, Files, Slot,
    finding::{Finding as _, Owner},
    serve,
};
use oxiflipper_pretend::Tasks;
use oxiflipper_protocol::oxi::{FindSave, FindStateOwner, ProblemCode, Reply, Request, ScreenContent};
use oxiflipper_storage::{Fault, Stamp, Storage};
use oxiflipper_ui::{Beside, By, Ending, Language, Order, SdCard, Ticket, Told};

use crate::device;

use device::{Device, System};

const STATE: &str = "apps_data/findmy/findmy_state.txt";
/// Made by upstream's generate_keys.py, for nobody.
const KEY: &str = include_str!("../../../protocols/findmy/tests/keys/test_ef1dc2bdb12c.keys");
const OTHER: &str = "\nPublic key: AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHA==\n";
const ADDRESS: Address = Address([0xEF, 0x1D, 0xC2, 0xBD, 0xB1, 0x2C]);

/// By its path from the card on.
fn has_folder(card: &oxiflipper_pretend::Card, folder: &str) -> bool {
    let (above, name) = folder.rsplit_once('/').unwrap_or(("", folder));
    name.is_empty() || has_folder(card, above) && card.names(above).iter().any(|there| there == name)
}

/// All of the device that has no screen.
struct Room {
    parts: oxiflipper_pretend::Device,
    desks: [Desk; 2],
}

struct Port<'p> {
    device: Device,
    world: World<'p>,
}

/// The one who has the files of the beacon, and the work that goes on.
struct World<'p> {
    room: &'p Room,
    keeper: Keeper<'p>,
    going: Option<(Order<Work>, Watching)>,
    /// The beacon, beside whatever is on the display.
    beacon: Option<Order<Work>>,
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
                serve(
                    async || storage.borrow_mut(),
                    &[&self.desks[0], &self.desks[1]],
                    Box::leak(Box::default()),
                    &self.parts.clock,
                )
                .await
            });
            tasks.add(async {
                // Some tests have no card.
                let _ = Slot::new(&self.desks[1]).mount().await;
                done.set(Some(work.await));
            });
            tasks.settle();
        }
        done.take().expect("it ends")
    }

    /// The device turns off and on. This is the keeper before it read anything.
    fn start(&self) -> Keeper<'_> {
        let oxiflipper_pretend::Device { clock, beacons, .. } = &self.parts;
        beacons.restart();
        Keeper::new(Parts { card: &self.desks[0], clock, finding: beacons })
    }

    /// A minute later, with the screen open. Whether it had the options of a card.
    fn tend(&self, keeper: &mut Keeper<'_>) -> bool {
        self.minute();
        self.run(keeper.tend()).is_some()
    }

    /// A minute later, when nobody has the screen open.
    fn minute(&self) {
        self.run(self.parts.beacons.round(&mut Files::new(&self.desks[0])));
    }

    fn is_on(&self) -> bool {
        self.parts.beacons.finds().is_on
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
    fn tend(&mut self) {
        self.room.tend(&mut self.keeper);
    }

    /// Does what is beside the screen: it begins, is another one, or is over.
    fn beside(&mut self, device: &mut Device) {
        if let Some(order) = self.beacon.take_if(|order| !device.shell.wants(order.number)) {
            self.room.parts.beacons.end(device.shell.goes_on(Beside::Beacon));
            device.shell.tell(order.number, Told::Over(Ending::Stopped));
        }
        let begin = |_, _: &Ticket| {
            self.jobs += 1;
            Some(self.jobs)
        };
        let next = match &self.beacon {
            Some(order) => device.change(order.number),
            None => device.order_beside(begin),
        };
        let Some(order) = next else { return };
        let Work::Find(work) = &order.work else { panic!("nothing else is beside the screen") };
        let mut found = Vec::new();
        let ending = self.room.run(self.keeper.work(work, order.permit.as_ref(), "claude", &mut |one| found.push(one)));
        for one in found {
            device.shell.tell(order.number, Told::Found(Found::Find(one)));
        }
        match ending {
            Some(ending) => _ = device.shell.tell(order.number, Told::Over(ending)),
            None => self.beacon = Some(order),
        }
    }

    /// Does all that there is to do now.
    fn run(&mut self, device: &mut Device) {
        loop {
            self.beside(device);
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
                Work::Files(files::Work::List { folder, from, show }) => {
                    let folder = folder.as_str().trim_start_matches("/ext").trim_start_matches('/');
                    let card = &self.room.parts.card;
                    if !has_folder(card, folder) {
                        let gone = Ending::Failed(ProblemCode::NotFound);
                        device.shell.tell(order.number, Told::Over(gone));
                        continue;
                    }
                    let mut names = card.names(folder);
                    names.retain(|name| show.files.have(name) && !show.without.as_str().ends_with(name.as_str()));
                    names.sort();
                    let at = match from {
                        files::From::Name { name, .. } => names.iter().position(|one| one == name.as_str()),
                        _ => None,
                    };
                    let rows =
                        names.iter().map(|name| files::Found::Row { name: Line::of(name), is_folder: false, id: 0 });
                    let window = files::Found::Window { first: 0, total: names.len(), at: at.unwrap_or(0) };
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
        let mut keeper = room.start();
        room.tend(&mut keeper);
        let mut port = Self { device, world: World { room, keeper, going: None, beacon: None, jobs: 0 } };
        if room.is_on() {
            port.device.shell.was_on(Beside::Beacon);
        }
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
    // It is off, and only a key of the person turns it on.
    assert_eq!(port.device.screen(), "find.added");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "find");
}

/// Whose it is, as a program is told.
fn owner(port: &Port<'_>) -> FindStateOwner {
    let mut owner = None;
    let mut give = |reply: Reply<'_>| {
        if let Reply::FindRead(state) = reply {
            owner = Some(state.owner);
        }
    };
    let beacons = &port.world.room.parts.beacons;
    oxiflipper_area_find::answer(beacons, None, "", &Request::FindRead, &mut give).expect("it is one of its own");
    owner.expect("it answers")
}

/// A program turns it on or off by name.
fn turn(port: &mut Port<'_>, is_on: bool) -> Result<(), ProblemCode> {
    oxiflipper_area_find::turn(&mut port.device.shell, &port.world.room.parts.beacons, is_on, "claude")?;
    port.world.run(&mut port.device);
    Ok(())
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
    assert_eq!((port.device.screen().as_str(), room.address()), ("home.read", Some(ADDRESS)));
    port.world.tend();

    // Another device goes by what the card says.
    let again = Room::new(&[(STATE, &room.state())]);
    let mut keeper = again.start();
    again.tend(&mut keeper);
    assert!(again.parts.beacons.sent() == Some(full), "it goes on as it was");
    // The network is told how the battery is now.
    again.parts.battery.set(oxiflipper_ports::Charge { percent: Some(10), is_charging: false });
    again.tend(&mut keeper);
    let low = again.parts.beacons.sent().expect("it goes on");
    assert!(low.address == ADDRESS && low.data() != full.data());
}

#[test]
fn a_program_has_it_until_its_link_is_over_or_the_person_keeps_it() {
    let room = with_a_tag();
    let mut port = Port::new(&room);
    port.choose("Active").expect("it can");
    port.wait(1500);
    assert_eq!((room.address(), port.active().as_str()), (Some(ADDRESS), "by claude"));
    assert_eq!(owner(&port), FindStateOwner::Agent);
    port.world.tend();
    assert!(room.state().contains("beacon_active: false"), "it does not outlive the link");
    // Back ends it, and does not leave the screen.
    port.press(&[Key::Back]);
    port.wait(1500);
    assert_eq!((port.device.screen().as_str(), room.address(), port.active().as_str()), ("find", None, "off"));
    assert_eq!(port.choose("Active"), Err(ProblemCode::StoppedByPerson));
    assert_eq!(turn(&mut port, true), Err(ProblemCode::StoppedByPerson));

    port.wait(12_000);
    assert_eq!(room.address(), None);
    turn(&mut port, true).expect("it can");
    port.wait(1500);
    assert_eq!((room.address(), owner(&port)), (Some(ADDRESS), FindStateOwner::Agent));
    port.device.shell.program_left();
    port.wait(1500);
    assert_eq!((room.address(), owner(&port)), (None, FindStateOwner::Nobody));

    turn(&mut port, true).expect("it can");
    port.wait(1500);
    port.press(&[Key::Ok]);
    port.wait(1500);
    assert_eq!(owner(&port), FindStateOwner::Person);
    port.device.shell.program_left();
    port.device.shell.lock();
    port.wait(1500);
    assert_eq!(room.address(), Some(ADDRESS), "the person kept it");
    port.world.tend();
    assert!(room.state().contains("beacon_active: true"));
}

#[test]
fn the_quick_panel_turns_it_off_and_a_restart_does_not() {
    let room = with_a_tag();
    let mut port = Port::new(&room);
    port.press(&[Key::Ok]);
    port.world.tend();
    let mut again = Port::new(&room);
    assert_eq!((room.address(), again.active().as_str()), (Some(ADDRESS), "on"));
    again.device.press_for(Key::Back, 1000, &mut |_| {});
    again.press(&[Key::Down, Key::Ok]);
    again.wait(1500);
    assert_eq!(room.address(), None);
    again.world.tend();
    assert!(room.state().contains("beacon_active: false"));
}

/// With the beacon on, and what goes out then.
fn left_on() -> (Room, Beacon) {
    let room = with_a_tag();
    let mut port = Port::new(&room);
    port.press(&[Key::Ok]);
    port.world.tend();
    let full = room.parts.beacons.sent().expect("it goes out");
    (room, full)
}

#[test]
fn what_was_left_on_goes_out_at_every_step_after_a_restart() {
    let (room, full) = left_on();
    let state = room.state();
    let sent = || room.parts.beacons.sent();
    // Before anybody looked at the card, without one, and with one that knows no finder tag or has another device's switch.
    let off = state.replace("beacon_active: true", "beacon_active: false");
    assert_ne!(off, state);
    for text in [None, Some(""), Some("Filetype: Something else\nVersion: 1\n"), Some(&off), Some(&state)] {
        match text {
            None => room.parts.card.pull_out(),
            Some(text) => {
                room.parts.card.put_in();
                room.parts.card.put(STATE, text.as_bytes());
            }
        }
        let mut keeper = room.start();
        assert!(room.is_on() && sent() == Some(full), "{text:?}");
        assert_eq!(keeper.standing().owner, Some(Owner::Person));
        for _ in 0..2 {
            assert_eq!(oxiflipper_area_find::can_begin(&room.parts.beacons, By::Person, ""), Ok(()));
            room.tend(&mut keeper);
            assert!(room.is_on() && sent() == Some(full), "{text:?}");
        }
    }
    assert!(room.state().contains("beacon_active: true"));

    // The battery is low, and that is said without a card too.
    room.parts.card.pull_out();
    room.start();
    room.parts.battery.set(oxiflipper_ports::Charge { percent: Some(10), is_charging: false });
    room.minute();
    assert!(sent().is_some_and(|low| low.address == ADDRESS && low != full));
}

#[test]
fn what_was_turned_off_or_lent_stays_off_after_a_restart() {
    let (room, _) = left_on();
    // Without a card there is still a switch to turn it off with.
    room.parts.card.pull_out();
    let mut port = Port::new(&room);
    assert_eq!(port.active(), "on");
    port.press(&[Key::Ok]);
    port.wait(1500);
    assert_eq!(room.address(), None);
    room.start();
    assert_eq!(room.address(), None);

    room.parts.card.put_in();
    let room = with_a_tag();
    let mut port = Port::new(&room);
    turn(&mut port, true).expect("it can");
    port.wait(1500);
    port.world.tend();
    assert_eq!(room.address(), Some(ADDRESS));
    let mut keeper = room.start();
    room.tend(&mut keeper);
    assert!(room.address().is_none() && !room.is_on());
}

#[test]
fn an_app_has_the_beacon_first_and_it_comes_back() {
    let (room, full) = left_on();
    let beacons = &room.parts.beacons;
    let mut of_app = full;
    of_app.address = Address([0xC0, 1, 2, 3, 4, 5]);
    beacons.set_app(Some(of_app));
    let mut port = Port::new(&room);
    // The restart ended the app, so it takes it again.
    beacons.set_app(Some(of_app));
    port.wait(1500);
    assert_eq!((beacons.sent(), port.active().as_str()), (Some(of_app), "on"));
    port.press(&[Key::Down, Key::Ok]);
    assert_eq!(port.device.screen(), "find.radio");
    port.press(&[Key::Back]);
    assert_eq!((port.device.screen().as_str(), port.device.selected().as_str()), ("find", "Paused"));
    // The battery changes meanwhile, and the switch is the person's all the time.
    room.parts.battery.set(oxiflipper_ports::Charge { percent: Some(10), is_charging: false });
    port.world.tend();
    assert_eq!(beacons.sent(), Some(of_app));
    beacons.set_app(None);
    port.wait(1500);
    assert!(beacons.sent().is_some_and(|sent| sent.address == ADDRESS && sent != full));
    assert_eq!(port.device.selected(), "Active");

    beacons.set_app(Some(of_app));
    port.wait(1500);
    port.press(&[Key::Ok]);
    beacons.set_app(None);
    assert_eq!(beacons.sent(), None, "it was turned off while the app had it");
}

#[test]
fn the_list_of_files_opens_on_the_last_one_and_has_only_what_can_be_added() {
    let room = with_a_tag();
    room.parts.card.put("apps_data/findmy/a.keys", OTHER.as_bytes());
    room.parts.card.put("apps_data/findmy/z.keys", OTHER.as_bytes());
    let mut port = Port::new(&room);
    let open = |port: &mut Port<'_>| {
        // Up from the first row is the last one, and over it is the one that changes the tag.
        port.press(&[Key::Up, Key::Up, Key::Ok, Key::Ok]);
        port.wait(500);
        let names = port.device.rows().into_iter().map(|(name, _)| name).collect::<Vec<_>>();
        assert_eq!(names, ["a.keys", "test.keys", "z.keys"]);
    };
    open(&mut port);
    assert_eq!(port.device.selected(), "test.keys", "it is the one that is in use");
    port.press(&[Key::Up, Key::Ok]);
    assert_eq!(port.device.screen(), "find.file");
    // It is known after all of this was closed, too.
    port.press(&[Key::Back, Key::Back, Key::Back, Key::Back]);
    assert_eq!(port.device.screen(), "home.read");
    port.device.shell.open("find", None).expect("there is such a screen");
    port.wait(1000);
    open(&mut port);
    assert_eq!(port.device.selected(), "a.keys");
}

#[test]
fn a_program_puts_another_one_in_and_hears_where_the_old_one_is() {
    let room = with_a_tag();
    room.parts.card.put("apps_data/findmy/a.keys", OTHER.as_bytes());
    let mut port = Port::new(&room);
    port.press(&[Key::Ok]);
    let save = |path| Request::FindSave(FindSave { path, ..FindSave::default() });
    let mut put = |request: &Request<'_>| {
        port.world.jobs += 1;
        let order = port.device.ask(port.world.jobs, request, None)?;
        let Work::Find(work) = &order.work else { panic!("it is about the finder tag") };
        let mut replaced = Line::default();
        let mut tell = |one| {
            if let oxiflipper_area_find::Found::Replaced(file) = one {
                replaced = file;
            }
        };
        let ending = room.run(port.world.keeper.work(work, order.permit.as_ref(), "claude", &mut tell));
        port.device.shell.tell(order.number, Told::Over(ending.expect("it ends")));
        let mut old = String::new();
        let mut give = |reply: Reply<'_>| {
            if let Reply::FindSave(state) = reply {
                old = state.old.to_owned();
            }
        };
        let oxiflipper_pretend::Device { beacons, battery, .. } = &room.parts;
        oxiflipper_area_find::answer(beacons, battery.charge().percent, replaced.as_str(), request, &mut give)?;
        if let Some(Ending::Failed(code)) = ending { Err(code) } else { Ok(old) }
    };
    assert_eq!(put(&save("/ext/nothing.keys")), Err(ProblemCode::NotFound));
    assert_eq!(room.address(), Some(ADDRESS));
    let old = put(&save("/ext/apps_data/findmy/a.keys"));
    assert_eq!(old.as_deref(), Ok("/ext/apps_data/findmy/EF-1D-C2-BD-B1-2C_old.txt"));
    assert!(room.address().is_some_and(|address| address != ADDRESS), "the beacon of the person goes on with it");
    // Neither a file nor a signal, and both.
    assert_eq!(put(&Request::FindSave(FindSave::default())), Err(ProblemCode::Invalid));
    assert_eq!(port.device.screen(), "find", "whatever is open stays open");
}

#[test]
fn the_address_shows_only_after_the_person_asks_for_it() {
    let room = with_a_tag();
    let mut port = Port::new(&room);
    port.press(&[Key::Down, Key::Down, Key::Down, Key::Down]);
    let shown = |port: &mut Port<'_>| {
        port.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows[4].value.to_owned(),
            _ => panic!("these are rows"),
        })
    };
    assert_eq!(shown(&mut port), "Hidden");
    port.press(&[Key::Ok]);
    assert_eq!(shown(&mut port), "EF:1D:C2:BD:B1:2C");
}

/// The two folders where it would begin are gone.
#[test]
fn a_picker_begins_in_the_nearest_folder_that_is_there() {
    let room = Room::new(&[("Bag.keys", KEY)]);
    let mut port = Port::new(&room);
    port.press(&[Key::Ok, Key::Ok]);
    port.wait(500);
    assert_eq!(port.device.screen(), "files.pick");
    port.device.shell.look(0).lend(|screen| {
        let ScreenContent::Rows(rows) = screen.content else { panic!("it is a list") };
        let is_the_file = |text: &str| text.starts_with("Bag");
        assert!(rows.rows.iter().any(|row| row.text.is_some_and(|text| is_the_file(text.text))), "{:?}", rows.rows);
    });
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "find.source", "it is the first folder now, and Back leaves it");
}

/// What goes out at these minutes of an hour, with no screen about it.
fn heard_at(room: &Room, minutes: [u8; 4]) -> [Option<Address>; 4] {
    minutes.map(|minute| {
        room.parts.clock.set_date(Stamp { year: 2026, month: 12, day: 25, hour: 12, minute, second: 0 });
        room.minute();
        room.address()
    })
}

#[test]
fn the_keys_of_one_file_take_turns() {
    let room = Room::new(&[("apps_data/findmy/both.keys", &(KEY.to_owned() + OTHER))]);
    let mut port = Port::new(&room);
    add(&mut port);
    port.press(&[Key::Ok]);
    let heard = heard_at(&room, [30, 44, 45, 59]);
    assert!(heard[0] == heard[1] && heard[1] != heard[2] && heard[2] == heard[3], "{heard:?}");
    room.parts.card.pull_out();
    room.start();
    assert_eq!(heard_at(&room, [30, 44, 45, 59]), heard, "the device has them itself");
}

#[test]
fn a_file_with_more_keys_than_the_device_keeps_has_them_on_the_card() {
    // They only differ in the first letters.
    let key = |number: usize| {
        let letters =
            |at: usize| char::from(b'A' + u8::try_from(number / 26_usize.pow(at as u32) % 26).expect("a letter"));
        format!("Public key: {}{}{}CBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHA==\n", letters(0), letters(1), letters(2))
    };
    let room = Room::new(&[("apps_data/findmy/many.keys", &(0..900).map(key).collect::<String>())]);
    let mut port = Port::new(&room);
    add(&mut port);
    port.press(&[Key::Ok]);
    let quarters = [0, 15, 30, 45];
    let with_card = heard_at(&room, quarters);
    room.parts.card.pull_out();
    room.start();
    let without = heard_at(&room, quarters);
    for heard in [with_card, without] {
        assert!(heard.windows(2).all(|two| two[0].is_some() && two[0] != two[1]), "{heard:?}");
    }
    assert!(with_card.iter().all(|address| !without.contains(address)), "{with_card:?} {without:?}");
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
    // It opens on the one that is in use.
    port.press(&[Key::Up, Key::Ok]);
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
