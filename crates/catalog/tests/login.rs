// SPDX-License-Identifier: GPL-3.0-only

//! A login key from the first key pressed to the packets that a computer gets. The card, the chip, the cable and the
//! clock are pretend ones, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{End, Job, Needs, News, Runner, Why};
use oxiflipper_area_login::{self as login, job};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_hash::sha256;
use oxiflipper_ports::{Asking, Desk, Files, Slot, serve};
use oxiflipper_pretend::{KeyChip, Tasks};
use oxiflipper_protocol::oxi::{Effect, LoginResultState, ProblemCode, Reply, Request};
use oxiflipper_storage::{Fault, Storage};
use oxiflipper_u2f::{Hid, Packet};
use oxiflipper_ui::{Ending, Language, Lets, Order, Permit, SdCard, Told, Work as _, settings::LockAfter};

use crate::device;

use device::{Device, System};

const KEY: &str = "u2f/key.u2f";
const GITHUB: &str = "github.com";
/// A site that nobody knows.
const OTHER: &str = "https://login.example";

const YES: u16 = 0x9000;
const ASK_AGAIN: u16 = 0x6985;

/// What lives in a `static` of the firmware.
struct Room {
    device: oxiflipper_pretend::Device,
    jobs: Runner<Order<Work>, login::Found, 2>,
    asking: Asking,
    desks: [Desk; 2],
    chip: RefCell<KeyChip>,
    is_mounted: Cell<bool>,
}

impl Room {
    /// The card has no key, and neither does the chip.
    fn new() -> Self {
        Self {
            device: oxiflipper_pretend::Device::new(),
            jobs: Runner::new(),
            asking: Asking::new(),
            desks: [Desk::new(), Desk::new()],
            chip: RefCell::new(KeyChip { own: None, ..KeyChip::default() }),
            is_mounted: Cell::new(false),
        }
    }

    /// The device starts again, and has nothing that was only in its memory.
    fn restarts(&mut self) {
        *self = Self { device: self.device.clone(), chip: self.chip.clone(), ..Self::new() };
    }
}

/// The task that has the drivers.
async fn work(room: &Room) {
    let mut hid = Hid::new(0);
    let mut chip = room.chip.borrow().clone();
    loop {
        let (running, Order { work, permit, .. }) = room.jobs.next().await;
        let (stop, tell) = (running.stop(), running.tell::<login::Found>());
        let (clock, files) = (&room.device.clock, Files::new(&room.desks[0]));
        match work {
            Work::Login(login::Work::Serve { insists }) => {
                let parts = job::Parts {
                    cable: &mut room.device.cable.clone(),
                    files,
                    chip: &mut chip,
                    clock,
                    hid: &mut hid,
                    asking: &room.asking,
                };
                running.run(clock, || job::serve(parts, insists, stop, &tell)).await;
            }
            Work::Login(login::Work::Make { start }) => {
                let permit = permit.expect("a key of the person began it");
                assert_eq!(permit.effect(), Effect::Changes);
                running.run(clock, || job::make(files, &mut chip, clock, hid.room(), start, &permit, &tell)).await;
                *room.chip.borrow_mut() = chip.clone();
            }
            other => panic!("nobody asked for {}", other.name()),
        }
    }
}

/// All that is not the shell.
struct World<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    worker: usize,
    jobs: u32,
    /// The channel that the computer got.
    channel: u32,
}

struct Stage<'r> {
    device: Device,
    world: World<'r>,
}

