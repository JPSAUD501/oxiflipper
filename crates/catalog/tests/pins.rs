// SPDX-License-Identifier: GPL-3.0-only

//! The header from the first key to the pins, and from what is wired to them back to the display. The header and the
//! card are pretend ones, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{End, Job, Needs, News, Runner, Why};
use oxiflipper_area_pins::{
    self as pins, Parts, UartParts, WiredParts, keep_five_volts, perform, perform_uart, perform_wired,
};
use oxiflipper_catalog::{Found, Work, waits_for_modules_on};
use oxiflipper_design::{Fit, Key, Turn};
use oxiflipper_ports::{
    self as ports, BridgeNews, Broken, Clock as _, Computer, Connected, Desk, DoorCode, Drives, Fault, Files, Holder,
    ModuleEnd, Passed, Pin, Slot, Taken, serve,
};
use oxiflipper_pretend::{Device as Pretend, Small, Tasks};
use oxiflipper_protocol::oxi::{
    ChipsRead, ChipsWrite, DoorRead, Effect, PinsPower, PinsPowerRail, PinsSet, PinsWatch, ProblemCode, Request,
    ScreenContent, SerialOpen, SerialOpenPort, SerialPass, SerialRead, SerialWrite,
};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Beside, Ending, Language, Order, Place, SdCard, Told, Work as _};

use crate::device;

use device::{Device, Held, System};

/// What lives in a `static` of the firmware.
struct Room {
    device: Pretend,
    lanes: [Lane; 2],
    desks: [Desk; 4],
}

/// Where the job in front runs, and the switch beside it.
struct Lane {
    jobs: Runner<Task, pins::Found, 2>,
    /// What the last job had of its area, on the way back.
    held: Cell<Option<(Place, Held)>>,
    /// How the last job ended.
    ended: Cell<Result<(), ProblemCode>>,
}

/// A work, on its way to who does it.
struct Task {
    order: Order<Work>,
    /// Whose code does it.
    part: u8,
    /// What goes on beside the screen has nothing of its area, and what a job goes on with has nothing of it anew.
    held: Option<Held>,
}

const FRONT: usize = 0;
const BESIDE: usize = 1;

impl Room {
    fn new() -> Self {
        let lane = |_| Lane { jobs: Runner::new(), held: Cell::new(None), ended: Cell::new(Ok(())) };
        Self { device: Pretend::new(), lanes: [FRONT, BESIDE].map(lane), desks: core::array::from_fn(|_| Desk::new()) }
    }

    /// The task that has the drivers.
    async fn work(&self, lane: usize) {
        let Lane { jobs, held: back, ended } = &self.lanes[lane];
        loop {
            let (running, Task { order: Order { work, permit, place, .. }, part, held }) = jobs.next().await;
            let Work::Pins(work) = &work else { panic!("nothing else has any work") };
            let header = self.device.header.clone();
            let (mut pins, mut power, mut wires) = (header.pins, header.power, header.wires);
            let (mut bridge, mut ear, mut reader) = (header.bridge, header.ear, header.reader);
            let changes = running.changes();
            let change = || match changes.take()?.order.work {
                Work::Pins(work) => Some(work),
                _ => None,
            };
            let permit = permit.as_ref().map(|permit| permit as &dyn ports::Permit);
            let (stop, tell) = (running.stop(), running.tell());
            let clock = &self.device.clock;
            let done = match held {
                Some(Held::Pins(mut held)) => {
                    let done = if part == 0 {
                        let parts = Parts {
                            pins: &mut pins,
                            power: &mut power,
                            modules: &header.modules,
                            slot: Slot::new(&self.desks[lane]),
                            clock,
                        };
                        running.run(clock, || perform(work, parts, permit, stop, &tell)).await
                    } else if part == 2 {
                        let parts = UartParts { bridge: &mut bridge, ear: &mut ear, clock, change: &change };
                        running.run(clock, || perform_uart(work, parts, permit, stop, &tell)).await
                    } else {
                        let parts = WiredParts {
                            power: &mut power,
                            wires: &mut wires,
                            reader: &mut reader,
                            files: Files::new(&self.desks[lane]),
                            clock,
                        };
                        running.run(clock, || perform_wired(work, parts, &mut held, permit, stop, &tell)).await
                    };
                    back.set(Some((place, Held::Pins(held))));
                    done
                }
                None => {
                    assert_eq!(work.does, pins::Does::FiveVolts);
                    running.run(clock, || keep_five_volts(&mut power, permit, stop, clock, &tell)).await
                }
                Some(_) => panic!("nothing else has any work"),
            };
            ended.set(done.expect("it hears that it has to stop"));
        }
    }
}

/// A person with a device, and what is wired to it.
struct Stage<'r> {
    device: Device,
    world: World<'r>,
}

struct World<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    /// The job of each lane, and whether it has to stop.
    going: [Option<(u32, Effect)>; 2],
    /// What a program asked for while the last job of the screen before is on its way out.
    next: Option<(Order<Work>, u8)>,
    jobs: u32,
    /// The last job that a program asked for, and what it gave.
    asked: u32,
    answer: Option<String>,
}

impl<'r> Stage<'r> {
    fn new(room: &'r Room) -> Self {
        Self::with(room, Small::default())
    }

