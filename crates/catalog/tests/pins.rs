// SPDX-License-Identifier: GPL-3.0-only

//! The header from the first key to the pins, and from what is wired to them back to the display. The header and the
//! card are pretend ones, and all else is what runs on the device.

use std::cell::Cell;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{End, Job, Needs, News, Runner, Why};
use oxiflipper_area_pins::{self as pins, Parts, perform};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_ports::{
    self as ports, BridgeNews, Computer, Desk, DoorCode, Drives, Fault, Files, Holder, Passed, Pin, Slot, Taken, serve,
};
use oxiflipper_pretend::{Device as Pretend, Tasks};
use oxiflipper_protocol::oxi::{
    ChipsRead, ChipsWrite, Effect, PinsPower, PinsSet, PinsWatch, ProblemCode, Request, ScreenContent, SerialOpen,
    SerialOpenPort, SerialWrite,
};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Order, Place, SdCard, Told, Work as _};

mod device;

use device::{Device, Held, System};

/// What lives in a `static` of the firmware.
struct Room {
    device: Pretend,
    /// What a job goes on with has nothing of the area anew.
    jobs: Runner<(Order<Work>, Option<Held>), pins::Found, 2>,
    desks: [Desk; 2],
    /// What the last job had of its area, on the way back.
    held: Cell<Option<(Place, Held)>>,
    /// How the last job ended.
    ended: Cell<Result<(), ProblemCode>>,
}

impl Room {
    fn new() -> Self {
        let desks = [Desk::new(), Desk::new()];
        Self { device: Pretend::new(), jobs: Runner::new(), desks, held: Cell::new(None), ended: Cell::new(Ok(())) }
    }

    /// The task that has the drivers.
    async fn work(&self) {
        loop {
            let (running, (Order { work, permit, place, .. }, held)) = self.jobs.next().await;
            let (Work::Pins(work), Some(Held::Pins(mut held))) = (&work, held) else {
                panic!("nothing else has any work")
            };
            let header = self.device.header.clone();
            let (mut pins, mut power, mut wires) = (header.pins, header.power, header.wires);
            let (mut bridge, mut ear, mut reader) = (header.bridge, header.ear, header.reader);
            let changes = running.changes();
            let change = || match changes.take()?.0.work {
                Work::Pins(work) => Some(work),
                _ => None,
            };
            let parts = Parts {
                pins: &mut pins,
                power: &mut power,
                wires: &mut wires,
                bridge: &mut bridge,
                ear: &mut ear,
                reader: &mut reader,
                modules: &header.modules,
                files: Files::new(&self.desks[0]),
                clock: &self.device.clock,
                change: &change,
            };
            let permit = permit.as_ref().map(|permit| permit as &dyn ports::Permit);
            let (stop, tell) = (running.stop(), running.tell());
            let done = running.run(&self.device.clock, || perform(work, parts, &mut held, permit, stop, &tell)).await;
            self.ended.set(done.expect("it hears that it has to stop"));
            self.held.set(Some((place, Held::Pins(held))));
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
    /// The job in front, and whether it has to stop.
    going: Option<(u32, Effect)>,
    /// What a program asked for while the last job of the screen before is on its way out.
    next: Option<Order<Work>>,
    jobs: u32,
    /// The last job that a program asked for, and what it gave.
    asked: u32,
    answer: Option<String>,
}

impl<'r> Stage<'r> {
    fn new(room: &'r Room) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let mut storage = Storage::new(room.device.card.clone());
            serve(&mut storage, &[&room.desks[0], &room.desks[1]], &room.device.clock).await
        });
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.map(|_| ()) });
        tasks.add(room.work());
        tasks.settle();
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        Self { device, world: World { room, tasks, going: None, next: None, jobs: 0, asked: 0, answer: None } }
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
        self.world.next = Some(order);
        Ok(())
    }

    fn answer(&mut self, request: &Request<'_>) -> (Result<(), ProblemCode>, String) {
        let name = self.device.screen();
        self.ask(request).unwrap_or_else(|code| panic!("{code:?} for {request:?} on {name}"));
        for _ in 0..100 {
            if let Some(answer) = self.world.answer.take() {
                return (self.world.room.ended.get(), answer);
            }
            self.wait(100);
        }
        panic!("it never ends")
    }
}