impl World<'_> {
    /// Does what the firmware does each time that something may have changed.
    fn go_on(&mut self, device: &mut Device) {
        let Self { room, tasks, jobs, .. } = self;
        room.device.clock.set_time(room.device.clock.time().max(u64::from(device.now)));
        loop {
            tasks.settle();
            let mut is_quiet = true;
            while let Poll::Ready((number, news)) = room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
                is_quiet = false;
                match news {
                    News::Fact(found) => {
                        let is_question = matches!(found, login::Found::Asks(_));
                        device.shell.tell(number, Told::Found(Found::Login(found)));
                        if is_question {
                            room.asking.seen();
                        }
                    }
                    News::Ended(End { why, .. }) => {
                        let ending = if why.is_some() { Ending::Stopped } else { Ending::Done };
                        device.shell.tell(number, Told::Over(ending));
                    }
                    other => panic!("nothing here has a progress: {other:?}"),
                }
            }
            if let Some(number) = room.jobs.front() {
                if !device.shell.wants(number) && room.jobs.stop(number, Why::Person) {
                    is_quiet = false;
                }
                if room.asking.is_open() {
                    match device.shell.lets(number, Effect::Changes) {
                        Lets::NotYet => {}
                        answer => {
                            room.asking.give(matches!(answer, Lets::Yes(_)));
                            is_quiet = false;
                        }
                    }
                }
            }
            let next = device.order(|_| {
                let is_free = room.jobs.front().is_none();
                *jobs += u32::from(is_free);
                is_free.then_some(*jobs)
            });
            if let Some(order) = next {
                start(room, order);
                is_quiet = false;
            }
            if is_quiet {
                return;
            }
        }
    }
}

fn start(room: &Room, order: Order<Work>) {
    let effect = order.permit.as_ref().map_or(Effect::Listens, Permit::effect);
    let job = Job { number: order.number, effect, needs: Needs::NOTHING, work: order };
    room.jobs.start(job).unwrap_or_else(|_| panic!("nothing else runs"));
}

impl<'r> Stage<'r> {
    /// The device starts, and somebody opens the area.
    fn new(room: &'r Room) -> Self {
        let mut stage = Self::at_home(room);
        stage.device.shell.open("login", None).expect("it opens");
        stage.wait(1000);
        stage
    }