    fn with(room: &'r Room, memory: Small) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(async || storage.borrow_mut(), &room.desks.each_ref(), Box::leak(Box::default()), &room.device.clock)
                .await
        });
        tasks.add(async { Slot::new(&room.desks[2]).mount().await.map(|_| ()) });
        tasks.add(room.work(FRONT));
        tasks.add(room.work(BESIDE));
        tasks.settle();
        let device = Device::new(System::new(memory), Turn::Landscape, Language::English);
        Self { device, world: World { room, tasks, going: [None; 2], next: None, jobs: 0, asked: 0, answer: None } }
    }

    fn at(room: &'r Room, screen: &str) -> Self {
        let mut stage = Self::new(room);
        stage.device.shell.open(screen, None).expect("it is an entry");
        stage.wait(300);
        assert!(room.device.header.pins.drives(Pin::A7).is_none(), "to open it drives nothing");
        assert!(!room.device.header.power.is_on());
        stage
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            self.device.press_for(*key, 50, &mut |device| self.world.run(device));
        }
    }

    /// Goes through a list until this row, and presses OK there.
    fn choose(&mut self, name: &str) {
        for _ in 0..20 {
            // A program reads a list in parts.
            let is_there = |first| {
                self.device.shell.look(first).lend(|screen| match screen.content {
                    ScreenContent::Rows(rows) => {
                        rows.rows.iter().any(|row| row.is_selected && row.text.is_some_and(|text| text.text == name))
                    }
                    _ => false,
                })
            };
            if (0..16).any(is_there) {
                return self.press(&[Key::Ok]);
            }
            self.press(&[Key::Down]);
        }
        panic!("there is no {name} in {}", self.read());
    }

    /// All that is on the screen.
    fn read(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| format!("{} {:?} {:?}", screen.name, screen.title, screen.content))
    }

    #[track_caller]
    fn shows(&mut self, screen: &str, words: &[&str]) {
        let read = self.read();
        assert_eq!(self.device.screen(), screen);
        words.iter().for_each(|words| assert!(read.contains(words), "no {words} in {read}"));
    }

    /// A program asks for it, and gets the answer when the job is over.
    fn ask(&mut self, request: &Request<'_>) -> Result<(), ProblemCode> {
        // Where the person is does not matter, only that nothing goes on.
        self.wait(500);
        let number = self.world.jobs + 1;
        let order = self.device.ask(number, request, None)?;
        (self.world.jobs, self.world.asked, self.world.answer) = (number, number, None);
        self.world.next = Some((order, self.device.part));
        Ok(())
    }

    fn answer(&mut self, request: &Request<'_>) -> (Result<(), ProblemCode>, String) {
        let name = self.device.screen();
        self.ask(request).unwrap_or_else(|code| panic!("{code:?} for {request:?} on {name}"));
        self.end()
    }

    /// What it says once it is over.
    fn end(&mut self) -> (Result<(), ProblemCode>, String) {
        for _ in 0..100 {
            if let Some(answer) = self.world.answer.take() {
                return (self.world.room.lanes[FRONT].ended.get(), answer);
            }
            self.wait(100);
        }
        panic!("it never ends")
    }

    /// Whether the files of the card can be reached.
    fn has_card(&mut self) -> bool {
        let room = self.world.room;
        let has_card = Rc::new(Cell::new(false));
        let says = has_card.clone();
        self.world.tasks.add(async move { says.set(Slot::new(&room.desks[2]).space().await.is_ok()) });
        self.wait(100);
        has_card.get()
    }
}

impl World<'_> {
    fn start(&mut self, (order, part): (Order<Work>, u8), device: &mut Device) {
        let (number, effect) = (order.number, order.work.effect());
        let lane = if order.beside.is_some() { BESIDE } else { FRONT };
        self.going[lane] = Some((number, effect));
        let held = (lane == FRONT).then(|| device.shell.lend(order.place).expect("nobody else has it"));
        let job = Job { number, effect, needs: Needs::NOTHING, work: Task { order, part, held } };
        self.room.lanes[lane].jobs.start(job).expect("nothing else runs");
    }

    /// One turn of the device.
    fn run(&mut self, device: &mut Device) {
        self.tasks.run_for(&self.room.device.clock, 10);
        [FRONT, BESIDE].into_iter().for_each(|lane| self.hear(lane, device));
        for (lane, going) in self.going.into_iter().enumerate() {
            let Some((number, effect)) = going else { continue };
            if lane == FRONT
                && let Some(order) = device.change(number)
            {
                let task = Task { order, part: device.part, held: None };
                assert!(self.room.lanes[lane].jobs.change(number, task));
            }
            if !device.shell.wants(number) {
                let why = if effect == Effect::Sends { Why::LetGo } else { Why::Person };
                self.room.lanes[lane].jobs.stop(number, why);
            }
        }
        if self.going[FRONT].is_none() {
            if let Some(order) = self.next.take() {
                self.start(order, device);
            } else if let Some(order) = device.order(|_| Some(self.jobs + 1)) {
                self.jobs = order.number;
                self.start((order, device.part), device);
            }
        }
        if self.going[BESIDE].is_none()
            && let Some(order) = device.order_beside(|_, _| Some(self.jobs + 1))
        {
            self.jobs = order.number;
            self.start((order, device.part), device);
        }
    }

    fn hear(&mut self, lane: usize, device: &mut Device) {
        let Lane { jobs, held, ended } = &self.room.lanes[lane];
        while let Poll::Ready((number, news)) = jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            let told = match news {
                News::Fact(found) => Told::Found(Found::Pins(found)),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(End { why, .. }) => {
                    self.going[lane] = None;
                    assert!(lane == BESIDE || self.room.device.header.is_free(), "it kept something");
                    Told::Over(match (why, ended.get()) {
                        (Some(_), _) => Ending::Stopped,
                        (None, Ok(())) => Ending::Done,
                        (None, Err(code)) => Ending::Failed(code),
                    })
                }
            };
            if let Some((place, held)) = held.take() {
                device.shell.give_back(place, held);
            }
            let is_over = matches!(told, Told::Over(_));
            device.shell.tell(number, told);
            if is_over && number == self.asked {
                self.answer = Some(format!("{:?}", device.shell.found().message));
            }
        }
    }
}

