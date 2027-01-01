// SPDX-License-Identifier: GPL-3.0-only

//! An area from the first key to the pulses that leave and the file that stays, with keys and with a program. The card,
//! the ears and the light are pretend ones, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, News, Runner, Why};
use oxiflipper_area_files as files;
use oxiflipper_area_home as home;
use oxiflipper_area_infrared as infrared;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{HOLD, Key, Line, Text, Turn};
use oxiflipper_infrared::{Decoder, Index, Message, Protocol, Raw, SILENCE, Signal};
use oxiflipper_ports::{self as ports, Desk, Files, Late, Pin, Sender, Slot, Taken, serve};
use oxiflipper_pretend::{Ear, Play, Small, Tasks};
use oxiflipper_protocol::oxi::{
    Effect, InfraredEdit, InfraredEditChange, InfraredFacts, InfraredLibraries, InfraredLibrariesResult,
    InfraredListen, InfraredSave, InfraredSaveResult, InfraredSend, InfraredSignals, InfraredTry, InfraredTryResult,
    JobFound, ProblemCode, Request, ScreenContent, ScreenSays, SignalSend, SignalSendResult,
};
use oxiflipper_signal::{Carrier, Decoder as _, Level, Pulse};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{
    App as _, By, Ending, Language, OPEN, Order, Place, SdCard, Target, Ticket, Told, Work as _, settings::Units,
};

use crate::device;

use device::{Device, Held, System};

const TV: &str = "/ext/infrared/TV.ir";
/// Where a computer finds it on the card.
const ON_CARD: &str = "infrared/TV.ir";
/// Written as Momentum does it: a pad has a place for the first five of its buttons.
const FILE: &str = "Filetype: IR signals file
Version: 1
#
name: Power
type: parsed
protocol: NEC
address: 04 00 00 00
command: 08 00 00 00
#
name: Vol_up
type: parsed
protocol: NEC
address: 04 00 00 00
command: 02 00 00 00
#
name: Vol_dn
type: parsed
protocol: NEC
address: 04 00 00 00
command: 03 00 00 00
#
name: Mute
type: parsed
protocol: NEC
address: 04 00 00 00
command: 09 00 00 00
#
name: Ok
type: parsed
protocol: SIRC
address: 01 00 00 00
command: 65 00 00 00
#
name: Netflix
type: raw
frequency: 38000
duty_cycle: 0.330000
data: 500 600 500 700 500
";

/// The remotes of three TVs. The first two switch on with the same signal.
const LIBRARY: &str = "Filetype: IR library file
Version: 1
#
# Model: One
#
name: Power
type: parsed
protocol: NEC
address: 01 00 00 00
command: 01 00 00 00
#
# Model: Two
#
name: Power
type: parsed
protocol: NEC
address: 01 00 00 00
command: 01 00 00 00
#
# Model: Three
#
name: Power
type: parsed
protocol: NEC
address: 07 00 00 00
command: 02 00 00 00
#
name: Mute
type: raw
frequency: 38000
duty_cycle: 0.330000
data: 500 600 500 700 500
#
name: Vol_up
type: parsed
protocol: NEC
address: 07 00 00 00
command: 03 00 00 00
";

/// What lives in a `static` of the firmware.
struct Room {
    pretend: oxiflipper_pretend::Device,
    jobs: Runner<Order<Work>, infrared::Found, 2>,
    /// What the works of the area keep, which the shell gets back when the job is over.
    kept: RefCell<Option<(Place, Held)>>,
    /// The part whose code does the work, as whoever loads it knows.
    part: Cell<u8>,
    desks: [Desk; 2],
    is_mounted: Cell<bool>,
    /// How the last job ended.
    ending: Cell<Option<Ending>>,
    /// Who let each of those that sent do it.
    senders: RefCell<Vec<By>>,
    light: Cell<infrared::Light>,
    /// Where each of them went out, and whether there were 5 V on the header.
    lit: RefCell<Vec<(infrared::Light, bool)>>,
}

/// Notes what the emitter lights. The light of a module is out once somebody else has its pin.
struct Noted<'r> {
    emitter: oxiflipper_pretend::Emitter,
    room: &'r Room,
}

impl Noted<'_> {
    fn has_light(&mut self) -> bool {
        let has_light =
            self.room.light.get() == infrared::Light::Inside || self.room.pretend.header.pins.drives(Pin::A7).is_some();
        if !has_light {
            ports::Emitter::rest(&mut self.emitter);
        }
        has_light
    }
}

impl ports::Emitter for Noted<'_> {
    fn start(&mut self, carrier: Carrier) {
        self.room.lit.borrow_mut().push((self.room.light.get(), self.room.pretend.header.power.is_on()));
        self.emitter.start(carrier);
    }

    fn poll_play(&mut self, cx: &mut Context<'_>, pulses: &[Pulse]) -> Poll<Result<usize, Late>> {
        if self.has_light() { self.emitter.poll_play(cx, pulses) } else { Poll::Ready(Err(Late)) }
    }

    fn poll_left(&mut self, cx: &mut Context<'_>, microseconds: u32) -> Poll<Result<(), Late>> {
        if self.has_light() { self.emitter.poll_left(cx, microseconds) } else { Poll::Ready(Err(Late)) }
    }

    fn rest(&mut self) {
        self.emitter.rest();
    }
}

/// The task that has the drivers.
async fn work(room: &Room) {
    loop {
        let (running, Order { work, permit, .. }) = room.jobs.next().await;
        let Work::Infrared(work) = work else { panic!("it is of the infrared area") };
        let (stop, tell) = (running.stop(), running.tell());
        let mut ear = room.pretend.ear.clone();
        let mut emitter = Noted { emitter: room.pretend.emitter.clone(), room };
        let oxiflipper_pretend::Header { mut pins, mut power, .. } = room.pretend.header.clone();
        let out = permit.as_ref().filter(|permit| permit.effect() == Effect::Sends).map(|permit| {
            room.senders.borrow_mut().push(permit.by());
            let sender = Sender::new(&mut emitter, permit, stop);
            infrared::Out { sender, light: &room.light, power: &mut power, permit }
        });
        let clock = &room.pretend.clock;
        let ports =
            infrared::Ports { files: Files::new(&room.desks[0]), ear: Some(&mut ear), out, pins: &mut pins, clock };
        let mut kept = room.kept.take().expect("it came with the job");
        let Held::Infrared(held) = &mut kept.1 else { panic!("it is of another area") };
        let part = room.part.get();
        let begin = async || match part {
            0 => infrared::run(&work, ports, held, stop, &tell).await,
            1 => infrared::run_learning(&work, ports, held, stop, &tell).await,
            2 => infrared::run_universal(&work, ports, held, stop, &tell).await,
            3 => infrared::run_editing(&work, ports, held, stop, &tell).await,
            4 => infrared::run_saving(&work, ports, held, stop, &tell).await,
            6 => infrared::run_collecting(&work, ports, held, stop, &tell).await,
            _ => infrared::run_agent(&work, ports, held, stop, &tell).await,
        };
        room.ending.set(running.run(clock, begin).await);
        *room.kept.borrow_mut() = Some(kept);
    }
}

/// Whoever runs the work: it asks after every key and every tick, and has one work at a time.
struct Port {
    device: Device,
    world: World,
}

/// All that is not the shell.
struct World {
    room: &'static Room,
    tasks: Tasks<'static>,
    going: Option<Going>,
    /// How many there were.
    jobs: u32,
    has_card: bool,
    /// What the work that goes on ends with whatever it does, or the next one.
    ends_with: Option<Ending>,
    /// The next work finds this many things, and then goes on with no end.
    hangs_after: Option<usize>,
    /// The silence after what was heard did not come yet.
    is_cut: bool,
    /// How much of what was sent nobody asks about any more.
    seen: usize,
    /// How often a task went on, which it does for each question to the card.
    steps: usize,
}

struct Going {
    number: u32,
    name: String,
    by: By,
    /// How it stops: a command goes out whole, also when its key is up before it begins.
    why: Why,
    /// It was told to stop.
    is_told: bool,
    hangs_after: Option<usize>,
}