    fn at_home(room: &'r Room) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.desks[0], &room.desks[1]],
                Box::leak(Box::default()),
                &room.device.clock,
            )
            .await
        });
        let worker = tasks.add(work(room));
        let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
        device.shell.settings.lock.after = LockAfter::Never;
        // The clock of the room may have gone on since another start.
        device.now = room.device.clock.time() as u32;
        let mut stage = Self { device, world: World { room, tasks, worker, jobs: 0, channel: 0 } };
        stage.mount();
        stage
    }

    /// With a key on the card, and a computer at the cable.
    fn ready(room: &'r Room) -> Self {
        room.device.cable.plug_in();
        let mut stage = Self::new(room);
        stage.press(Key::Ok);
        stage.finds("Ready");
        stage.connect();
        stage
    }

    /// The card comes out, and the task of the card finds that.
    fn lose_card(&mut self) {
        let room = self.world.room;
        room.device.card.pull_out();
        self.world.tasks.add(async { Slot::new(&room.desks[1]).unmount().await });
        self.world.tasks.settle();
        self.device.shell.sd_card(SdCard::Missing);
    }

    /// The card is in the slot, as the task of the card finds it.
    fn mount(&mut self) {
        let Room { desks, is_mounted, .. } = self.world.room;
        is_mounted.set(false);
        self.world.tasks.add(async {
            is_mounted.set(Slot::new(&desks[1]).mount().await.is_ok());
        });
        self.world.tasks.settle();
        let card = if is_mounted.get() { SdCard::Ready { serial: 1, has_trash: false } } else { SdCard::Missing };
        self.device.shell.sd_card(card);
    }

    fn wait(&mut self, milliseconds: u32) {
        let Self { device, world } = self;
        device.wait_and(milliseconds, &mut |device| world.go_on(device));
    }

    fn press(&mut self, key: Key) {
        let Self { device, world } = self;
        device.press_for(key, 50, &mut |device| world.go_on(device));
    }

    fn hold(&mut self, key: Key) {
        let Self { device, world } = self;
        device.press_for(key, oxiflipper_design::HOLD, &mut |device| world.go_on(device));
    }

    fn sees(&mut self) -> String {
        self.device.screen()
    }

    /// The computer that is at the cable finds the key, or there is none.
    fn finds(&mut self, words: &str) {
        self.wait(1000);
        assert!(self.sees() == "login" && self.reads().contains(words), "{}", self.reads());
    }

    /// What `login.read` says, and who asks.
    fn state(&self) -> (LoginResultState, String) {
        let mut state = None;
        let is_open = self.device.shell.answer(&Request::LoginRead, &mut |reply| {
            let Reply::LoginRead(result) = reply else { panic!("it answers something else") };
            state = Some((result.state, result.site.to_owned()));
        });
        assert_eq!(is_open, state.is_some());
        state.unwrap_or_default()
    }

    /// What the person reads.
    fn reads(&mut self) -> String {
        format!("{:?}", self.device.shell.look(0))
    }

    /// Sends one message to the key, and gives what comes back within a moment.
    fn say(&mut self, channel: u32, command: u8, data: &[u8]) -> Vec<u8> {
        self.send(channel, command, data);
        self.wait(100);
        self.hear()
    }

    fn send(&mut self, channel: u32, command: u8, data: &[u8]) {
        let mut head = [0; 64];
        head[..4].copy_from_slice(&channel.to_be_bytes());
        head[4] = 0x80 | command;
        head[5..7].copy_from_slice(&(data.len() as u16).to_be_bytes());
        let (start, rest) = data.split_at(data.len().min(57));
        head[7..7 + start.len()].copy_from_slice(start);
        let mut packets: Vec<Packet> = vec![head];
        for (place, data) in rest.chunks(59).enumerate() {
            let mut packet = [0; 64];
            packet[..4].copy_from_slice(&channel.to_be_bytes());
            packet[4] = place as u8;
            packet[5..5 + data.len()].copy_from_slice(data);
            packets.push(packet);
        }
        self.world.room.device.cable.send(packets);
    }

    /// The one answer that came, or nothing.
    fn hear(&mut self) -> Vec<u8> {
        let packets = self.world.room.device.cable.take();
        let Some((first, rest)) = packets.split_first() else { return Vec::new() };
        let length = usize::from(u16::from_be_bytes([first[5], first[6]]));
        let mut data = first[7..].to_vec();
        rest.iter().for_each(|packet| data.extend(&packet[5..]));
        data.truncate(length);
        data
    }

    fn connect(&mut self) {
        let answer = self.say(u32::MAX, 0x06, &[7; 8]);
        self.world.channel = u32::from_be_bytes(answer[8..12].try_into().expect("a channel"));
    }

    /// Asks as a browser does, and gives the status and what comes with it.
    fn ask(&mut self, request: &[u8]) -> (u16, Vec<u8>) {
        let mut answer = self.say(self.world.channel, 0x03, request);
        let status = answer.split_off(answer.len().saturating_sub(2));
        (u16::from_be_bytes(status.try_into().expect("an answer")), answer)
    }

    /// Asks again and again, for as long.
    fn insist(&mut self, request: &[u8], milliseconds: u32) {
        for _ in 0..milliseconds / 200 {
            assert_eq!(self.ask(request).0, ASK_AGAIN);
            self.wait(100);
        }
    }

    /// The person agrees to what a site wants, once they read it.
    fn allows(&mut self, request: &[u8]) -> Vec<u8> {
        self.insist(request, 1000);
        self.press(Key::Ok);
        let (status, data) = self.ask(request);
        assert_eq!(status, YES);
        data
    }

    /// Adds the key to a site, and gives the handle that the site keeps.
    fn is_added_to(&mut self, site: &str) -> Vec<u8> {
        let data = self.allows(&register(site));
        assert_eq!(self.sees(), "login.added");
        let length = usize::from(data[66]);
        data[67..67 + length].to_vec()
    }
}

/// What a browser sends to add a key.
fn register(site: &str) -> Vec<u8> {
    [&[0, 1, 0, 0, 0, 0, 64][..], &[9; 32], &sha256(&[site.as_bytes()]), &[0, 0]].concat()
}

/// What it sends to log in. With `asks` a person has to agree.
fn sign_in(site: &str, handle: &[u8], asks: bool) -> Vec<u8> {
    let (how, length) = (if asks { 3 } else { 8 }, 65 + handle.len() as u8);
    let head = [0, 2, how, 0, 0, 0, length];
    [&head[..], &[9; 32], &sha256(&[site.as_bytes()]), &[handle.len() as u8], handle, &[0, 0]].concat()
}