#[test]
fn a_pin_does_what_the_keys_say_and_is_let_go() {
    let room = Room::new();
    let header = &room.device.header;
    let mut stage = Stage::at(&room, "pins.pin");
    let mut levels = Vec::new();
    stage.device.press_for(Key::Ok, 300, &mut |device| {
        stage.world.run(device);
        levels.push(header.pins.drives(Pin::A7));
    });
    levels.dedup();
    assert_eq!(levels, [None, Some(Drives::High), None], "as long as the key is down");

    stage.press(&[Key::Up]);
    stage.wait(2000);
    assert_eq!(header.pins.drives(Pin::A7), Some(Drives::High), "it stays");
    // The next pin is only looked at.
    stage.press(&[Key::Right]);
    assert_eq!((header.pins.drives(Pin::A7), header.pins.drives(Pin::A6)), (Some(Drives::High), None));
    stage.press(&[Key::Back]);
    assert_eq!((header.pins.drives(Pin::A7), stage.device.screen().as_str()), (None, "pins.pin"));
    stage.press(&[Key::Back]);
    assert_eq!(stage.device.screen(), "home.read");
}

#[test]
fn a_pin_that_something_holds_is_let_go_at_once() {
    let room = Room::new();
    let mut stage = Stage::at(&room, "pins.pin");
    room.device.header.pins.hold(Pin::A7, Some(false));
    stage.press(&[Key::Up]);
    stage.wait(100);
    stage.shows("pins.pin.shorted", &["2 · A7"]);
    assert_eq!(room.device.header.pins.drives(Pin::A7), None);
    stage.press(&[Key::Ok]);
    stage.shows("pins.pin", &[]);
}

#[test]
fn power_stays_on_or_says_why_not() {
    let room = Room::new();
    let power = &room.device.header.power;
    let mut stage = Stage::at(&room, "pins");
    power.fail(Some(Fault::BatteryLow));
    stage.choose("5 V output");
    stage.shows("pins.power.failed", &["The battery is too low"]);
    power.fail(None);
    stage.press(&[Key::Ok]);
    stage.wait(100);
    stage.shows("pins", &[]);
    assert!(power.is_on());
    stage.press(&[Key::Back]);
    stage.wait(1000);
    assert!(power.is_on(), "a board goes on working");
    assert!(stage.device.shell.goes_on(Beside::FiveVolts), "and there is a sign of it");
    stage.device.shell.lock();
    stage.wait(1000);
    assert!(power.is_on());
}

#[test]
fn power_that_ends_while_its_area_is_closed_says_why() {
    let room = Room::new();
    let power = &room.device.header.power;
    let mut stage = Stage::at(&room, "pins");
    stage.choose("5 V output");
    // The first one is for the program that opened it.
    stage.press(&[Key::Back]);
    stage.wait(1000);
    stage.press(&[Key::Back]);
    stage.wait(1000);
    assert!(power.is_on() && !stage.device.screen().starts_with("pins"));
    power.fail(Some(Fault::BatteryLow));
    stage.wait(1000);
    stage.shows("pins.notice.power", &["The battery is too low"]);
    assert!(!stage.device.shell.goes_on(Beside::FiveVolts));
    stage.press(&[Key::Ok]);
    stage.shows("pins", &[]);
    assert!(!power.is_on(), "only the switch turns it on");
}

#[test]
fn a_board_that_takes_too_much_ends_5_v_whatever_is_open() {
    let room = Room::new();
    let power = &room.device.header.power;
    let mut stage = Stage::at(&room, "pins");
    stage.choose("5 V output");
    stage.wait(100);
    stage.choose("Serial monitor");
    stage.wait(100);
    stage.shows("pins.monitor", &[]);
    power.fail(Some(Fault::TooMuchCurrent));
    stage.wait(500);
    stage.shows("pins.power.failed", &[]);
    assert!(!stage.device.shell.goes_on(Beside::FiveVolts));
    // The reason is still there for the first try, and not for the next one.
    stage.press(&[Key::Ok]);
    stage.wait(100);
    stage.shows("pins.power.failed", &[]);
    power.fail(None);
    stage.press(&[Key::Ok]);
    stage.wait(100);
    stage.shows("pins.monitor", &[]);
    assert!(power.is_on());
}

/// The person turns on debug mode, which is in the settings.
fn debugging<'r>(room: &'r Room, screen: &str) -> Stage<'r> {
    let mut stage = Stage::at(room, screen);
    stage.device.shell.settings.system.debug = true;
    stage.wait(100);
    stage
}