impl World {
    fn new() -> Self {
        let room: &'static Room = Box::leak(Box::new(Room {
            pretend: oxiflipper_pretend::Device::new(),
            jobs: Runner::new(),
            kept: RefCell::default(),
            part: Cell::new(0),
            desks: [Desk::new(), Desk::new()],
            is_mounted: Cell::new(false),
            ending: Cell::new(None),
            senders: RefCell::default(),
            light: Cell::default(),
            lit: RefCell::default(),
        }));
        let mut tasks = Tasks::new();
        tasks.add(async move {
            let storage = RefCell::new(Storage::new(room.pretend.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.desks[0], &room.desks[1]],
                Box::leak(Box::default()),
                &room.pretend.clock,
            )
            .await
        });
        tasks.add(work(room));
        let mut world = Self {
            room,
            tasks,
            going: None,
            jobs: 0,
            has_card: true,
            ends_with: None,
            hangs_after: None,
            is_cut: false,
            seen: 0,
            steps: 0,
        };
        world.put(ON_CARD, FILE);
        world
    }

    /// A computer puts a file on the card.
    fn put(&mut self, path: &str, text: &str) {
        self.put_bytes(path, text.as_bytes());
    }

    fn put_bytes(&mut self, path: &str, bytes: &[u8]) {
        let room = self.room;
        room.pretend.card.put(path, bytes);
        room.is_mounted.set(false);
        self.tasks.add(async move {
            room.is_mounted.set(Slot::new(&room.desks[1]).mount().await.is_ok());
        });
        self.tasks.settle();
        assert!(room.is_mounted.get());
    }

    fn pull_out_the_card(&mut self) {
        self.has_card = false;
        self.room.pretend.card.pull_out();
    }

    /// The same one goes in again, and whoever has it finds out what is on it.
    fn put_in_the_card(&mut self, device: &mut Device) {
        self.has_card = true;
        self.room.pretend.card.put_in();
        self.put("infrared/notes.txt", "");
        device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    }

    fn begin(&mut self, order: Order<Work>, device: &mut Device) {
        let (number, work, by) = (order.number, order.work.clone(), order.by);
        let name = work.name().to_owned();
        if let Some(ending) = self.ends_with.take() {
            device.shell.tell(number, Told::Over(ending));
            return;
        }
        let hangs_after = self.hangs_after.take();
        let work = match &work {
            // Where a person who uses remotes begins.
            Work::Home(_) => {
                let target = Target::Place(Text::of("infrared"));
                for seen in [home::Seen::Row { index: 0, target, is_there: true }, home::Seen::Count(1)] {
                    device.shell.tell(number, Told::Found(Found::Home(home::Found::Row(seen))));
                }
                device.shell.tell(number, Told::Over(Ending::Done));
                return;
            }
            Work::Files(files::Work::List { folder, from, show }) => {
                let is_over = self.list(folder.as_str(), from, show, number, hangs_after, device);
                self.going = (!is_over).then_some(Going {
                    number,
                    name,
                    by,
                    why: Why::Person,
                    is_told: false,
                    hangs_after: Some(0),
                });
                return;
            }
            Work::Infrared(work) => work,
            _ => panic!("nothing else has any work"),
        };
        let effect = work.effect();
        let why = if effect == Effect::Sends { Why::LetGo } else { Why::Person };
        let needs = work.needs();
        let kept = device.shell.lend(order.place).expect("nobody else has it");
        *self.room.kept.borrow_mut() = Some((order.place, kept));
        self.room.part.set(device.part);
        self.room.jobs.start(Job { number, effect, needs, work: order }).expect("nothing else runs");
        self.going = Some(Going { number, name, by, why, is_told: false, hangs_after });
    }

    /// Whether that was all.
    fn list(
        &self,
        folder: &str,
        from: &files::From,
        show: &files::Show,
        number: u32,
        hangs_after: Option<usize>,
        device: &mut Device,
    ) -> bool {
        let there: Result<&[_], _> = match folder {
            _ if !self.has_card => Err(ProblemCode::NoCard),
            "/ext/infrared" => Ok(&[("TV.ir", false), ("notes.txt", false), ("attic", true), (".draft.ir", false)]),
            "/ext/infrared/attic" => Ok(&[]),
            _ => Err(ProblemCode::NotFound),
        };
        let is_shown =
            |(name, is_folder): &&(&str, bool)| *is_folder || (show.files.have(name) && !name.starts_with('.'));
        let mut rows: Vec<_> = there.unwrap_or_default().iter().filter(is_shown).collect();
        rows.sort_by_key(|(_, is_folder)| !is_folder);
        if there.is_ok() {
            let at = match from {
                files::From::Name { name, .. } => rows.iter().position(|(row, _)| *row == name.as_str()).unwrap_or(0),
                _ => 0,
            };
            let window = files::Found::Window { first: 0, total: rows.len(), at };
            device.shell.tell(number, Told::Found(Found::Files(window)));
        }
        for (name, is_folder) in rows.into_iter().take(hangs_after.unwrap_or(usize::MAX)) {
            let found = files::Found::Row { name: Line::of(name), is_folder: *is_folder, id: 0 };
            device.shell.tell(number, Told::Found(Found::Files(found)));
        }
        if hangs_after.is_none() {
            device.shell.tell(number, Told::Over(there.map_or_else(Ending::Failed, |_| Ending::Done)));
        }
        hangs_after.is_none()
    }

    /// Does all that there is to do now.
    fn run(&mut self, device: &mut Device) {
        self.run_until(device, |_| false);
    }

    /// Until it is so or nothing happens any more.
    fn run_until(&mut self, device: &mut Device, is_so: impl Fn(&Self) -> bool) {
        self.room.pretend.clock.set_time(device.now.into());
        while !is_so(self) {
            if self.going.is_none() {
                let begin = |_: &Ticket| {
                    self.jobs += 1;
                    Some(self.jobs)
                };
                let Some(order) = device.next(begin) else { return };
                self.begin(order, device);
                continue;
            }
            if !self.go_on(device) {
                return;
            }
        }
    }

    /// One turn, and whether anything happened.
    fn go_on(&mut self, device: &mut Device) -> bool {
        let Some(going) = &mut self.going else { return false };
        let number = going.number;
        let has_job = self.room.jobs.front() == Some(number);
        if self.ends_with.is_some() && device.shell.wants(number) {
            self.ends_with.take().map(|ending| device.shell.tell(number, Told::Over(ending)));
        }
        if !device.shell.wants(number) {
            going.hangs_after = None;
            if !has_job {
                device.shell.tell(number, Told::Over(Ending::Stopped));
                self.going = None;
                return true;
            }
            if !std::mem::replace(&mut going.is_told, true) {
                self.room.jobs.stop(number, going.why);
            }
        }
        if going.hangs_after == Some(0) {
            return false;
        }
        match self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready((_, News::Fact(found))) => {
                going.hangs_after = going.hangs_after.map(|left| left - 1);
                device.shell.tell(number, Told::Found(Found::Infrared(found)));
            }
            Poll::Ready((_, News::Progress(progress))) => {
                device.shell.tell(number, Told::Progress { done: progress.done, total: progress.total });
            }
            Poll::Ready((_, News::Ended(_))) => {
                let ending = self.room.ending.take().unwrap_or(Ending::Stopped);
                if let Some((place, kept)) = self.room.kept.take() {
                    device.shell.give_back(place, kept);
                }
                device.shell.tell(number, Told::Over(ending));
                self.going = None;
            }
            Poll::Pending => {
                self.steps += 1;
                return self.tasks.step();
            }
        }
        true
    }

    /// What went out since the last [`World::forget`].
    fn plays(&self) -> Vec<Play> {
        self.room.pretend.emitter.plays().split_off(self.seen)
    }

    fn forget(&mut self) {
        self.seen = self.room.pretend.emitter.plays().len();
        self.room.senders.borrow_mut().clear();
    }

    fn senders(&self) -> Vec<By> {
        self.room.senders.borrow().clone()
    }

    fn file(&self, path: &str) -> Option<String> {
        self.room.pretend.card.file(path).map(|bytes| String::from_utf8(bytes).expect("it is text"))
    }
}

impl Port {
    fn new() -> Self {
        Self::with(System::default())
    }

    fn with(system: System) -> Self {
        let device = Device::new(system, Turn::Landscape, Language::English);
        let mut port = Self { device, world: World::new() };
        port.wait(500);
        port
    }

    /// Where the light goes out is chosen in the settings.
    fn sending_from(send_from: infrared::SendFrom) -> Self {
        let mut system = System::default();
        system.options.infrared.send_from = send_from;
        Self::with(system)
    }

    /// Where a person has learned two buttons of a TV, and still listens.
    fn learning() -> Self {
        let mut port = Self::new();
        port.press(LEARN_TV);
        port.hear("test_kaseikyo decoder_input1");
        port.hear("test_kaseikyo decoder_input2");
        assert_eq!((port.device.screen().as_str(), port.rows_chosen()), ("infrared.learn", 2));
        port
    }

    /// What was learned and not saved, as it is on the card.
    fn draft(&self) -> String {
        self.world.file("infrared/.draft.ir").expect("it is on the card while it listens")
    }