/// The number that goes up with each signature.
fn count(signature: &[u8]) -> u32 {
    u32::from_be_bytes(signature[1..5].try_into().expect("a counter"))
}

#[test]
fn a_new_key_is_made_added_to_a_site_and_logs_in_there() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    // Nothing is made on arrival.
    assert_eq!(stage.sees(), "login.make");
    stage.wait(5000);
    assert!(room.device.card.names("").is_empty() && room.chip.borrow().own.is_none() && !room.device.cable.is_key());

    stage.press(Key::Ok);
    assert_eq!(stage.sees(), "login");
    assert!(room.device.card.file(KEY).is_some() && room.chip.borrow().own.is_some() && room.device.cable.is_key());
    assert!(stage.reads().contains("Plug in the cable"));
    room.device.cable.plug_in();
    stage.finds("Ready");

    stage.connect();
    stage.insist(&register(GITHUB), 400);
    assert_eq!(stage.sees(), "login.add");
    assert!(stage.reads().contains(GITHUB));
    let handle = stage.is_added_to(GITHUB);
    // It says something to read, so it stays.
    stage.wait(5000);
    assert_eq!(stage.sees(), "login.added");
    stage.press(Key::Ok);
    assert_eq!(stage.sees(), "login");

    let request = sign_in(GITHUB, &handle, true);
    stage.insist(&request, 400);
    assert_eq!(stage.sees(), "login.ask");
    let first = stage.allows(&request);
    assert_eq!((stage.sees().as_str(), first[0]), ("login.done", 1));
    let points = stage.device.shell.home.dolphin.points();
    stage.wait(1500);
    assert_eq!(stage.sees(), "login");
    assert!(count(&stage.allows(&request)) > count(&first));

    // A signature that needs nobody is made, says that nobody agreed, and is not kept from the person.
    stage.wait(1500);
    let (status, alone) = stage.ask(&sign_in(GITHUB, &handle, false));
    assert_eq!((status, alone[0], stage.sees().as_str()), (YES, 0, "login.alone"));
    // The dolphin counts what the person agreed to: the second login, and not this one.
    assert_eq!(stage.device.shell.home.dolphin.points(), points + 3);
    stage.wait(1000);
    stage.press(Key::Down);
    assert!(stage.sees() == "login.about" && stage.reads().contains("Logins"));
}

#[test]
fn a_yes_is_for_one_question_of_one_site() {
    let room = Room::new();
    let mut stage = Stage::ready(&room);
    // One that comes right before OK goes down was not read.
    stage.ask(&register(GITHUB));
    stage.press(Key::Ok);
    assert_eq!(stage.ask(&register(GITHUB)).0, ASK_AGAIN);
    // The program that asked went away, and another one is there as the person agrees.
    stage.insist(&register(GITHUB), 1000);
    stage.wait(1000);
    assert_eq!(stage.sees(), "login.expired");
    stage.ask(&register(OTHER));
    assert!(stage.sees() == "login.add" && stage.reads().contains("Unknown site"));
    stage.press(Key::Ok);
    assert_eq!(stage.ask(&register(OTHER)).0, ASK_AGAIN);
    // The yes to this one is good for no other.
    stage.insist(&register(OTHER), 1000);
    stage.press(Key::Ok);
    assert_eq!(stage.ask(&register(GITHUB)).0, ASK_AGAIN);
    // Nobody came for that yes, so it is gone.
    stage.wait(2000);
    assert_eq!(stage.sees(), "login.expired");
    assert_eq!(stage.ask(&register(OTHER)).0, ASK_AGAIN);
}