#[test]
fn a_pin_of_the_device_itself_needs_debug_mode_and_a_yes_each_time() {
    let room = Room::new();
    let pins = &room.device.header.pins;
    let mut stage = Stage::at(&room, "pins.header");
    stage.choose("10 · SWC");
    stage.shows("pins.header.about", &["debug mode"]);
    stage.press(&[Key::Ok]);
    stage.shows("pins.header.about", &[]);
    stage.press(&[Key::Back]);

    stage.device.shell.settings.system.debug = true;
    for name in ["10 · SWC", "Speaker"] {
        for _ in 0..2 {
            stage.choose(name);
            stage.press(&[Key::Ok]);
            stage.shows("pins.header.warning", &["break"]);
            stage.press(&[Key::Ok]);
            stage.shows("pins.pin", &[name]);
            stage.press(&[Key::Up]);
            stage.wait(100);
            let pin = if name == "Speaker" { Pin::B8 } else { Pin::A14 };
            assert_eq!(pins.drives(pin), Some(Drives::High));
            // Neither the pin beside it nor all of them come without the warning.
            stage.press(&[Key::Right, Key::Left]);
            stage.shows("pins.pin", &[name]);
            stage.press(&[Key::Back]);
            assert_eq!(pins.drives(pin), None);
            stage.press(&[Key::Back]);
            stage.shows("pins.header", &[]);
        }
    }
}

#[test]
fn pin_9_lets_go_of_the_card_before_it_goes_off() {
    let room = Room::new();
    let power = &room.device.header.power;
    let mut stage = debugging(&room, "pins.header");
    assert!(stage.has_card());
    stage.choose("9 · 3V3");
    stage.press(&[Key::Ok]);
    stage.shows("pins.header.warning", &["SD card"]);
    assert!(power.has_low_rail());
    stage.press(&[Key::Ok]);
    stage.wait(200);
    assert!(!power.has_low_rail() && !stage.has_card());
    // The way back asks nothing.
    stage.shows("pins.header", &[]);
    stage.press(&[Key::Ok, Key::Ok]);
    stage.wait(500);
    assert!(power.has_low_rail() && stage.has_card());
}

/// No scene is in debug mode, so what it adds is looked at here.
#[test]
fn what_debug_mode_adds_can_be_read() {
    let mut broken = Vec::new();
    for turn in Turn::ALL {
        for language in Language::ALL {
            let room = Room::new();
            let mut stage = debugging(&room, "pins.header");
            stage.device.shell.settings.turn = turn;
            stage.device.shell.settings.language = language;
            let mut look = |stage: &mut Stage<'_>| {
                stage.wait(500);
                if stage.device.shell.draw().fit() == Fit::Broken {
                    broken.push(format!("{turn:?} {language:?} {}", stage.read()));
                }
            };
            for _ in 0..20 {
                look(&mut stage);
                stage.press(&[Key::Ok]);
                while stage.device.screen() != "pins.header" {
                    look(&mut stage);
                    let is_last = stage.device.screen() == "pins.pin" || {
                        let before = stage.device.screen();
                        stage.press(&[Key::Ok]);
                        before == stage.device.screen()
                    };
                    if is_last {
                        while stage.device.screen() != "pins.header" {
                            stage.press(&[Key::Back]);
                        }
                    }
                }
                stage.press(&[Key::Down]);
            }
        }
    }
    assert!(broken.is_empty(), "{broken:#?}");
}

#[test]
fn the_adapter_asks_before_it_takes_the_cable() {
    let room = Room::new();
    let bridge = &room.device.header.bridge;
    bridge.use_by(Taken { by: Holder::of("qFlipper"), is_cable: true });
    let mut stage = Stage::at(&room, "pins");
    stage.press(&[Key::Ok]);
    stage.wait(100);
    stage.shows("pins.serial.taken", &["qFlipper"]);
    stage.press(&[Key::Ok]);
    assert!(bridge.how().is_none(), "the first answer keeps it");
    stage.shows("pins.serial", &[]);

    stage.choose("On 13, 14");
    stage.wait(100);
    stage.press(&[Key::Down, Key::Ok]);
    stage.wait(100);
    assert!(bridge.how().is_some_and(|how| how.speed.is_none()));
    bridge.say(BridgeNews::Computer(Computer::Open(921_600)));
    for _ in 0..3 {
        bridge.say(BridgeNews::Passed(Passed { to_pin: 500, from_pin: 20, lost: 0 }));
    }
    stage.wait(500);
    stage.shows("pins.serial", &["Computer 921600", "1.5 KB", "60 B"]);
    stage.press(&[Key::Back]);
    assert!(bridge.how().is_none());
    stage.shows("pins.serial", &["1.5 KB"]);
}

#[test]
fn the_monitor_only_answers_when_it_is_told_to() {
    let room = Room::new();
    let ear = &room.device.header.ear;
    let mut stage = Stage::at(&room, "pins.monitor");
    assert_eq!(ear.line().map(|line| line.speed), Some(230_400));
    ear.say(b"boot: ready\r\n");
    stage.wait(100);
    stage.shows("pins.monitor", &["boot: ready"]);
    assert!(ear.sent().is_empty());
    stage.press(&[Key::Ok]);
    stage.choose("Echo");
    stage.wait(100);
    ear.say(b"marco");
    stage.wait(100);
    assert_eq!(ear.sent(), b"marco");
    // Back stops the echo, and the next one goes back to the text.
    stage.press(&[Key::Back, Key::Back]);
    stage.wait(100);
    ear.say(b"polo");
    stage.wait(100);
    stage.shows("pins.monitor", &["marcopolo"]);
    assert_eq!(ear.sent(), b"marco");
}