    /// How many rows of the screen say that they are done.
    fn rows_chosen(&mut self) -> usize {
        self.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows.iter().filter(|row| row.value == "chosen").count(),
            _ => 0,
        })
    }

    /// All that a program reads there.
    fn read(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| format!("{} {:?} {:?}", screen.name, screen.title, screen.content))
    }

    /// Gets to the row with these words, and presses OK on it.
    fn choose(&mut self, words: &str) {
        let look = self.device.shell.look(0);
        let row = look.lend(|screen| {
            let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
            let selected = rows.rows.iter().position(|row| row.is_selected).expect("a row is selected");
            let wanted = rows.rows.iter().position(|row| row.text.is_some_and(|text| text.text == words));
            wanted.unwrap_or_else(|| panic!("{words} is not in {rows:?}")).abs_diff(selected)
        });
        (0..row).for_each(|_| self.press(&[Key::Down]));
        self.press(&[Key::Ok]);
    }

    /// The link takes what a program asks for.
    fn ask(&mut self, path: &str, button: &str, times: u32) -> Result<u32, ProblemCode> {
        self.ask_for(&Request::SignalSend(SignalSend { path, button, times, ..SignalSend::default() }))
    }

    fn ask_for(&mut self, request: &Request<'_>) -> Result<u32, ProblemCode> {
        let number = self.world.jobs + 1;
        let order = self.device.ask(number, request, None)?;
        assert_eq!(order.number, number);
        // The one before ends first, as the shell does not want it any more.
        while self.world.going.is_some() {
            assert!(self.world.go_on(&mut self.device), "it does not end");
        }
        self.world.jobs = number;
        self.world.begin(order, &mut self.device);
        Ok(number)
    }

    fn run(&mut self) {
        self.world.run(&mut self.device);
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press_for(&mut self, key: Key, milliseconds: u32) {
        self.device.press_for(key, milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        keys.iter().for_each(|key| self.press_for(*key, 50));
    }

    fn hear(&mut self, case: &str) {
        self.hear_pulses(recorded(case).into_iter());
    }

    /// Of a remote that no protocol knows.
    fn hear_lengths(&mut self, lengths: &[u32]) {
        let levels = [Level::High, Level::Low].into_iter().cycle();
        self.hear_pulses(lengths.iter().zip(levels).map(|(length, level)| Pulse::new(level, *length)));
    }

    fn hear_pulses(&mut self, pulses: impl Iterator<Item = Pulse>) {
        let pulses: Vec<_> = pulses.collect();
        // No faster than they are taken.
        for some in pulses.chunks(Ear::ROOM / 2) {
            self.world.room.pretend.ear.give(some.iter().copied());
            self.run();
        }
        if !self.world.is_cut {
            self.world.room.pretend.ear.give_silence();
        }
        // Nobody presses the next one any faster.
        self.wait(200);
    }

    fn messages(&self) -> Vec<Message> {
        let mut decoder = Decoder::default();
        let mut found = Vec::new();
        for play in self.world.plays() {
            for pulse in play.pulses {
                if pulse.length() > SILENCE {
                    found.extend(decoder.silence());
                }
                found.extend(decoder.feed(pulse));
            }
            found.extend(decoder.silence());
        }
        found.iter().filter(|found| !found.is_repeat).map(|found| found.message).collect()
    }
}

fn recorded(case: &str) -> Vec<Pulse> {
    let recorded = oxiflipper_golden::open("infrared/decode");
    let case = recorded.cases().iter().find(|other| other.name() == case).expect("it is recorded");
    let level = |signed: i32| if signed > 0 { Level::High } else { Level::Low };
    case.pulses("pulses").into_iter().map(|signed| Pulse::new(level(signed), signed.unsigned_abs())).collect()
}

/// From the first screen: the favorite, and what is there to do with remotes.
const PICK: &[Key] = &[Key::Ok, Key::Ok];
const LEARN_TV: &[Key] = &[Key::Ok, Key::Down, Key::Ok, Key::Ok];
const LEARN_ANY: &[Key] = &[Key::Ok, Key::Down, Key::Ok, Key::Up, Key::Ok];
const UNIVERSAL: &[Key] = &[Key::Ok, Key::Down, Key::Down, Key::Ok];

fn nec(command: u32) -> Message {
    Message::new(Protocol::Nec, 4, command).expect("it fits")
}

/// Panasonic, as Momentum's own test has it.
fn panasonic(command: u32) -> Message {
    Message::new(Protocol::Kaseikyo, 0x325441, command).expect("it fits")
}

/// The remote as the person finds it, a while after it opened.
fn open(port: &mut Port) {
    port.device.shell.open("", Some(TV)).expect("this opens such files");
    port.run();
    port.wait(3000);
    assert_eq!(port.device.screen(), "infrared.remote");
    assert!(port.world.plays().is_empty(), "to open it sends nothing");
}

#[test]
fn the_keys_of_the_device_are_those_of_a_saved_remote() {
    let mut port = Port::new();
    open(&mut port);
    // Volume, then the other layer with power and mute, then all of them.
    port.press(&[Key::Up, Key::Down, Key::Ok, Key::Up, Key::Left]);
    assert_eq!(port.messages(), [2, 3, 8, 9].map(nec));
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.remote.keys");
    port.world.forget();
    // The one that was used last is selected. What no protocol knows goes out as it was recorded.
    assert!(!port.read().contains("Netflix"), "{}", port.read());
    port.press(&[Key::Down, Key::Down, Key::Ok]);
    assert_eq!(lengths(&port)[1..6], [500, 600, 500, 700, 500]);
    assert_eq!(port.world.senders(), [By::Person]);
    // To the keys that were used last, to the first ones, and out.
    port.press(&[Key::Back, Key::Back, Key::Back]);
    assert_eq!(port.device.screen(), "home.favorites");
}

/// It has names of its own for the buttons that every TV has.
#[test]
fn the_remote_that_comes_as_an_example_has_its_buttons_under_the_keys() {
    let mut port = Port::new();
    port.world.put_bytes(ON_CARD, include_bytes!("../../../protocols/infrared/libraries/remotes/Samsung.ir"));
    open(&mut port);
    port.press(&[Key::Up, Key::Down, Key::Left, Key::Right, Key::Ok, Key::Up]);
    let commands: Vec<_> = port.messages().iter().map(|message| message.command()).collect();
    assert_eq!(commands, [0x07, 0x0B, 0x10, 0x12, 0x02]);
}

/// An air conditioner keeps nothing of what it was told before, so each press says all of it, and the display says what
/// was said last.
#[test]
fn an_air_conditioner_is_a_number_that_goes_up_and_down() {
    let mut port = Port::new();
    let one = |(name, command): (&str, &str)| {
        format!("#\nname: {name}\ntype: parsed\nprotocol: NEC\naddress: 04 00 00 00\ncommand: {command} 00 00 00\n")
    };
    let all: String = [("Cool_18", "12"), ("Cool_23", "17"), ("Off", "01"), ("Heat_23", "27")].map(one).concat();
    port.world.put(ON_CARD, &format!("Filetype: IR signals file\nVersion: 1\n{all}"));
    port.device.shell.settings.advanced.units = Units::Imperial;
    port.device.shell.open("", Some(TV)).expect("this opens such files");
    port.run();
    port.wait(3000);
    assert!(port.device.screen() == "infrared.remote.air" && port.read().contains("64°"), "{}", port.read());
    port.press(&[Key::Up]);
    assert!(port.read().contains("73°") && port.read().contains("Sent"), "{}", port.read());
    // It is turned off once, however long OK is down.
    port.press_for(Key::Ok, 5000);
    assert!(port.read().contains("73°") && port.read().contains("Sent: off"), "{}", port.read());
    port.press(&[Key::Right]);
    assert_eq!(port.messages(), [0x17, 0x01, 0x27].map(nec));
}

/// A lamp has both on its arrows already.
#[test]
fn a_held_ok_turns_off_what_no_arrow_does() {
    for (names, sent) in
        [(["Vol_up", "Power"], Some(1)), (["Vol_up", "Off"], Some(1)), (["Power_on", "Power_off"], None)]
    {
        let mut port = Port::new();
        let one = |(at, name): (usize, &str)| {
            format!("#\nname: {name}\ntype: parsed\nprotocol: NEC\naddress: 04 00 00 00\ncommand: 0{at} 00 00 00\n")
        };
        let all: String = names.into_iter().enumerate().map(one).collect();
        port.world.put(ON_CARD, &format!("Filetype: IR signals file\nVersion: 1\n{all}"));
        open(&mut port);
        port.press_for(Key::Ok, 3000);
        assert_eq!(port.messages(), sent.map(nec).into_iter().collect::<Vec<_>>(), "{names:?}");
    }
}

/// Power is one press away for whoever turned the TV on before.
#[test]
fn a_remote_opens_on_the_keys_that_were_used_last() {
    let mut port = Port::new();
    open(&mut port);
    port.press(&[Key::Ok, Key::Up, Key::Back, Key::Back]);
    port.world.forget();
    open(&mut port);
    port.press(&[Key::Up]);
    assert_eq!(port.messages(), [nec(8)]);
    // The others are one step back.
    port.press(&[Key::Back, Key::Up]);
    assert_eq!(port.messages(), [8, 2].map(nec));
}

/// With "Automatic" the module goes when it is there, its 5 V go with it, and the LED inside is never used in its place
/// without a word.
#[test]
fn a_module_is_looked_for_before_each_send() {
    use infrared::{Light::*, SendFrom};
    let mut port = Port::sending_from(SendFrom::Automatic);
    let oxiflipper_pretend::Header { pins, mut power, .. } = port.world.room.pretend.header.clone();
    open(&mut port);
    port.press(&[Key::Up]);
    pins.hold(Pin::A7, Some(false));
    port.press(&[Key::Up]);
    assert!(!power.is_on(), "what was turned on for the module goes off with it");
    // The person had them on.
    ports::Power::poll_on(&mut power, &mut Context::from_waker(Waker::noop())).is_ready();
    port.press(&[Key::Up]);
    assert!(power.is_on());
    assert_eq!(port.world.room.lit.take(), [(Inside, false), (Module, true), (Module, true)]);

    ports::Power::turn_off(&mut power);
    power.fail(Some(ports::Fault::BatteryLow));
    port.press(&[Key::Up]);
    assert!(port.read().contains("The battery is too low"), "{}", port.read());
    assert_eq!(port.world.room.lit.take(), []);
}

#[test]
fn whoever_chose_the_module_chooses_whether_it_gets_5_volts() {
    for power_module in [false, true] {
        let mut system = System::default();
        (system.options.infrared.send_from, system.options.infrared.power_module) =
            (infrared::SendFrom::Pin2, power_module);
        let mut port = Port::with(system);
        open(&mut port);
        port.press(&[Key::Up]);
        assert_eq!(port.world.room.lit.take(), [(infrared::Light::Module, power_module)]);
        assert!(!port.world.room.pretend.header.power.is_on());
    }
}

#[test]
fn what_has_the_pin_of_the_module_is_not_disturbed() {
    let mut port = Port::sending_from(infrared::SendFrom::Pin2);
    port.world.room.pretend.header.pins.use_by(Taken { by: ports::Holder::of("Logger"), is_cable: false });
    open(&mut port);
    port.press(&[Key::Up]);
    assert!(port.read().contains("Pin 2 is in use"), "{}", port.read());
    assert!(port.world.plays().is_empty());
}

#[test]
fn what_ends_the_light_of_a_module_while_a_key_is_held_is_told() {
    fn logger() -> Taken {
        Taken { by: ports::Holder::of("Logger"), is_cable: false }
    }
    type Harm = fn(&oxiflipper_pretend::Header);
    let harms: [(Harm, _); 2] = [
        (|header| header.pins.take_away(logger()), "Pin 2 is in use"),
        (|header| header.power.fail(Some(ports::Fault::BatteryLow)), "The battery is too low"),
    ];
    for (harm, says) in harms {
        let mut system = System::default();
        (system.options.infrared.send_from, system.options.infrared.power_module) = (infrared::SendFrom::Pin2, true);
        let mut port = Port::with(system);
        open(&mut port);
        let Port { device, world } = &mut port;
        let mut is_done = false;
        device.press_for(Key::Up, 1000, &mut |device| {
            world.run(device);
            if !is_done && world.room.pretend.emitter.plays().iter().any(|play| play.pulses.len() > 10) {
                harm(&world.room.pretend.header);
                is_done = true;
            }
        });
        assert!(is_done && port.read().contains(says), "{}", port.read());
        let pretend = &port.world.room.pretend;
        assert!(!pretend.emitter.is_sending() && pretend.header.is_free() && !pretend.header.power.is_on());
    }
}

/// Of what went out last. A silence comes before it.
fn lengths(port: &Port) -> Vec<u32> {
    port.world.plays().last().expect("something went out").pulses.iter().map(|pulse| pulse.length()).collect()
}

#[test]
fn a_program_uses_the_same_remote() {
    let mut port = Port::new();
    open(&mut port);
    let look = port.device.shell.look(0);
    let quieter = look.lend(|screen| {
        assert_eq!(screen.title.map(|title| (title.text, title.is_from_outside)), Some(("TV", true)));
        let ScreenContent::Rows(rows) = screen.content else { panic!("a pad has rows") };
        rows.rows.iter().find(|row| row.text.is_some_and(|text| text.text == "Volume −")).map(|row| row.node)
    });
    assert_eq!(port.device.shell.choose(look.revision(), quieter.expect("it is a key")), Ok(()));
    port.run();
    port.wait(500);
    assert_eq!((port.messages(), port.world.senders()), (vec![nec(3)], vec![By::Agent]));
    port.world.forget();

    // The same without a screen in between, and the display says what goes on.
    assert!(port.ask(TV, "Vol_up", 2).is_ok());
    assert_eq!(port.device.screen(), "infrared.sending");
    port.wait(600);
    assert_eq!(port.device.shell.found().message, JobFound::SignalSend(SignalSendResult { sent: 2 }));
    assert_eq!((port.messages(), port.world.senders()), (vec![nec(2); 2], vec![By::Agent]));
    assert_eq!(port.device.screen(), "infrared.sent");
    port.wait(2000);
    assert_eq!(port.device.screen(), "infrared.remote", "it is where the person was");

    assert!(port.ask(TV, "Nobody", 1).is_ok());
    port.run();
    assert_eq!(port.device.screen(), "infrared.problem");
    assert_eq!(port.ask("/ext/nfc/Card.nfc", "", 1), Err(ProblemCode::Invalid));
}

/// What a program reads of a file, as soon as the work for it is over.
fn facts(port: &mut Port, path: &str, button: &str, from: u32) -> (Vec<String>, u32) {
    port.ask_for(&Request::InfraredFacts(InfraredFacts { path, button, from })).expect("nothing goes on");
    port.wait(500);
    let JobFound::InfraredFacts(InfraredSignals { rows, next, .. }) = port.device.shell.found().message else {
        panic!("{}", port.read())
    };
    let found = (rows.lines().map(str::to_owned).collect(), next);
    port.wait(2000);
    found
}

#[test]
fn a_program_reads_all_of_a_file_page_by_page() {
    let mut port = Port::new();
    let recorded = oxiflipper_golden::open("infrared/decode");
    let case = recorded.cases().iter().find(|case| case.name() == "test_kaseikyo decoder_input1").expect("it is there");
    // Without the silence before it, as a file has it.
    let lengths: Vec<_> = case.pulses("pulses").into_iter().skip_while(|pulse| *pulse < 0).take(100).collect();
    let data: Vec<_> = lengths.iter().map(|length| length.unsigned_abs().to_string()).collect();
    let known = format!("name: Air on\ntype: raw\nfrequency: 36000\nduty_cycle: 0.330000\ndata: {}\n", data.join(" "));
    port.world.put(ON_CARD, &format!("{FILE}#\n{known}#\nname: Bad\ntype: parsed\nprotocol: Nobody\n"));
    let mut all = Vec::new();
    let mut from = 0;
    loop {
        let (rows, next) = facts(&mut port, TV, "", from);
        all.extend(rows);
        from = next;
        if next == 0 {
            break;
        }
    }
    assert_eq!(all[0], "1 NEC 0x04 0x08 - - Power");
    assert_eq!(
        all[5..],
        [
            "6 - - - 38000 5 Netflix".to_owned(),
            format!("7 Kaseikyo {:#04X} 0x1B 36000 {} Air on", 0x325441, data.len()),
            "8 - - - - - Bad".to_owned(),
        ]
    );

    let six = FILE.split_once("#\n").expect("it is there").1;
    let many: String = (0..20).map(|at| six.replace("name: ", &format!("name: {at} "))).collect();
    port.world.put(ON_CARD, &format!("Filetype: IR signals file\nVersion: 1\n{many}"));
    let (mut count, mut from) = (0, 1);
    while from != 0 {
        let (rows, next) = facts(&mut port, TV, "", from);
        assert!(
            rows.first().is_some_and(|row| row.starts_with(&format!("{} ", count + 1))),
            "{count} {rows:?} {}",
            port.read()
        );
        (count, from) = (count + rows.len(), next);
    }
    assert_eq!(count, 120);
    assert_eq!(facts(&mut port, TV, "19 vol_up", 0), (vec!["116 NEC 0x04 0x02 - - 19 Vol_up".to_owned()], 0));
}

#[test]
fn a_program_sends_what_is_not_saved_and_tries_a_library() {
    let mut port = Port::new();
    let send = |protocol, address| {
        Request::InfraredSend(InfraredSend { protocol, address, command: 8, times: 2, ..Default::default() })
    };
    assert_eq!(port.ask_for(&send("NEC", 0x100)), Err(ProblemCode::Invalid), "it has more bits than NEC");
    assert_eq!(port.ask_for(&send("Nobody", 4)), Err(ProblemCode::Invalid));
    assert!(port.ask_for(&send("NEC", 4)).is_ok());
    assert!(port.read().contains("NEC 04 08"), "{}", port.read());
    port.wait(2500);
    assert_eq!((port.messages(), port.world.senders()), (vec![nec(8); 2], vec![By::Agent]));

    port.world.forget();
    port.world.put("infrared/assets/tv.ir", LIBRARY);
    let path = "/ext/infrared/assets/tv.ir";
    let tries = Request::InfraredTry(InfraredTry { path, button: "power", from: 0, to: 0 });
    let number = port.ask_for(&tries).expect("nothing goes on");
    port.run();
    // It is told that the TV went on.
    assert!(port.device.shell.stop(number));
    assert_eq!(port.device.shell.found().message, JobFound::InfraredTry(InfraredTryResult { last: 1 }));
    port.wait(1000);
    // The person can send that one again, and look at the rest of the library.
    assert_eq!(port.device.screen(), "infrared.tried");
    port.world.forget();
    port.press(&[Key::Ok, Key::Down, Key::Down, Key::Right, Key::Up, Key::Up, Key::Up, Key::Ok, Key::Down, Key::Down]);
    // One that is held goes on, and nothing goes out for that.
    port.press_for(Key::Right, 1000);
    port.press_for(Key::Left, 3000);
    port.press(&[Key::Up, Key::Up, Key::Up, Key::Ok]);
    let tried = |command, address| Message::new(Protocol::Nec, address, command).expect("it fits");
    assert_eq!(port.messages(), [tried(1, 1), tried(2, 7), tried(1, 1)]);
    port.press(&[Key::Back]);
    port.wait(500);
    assert!(port.device.screen() == "infrared.universal.keys" && port.read().contains("Mute"), "{}", port.read());
}

#[test]
fn a_program_sends_timings_and_holds_a_button() {
    let mut port = Port::new();
    let raw = InfraredSend { timings: "9024 4512 564 20000 564", ..Default::default() };
    port.ask_for(&Request::InfraredSend(raw)).expect("nothing goes on");
    port.wait(1000);
    assert_eq!(lengths(&port)[1..6], [9024, 4512, 564, 20000, 564]);
    port.wait(2000);
    port.world.forget();

    // NEC says once which button it is, and then only that it is still down.
    let held = InfraredSend { protocol: "NEC", address: 4, command: 8, hold: 1000, ..Default::default() };
    port.ask_for(&Request::InfraredSend(held)).expect("nothing goes on");
    port.wait(3000);
    assert_eq!(port.messages(), [nec(8)]);
    let sent: u32 = lengths(&port).iter().sum();
    assert!((900_000..1_300_000).contains(&sent), "{sent}");
    port.wait(2000);

    let long = "500 ".repeat(225);
    for (wrong, code) in [
        (InfraredSend { times: 2, hold: 5, ..held }, ProblemCode::Invalid),
        (InfraredSend { protocol: "NEC", ..raw }, ProblemCode::Invalid),
        (InfraredSend { timings: "500 x 500", ..raw }, ProblemCode::Invalid),
        (InfraredSend { carrier: 5, ..raw }, ProblemCode::Invalid),
        (InfraredSend { timings: &long, ..raw }, ProblemCode::TooLong),
    ] {
        assert_eq!(port.ask_for(&Request::InfraredSend(wrong)), Err(code), "{wrong:?}");
    }

    // All that a signal can have, which no message has room for.
    let all: Vec<u32> = (0..1023).map(|at| 400 + at % 7 * 100).collect();
    let text: String = all.iter().map(|length| format!("{length} ")).collect();
    port.world.put("infrared/long.txt", &text);
    port.world.forget();
    let from = |timings_file| Request::InfraredSend(InfraredSend { timings_file, ..Default::default() });
    port.ask_for(&from("/ext/infrared/long.txt")).expect("nothing goes on");
    port.wait(3000);
    assert_eq!(lengths(&port)[1..], all);
    port.wait(2000);
    port.world.forget();
    port.world.put("infrared/long.txt", &text.repeat(2));
    port.ask_for(&from("/ext/infrared/long.txt")).expect("nobody read it yet");
    port.wait(3000);
    assert!(port.world.plays().is_empty(), "{}", port.read());
}

/// The names of the libraries, and a part of one of them, is all that an agent needs to look for a TV with the person.
#[test]
fn a_program_knows_the_libraries_and_tries_a_part_of_one() {
    let mut port = Port::new();
    port.world.put("infrared/assets/tv.ir", LIBRARY);
    port.ask_for(&Request::InfraredLibraries(InfraredLibraries::default())).expect("nothing goes on");
    port.wait(500);
    let rows = "/ext/infrared/assets/tv.ir TV\n2 Power\n1 Vol_up\n1 Mute";
    let found = InfraredLibrariesResult { rows, next: 0 };
    assert_eq!(port.device.shell.found().message, JobFound::InfraredLibraries(found));
    port.wait(2000);

    let tries =
        |from, to| Request::InfraredTry(InfraredTry { path: "/ext/infrared/assets/tv.ir", button: "Power", from, to });
    assert_eq!(port.ask_for(&tries(2, 1)), Err(ProblemCode::Invalid));
    port.ask_for(&tries(1, 1)).expect("nothing goes on");
    port.wait(1500);
    assert_eq!(port.device.shell.found().message, JobFound::InfraredTry(InfraredTryResult { last: 1 }));
    let power = Message::new(Protocol::Nec, 1, 1).expect("it fits");
    assert!(port.messages().iter().all(|message| *message == power) && port.device.screen() == "infrared.tried");
}

/// What the person changed after a program read the remote is not lost.
#[test]
fn a_program_changes_only_the_remote_that_it_read() {
    let mut port = Port::new();
    let read = |port: &mut Port, request: &Request<'_>| {
        port.ask_for(request).expect("nothing goes on");
        port.wait(500);
        let found = match port.device.shell.found().message {
            JobFound::InfraredFacts(found) | JobFound::InfraredEdit(found) => (found.rows.to_owned(), found.revision),
            _ => panic!("{}", port.read()),
        };
        port.wait(3000);
        found
    };
    let (_, first) = read(&mut port, &Request::InfraredFacts(InfraredFacts { path: TV, button: "", from: 0 }));
    let delete = |button, revision| {
        let change = InfraredEditChange::Delete;
        Request::InfraredEdit(InfraredEdit { path: TV, button, change, revision, ..Default::default() })
    };
    let (rows, second) = read(&mut port, &delete("Power", first));
    assert!(first != second && rows.starts_with("1 NEC 0x04 0x02 - - Vol_up\n2 "), "{rows}");
    let before = port.world.file(ON_CARD);
    port.ask_for(&delete("Mute", first)).expect("nothing goes on");
    port.wait(500);
    assert!(port.read().contains("The file changed on the card"), "{}", port.read());
    assert_eq!(port.world.file(ON_CARD), before);
}