#[test]
fn after_a_no_the_site_has_to_be_quiet_before_it_asks_again() {
    let room = Room::new();
    let mut stage = Stage::ready(&room);
    let handle = stage.is_added_to(OTHER);
    let request = sign_in(OTHER, &handle, true);
    stage.insist(&request, 1000);
    stage.press(Key::Back);
    assert_eq!(stage.sees(), "login");
    for _ in 0..40 {
        let (status, _) = stage.ask(&request);
        assert!(status != YES && stage.sees() == "login", "{status:04X}");
        stage.wait(100);
    }
    // Another one may ask.
    stage.ask(&register(GITHUB));
    assert_eq!(stage.sees(), "login.add");
    stage.wait(6000);
    stage.ask(&request);
    assert_eq!(stage.sees(), "login.ask");
    // The second Back leaves.
    stage.wait(800);
    stage.press(Key::Back);
    stage.press(Key::Back);
    assert!(stage.sees().starts_with("home") && !room.device.cable.is_key());
}

#[test]
fn a_cable_that_comes_out_takes_the_question_with_it() {
    let room = Room::new();
    let mut stage = Stage::ready(&room);
    stage.insist(&register(GITHUB), 1000);
    room.device.cable.pull_out();
    stage.wait(100);
    assert_eq!(stage.sees(), "login.lost");
    room.device.cable.plug_in();
    stage.finds("Ready");
    stage.connect();
    assert_eq!(stage.ask(&register(GITHUB)).0, ASK_AGAIN);

    // It is in again before anybody looked. The program that asked is of the computer before.
    stage.wait(500);
    room.device.cable.pull_out();
    room.device.cable.plug_in();
    stage.wait(100);
    assert_eq!(stage.sees(), "login.lost");
    stage.finds("Ready");
}

#[test]
fn a_program_that_left_before_its_answer_did_not_log_in() {
    let room = Room::new();
    let mut stage = Stage::ready(&room);
    stage.insist(&register(GITHUB), 1000);
    stage.press(Key::Ok);
    room.device.cable.set_deaf(true);
    stage.send(stage.world.channel, 0x03, &register(GITHUB));
    stage.wait(2000);
    assert_eq!(stage.sees(), "login.expired");
    room.device.cable.set_deaf(false);
    stage.connect();
    assert_eq!(stage.ask(&register(GITHUB)).0, ASK_AGAIN);
}

#[test]
fn somebody_else_who_gets_the_cable_ends_it_with_their_name() {
    let room = Room::new();
    let mut stage = Stage::ready(&room);
    stage.insist(&register(GITHUB), 1000);
    room.device.cable.take_over("Keyboard");
    stage.wait(100);
    assert!(stage.sees() == "login.taken" && stage.reads().contains("Keyboard"));
    assert!(room.jobs.front().is_none() && !room.device.cable.is_key());
    stage.wait(1000);
    stage.press(Key::Down);
    stage.press(Key::Ok);
    stage.finds("Ready");
}

#[test]
fn a_card_that_is_out_is_waited_for() {
    let mut room = Room::new();
    let mut stage = Stage::ready(&room);
    let handle = stage.is_added_to(GITHUB);
    let request = sign_in(GITHUB, &handle, true);
    stage.press(Key::Ok);
    stage.lose_card();
    stage.wait(3000);
    assert!(stage.sees() == "sdcard.gone" && !room.device.cable.is_key());
    room.device.card.put_in();
    stage.mount();
    stage.wait(1000);
    assert_eq!(stage.sees(), "login");
    stage.connect();
    stage.allows(&request);

    // It comes out as the site asks, and nobody knows it yet. No signature goes out that the card has not counted.
    stage.wait(1500);
    stage.insist(&request, 1000);
    room.device.card.pull_out();
    stage.press(Key::Ok);
    assert!(stage.ask(&request).0 != YES);
    stage.lose_card();
    assert_eq!(stage.sees(), "sdcard.gone");

    drop(stage);
    room.restarts();
    let mut stage = Stage::new(&room);
    assert_eq!(stage.sees(), "sdcard.missing");
    room.device.card.put_in();
    stage.mount();
    stage.wait(1000);
    assert_eq!(stage.sees(), "login");
}