#[test]
fn a_chip_is_found_read_and_saved() {
    let room = Room::new();
    let wires = &room.device.header.wires;
    wires.set_low(true);
    let mut stage = Stage::at(&room, "pins.chips");
    stage.shows("pins.chips", &["The lines are low"]);
    wires.set_low(false);
    wires.plug(0x68, (0..=255).collect::<Vec<u8>>());
    stage.wait(1500);
    stage.shows("pins.chips", &["0x68", "Clock"]);

    stage.press(&[Key::Ok, Key::Ok]);
    stage.wait(100);
    stage.shows("pins.chip.registers", &[]);
    // Twice, and the second one gets another name.
    for _ in 0..2 {
        stage.press(&[Key::Ok]);
        stage.wait(1000);
        stage.press(&[Key::Ok]);
        stage.wait(500);
        stage.shows("pins.name.saved", &[]);
        stage.wait(2000);
        stage.shows("pins.chip.registers", &[]);
    }
    let names = room.device.card.names("pins");
    assert_eq!(names, ["Chip 68 25-12-2026 12.30.txt", "Chip 68 25-12-2026 12.30 2.txt"]);
    let file = String::from_utf8(room.device.card.file("pins/Chip 68 25-12-2026 12.30.txt").expect("it is there"))
        .expect("text");
    let lines: Vec<_> = file.lines().collect();
    assert_eq!(lines[..2], ["Address: 0x68", "Maybe: DS3231, DS1307, MPU-6050"]);
    assert_eq!((lines[2], lines.len()), ("00: 00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F", 18));

    stage.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    room.device.card.pull_out();
    stage.press(&[Key::Ok]);
    stage.wait(1000);
    stage.press(&[Key::Ok]);
    stage.wait(500);
    stage.device.shell.sd_card(SdCard::Missing);
    stage.shows("sdcard.gone", &[]);
    stage.wait(500);
    // First back to the name, which may be what was wrong.
    stage.press(&[Key::Back]);
    stage.shows("pins.name", &[]);
    stage.press(&[Key::Back]);
    stage.shows("pins.chip.registers", &[]);

    // Whoever pulls a wire hears of it.
    stage.press(&[Key::Back]);
    wires.unplug(0x68);
    stage.wait(1500);
    stage.shows("pins.chips", &["0x68", "No answer"]);
}

#[test]
fn a_reader_of_doors_has_power_only_while_somebody_listens() {
    let room = Room::new();
    let header = &room.device.header;
    let mut stage = Stage::at(&room, "pins.door");
    stage.press(&[Key::Ok]);
    stage.wait(100);
    assert!(header.power.is_on());
    header.reader.show(DoorCode { value: 0x216_611E, bits: 26, is_key: false });
    stage.wait(100);
    stage.shows("pins.door", &["216611E", "26 bits"]);
    stage.press(&[Key::Back]);
    stage.wait(100);
    assert!(!header.power.is_on());
    stage.shows("pins.door", &["216611E"]);
}

#[test]
fn a_module_is_looked_for_where_the_person_says() {
    let room = Room::new();
    let mut stage = Stage::at(&room, "pins.modules");
    // Under what is connected.
    stage.press(&[Key::Down]);
    let mut places = vec![waits_for_modules_on(stage.device.shell.app())];
    for _ in 0..3 {
        stage.press(&[Key::Right]);
        places.push(waits_for_modules_on(stage.device.shell.app()));
    }
    assert_eq!(places, [Some(ports::Uart::First), Some(ports::Uart::Second), None, Some(ports::Uart::First)]);
}

#[test]
fn a_program_reads_what_is_wired() {
    let room = Room::new();
    let header = &room.device.header;
    let mut stage = Stage::new(&room);
    header.wires.plug(0x3C, vec![7; 16]);
    header.wires.plug(0x57, (0..512).map(|at| at as u8 ^ 0x55).collect::<Vec<u8>>());
    header.pins.set_volts(165);
    header.modules.connect(Connected { speed: 230_400, since: room.device.clock.now() });

    let (done, found) = stage.answer(&Request::ChipsFind);
    assert_eq!((done, found.contains("count: 2, addresses: \"3C 57\"")), (Ok(()), true), "{found}");
    let read = ChipsRead { address: 0x57, register: 0x102, register_bytes: 2, count: 20 };
    let (done, found) = stage.answer(&Request::ChipsRead(read));
    let bytes: Vec<u8> = (0..20).map(|at| (2 + at) ^ 0x55).collect();
    assert_eq!((done, found.contains(&format!("data: {bytes:?}"))), (Ok(()), true), "{found}");
    let (done, _) = stage.answer(&Request::ChipsRead(ChipsRead { address: 0x20, ..read }));
    assert_eq!(done, Err(ProblemCode::NotFound));

    let write = ChipsWrite { address: 0x57, register: 0x102, register_bytes: 2, data: &[1, 2, 3] };
    let (done, found) = stage.answer(&Request::ChipsWrite(write));
    assert_eq!((done, found.contains("written: 3")), (Ok(()), true), "{found}");
    assert_eq!(header.wires.registers(0x57).expect("it is there")[0x101..0x106], [0x54, 1, 2, 3, 0x50]);
    stage.shows("pins.chip.written", &[]);

    let watch = PinsWatch { pin: 3, ..PinsWatch::default() };
    let (done, found) = stage.answer(&Request::PinsWatch(watch));
    assert_eq!((done, found.contains("millivolts: 1650")), (Ok(()), true), "{found}");
    let (done, found) = stage.answer(&Request::ModulesLook);
    assert_eq!((done, found.contains("is_connected: true, listens: Pins1314")), (Ok(()), true), "{found}");
    let (done, found) = stage.answer(&Request::PinsLook);
    assert_eq!((done, found.contains("number: 18, does: Ground")), (Ok(()), true), "{found}");

    header.reader.show(DoorCode { value: 0x216_611E, bits: 26, is_key: false });
    let (done, found) = stage.answer(&Request::DoorRead(DoorRead::default()));
    assert_eq!((done, found.contains("code: \"216611E\", bits: 26")), (Ok(()), true), "{found}");
    assert_eq!(stage.answer(&Request::SfpRead).0, Err(ProblemCode::NotFound));
}