impl World<'_> {
    fn start(&mut self, order: Order<Work>, device: &mut Device) {
        let (number, effect) = (order.number, order.work.effect());
        self.going = Some((number, effect));
        let held = device.shell.lend(order.place).expect("nobody else has it");
        let job = Job { number, effect, needs: Needs::NOTHING, work: (order, Some(held)) };
        self.room.jobs.start(job).expect("nothing else runs");
    }

    /// One turn of the device.
    fn run(&mut self, device: &mut Device) {
        self.tasks.run_for(&self.room.device.clock, 10);
        while let Poll::Ready((number, news)) = self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            let told = match news {
                News::Fact(found) => Told::Found(Found::Pins(found)),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(End { why, .. }) => {
                    self.going = None;
                    assert!(self.room.device.header.is_free(), "it kept something");
                    Told::Over(match (why, self.room.ended.get()) {
                        (Some(_), _) => Ending::Stopped,
                        (None, Ok(())) => Ending::Done,
                        (None, Err(code)) => Ending::Failed(code),
                    })
                }
            };
            if let Some((place, held)) = self.room.held.take() {
                device.shell.give_back(place, held);
            }
            let is_over = matches!(told, Told::Over(_));
            device.shell.tell(number, told);
            if is_over && number == self.asked {
                self.answer = Some(format!("{:?}", device.shell.found()));
            }
        }
        if let Some((number, effect)) = self.going {
            if let Some(order) = device.change(number) {
                assert!(self.room.jobs.change(number, (order, None)));
            }
            if !device.shell.wants(number) {
                self.room.jobs.stop(number, if effect == Effect::Sends { Why::LetGo } else { Why::Person });
            }
        } else if let Some(order) = self.next.take() {
            self.start(order, device);
        } else if let Some(order) = device.order(|_| Some(self.jobs + 1)) {
            self.jobs = order.number;
            self.start(order, device);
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
    assert_eq!(stage.device.screen(), "home.favorites");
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
    assert_eq!(names, ["Chip 68.txt", "Chip 68 2.txt"]);
    let file = String::from_utf8(room.device.card.file("pins/Chip 68.txt").expect("it is there")).expect("text");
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
fn a_program_reads_what_is_wired() {
    let room = Room::new();
    let header = &room.device.header;
    let mut stage = Stage::new(&room);
    header.wires.plug(0x3C, vec![7; 16]);
    header.wires.plug(0x57, (0..512).map(|at| at as u8 ^ 0x55).collect::<Vec<u8>>());
    header.pins.set_volts(165);
    header.modules.connect(true);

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
    let (done, found) = stage.answer(&Request::DoorRead);
    assert_eq!((done, found.contains("code: \"216611E\", bits: 26")), (Ok(()), true), "{found}");
    assert_eq!(stage.answer(&Request::SfpRead).0, Err(ProblemCode::NotFound));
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
    let (done, found) = stage.answer(&Request::PinsPower(PinsPower { is_on: true }));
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
    assert_eq!(stage.device.screen(), "home.favorites");
}

/// All of it goes out in its order and once, through the port that a program opened and no other.
#[test]
fn a_program_writes_to_the_port_that_it_opened() {
    let room = Room::new();
    let bridge = &room.device.header.bridge;
    let mut stage = Stage::at(&room, "pins.serial");
    let write =
        |stage: &mut Stage<'_>, data: &[u8]| stage.device.shell.bring(&Request::SerialWrite(SerialWrite { data }));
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