#[test]
fn a_key_that_does_not_open_is_never_lost_without_a_yes() {
    let room = Room::new();
    room.device.card.put(KEY, b"Filetype: something else\nVersion: 1\n");
    room.device.cable.plug_in();
    let before = room.device.card.file(KEY);
    let mut stage = Stage::new(&room);
    assert!(stage.sees() == "login.broken" && !room.device.cable.is_key());
    // An agent does not decide this.
    stage.press(Key::Ok);
    stage.wait(100);
    stage.press(Key::Down);
    stage.wait(100);
    assert_eq!(stage.sees(), "login.replace");
    assert_eq!(stage.device.shell.press_key(0, Key::Ok, true), Err(ProblemCode::Refused));
    // One press does not either.
    stage.press(Key::Ok);
    assert_eq!(stage.sees(), "login.replace");
    stage.press(Key::Back);
    // The first Back after it did something would only stop it.
    stage.wait(5000);
    stage.press(Key::Down);
    assert_eq!(stage.sees(), "login.broken.details");
    stage.press(Key::Back);
    stage.wait(100);
    assert!(room.device.card.file(KEY) == before && room.chip.borrow().own.is_none());

    stage.press(Key::Ok);
    stage.press(Key::Down);
    stage.hold(Key::Ok);
    stage.finds("Ready");
    assert_eq!(stage.sees(), "login");
    assert_eq!(room.device.card.file("u2f/key.u2f.old"), before);
    assert!(room.device.card.file(KEY) != before);
    stage.connect();
    stage.is_added_to(GITHUB);
}

#[test]
fn a_count_that_does_not_open_costs_no_login() {
    const COUNT: &str = "u2f/cnt.u2f";
    let mut room = Room::new();
    room.device.cable.plug_in();
    let mut stage = Stage::new(&room);
    stage.press(Key::Ok);
    let key = room.device.card.file(KEY);
    drop(stage);
    room.restarts();
    room.device.card.put(COUNT, b"Filetype: Flipper U2F Counter File\nVersion: 3\n");
    let mut stage = Stage::new(&room);
    assert_eq!(stage.sees(), "login.broken");
    stage.wait(100);
    stage.press(Key::Ok);
    stage.finds("Ready");
    assert_eq!(stage.sees(), "login");
    assert!(key.is_some() && room.device.card.file(KEY) == key);
    assert!(room.device.card.file("u2f/cnt.u2f.old").is_some());
}

#[test]
fn whoever_uses_the_cable_keeps_it_until_the_person_says_so() {
    let mut room = Room::new();
    drop(Stage::ready(&room));
    room.restarts();
    room.device.cable.set_user("oxi on laptop");
    let mut stage = Stage::new(&room);
    assert!(stage.sees() == "login.taken" && stage.reads().contains("oxi on laptop"));
    // It is about to press what is first.
    stage.press(Key::Ok);
    assert!(stage.sees().starts_with("home") && room.device.cable.has_user());

    stage.device.shell.open("login", None).expect("it opens");
    stage.wait(1000);
    stage.press(Key::Down);
    stage.press(Key::Ok);
    stage.finds("Ready");
    assert!(room.device.cable.is_key() && !room.device.cable.has_user());
}

#[test]
fn it_is_a_key_only_while_it_is_open_and_stays_open_for_as_long_as_the_person_wants() {
    let room = Room::new();
    let mut stage = Stage::ready(&room);
    stage.device.shell.settings.lock.after = LockAfter::Seconds10;
    stage.wait(120_000);
    assert!(room.device.cable.is_key() && !stage.device.shell.is_locked() && !stage.device.shell.is_lit());
    stage.ask(&register(GITHUB));
    assert!(stage.sees() == "login.add" && stage.device.shell.is_lit());
    stage.device.shell.lock();
    stage.wait(100);
    assert!(!room.device.cable.is_key());
}