#[test]
fn a_program_gets_all_that_there_is_to_know() {
    let room = Room::new();
    let header = &room.device.header;
    let mut stage = Stage::new(&room);
    let hears = |(done, found): (Result<(), ProblemCode>, String), words: &[&str]| {
        assert_eq!(done, Ok(()), "{found}");
        words.iter().for_each(|words| assert!(found.contains(words), "no {words} in {found}"));
    };

    header.modules.connect(Connected { speed: 230_400, since: room.device.clock.now() });
    stage.wait(5000);
    hears(stage.answer(&Request::ModulesLook), &["speed: 230400, connected_for_s: 5, last_end: None"]);
    header.modules.end(ModuleEnd::Garbled);
    hears(stage.answer(&Request::ModulesLook), &["is_connected: false", "speed: 0", "last_end: Garbled"]);

    let pin = "number: 4, does: Free, can_control: true, can_measure: true";
    let reserved = "number: 10, does: Free, can_control: false";
    hears(stage.answer(&Request::PinsLook), &[pin, reserved, "\"1 5V, 2 A7 PA7, 3", ", 18 GND\""]);

    let watch = PinsWatch { pin: 2, for_ms: 1000, ..PinsWatch::default() };
    stage.ask(&Request::PinsWatch(watch)).expect("it can begin");
    stage.wait(100);
    header.pins.hold_after(1500, Pin::A7, true);
    header.pins.hold_after(250, Pin::A7, false);
    hears(stage.end(), &["changes: 2", "stays: [PinsWatchResultStay { us: 1500 }, PinsWatchResultStay { us: 250 }]"]);

    header.wires.plug(0x57, vec![0; 512]);
    let data: Vec<u8> = (1..=100).collect();
    let write = ChipsWrite { address: 0x57, register: 0x80, register_bytes: 2, data: &data };
    hears(stage.answer(&Request::ChipsWrite(write)), &["written: 100"]);
    assert_eq!(header.wires.registers(0x57).expect("it is there")[0x80..0x80 + 100], data);

    // The same card a moment later is one card.
    let show = |value| header.reader.show(DoorCode { value, bits: 26, is_key: false });
    [0x216_611E, 0x216_611E, 0x216_611F].into_iter().for_each(show);
    let read = stage.answer(&Request::DoorRead(DoorRead { count: 2 }));
    hears(read, &["code: \"216611F\"", "all: \"216611E/26 216611F/26\""]);

    let mut id = vec![0; 256];
    (id[0], id[2], id[12]) = (3, 7, 103);
    id[20..36].copy_from_slice(b"ACME OPTICS     ");
    id[63] = id[..63].iter().fold(0, |sum: u8, byte| sum.wrapping_add(*byte));
    header.wires.plug(0x50, id);
    hears(stage.answer(&Request::SfpRead), &["ACME OPTICS\\n", "Connector: LC"]);

    hears(stage.answer(&Request::PinsPower(PinsPower { is_on: true, ..PinsPower::default() })), &["millivolts: 5080"]);
    stage.wait(1000);
    assert!(header.power.is_on(), "the answer is over, and 5 V stays");
    let off = PinsPower::default();
    hears(stage.answer(&Request::PinsPower(off)), &["is_on: false"]);
    stage.wait(1000);
    assert!(!header.power.is_on());
}

#[test]
fn a_program_talks_to_what_is_on_the_serial_pins() {
    let room = Room::new();
    let ear = &room.device.header.ear;
    let mut stage = Stage::new(&room);
    let write = SerialWrite { data: b"AT\r\n", speed: 9600, for_ms: 5000, quiet_ms: 300, ..SerialWrite::default() };
    stage.ask(&Request::SerialWrite(write)).expect("it can begin");
    stage.wait(100);
    assert_eq!((ear.sent().as_slice(), ear.line().map(|line| line.speed)), (&b"AT\r\n"[..], Some(9600)));
    // It waits for the first byte as long as it was told, and not much longer for the next one.
    stage.wait(2000);
    ear.say(b"O");
    stage.wait(200);
    ear.say(b"K");
    stage.wait(100);
    assert!(ear.line().is_some());
    stage.wait(400);
    assert!(ear.line().is_none());
    let (done, found) = stage.end();
    assert_eq!((done, found.contains("written: 4, data: [79, 75], broken: 0")), (Ok(()), true), "{found}");

    let read = SerialRead { port: SerialOpenPort::Pins1516, for_ms: 500, ..SerialRead::default() };
    stage.ask(&Request::SerialRead(read)).expect("it can begin");
    stage.wait(100);
    let line = ear.line().map(|line| (line.uart, line.speed));
    assert_eq!(line, Some((ports::Uart::Second, 230_400)), "the speed is the one of the person");
    ear.spoil(Broken::Frame);
    ear.say(&[0, 255]);
    let (done, found) = stage.end();
    assert_eq!((done, found.contains("data: [0, 255], broken: 1")), (Ok(()), true), "{found}");
    assert_eq!(ear.sent(), b"AT\r\n", "it only listens");

    // What is more than the answer holds ends it.
    stage.ask(&Request::SerialRead(SerialRead::default())).expect("it can begin");
    stage.wait(100);
    (0..20).for_each(|_| ear.say(&[7; 30]));
    let (done, found) = stage.end();
    assert_eq!((done, found.matches('7').count()), (Ok(()), 512));

    // Back stops it before the answer came.
    stage.ask(&Request::SerialWrite(write)).expect("it can begin");
    stage.wait(100);
    stage.press(&[Key::Back]);
    assert!(ear.line().is_none());
}