#[test]
fn a_program_hears_a_remote_and_the_person_can_save_it() {
    let mut port = Port::new();
    port.ask_for(&Request::InfraredListen(InfraredListen { count: 2, ..Default::default() })).expect("nothing goes on");
    port.run();
    // The same one twice is one.
    for case in ["decoder_input1", "decoder_input1", "decoder_input2"] {
        assert_eq!(port.device.screen(), "infrared.learn");
        port.hear(&format!("test_kaseikyo {case}"));
    }
    let rows = "1 Kaseikyo 0x325441 0x1B - - Kaseikyo 1B\n2 Kaseikyo 0x325441 0x1C - - Kaseikyo 1C";
    assert_eq!(
        port.device.shell.found().message,
        JobFound::InfraredListen(InfraredSignals { rows, next: 0, revision: 0 })
    );
    assert!(port.device.screen() == "infrared.learned" && port.world.going.is_none());
    assert!(port.world.plays().is_empty());
}

#[test]
fn a_program_adds_a_button_and_changes_one() {
    let mut port = Port::new();
    let new = InfraredSave { protocol: "NEC", address: 4, command: 0x55, is_numbered: true, ..Default::default() };
    let save = |path, button| Request::InfraredSave(InfraredSave { path, button, ..new });
    let edit = |button, change| InfraredEdit { path: TV, button, change, ..Default::default() };
    let does = |port: &mut Port, request: &Request<'_>| {
        port.ask_for(request).expect("nothing goes on");
        port.wait(100);
        let name = match port.device.shell.found().message {
            JobFound::InfraredSave(InfraredSaveResult { button, position }) => (button.to_owned(), position),
            _ => Default::default(),
        };
        let screen = port.read();
        port.wait(3000);
        (name, screen)
    };
    let names = |port: &Port, path: &str| -> Vec<String> {
        let file = port.world.file(path).expect("it is there");
        file.lines().filter_map(|line| line.strip_prefix("name: ")).map(str::to_owned).collect()
    };
    // One that is not there is made, and a name that is taken gets a number.
    assert_eq!(does(&mut port, &save("/ext/infrared/New.ir", "Power")).0, ("Power".into(), 1));
    assert_eq!(does(&mut port, &save("/ext/infrared/New.ir", "power")).0, ("power 2".into(), 2));
    // It goes where the program says, and the ones after it move on.
    let path = "/ext/infrared/New.ir";
    let first = InfraredSave { path, button: "Exit", position: 1, is_numbered: false, ..new };
    assert_eq!(does(&mut port, &Request::InfraredSave(first)).0, ("Exit".into(), 1));
    let screen = does(&mut port, &Request::InfraredSave(first)).1;
    assert!(screen.contains("Not saved") && screen.contains("Name in use"), "{screen}");
    port.press(&[Key::Back]);
    assert_eq!(names(&port, "infrared/New.ir"), ["Exit", "Power", "power 2"]);
    for (path, button) in [("/ext/infrared/New.txt", "Power"), (TV, " Power"), (TV, "Two\nlines")] {
        assert_eq!(port.ask_for(&save(path, button)), Err(ProblemCode::Invalid));
    }

    use InfraredEditChange::{Carrier, Delete, Move, Nothing, Rename};
    let screen = does(&mut port, &Request::InfraredEdit(InfraredEdit { name: "mute", ..edit("Power", Rename) })).1;
    assert!(screen.contains("Name in use"), "{screen}");
    assert_eq!(port.world.file(ON_CARD).as_deref(), Some(FILE));
    port.press(&[Key::Back]);
    does(&mut port, &Request::InfraredEdit(InfraredEdit { name: "On", ..edit("#1", Rename) }));
    does(&mut port, &Request::InfraredEdit(InfraredEdit { position: 1, ..edit("Netflix", Move) }));
    does(&mut port, &Request::InfraredEdit(edit("Ok", Delete)));
    does(&mut port, &Request::InfraredEdit(InfraredEdit { carrier: 40_000, ..edit("Netflix", Carrier) }));
    assert_eq!(names(&port, ON_CARD), ["Netflix", "On", "Vol_up", "Vol_dn", "Mute"]);
    assert!(port.world.file(ON_CARD).is_some_and(|file| file.contains("frequency: 40000")));
    assert_eq!(port.ask_for(&Request::InfraredEdit(edit("On", Nothing))), Err(ProblemCode::Invalid));
    assert_eq!(port.ask_for(&Request::InfraredEdit(edit("On", Move))), Err(ProblemCode::Invalid));
    assert!(port.world.plays().is_empty());
}