#[test]
fn a_program_opens_it_and_never_says_yes_there() {
    let mut room = Room::new();
    drop(Stage::ready(&room));
    room.restarts();
    let mut stage = Stage::at_home(&room);
    assert_eq!(stage.state(), (LoginResultState::Closed, String::new()));
    stage.world.jobs += 1;
    let order = stage.device.ask(stage.world.jobs, &Request::LoginOpen, None).expect("it opens");
    start(&room, order);
    stage.finds("Ready");
    assert!(room.device.cable.is_key());
    assert_eq!(stage.state(), (LoginResultState::Ready, String::new()));

    stage.connect();
    stage.insist(&register(GITHUB), 1000);
    assert_eq!(stage.state(), (LoginResultState::Asks, GITHUB.to_owned()));
    assert_eq!(stage.device.shell.press_key(0, Key::Ok, false), Err(ProblemCode::Refused));
    assert_eq!(stage.ask(&register(GITHUB)).0, ASK_AGAIN);
    stage.press(Key::Ok);
    assert_eq!(stage.ask(&register(GITHUB)).0, YES);
}

/// The device locks, or its power goes, as a login is answered. The key still opens, and the counter never goes back: a
/// site takes a lower one for a copy of the key.
#[test]
fn a_login_that_is_cut_anywhere_leaves_a_key_that_logs_in() {
    for has_power in [true, false] {
        for steps in 0.. {
            let mut room = Room::new();
            let mut stage = Stage::ready(&room);
            let handle = stage.is_added_to(GITHUB);
            let request = sign_in(GITHUB, &handle, true);
            let mut newest = count(&stage.allows(&request));
            stage.wait(1500);
            stage.insist(&request, 1000);
            stage.press(Key::Ok);
            stage.send(stage.world.channel, 0x03, &request);
            let is_over = (0..steps).any(|_| !stage.world.tasks.step());
            if has_power {
                stage.device.shell.lock();
                stage.wait(100);
            } else {
                stage.world.tasks.drop(stage.world.worker);
            }
            let place = format!("power: {has_power}, after {steps}");
            assert!(!room.device.cable.is_key(), "{place}");
            let cut = stage.hear();
            if cut.ends_with(&YES.to_be_bytes()) {
                newest = count(&cut);
            }
            drop(stage);

            room.restarts();
            let mut stage = Stage::new(&room);
            assert_eq!(stage.sees(), "login", "{place}");
            stage.connect();
            assert!(count(&stage.allows(&request)) > newest, "{place}");
            if is_over {
                assert!(steps > 10, "it was cut at {steps} places only");
                break;
            }
        }
    }
}

/// A very old firmware kept the key somewhere else. The sites that know it go on knowing it, also when the power goes as it
/// is taken over, and a key that is in use is never exchanged for it.
#[test]
fn a_key_of_a_very_old_firmware_is_taken_over() {
    let (old_key, old_counter) = (".int/.key.u2f", ".int/.cnt.u2f");
    let mut made = Room::new();
    let mut stage = Stage::ready(&made);
    let handle = stage.is_added_to(GITHUB);
    let request = sign_in(GITHUB, &handle, true);
    let newest = count(&stage.allows(&request));
    drop(stage);
    let card = &made.device.card;
    let [key, counter] = [KEY, "u2f/cnt.u2f"].map(|path| card.file(path).expect("it is there"));

    for writes in 0.. {
        let mut room = Room::new();
        room.chip = made.chip.clone();
        room.device.card.put(old_key, &key);
        room.device.card.put(old_counter, &counter);
        room.device.cable.plug_in();
        let before = room.device.card.written();
        room.device.card.fail_after(writes, Fault::Gone);
        drop(Stage::new(&room));
        let is_over = room.device.card.written() - before < writes;

        room.device.card.heal();
        room.restarts();
        let mut stage = Stage::new(&room);
        assert_eq!(stage.sees(), "login", "after {writes}");
        stage.connect();
        assert!(count(&stage.allows(&request)) > newest, "after {writes}");
        assert!(room.device.card.file(old_key).is_none() && room.device.card.file(old_counter).is_none());
        if is_over {
            assert!(writes > 2, "it was cut at {writes} places only");
            break;
        }
    }

    // Another key is there by now.
    made.device.card.put(old_key, b"an old one");
    made.restarts();
    assert_eq!(Stage::new(&made).sees(), "login");
    assert_eq!(made.device.card.file(KEY), Some(key));
    assert!(made.device.card.file(old_key).is_some());
}