#[test]
fn a_program_reaches_the_pins_of_the_device_itself_only_in_debug_mode() {
    let room = Room::new();
    let header = &room.device.header;
    let mut stage = Stage::new(&room);
    let set = Request::PinsSet(PinsSet { low: "19", for_ms: 500, ..PinsSet::default() });
    let watch = Request::PinsWatch(PinsWatch { pin: 17, ..PinsWatch::default() });
    let rail = |is_on| Request::PinsPower(PinsPower { is_on, rail: PinsPowerRail::ThreeVolts });
    for request in [&set, &watch, &rail(false)] {
        assert_eq!(stage.ask(request), Err(ProblemCode::Invalid), "{request:?}");
    }
    assert!(!stage.answer(&Request::PinsLook).1.contains("number: 19"));

    stage.device.shell.settings.system.debug = true;
    stage.ask(&set).expect("it can begin");
    stage.wait(100);
    assert_eq!(header.pins.drives(Pin::B8), Some(Drives::Low));
    assert_eq!(stage.end().0, Ok(()));
    assert_eq!(stage.answer(&watch).0, Ok(()));
    let (_, found) = stage.answer(&Request::PinsLook);
    assert!(found.contains("number: 20, does: Free, can_control: true"), "{found}");
    assert!(found.contains(", 19 PB8, 20 PB9\""), "{found}");
    for is_on in [false, true] {
        let (done, found) = stage.answer(&rail(is_on));
        assert_eq!((done, found.contains(&format!("is_on: {is_on}"))), (Ok(()), true), "{found}");
        assert_eq!((header.power.has_low_rail(), stage.has_card()), (is_on, is_on));
    }
}

#[test]
fn a_program_drives_a_pin_until_it_is_told_to_stop() {
    let room = Room::new();
    let header = &room.device.header;
    let mut stage = Stage::new(&room);
    let set = PinsSet { high: "2 5", low: "15", wave: 4, hertz: 1000, ..PinsSet::default() };
    stage.ask(&Request::PinsSet(set)).expect("it can begin");
    stage.wait(3000);
    let wave = Drives::Wave { hertz: 1000, pulse: 50 };
    let levels = [Pin::A7, Pin::B3, Pin::C1, Pin::A4].map(|pin| header.pins.drives(pin));
    assert_eq!(levels, [Some(Drives::High), Some(Drives::High), Some(Drives::Low), Some(wave)]);
    // The person stops it with one key.
    stage.press(&[Key::Back]);
    assert_eq!(header.pins.drives(Pin::A7), None);
    stage.wait(10_000);

    let (done, found) = stage.answer(&Request::PinsSet(PinsSet { high: "2", for_ms: 500, ..PinsSet::default() }));
    assert_eq!((done, found.as_str()), (Ok(()), "PinsSet(PinsSetResult { shorted: 0 })"));
    header.pins.hold(Pin::B3, Some(true));
    let (done, found) = stage.answer(&Request::PinsSet(PinsSet { low: "2 5", ..PinsSet::default() }));
    assert_eq!((done, found.as_str()), (Err(ProblemCode::Failed), "PinsSet(PinsSetResult { shorted: 5 })"));

    header.power.fail(Some(Fault::Charging));
    let (done, found) = stage.answer(&Request::PinsPower(PinsPower { is_on: true, ..PinsPower::default() }));
    assert_eq!((done, found.contains("is_on: false, fault: Charging")), (Err(ProblemCode::Failed), true), "{found}");

    // Only the person can take something from somebody.
    header.pins.use_by(Taken { by: Holder::of("Wi-Fi board"), is_cable: false });
    let (done, _) = stage.answer(&Request::PinsSet(PinsSet { high: "2", ..PinsSet::default() }));
    assert_eq!(done, Err(ProblemCode::Busy));
    stage.shows("pins.taken", &["Wi-Fi board"]);
}

#[test]
fn a_program_that_asks_for_nonsense_gets_nothing() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let set = PinsSet::default();
    for wrong in [
        set,
        PinsSet { high: "2 2", ..set },
        PinsSet { high: "2", low: "2", ..set },
        PinsSet { high: "13", ..set },
        PinsSet { high: "two", ..set },
        PinsSet { wave: 3, hertz: 100, ..set },
        PinsSet { wave: 2, hertz: 200_001, ..set },
        PinsSet { high: "2", wave: 2, hertz: 100, ..set },
        PinsSet { wave: 2, hertz: 100, pulse: 100, ..set },
    ] {
        assert_eq!(stage.ask(&Request::PinsSet(wrong)), Err(ProblemCode::Invalid), "{wrong:?}");
    }
    let read = ChipsRead { address: 0x50, register: 0, register_bytes: 1, count: 1 };
    for wrong in [
        ChipsRead { address: 0x78, ..read },
        ChipsRead { register: 256, ..read },
        ChipsRead { register_bytes: 3, ..read },
        ChipsRead { count: 257, ..read },
    ] {
        assert_eq!(stage.ask(&Request::ChipsRead(wrong)), Err(ProblemCode::Invalid), "{wrong:?}");
    }
    let lines = oxiflipper_protocol::oxi::SerialOpenLines::Pins1615;
    let open = SerialOpen { port: SerialOpenPort::Pins1516, lines, ..SerialOpen::default() };
    assert_eq!(stage.ask(&Request::SerialOpen(open)), Err(ProblemCode::Invalid));
    assert_eq!(stage.device.screen(), "home.read");
}