/// An agent that finds a code on the web, or that tidies up a remote that was learned as it came.
#[test]
fn a_program_replaces_a_signal_and_recognizes_recordings() {
    let mut port = Port::new();
    let edit = |button, change| InfraredEdit { path: TV, button, change, ..Default::default() };
    let does = |port: &mut Port, request: &Request<'_>| {
        port.ask_for(request).expect("nothing goes on");
        port.wait(100);
        let rows = match port.device.shell.found().message {
            JobFound::InfraredEdit(InfraredSignals { rows, .. }) => rows.to_owned(),
            JobFound::InfraredSave(_) => String::new(),
            _ => panic!("{}", port.read()),
        };
        port.wait(3000);
        rows
    };
    use InfraredEditChange::{Recognize, Replace};
    let raw = |message| -> String {
        let pulses = Signal::Known(message).play(false).skip(1);
        pulses.map(|pulse| format!("{} ", pulse.length())).collect()
    };
    // With something after it, the recording says more than the protocol does.
    let (whole, more) = (raw(nec(0x33)), format!("{}40000 600 500 600 500 600 500", raw(nec(0x44))));
    let sent = InfraredEdit { new_timings: &whole, ..edit("Power", Replace) };
    let rows = does(&mut port, &Request::InfraredEdit(sent));
    assert!(rows.starts_with("1 NEC 0x04 0x33 38000 67 Power\n2 NEC 0x04 0x02 - - Vol_up"), "{rows}");
    let sent = InfraredEdit { new_protocol: "SIRC", new_address: 1, new_command: 0x15, ..edit("Mute", Replace) };
    assert!(does(&mut port, &Request::InfraredEdit(sent)).contains("4 SIRC 0x01 0x15 - - Mute"));
    let save = InfraredSave { path: TV, button: "Lamp", timings: &more, carrier: 36_000, ..Default::default() };
    does(&mut port, &Request::InfraredSave(save));

    let before = port.world.file(ON_CARD).expect("it is there");
    let rows = does(&mut port, &Request::InfraredEdit(edit("Lamp", Recognize)));
    assert!(rows.contains("36000") && port.world.file(ON_CARD).as_ref() == Some(&before), "{rows}");
    let rows = does(&mut port, &Request::InfraredEdit(edit("", Recognize)));
    assert!(rows.starts_with("1 NEC 0x04 0x33 - - Power\n"), "{rows}");
    let after = port.world.file(ON_CARD).expect("it is there");
    let (_, rest) = before.split_once("#\nname: Vol_up").expect("it is there");
    assert!(after.ends_with(rest), "{after}");
    for wrong in [
        edit("", Replace),
        edit("Power", Replace),
        InfraredEdit { new_protocol: "NEC", new_timings: "500 500", ..edit("Power", Replace) },
    ] {
        assert_eq!(port.ask_for(&Request::InfraredEdit(wrong)), Err(ProblemCode::Invalid));
    }
    assert!(port.world.plays().is_empty());
}

#[test]
fn a_remote_is_learned_and_saved_and_opens_again() {
    let mut port = Port::new();
    port.press(LEARN_TV);
    assert_eq!(port.device.screen(), "infrared.learn");
    for (at, case) in ["decoder_input1", "decoder_input2", "decoder_input3"].into_iter().enumerate() {
        port.hear(&format!("test_kaseikyo {case}"));
        // The next one that is missing waits, and nobody pressed anything.
        let selected = port.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows.iter().position(|row| row.is_selected),
            _ => None,
        });
        assert_eq!(selected, Some(at + 1));
    }
    // The button that is still down says nothing new.
    port.hear("test_kaseikyo decoder_input3");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared.learned");
    assert!(port.world.plays().is_empty(), "nothing goes out while it listens");
    // It is a remote already: power, and the volume.
    port.choose("Test");
    port.press(&[Key::Up, Key::Down]);
    assert_eq!(port.device.screen(), "infrared.remote");
    assert_eq!(port.messages(), [0x1C, 0x170].map(panasonic));

    // The name of the kind is taken, whatever the size of its letters, so the next one is first.
    port.press(&[Key::Back]);
    port.choose("Save");
    assert_eq!(port.device.screen(), "infrared.name");
    assert!(!port.read().contains("\"TV\"") && port.read().contains("Bedroom TV"), "{}", port.read());
    port.choose("Bedroom TV");
    port.wait(2000);
    assert!(port.device.screen() == "infrared.remote" && port.read().contains("Bedroom TV"), "{}", port.read());
    port.world.forget();
    port.press(&[Key::Up]);
    assert_eq!(port.messages(), [panasonic(0x1C)]);
    assert_eq!(port.world.file(ON_CARD).as_deref(), Some(FILE), "no other remote changed");
    let saved = port.world.file("infrared/Bedroom TV.ir").expect("it is on the card");
    let names: Vec<_> = saved.lines().filter_map(|line| line.strip_prefix("name: ")).collect();
    assert_eq!(names, ["Power", "Vol_up", "Vol_dn"]);
}

/// The person never types a name that somebody else wrote down already.
#[test]
fn a_button_that_a_library_knows_has_its_name() {
    let mut port = Port::new();
    let of = |command| format!("type: parsed\nprotocol: Kaseikyo\naddress: 41 54 32 00\ncommand: {command} 00 00 00\n");
    let sound = format!("{LIBRARY}#\nname: Vol_up\n{}#\nname: Surround\n{}", of("1C"), of("1B"));
    let index = oxiflipper_libraries::index(sound.as_bytes()).expect("it is a library");
    port.world.put_bytes("infrared/assets/audio.ir.index", &index);
    port.press(LEARN_ANY);
    for (case, name) in [("decoder_input1", "Surround"), ("decoder_input2", "Volume +"), ("decoder_input3", "Power")] {
        port.hear(&format!("test_kaseikyo {case}"));
        port.wait(1000);
        assert_eq!(port.device.screen(), "infrared.key.name");
        assert!(port.read().contains(name), "{}", port.read());
        // To go back keeps what a library calls it. Without one it is the last row that gives it no name.
        port.press(match name {
            "Surround" => &[Key::Back],
            "Power" => &[Key::Up, Key::Ok],
            _ => &[Key::Ok],
        });
        assert_eq!(port.device.screen(), "infrared.learn");
    }
    port.wait(500);
    let draft = port.world.file("infrared/.draft.ir").expect("it is on the card");
    let names: Vec<_> = draft.lines().filter_map(|line| line.strip_prefix("name: ")).collect();
    assert_eq!(names, ["Surround", "Vol_up", "Button 1"]);
}

/// The card is slower than a person who goes from one button of a remote to the next.
#[test]
fn a_button_is_heard_while_the_one_before_it_is_written() {
    let mut port = Port::new();
    port.press(LEARN_TV);
    let (first, ear) = (port.world.jobs, port.world.room.pretend.ear.clone());
    ear.give(recorded("test_kaseikyo decoder_input1"));
    ear.give_silence();
    port.world.run_until(&mut port.device, |world| world.jobs > first && ear.is_listening());
    assert_eq!((port.world.jobs, port.world.file("infrared/.draft.ir")), (first + 1, None), "it was not written yet");
    port.device.now += 200;
    port.hear("test_kaseikyo decoder_input2");
    assert_eq!(port.rows_chosen(), 2);
}

/// The battery is empty, or the person leaves: it is offered again, and only once it is saved it is not.
#[test]
fn what_was_learned_and_not_saved_waits() {
    const DRAFT: &str = "infrared/.draft.ir";
    let mut port = Port::learning();
    // One that nobody asked for, and that no protocol knows. More of them than there is memory for.
    let long = |start: u32| (0..699).map(|at| start + at * 7 % 900).collect::<Vec<u32>>();
    for start in [300, 1500] {
        port.press(&[Key::Up; 4]);
        port.hear_lengths(&long(start));
        assert_eq!(port.device.screen(), "infrared.key.name", "{}", port.read());
        port.wait(1000);
        port.press(&[Key::Up, Key::Ok]);
    }
    let draft = port.world.file(DRAFT).expect("it is on the card while it listens");
    for mut port in [port, Port::new()] {
        if port.world.file(DRAFT).is_none() {
            port.world.put(DRAFT, &draft);
            port.press(&[Key::Ok]);
        } else {
            port.press(&[Key::Back, Key::Back]);
        }
        port.wait(500);
        assert_eq!(port.device.screen(), "infrared");
        port.choose("Unsaved");
        port.wait(500);
        assert!(port.device.screen() == "infrared.learned" && port.read().contains("TV, 4 buttons"), "{}", port.read());
        port.press(&[Key::Back]);
        port.wait(500);
        // It is the row that is selected, and it goes on from there.
        port.press(&[Key::Ok]);
        port.wait(500);
        port.choose("Go on");
        port.hear("test_kaseikyo decoder_input3");
        port.press(&[Key::Back]);
        port.choose("Save");
        port.choose("Bedroom TV");
        port.wait(2000);
        let saved = port.world.file("infrared/Bedroom TV.ir").expect("it is on the card");
        let names: Vec<_> = saved.lines().filter_map(|line| line.strip_prefix("name: ")).collect();
        assert_eq!(names, ["Power", "Vol_up", "Vol_dn", "Button 1", "Button 2"]);
        for start in [300, 1500] {
            let lengths: Vec<_> = long(start).iter().map(u32::to_string).collect();
            assert!(saved.contains(&format!("\ndata: {}\n", lengths.join(" "))));
        }
        assert_eq!(port.world.file(DRAFT), None);
        assert!(port.world.plays().is_empty());
        port.press(&[Key::Back]);
        port.wait(500);
        assert!(port.device.screen() == "infrared" && !port.read().contains("Unsaved"), "{}", port.read());
    }
}

/// Only one can wait, so the one from before becomes a remote.
#[test]
fn what_waits_is_kept_when_another_remote_is_learned() {
    let mut port = Port::learning();
    port.press(&[Key::Back, Key::Back]);
    port.wait(500);
    assert_eq!(port.device.screen(), "infrared");
    port.choose("Learn");
    port.press(&[Key::Ok]);
    port.wait(500);
    assert_eq!(port.device.screen(), "infrared.learn", "{}", port.read());
    port.hear("test_kaseikyo decoder_input3");
    port.wait(1000);
    let count = |port: &Port, path| port.world.file(path).map(|file| file.matches("\nname: ").count());
    assert_eq!(count(&port, "infrared/Not saved.ir"), Some(2));
    assert_eq!(count(&port, "infrared/.draft.ir"), Some(1));
}