/// All of it goes out in its order and once, through the port that a program opened and no other.
#[test]
fn a_program_writes_to_the_port_that_it_opened() {
    let room = Room::new();
    let bridge = &room.device.header.bridge;
    let mut stage = Stage::at(&room, "pins.serial");
    let write =
        |stage: &mut Stage<'_>, data: &[u8]| stage.device.shell.bring(&Request::SerialPass(SerialPass { data }));
    assert_eq!(write(&mut stage, b"AT"), Err(ProblemCode::NotFound));
    stage.press(&[Key::Ok]);
    assert!(bridge.how().is_some());
    assert_eq!(write(&mut stage, b"AT"), Err(ProblemCode::NotFound), "the person opened this one");
    stage.press(&[Key::Back, Key::Back]);
    // What a person stops stays quiet for a while.
    stage.wait(10_000);

    let open = SerialOpen { speed: 9600, ..SerialOpen::default() };
    stage.ask(&Request::SerialOpen(open)).expect("it can begin");
    stage.wait(100);
    let long = [b'x'; 64];
    let mut whole = Vec::new();
    for data in [&b"AT\r\n"[..], b"AT\r\n", &long] {
        assert_eq!(write(&mut stage, data), Ok(stage.world.asked));
        assert_eq!(write(&mut stage, b"AT"), Err(ProblemCode::Busy), "the ones before did not go out yet");
        stage.wait(50);
        whole.extend(data);
        assert_eq!(bridge.sent(), whole);
    }
    assert_eq!(write(&mut stage, &[b'x'; 65]), Err(ProblemCode::Invalid));
    assert!(bridge.how().is_some_and(|how| how.speed == Some(9600)), "it is the same job");
    stage.press(&[Key::Back]);
    assert_eq!(write(&mut stage, b"AT"), Err(ProblemCode::StoppedByPerson));
}

/// An adapter that a program opened is as the program wants it, and the settings of the person stay.
#[test]
fn the_adapter_begins_when_its_code_comes_late() {
    let room = Room::new();
    let bridge = &room.device.header.bridge;
    let memory = Small::default();
    let mut stage = Stage::with(&room, memory.clone());
    stage.device.shell.open("pins", None).expect("it is an area");
    stage.wait(300);
    let comes = |stage: &mut Stage<'_>| {
        stage.device.shell.arrived(memory.ends());
        stage.wait(100);
    };
    memory.waits();
    stage.press(&[Key::Ok]);
    // Nothing is sent, and the list does not move, until the code is there.
    stage.press(&[Key::Down]);
    assert!(bridge.how().is_none());
    comes(&mut stage);
    stage.shows("pins.serial", &["On 13, 14"]);
    assert!(bridge.how().is_some(), "the key said that it begins");

    stage.press(&[Key::Back]);
    assert!(bridge.how().is_none());
    stage.press(&[Key::Back]);
    comes(&mut stage);
    assert_eq!((stage.device.screen().as_str(), stage.device.selected().as_str()), ("pins", "USB serial"));

    stage.press(&[Key::Ok]);
    stage.device.shell.sd_card(SdCard::Missing);
    memory.has_card(false);
    comes(&mut stage);
    assert_eq!(stage.device.screen(), "opening.no-card");
    memory.has_card(true);
    stage.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    comes(&mut stage);
    stage.shows("pins.serial", &["On 13, 14"]);
    assert!(bridge.how().is_none(), "a card that is put in begins nothing");
    stage.press(&[Key::Up, Key::Ok]);
    assert!(bridge.how().is_some());
}

#[test]
fn a_program_opens_the_adapter_in_its_own_way() {
    let room = Room::new();
    let bridge = &room.device.header.bridge;
    let mut stage = Stage::new(&room);
    let open = SerialOpen { port: SerialOpenPort::Pins1516, speed: 9600, for_ms: 1000, ..SerialOpen::default() };
    stage.ask(&Request::SerialOpen(open)).expect("it can begin");
    stage.wait(100);
    assert!(bridge.how().is_some_and(|how| how.uart == ports::Uart::Second && how.speed == Some(9600)));
    stage.shows("pins.serial", &["On 15, 16", "9600"]);
    bridge.say(BridgeNews::Passed(Passed { to_pin: 3, from_pin: 4, lost: 0 }));
    stage.wait(1500);
    assert!(bridge.how().is_none());
    let found = stage.world.answer.take().expect("it is over");
    assert!(found.contains("to_pin: 3, from_pin: 4"), "{found}");
    stage.press(&[Key::Back]);
    // What a person stops stays quiet for a while.
    stage.wait(10_000);
    stage.device.shell.open("pins.serial", None).expect("it is an entry");
    stage.wait(100);
    stage.shows("pins.serial", &["On 13, 14"]);
}