/// New buttons for a remote wait too, and still know which one they are for.
#[test]
fn new_buttons_that_wait_go_to_their_remote() {
    let mut port = Port::new();
    open(&mut port);
    port.press(&[Key::Ok, Key::Ok, Key::Up, Key::Up, Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.learn");
    port.hear("test_kaseikyo decoder_input1");
    port.press(&[Key::Back; 3]);
    assert_eq!(port.device.screen(), "home.favorites");
    port.press(&[Key::Ok]);
    port.wait(500);
    port.choose("Unsaved");
    port.wait(500);
    assert!(port.device.screen() == "infrared.learned" && port.read().contains("TV, 1 new"), "{}", port.read());
    port.choose("Save");
    port.wait(2000);
    assert_eq!(port.device.screen(), "infrared.remote");
    let new = "# \nname: Play\ntype: parsed\nprotocol: Kaseikyo\naddress: 41 54 32 00\ncommand: 1B 00 00 00\n";
    assert_eq!(port.world.file(ON_CARD), Some(format!("{FILE}{new}")));
}

/// Nothing that was learned is lost, and nothing half written is there.
#[test]
fn a_card_that_goes_while_it_saves_costs_nothing() {
    let mut port = Port::learning();
    port.press(&[Key::Back]);
    port.choose("Save");
    port.world.pull_out_the_card();
    port.choose("Office TV");
    assert!(port.read().contains("No SD card"), "{}", port.read());
    port.world.put_in_the_card(&mut port.device);
    port.wait(1000);
    // Nothing is saved by that alone.
    assert_eq!((port.device.screen().as_str(), port.world.file("infrared/Office TV.ir")), ("infrared.learned", None));
    port.choose("Save");
    port.choose("Office TV");
    port.wait(2000);
    assert_eq!(port.device.screen(), "infrared.remote");
    assert!(port.world.file("infrared/Office TV.ir").is_some_and(|saved| saved.contains("Kaseikyo")));
}

/// From the first button to the saved remote the device goes through three parts, and there is only room for one. What was
/// learned is in none of them.
#[test]
fn what_was_learned_waits_for_code_that_comes_late() {
    let memory = Small::default();
    let mut port = Port::with(System::new(memory.clone()));
    let comes = |port: &mut Port| {
        port.device.shell.arrived(memory.ends());
        port.wait(500);
    };
    port.press(LEARN_TV);
    port.hear("test_kaseikyo decoder_input1");
    port.hear("test_kaseikyo decoder_input2");
    memory.waits();
    port.press(&[Key::Back]);
    // The keys that were in a hurry do nothing, and nobody listens any more.
    port.press(&[Key::Down, Key::Ok]);
    port.hear("test_kaseikyo decoder_input3");
    port.world.pull_out_the_card();
    port.device.shell.sd_card(SdCard::Missing);
    memory.has_card(false);
    comes(&mut port);
    assert_eq!(port.device.screen(), "opening.no-card");
    memory.has_card(true);
    port.world.put_in_the_card(&mut port.device);
    comes(&mut port);
    assert!(port.device.screen() == "infrared.learned" && port.read().contains("TV, 2 buttons"), "{}", port.read());

    // The first press on the keys of the remote waits for nothing: they are there already.
    port.choose("Test");
    comes(&mut port);
    assert!(port.world.plays().is_empty(), "to go there sends nothing");
    port.press(&[Key::Up]);
    assert_eq!(port.messages(), [panasonic(0x1C)]);
    port.press(&[Key::Back]);
    comes(&mut port);

    port.choose("Save");
    port.choose("Office TV");
    port.wait(2000);
    let saved = port.world.file("infrared/Office TV.ir").expect("it is saved before anything else is loaded");
    comes(&mut port);
    assert!(port.device.screen() == "infrared.remote" && port.read().contains("Office TV"), "{}", port.read());
    let names: Vec<_> = saved.lines().filter_map(|line| line.strip_prefix("name: ")).collect();
    assert_eq!(names, ["Power", "Vol_up"]);
}

#[test]
fn a_remote_is_edited_and_the_rest_of_the_file_stays() {
    let mut port = Port::new();
    open(&mut port);
    // More, all, and the last row, which is the details.
    port.press(&[Key::Ok, Key::Ok, Key::Up, Key::Ok, Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.edit");
    port.choose("Edit a button");
    port.choose("Mute");
    assert_eq!(port.device.screen(), "infrared.key");
    port.choose("Rename");
    port.choose("Input");
    port.wait(2000);
    let renamed = FILE.replace("name: Mute", "name: Input");
    assert_eq!(port.world.file(ON_CARD).as_deref(), Some(renamed.as_str()));

    // Back on the button. The first answer keeps it.
    assert!(port.device.screen() == "infrared.key" && port.read().contains("Input"), "{}", port.read());
    port.choose("Delete");
    port.wait(1000);
    assert!(port.read().contains("Input"), "{}", port.read());
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.key");
    port.choose("Delete");
    port.wait(1000);
    port.press(&[Key::Down, Key::Ok]);
    port.wait(2000);
    let [before, after] =
        [renamed.find("#\nname: Input"), renamed.find("#\nname: Ok")].map(|at| at.expect("it is there"));
    let deleted = [&renamed[..before], &renamed[after..]].concat();
    assert_eq!(port.world.file(ON_CARD).as_deref(), Some(deleted.as_str()));

    // The first one goes behind the second. It is still where it was until it is dropped.
    assert_eq!(port.device.screen(), "infrared.edit.keys");
    port.press(&[Key::Back]);
    port.choose("Order");
    port.press(&[Key::Ok, Key::Down]);
    assert_eq!(port.world.file(ON_CARD).as_deref(), Some(deleted.as_str()));
    port.press(&[Key::Ok]);
    port.wait(1000);
    let moved = port.world.file(ON_CARD).expect("it is there");
    let names: Vec<_> = moved.lines().filter_map(|line| line.strip_prefix("name: ")).collect();
    assert_eq!(names, ["Vol_up", "Power", "Vol_dn", "Ok", "Netflix"]);

    // Over the first one is the last one, on the display and in the file.
    port.press(&[Key::Ok, Key::Up, Key::Up, Key::Ok]);
    port.wait(1000);
    let moved = port.world.file(ON_CARD).expect("it is there");
    let names: Vec<_> = moved.lines().filter_map(|line| line.strip_prefix("name: ")).collect();
    assert_eq!(names, ["Vol_up", "Vol_dn", "Ok", "Netflix", "Power"]);
    assert!(port.world.plays().is_empty());
}

#[test]
fn a_recording_gets_another_carrier() {
    let mut port = Port::new();
    open(&mut port);
    port.press(&[Key::Ok, Key::Ok, Key::Up, Key::Ok, Key::Ok]);
    port.choose("Edit a button");
    port.press(&[Key::Up, Key::Ok]);
    port.wait(500);
    assert!(port.read().contains("Netflix") && port.read().contains("38 kHz"), "{}", port.read());
    port.choose("Carrier");
    port.press(&[Key::Down, Key::Ok]);
    port.wait(1000);
    let changed = port.world.file(ON_CARD).expect("it is there");
    // The signal is written anew, the way that Momentum writes one, and the others are as they were.
    let new = "# \nname: Netflix\ntype: raw\nfrequency: 40000";
    assert_eq!(changed, FILE.replace("#\nname: Netflix\ntype: raw\nfrequency: 38000", new));
}

#[test]
fn a_remote_that_is_lost_is_found_by_trying() {
    // With the index that comes with it, without one, and with one that is wrong about where they are.
    let mut index = oxiflipper_libraries::index(LIBRARY.as_bytes()).expect("it is a library");
    find_by_trying(Some(&index));
    find_by_trying(None);
    let spots = Index::of(index.first_chunk().expect("it has a head")).expect("it is an index").spot_at(0) as usize;
    index[spots..].fill(0xFF);
    find_by_trying(Some(&index));
}

/// The last signal of a library goes out as soon as the first one, whatever is before it.
#[test]
fn the_end_of_a_library_is_as_near_as_its_start() {
    let library = include_bytes!("../../../protocols/infrared/libraries/tv.ir");
    let mut port = Port::new();
    port.world.put_bytes("infrared/assets/tv.ir", library);
    port.world.put_bytes("infrared/assets/tv.ir.index", &oxiflipper_libraries::index(library).expect("it is one"));
    let mut tries = |from| {
        let steps = port.world.steps;
        let path = "/ext/infrared/assets/tv.ir";
        let tries = Request::InfraredTry(InfraredTry { path, button: "Power", from, to: 0 });
        let number = port.ask_for(&tries).expect("nothing goes on");
        port.run();
        let JobFound::InfraredTry(InfraredTryResult { last }) = port.device.shell.found().message else { panic!() };
        let steps = port.world.steps - steps;
        assert!(port.device.shell.stop(number));
        port.wait(5000);
        (last, steps)
    };
    let ((first, near), (last, far)) = (tries(1), tries(300));
    assert_eq!((first, last), (1, 300));
    assert!(far < near + 20, "{far} steps to the last one, and {near} to the first");
}

fn find_by_trying(index: Option<&[u8]>) {
    let mut port = Port::new();
    port.world.put("infrared/assets/tv.ir", LIBRARY);
    if let Some(index) = index {
        port.world.put_bytes("infrared/assets/tv.ir.index", index);
    }
    port.press(UNIVERSAL);
    assert_eq!(port.device.screen(), "infrared.universal");
    port.press(&[Key::Ok]);
    port.wait(500);
    assert_eq!(port.device.screen(), "infrared.universal.keys");
    assert!(port.world.plays().is_empty(), "it waits for the person");
    // The second one goes out, and the TV answers.
    port.device.press_for(Key::Ok, 50, &mut |device| port.world.run(device));
    assert_eq!(port.device.screen(), "infrared.trying");
    // One signal that two of them share is one.
    assert!(port.read().contains("of 2"), "{}", port.read());
    assert!(["One", "Two", "Three"].iter().any(|model| port.read().contains(model)), "{}", port.read());
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.tried");
    let tried = |command, address| Message::new(Protocol::Nec, address, command).expect("it fits");
    assert_eq!(port.messages().last(), Some(&tried(2, 7)));
    port.world.forget();
    port.press(&[Key::Down; 3]);
    port.press(&[Key::Right, Key::Up, Key::Up, Key::Up, Key::Ok]);
    assert_eq!(port.messages(), [tried(2, 7)]);

    // After the test the next OK saves it, and all that is of the same TV comes with it.
    port.wait(1000);
    port.press(&[Key::Ok]);
    port.choose("Bedroom TV");
    port.wait(2000);
    let saved = port.world.file("infrared/Bedroom TV.ir").expect("it is on the card");
    let three = LIBRARY.split_once("# Model: Three\n#\n").expect("it is there").1;
    assert_eq!(saved, format!("Filetype: IR signals file\nVersion: 1\n#\n{three}"));
    // The person is told once that the rest can be learned, and goes to the remote from there.
    assert_eq!(port.device.screen(), "infrared.done");
    port.press(&[Key::Ok]);
    port.wait(1000);
    assert_eq!(port.device.screen(), "infrared.learn", "{}", port.read());
    port.press(&[Key::Back]);
    port.wait(1000);
    assert_eq!(port.device.screen(), "infrared.remote");
}

#[test]
fn back_ends_the_trying_at_once() {
    let mut port = Port::new();
    port.world.put("infrared/assets/tv.ir", LIBRARY);
    port.press(UNIVERSAL);
    port.press(&[Key::Ok]);
    port.wait(500);
    port.press_for(Key::Ok, 10);
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared.universal.keys");
    let count = port.world.plays().len();
    port.wait(2000);
    assert_eq!(port.world.plays().len(), count);

    // With nobody there to stop it, it gets to the end and says so.
    port.world.forget();
    port.press(&[Key::Ok]);
    port.wait(1000);
    assert_eq!(port.device.screen(), "infrared.trying.none");
    // What is there twice in a row goes out twice: a projector asks for that before it turns off.
    let power = |address, command| Message::new(Protocol::Nec, address, command).expect("it fits");
    assert_eq!(port.messages(), [power(1, 1), power(1, 1), power(7, 2)]);
}

#[test]
fn trying_goes_on_where_it_stopped() {
    let mut port = Port::new();
    port.world.put("infrared/assets/tv.ir", LIBRARY);
    port.press(UNIVERSAL);
    port.press(&[Key::Ok]);
    port.wait(500);
    port.press_for(Key::Ok, 10);
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.tried");
    port.wait(1000);
    port.world.forget();
    port.choose("No, go on");
    port.wait(1000);
    assert_eq!(port.device.screen(), "infrared.trying.none");
    assert_eq!(port.messages(), [Message::new(Protocol::Nec, 7, 2).expect("it fits")]);
}

#[test]
fn another_file_is_tried_like_a_library() {
    // A library that the person has, and a remote.
    for (text, count) in [(LIBRARY, 3), (FILE, 1)] {
        let mut port = Port::new();
        port.world.put(ON_CARD, text);
        port.press(UNIVERSAL);
        port.press(&[Key::Up, Key::Ok]);
        port.wait(500);
        port.press(&[Key::Down]);
        // The file that was used last is the one that is selected the next time.
        for _ in 0..2 {
            assert_eq!(port.device.screen(), "files.pick");
            port.press(&[Key::Ok]);
            port.wait(500);
            assert_eq!(port.device.screen(), "infrared.universal.keys");
            port.world.forget();
            port.press(&[Key::Ok]);
            port.wait(1000);
            assert_eq!((port.device.screen().as_str(), port.messages().len()), ("infrared.trying.none", count));
            port.press(&[Key::Back, Key::Back, Key::Ok]);
            port.wait(500);
        }
        port.press(&[Key::Back]);
        assert_eq!(port.device.screen(), "infrared.universal");
    }

    // The file says which of the two it is, whatever row it was opened from.
    let mut port = Port::new();
    port.world.put(ON_CARD, LIBRARY);
    port.press(PICK);
    port.wait(500);
    port.press(&[Key::Down, Key::Ok]);
    port.wait(1000);
    assert_eq!(port.device.screen(), "infrared.universal.keys");
}

/// Nothing of the area says that it found a library when there is none.
#[test]
fn a_library_that_is_not_there_is_said() {
    let mut port = Port::new();
    port.press(UNIVERSAL);
    port.press(&[Key::Ok]);
    port.wait(500);
    assert!(port.read().contains("Library missing"), "{}", port.read());
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.universal");
}

#[test]
fn a_learned_key_is_tried_before_it_is_kept() {
    let mut port = Port::new();
    port.press(LEARN_TV);
    port.hear("test_kaseikyo decoder_input1");
    port.press(&[Key::Up]);
    port.press_for(Key::Ok, HOLD);
    let messages = port.messages();
    assert!(!messages.is_empty() && messages.iter().all(|message| *message == panasonic(0x1B)));
    // Then it listens again.
    port.press(&[Key::Down]);
    port.hear("test_kaseikyo decoder_input2");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared.learned");
}

#[test]
fn a_program_learns_too() {
    let mut port = Port::new();
    assert_eq!(port.device.shell.open("infrared.learn", None), Ok(()));
    port.run();
    port.hear("test_kaseikyo decoder_input1");
    port.device.shell.look(0).lend(|screen| {
        let ScreenContent::Rows(rows) = screen.content else { panic!("it is a list") };
        assert_eq!(rows.rows[0].value, "chosen");
        assert!(rows.rows[0].ok.is_some_and(|ok| ok.sends));
    });
    assert!(port.world.plays().is_empty());
}

/// Whatever a program does, the person finds what they had where they left it.
#[test]
fn what_a_program_asks_for_comes_over_the_screen_of_the_person_and_goes() {
    for (is_deep, path, asks) in [false, true]
        .into_iter()
        .flat_map(|deep| [(deep, TV, 1), (deep, TV, 2), (deep, TV, 3), (deep, "/ext/No.ir", 10)])
    {
        let mut port = Port::learning();
        port.press(&[Key::Back]);
        if is_deep {
            // Two areas, one over the other: the person is about to pick a file.
            port.press(&[Key::Back, Key::Up, Key::Ok]);
        }
        port.wait(1000);
        let before = port.read();
        assert!(before.starts_with(if is_deep { "files.pick" } else { "infrared.learned" }), "{before}");
        for _ in 0..asks {
            assert_eq!(port.ask(path, "Power", 1).map(drop), Ok(()), "{is_deep} {path} {}", port.read());
            port.run();
            port.wait(200);
        }
        port.wait(5000);
        if path != TV {
            // How the last one ended is there until somebody saw it, and nothing of the others.
            assert_eq!(port.device.screen(), "infrared.problem");
            port.press(&[Key::Back]);
        }
        assert_eq!(port.read(), before, "{asks}");
    }
}

/// A program opened the screen, but what was heard there does not come again.
#[test]
fn what_was_learned_for_a_program_stays_when_it_does_the_next_thing() {
    let failure = Some(Ending::Failed(ProblemCode::Busy));
    // The program ends the listening, or the person does, or it fails.
    for (is_person, ends_with) in [(false, None), (true, None), (false, failure)] {
        let mut port = Port::new();
        assert_eq!(port.device.shell.open("infrared.learn", None), Ok(()));
        port.run();
        port.hear("test_kaseikyo decoder_input1");
        port.hear("test_kaseikyo decoder_input2");
        port.wait(3000);
        if is_person {
            port.press(&[Key::Back]);
        } else if ends_with.is_some() {
            port.world.ends_with = ends_with;
        } else {
            assert!(port.device.shell.stop(port.world.jobs));
        }
        port.wait(11_000);
        let before = port.read();
        for _ in 0..10 {
            assert!(port.ask(TV, "Power", 1).is_ok(), "{before}");
            port.run();
            port.wait(200);
        }
        port.wait(5000);
        assert_eq!(port.read(), before);
        if ends_with.is_some() {
            assert_eq!(port.device.screen(), "infrared.problem");
            port.press(&[Key::Back]);
        }
        assert!(port.device.screen() == "infrared.learned" && port.read().contains("2 buttons"), "{}", port.read());
        port.press(&[Key::Back]);
        assert_eq!(port.device.screen(), "home.favorites");
    }
}

/// Also long after the program did something, and with a Back that opens the panel.
#[test]
fn back_stops_a_program_however_long_its_work_goes_on() {
    #[derive(Clone, Copy, Debug)]
    enum Work {
        Sends,
        Listens,
        /// Its screen does not say that it is at work.
        Reads,
    }
    let stopped = Err(ProblemCode::StoppedByPerson);
    let ways = [Work::Sends, Work::Listens, Work::Reads].map(|work| [(work, 50), (work, HOLD)]);
    for (after, (work, length)) in
        [500, 2500, 20_000].into_iter().flat_map(|after| ways.into_iter().flatten().map(move |way| (after, way)))
    {
        let name = format!("after {after}, {work:?}, Back for {length}");
        let mut port = Port::new();
        match work {
            Work::Sends => {
                // It goes on for as long as this.
                port.ask(TV, "Power", 1000).map(|_| ())
            }
            Work::Listens => port.device.shell.open("infrared.learn", None),
            Work::Reads => {
                port.world.hangs_after = Some(2);
                port.device.shell.open("", Some(TV))
            }
        }
        .expect("nothing goes on");
        port.wait(after);
        assert!(port.device.shell.wants(port.world.jobs), "{name}");
        port.press_for(Key::Back, length);
        assert!(port.world.going.is_none(), "{name}");
        assert_eq!(port.device.shell.open("infrared.learn", None), stopped, "{name}");
        assert_eq!(port.device.shell.choose(0, 1), stopped, "{name}");
        assert_eq!(port.device.shell.press_key(0, Key::Down, false), stopped, "{name}");
        assert_eq!(port.ask(TV, "Power", 2).map(|_| ()), stopped, "{name}");
        if length == HOLD {
            assert_eq!(port.device.screen(), "quick", "{name}");
            port.press(&[Key::Back]);
        }
        // What sent says how often it did, for a while. That goes away behind the panel.
        let says_so = matches!(work, Work::Sends) && length != HOLD;
        let left = if says_so { "infrared.sent" } else { "home.favorites" };
        assert_eq!(port.device.screen(), left, "{name}");
        port.wait(10_000);
        assert_eq!(port.device.screen(), "home.favorites", "{name}");
        assert!(port.ask(TV, "Power", 2).is_ok(), "{name}");
    }
}

#[test]
fn back_says_how_often_it_was_sent() {
    let mut port = Port::new();
    port.ask(TV, "Power", 1000).expect("nothing goes on");
    port.wait(700);
    port.press(&[Key::Back]);
    let JobFound::SignalSend(SignalSendResult { sent }) = port.device.shell.found().message else {
        panic!("{}", port.read())
    };
    // What was on its way counts too.
    assert_eq!(sent as usize, port.messages().len());
    assert!(sent > 1 && port.read().contains(&format!("Sent {sent} times")), "{sent} {}", port.read());
}

/// A program was over it, and the work of the person began again since. It is still theirs, so Back leaves at once.
#[test]
fn what_the_person_began_stays_theirs() {
    let mut port = Port::new();
    port.press(&[Key::Ok]);
    port.world.hangs_after = Some(0);
    port.press(&[Key::Ok]);
    port.ask(TV, "Power", 2).expect("nothing goes on");
    port.world.hangs_after = None;
    port.run();
    port.world.hangs_after = Some(0);
    port.wait(5000);
    let Going { name, by, .. } = port.world.going.as_ref().expect("it reads again");
    assert_eq!((name.as_str(), *by, port.device.screen().as_str()), ("files.list", By::Person, "files.pick"));
    port.press(&[Key::Back]);
    assert_eq!((port.device.screen().as_str(), port.device.shell.open("settings", None)), ("infrared", Ok(())));

    // The program goes back to where they listen.
    let mut port = Port::learning();
    port.press(&[Key::Up]);
    port.world.ends_with = Some(Ending::Failed(ProblemCode::Busy));
    port.press_for(Key::Ok, HOLD);
    assert_eq!(port.device.shell.press_key(0, Key::Back, false), Ok(()));
    port.wait(5000);
    let Going { name, by, .. } = port.world.going.as_ref().expect("it listens again");
    assert_eq!((name.as_str(), *by), ("infrared.learn", By::Person));
}

/// The job before still ends, at every moment around the Back that stops the program.
#[test]
fn no_command_of_a_program_begins_after_back_went_down() {
    for length in [50, HOLD + 100] {
        for ends_after in (0..1_000).step_by(20) {
            let mut port = Port::new();
            open(&mut port);
            let order = |port: &mut Port, number| port.device.next(|_| number);
            // The key of the pad that is louder: one command each time.
            assert_eq!(port.device.shell.press_key(0, Key::Up, false), Ok(()));
            let first = order(&mut port, Some(100)).expect("it is a command");
            port.device.wait_and(100, &mut |device| assert!(device.next(|_| None).is_none()));
            assert_eq!(port.device.shell.press_key(0, Key::Up, false), Ok(()));
            assert!(order(&mut port, None).is_none());
            let mut time = 0;
            port.device.press_for(Key::Back, length, &mut |device| {
                time += 10;
                if time >= ends_after {
                    device.shell.tell(first.number, Told::Over(Ending::Done));
                }
                let next = device.next(|_| (time >= ends_after).then_some(101));
                assert!(next.is_none(), "Back for {length}, and it ends after {ends_after}");
            });
        }
    }
}

/// When something comes over a screen its work is over, and begins from its start again afterwards.
#[test]
fn a_work_that_begins_again_brings_nothing_twice() {
    fn panel(port: &mut Port) {
        port.press_for(Key::Back, HOLD);
        port.press(&[Key::Back]);
    }
    fn program(port: &mut Port) {
        port.ask("/ext/No.ir", "", 2).expect("nothing goes on");
        port.wait(3000);
        port.press(&[Key::Back]);
    }
    // The first row of the remotes opens the folder, and its second one the remote.
    let ways: [(&str, &[Key]); 2] = [("files.pick", &[Key::Ok]), ("infrared.remote", &[Key::Ok, Key::Ok, Key::Down])];
    for (screen, way) in ways {
        for (interrupt, by) in [(panel as fn(&mut Port), "the panel"), (program, "a program")] {
            let read = |hangs_after| {
                let mut port = Port::new();
                port.press(way);
                port.world.hangs_after = hangs_after;
                port.press(&[Key::Ok]);
                if hangs_after.is_some() {
                    assert!(port.read().contains("Opening"), "{}", port.read());
                    interrupt(&mut port);
                }
                port.wait(1000);
                assert_eq!(port.device.screen(), screen);
                if screen == "infrared.remote" {
                    // All of its keys.
                    port.press(&[Key::Ok, Key::Ok]);
                }
                port.read()
            };
            for count in 0..4 {
                assert_eq!(read(Some(count)), read(None), "{by} came after {count}");
            }
        }
    }
}

#[test]
fn half_of_a_signal_is_no_part_of_the_next_one() {
    let mut port = Port::new();
    port.press(LEARN_ANY);
    port.world.is_cut = true;
    port.hear_lengths(&[700; 3]);
    port.press(&[Key::Back]);
    port.world.is_cut = false;
    // The same area, with what it holds.
    port.press(&[Key::Ok]);
    port.hear_lengths(&[900; 9]);
    port.wait(1000);
    port.press(&[Key::Ok]);
    port.wait(1000);
    assert!(port.draft().ends_with("\ndata: 900 900 900 900 900 900 900 900 900\n"), "{}", port.draft());
}

/// Three keys at once, and OK is up again before what it did had its turn.
#[test]
fn a_tap_of_ok_after_two_other_keys_does_not_go_on() {
    let mut port = Port::new();
    open(&mut port);
    port.press(&[Key::Ok, Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.remote.keys");
    port.press_for(Key::Back, HOLD);
    assert_eq!(port.device.screen(), "quick");
    port.wait(1000);
    let now = 20_000;
    port.device.now = now;
    [Key::Back, Key::Left, Key::Ok].into_iter().for_each(|key| port.device.shell.down(key, now));
    port.device.shell.up(Key::Ok, now);
    // Whoever does the work asks for it after every key.
    port.run();
    port.device.shell.tick(now + 10);
    port.run();
    assert_eq!(port.device.screen(), "infrared.remote.keys");
    assert_eq!(port.device.shell.look(0).lend(|screen| screen.says), ScreenSays::Nothing);
    // One whole code goes out all the same.
    port.wait(1000);
    assert_eq!(port.messages(), [nec(8)]);
}

/// Nothing of what is open is thrown away to make room for what a program wants.
#[test]
fn what_does_not_fit_does_not_open() {
    // Two more than there is room for: of those only the row is kept.
    const DEEP: usize = OPEN + 2;
    let mut port = Port::new();
    for _ in 0..DEEP {
        assert_eq!(port.device.shell.open("settings", None), Ok(()));
        port.wait(3000);
        // From here on it is in use, and nothing takes its place.
        port.press(&[Key::Down]);
    }
    let before = port.read();
    assert_eq!(port.ask(TV, "Power", 2), Err(ProblemCode::TooManyOpen));
    assert_eq!(port.device.shell.open("settings.about", None), Err(ProblemCode::TooManyOpen));
    assert_eq!(port.read(), before);
    for _ in 0..DEEP {
        let row = port.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows.iter().position(|row| row.is_selected),
            _ => None,
        });
        assert_eq!((port.device.screen().as_str(), row), ("settings", Some(1)));
        port.press(&[Key::Back]);
    }
    assert_eq!(port.device.screen(), "home.favorites");
}

#[test]
fn to_go_home_by_name_leaves_nothing_open_under_it() {
    for (name, screen) in [("home", "home.favorites"), ("home.more", "home.more")] {
        let mut port = Port::learning();
        port.press(&[Key::Back]);
        port.wait(1000);
        // Nobody saved what the person learned, also when something is over it.
        assert_eq!(port.device.shell.open(name, None), Err(ProblemCode::Busy));
        assert_eq!(port.device.screen(), "infrared.learned");
        open(&mut port);
        assert_eq!(port.device.shell.open(name, None), Err(ProblemCode::Busy));
        // The person leaves the remote, then what they learned, and then where they began it.
        port.press(&[Key::Back; 3]);
        assert_eq!(port.device.screen(), "home.favorites");
        open(&mut port);
        assert_eq!(port.device.shell.open(name, None), Ok(()));
        assert_eq!((port.device.screen().as_str(), port.device.shell.app().place().opening), (screen, 0));
        port.wait(3000);
        port.press(&[Key::Back]);
        let below = if screen == "home.more" { "home.favorites" } else { "mine.arrows" };
        assert_eq!(port.device.screen(), below);
    }
}

#[test]
fn what_was_learned_is_still_there_after_a_failure() {
    let failure = Some(Ending::Failed(ProblemCode::Busy));
    // A key that is tried does not go out.
    let mut port = Port::learning();
    port.press(&[Key::Up]);
    port.world.ends_with = failure;
    port.press_for(Key::Ok, HOLD);
    assert_eq!(port.device.screen(), "infrared.problem");
    port.press(&[Key::Back]);
    assert_eq!((port.device.screen().as_str(), port.rows_chosen()), ("infrared.learn", 2));

    // The ears stop working.
    let mut port = Port::learning();
    port.world.ends_with = failure;
    port.wait(1000);
    assert_eq!(port.device.screen(), "infrared.problem");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared.learned");
    port.choose("Test");
    assert!(port.read().contains("Volume"), "{}", port.read());

    // The same with a remote that is saved.
    let mut port = Port::new();
    open(&mut port);
    port.world.ends_with = failure;
    port.press(&[Key::Up]);
    assert_eq!(port.device.screen(), "infrared.problem");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared.remote");
}

/// The link, the time or the hardware can end a work, and no key says so.
#[test]
fn no_screen_says_that_it_goes_on_when_nothing_does() {
    let says = |port: &mut Port| port.device.shell.look(0).lend(|screen| screen.says);
    let mut port = Port::learning();
    port.world.ends_with = Some(Ending::Stopped);
    port.run();
    assert_eq!((port.device.screen().as_str(), says(&mut port)), ("infrared.learned", ScreenSays::Nothing));
    assert!(port.ask(TV, "Power", 2).is_ok());
    port.world.ends_with = Some(Ending::Stopped);
    port.run();
    assert_eq!((port.device.screen().as_str(), says(&mut port)), ("infrared.sent", ScreenSays::Nothing));

    // A program stops each job by its number, and only that one.
    for is_listening in [true, false] {
        let mut port = Port::learning();
        if !is_listening {
            port.press(&[Key::Back]);
            port.wait(1000);
            port.ask(TV, "Power", 2).expect("nothing goes on");
        }
        let number = port.world.jobs;
        assert!(!port.device.shell.stop(number - 1) && !port.device.shell.stop(number + 1));
        assert!(port.device.shell.stop(number) && !port.device.shell.wants(number));
        let left = if is_listening { "infrared.learned" } else { "infrared.sent" };
        assert_eq!((port.device.screen().as_str(), says(&mut port)), (left, ScreenSays::Nothing));
        port.wait(300);
        assert!(port.world.going.is_none() && !port.device.shell.stop(number));
    }
}

#[test]
fn the_same_work_twice_is_two_jobs() {
    let mut port = Port::learning();
    let first = port.world.jobs;
    port.press(&[Key::Back]);
    port.wait(1000);
    port.choose("Go on");
    let second = port.world.jobs;
    assert_eq!(port.world.going.as_ref().map(|going| going.number), Some(second));
    assert!(second > first);
    // The end of the first is late, and is not that of the second.
    assert!(!port.device.shell.tell(first, Told::Over(Ending::Failed(ProblemCode::Failed))));
    assert_eq!((port.device.screen().as_str(), port.device.shell.wants(second)), ("infrared.learn", true));
}

/// The longest one that a receiver can hear, which begins and ends with light, and there is no card for it.
#[test]
fn a_signal_that_no_protocol_knows_is_learned_whole_and_sent_again() {
    let mut port = Port::new();
    port.world.pull_out_the_card();
    port.press(LEARN_ANY);
    let lengths: Vec<u32> = (1..Raw::MOST as u32).map(|at| 300 + at * 7 % 900).collect();
    let title = |port: &mut Port| {
        let look = port.device.shell.look(0);
        look.lend(|screen| screen.title.map(|title| title.text.to_owned())).unwrap_or_default()
    };
    // Somebody holds the button.
    port.hear_lengths(&[&lengths[..], &[500, 500]].concat());
    assert_eq!((title(&mut port).as_str(), port.rows_chosen()), ("Just a quick tap", 0));
    port.hear_lengths(&lengths);
    // Nobody asked for this one, so it needs a name, and the first one is what most people learn first.
    assert_eq!((title(&mut port).as_str(), port.device.screen().as_str()), ("Which button?", "infrared.key.name"));
    port.wait(1000);
    port.press(&[Key::Ok]);
    assert_eq!((title(&mut port).as_str(), port.rows_chosen()), ("Point and press", 1));
    assert!(port.read().contains("Power"));
    // The same button once more, as a receiver hears it, is not another one.
    port.hear_lengths(&lengths.iter().map(|length| length + length / 10).collect::<Vec<_>>());
    assert_eq!(port.rows_chosen(), 1);
    port.hear_lengths(&[900; 9]);
    assert_eq!((title(&mut port).as_str(), port.rows_chosen()), ("Needs the SD card", 1));

    port.press(&[Key::Up]);
    port.press_for(Key::Ok, HOLD);
    port.wait(1000);
    let plays = port.world.plays();
    let sent: Vec<_> = plays[0].pulses.iter().map(|pulse| pulse.length()).collect();
    // A silence comes before it.
    assert!(sent[1..Raw::MOST] == lengths, "{} went out", sent.len());

    // It is of this area only: the next one begins with nothing.
    port.press(&[Key::Back, Key::Back]);
    port.press(&[Key::Ok, Key::Ok]);
    port.hear_lengths(&[900; 9]);
    port.wait(1000);
    port.press(&[Key::Ok, Key::Up]);
    port.world.forget();
    port.press_for(Key::Ok, HOLD);
    let plays = port.world.plays();
    assert!(plays[0].pulses[1..9].iter().all(|pulse| pulse.length() == 900), "{:?}", plays[0].pulses);
}

#[test]
fn what_it_listens_for_changes_while_it_listens() {
    let mut port = Port::new();
    port.press(LEARN_ANY);
    // Only what a protocol knows.
    port.press(&[Key::Up, Key::Ok]);
    port.hear_lengths(&[900; 9]);
    assert_eq!((port.device.screen().as_str(), port.rows_chosen()), ("infrared.learn", 0));
    assert!(port.read().contains("Unknown"), "{}", port.read());
    // Everything as it comes, also what a protocol knows.
    port.press(&[Key::Ok]);
    port.hear("test_kaseikyo decoder_input1");
    assert_eq!(port.device.screen(), "infrared.key.name");
    port.wait(1000);
    port.press(&[Key::Ok]);
    port.wait(1000);
    assert!(port.draft().contains("\ntype: raw\n"), "{}", port.draft());
}

#[test]
fn an_area_gets_the_file_that_the_person_picks_in_another_one() {
    let pick = |port: &mut Port| {
        port.press(PICK);
        port.wait(1000);
        port.device.screen()
    };
    let mut port = Port::new();
    assert_eq!(pick(&mut port), "files.pick");
    // Only what it is for, and the folders before.
    let read = port.read();
    assert!(
        read.contains("Which remote") && read.contains("TV.ir") && !read.contains("notes") && !read.contains("draft")
    );
    // A folder with nothing in it, back to the one before, and the file.
    port.press(&[Key::Ok]);
    port.wait(1000);
    assert!(port.read().contains("No .ir file here"), "{}", port.read());
    port.press(&[Key::Back, Key::Down, Key::Ok]);
    port.wait(1000);
    assert!(port.device.screen() == "infrared.remote" && port.read().contains("\"TV\""), "{}", port.read());
    port.press(&[Key::Up]);
    assert_eq!(port.messages(), [nec(2)]);
    // It goes back to where it was picked.
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared");

    // Nothing was picked.
    let mut port = Port::new();
    pick(&mut port);
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared");

    // There is nothing to pick from, until a card comes.
    for is_put_in in [false, true] {
        let mut port = Port::new();
        port.world.pull_out_the_card();
        assert_eq!(pick(&mut port), "sdcard.missing");
        if is_put_in {
            port.world.put_in_the_card(&mut port.device);
            port.wait(1000);
            assert_eq!(port.device.screen(), "files.pick");
        }
        port.press(&[Key::Back]);
        assert_eq!(port.device.screen(), "infrared");
    }
}

#[test]
fn a_program_picks_too() {
    let mut port = Port::new();
    assert_eq!(port.device.shell.open("infrared", None), Ok(()));
    let choose = |port: &mut Port, words: &str| {
        let look = port.device.shell.look(0);
        let node = look.lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => {
                rows.rows.iter().find(|row| row.text.is_some_and(|text| text.text == words)).map(|row| row.node)
            }
            _ => None,
        });
        assert_eq!(port.device.shell.choose(look.revision(), node.expect(words)), Ok(()), "{words}");
        port.run();
    };
    choose(&mut port, "Saved");
    assert_eq!(port.device.screen(), "files.pick");
    choose(&mut port, "TV.ir");
    assert_eq!(port.device.screen(), "infrared.remote");
}
