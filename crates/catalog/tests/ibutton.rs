// SPDX-License-Identifier: GPL-3.0-only

//! Contact keys from the button that is pressed to the wire and the card, by a person and by a program. The keys on the
//! pins, the reader and the blocks of the card are pretend ones, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::convert::Infallible;
use std::future::{pending, poll_fn};
use std::rc::Rc;
use std::task::Poll;

use oxiflipper_area_home as home;
use oxiflipper_area_ibutton::{Bench, Shelf};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key as Button, Turn};
use oxiflipper_ibutton::{Cyfral, Dallas, Decoder, Exchange, Host, Job, Key, Rom, Slave, Speed};
use oxiflipper_ports::{Answering, Contact, Desk, Ear, Files, Late, Permit, Slot, Stop, contact::Pull, serve};
use oxiflipper_pretend::Tasks;
use oxiflipper_protocol::oxi::{
    IbuttonSearch, JobFound, ProblemCode, Request, ScreenContent, TagContents, TagCopy, TagCopyPart, TagCopyResultEnd,
    TagEdit, TagFacts, TagRead, TagReadTechnology, TagSave, TagUse,
};
use oxiflipper_signal::{Decoder as _, Encoder as _, Level, Pulse};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Order, Ticket, Told};

mod device;

use device::{Device, System};

const GATE: Rom = Rom([0x01, 0x2F, 0x3A, 0x4B, 0x5C, 0x00, 0x00, 0x22]);
const FILE: &str = "Filetype: Flipper iButton key
Version: 2
Protocol: DS1990
Rom Data: 01 2F 3A 4B 5C 00 00 22
";

/// Something that is held to the pins, or the device itself while it is a key.
struct Held {
    slave: Slave<'static>,
    /// It takes the number that is written as onto an RW1990: 0xD5, and then each bit upside down.
    is_blank: bool,
    bits: Vec<bool>,
}

impl Held {
    fn new(rom: Rom, memory: &[u8]) -> Self {
        let memory: &'static mut [u8] = Box::leak(memory.into());
        Self {
            slave: Slave::new(Dallas::of(rom), memory).expect("all of its memory"),
            is_blank: false,
            bits: Vec::new(),
        }
    }

    fn blank(rom: Rom) -> Self {
        Self { is_blank: true, ..Self::new(rom, &[]) }
    }

    fn rom(&self) -> Rom {
        let Key::Dallas(key) = self.slave.key() else { panic!("only these answer") };
        key.rom
    }
}

impl Answering for Held {
    fn answer(&self) -> Option<u32> {
        self.slave.answer()
    }

    fn rose(&mut self, low: u32) -> Option<(u32, u32)> {
        const RESET: u32 = 136;
        // What it says itself after that.
        const PRESENCE: u32 = 100;
        if low >= RESET {
            self.bits.clear();
        } else if low < PRESENCE {
            self.bits.push(low <= 20);
        }
        let hold = self.slave.rose(low).map(|hold| (hold.after, hold.low));
        let bytes: Vec<u8> =
            self.bits.chunks(8).map(|bits| bits.iter().rev().fold(0, |byte, bit| byte << 1 | u8::from(*bit))).collect();
        if let ([0xD5, rom @ ..], true, 72) = (bytes.as_slice(), self.is_blank, self.bits.len()) {
            let rom: [u8; 8] = rom.try_into().expect("eight of them");
            *self = Self::blank(Rom(rom.map(|byte| !byte)));
        }
        hold
    }

    fn is_fast(&self) -> bool {
        self.slave.is_fast()
    }
}

/// Pulls the wire once, with all of these on it.
fn pull(keys: &mut [&mut dyn Answering], Pull { low, look, .. }: Pull) -> bool {
    if low == 0 {
        return true;
    }
    let is_low_for = keys.iter().filter_map(|key| key.answer()).fold(low, u32::max);
    let holds: Vec<_> = keys.iter_mut().filter_map(|key| key.rose(is_low_for)).collect();
    let from = is_low_for + holds.iter().map(|(after, _)| *after).min().unwrap_or(0);
    let to = is_low_for + holds.iter().map(|(after, low)| after + low).max().unwrap_or(0);
    if to > from {
        keys.iter_mut().for_each(|key| assert_eq!(key.rose(to - from), None));
    }
    let look = low + look.unwrap_or(0);
    look >= is_low_for && !(from..to).contains(&look)
}

/// What is at the pins, and what came of it.
#[derive(Default)]
struct Pins {
    keys: Vec<Held>,
    /// A key is taken away after so many more pulls.
    leaves_after: Option<usize>,
    /// A reader asks the device for its number that often.
    asks: usize,
    /// What a reader got.
    read: Vec<Rom>,
    /// What went out by itself.
    said: Vec<Pulse>,
}

struct Wire<'r> {
    pins: &'r RefCell<Pins>,
    ear: oxiflipper_pretend::Ear,
}

impl Contact for Wire<'_> {
    async fn pull(&mut self, now: Pull) -> bool {
        let pins = &mut *self.pins.borrow_mut();
        if let Some(left) = &mut pins.leaves_after {
            match left.checked_sub(1) {
                Some(less) => *left = less,
                None => {
                    pins.keys.clear();
                    pins.leaves_after = None;
                }
            }
        }
        let mut keys: Vec<&mut dyn Answering> = pins.keys.iter_mut().map(|key| key as _).collect();
        pull(&mut keys, now)
    }

    async fn be<K: Answering + Send>(&mut self, _: &impl Permit, key: &mut K) -> Infallible {
        poll_fn(|_| {
            let mut pins = self.pins.borrow_mut();
            for _ in 0..std::mem::take(&mut pins.asks) {
                let mut host = Host::new(Exchange::new(Speed::Regular).send(&[0x33]).read(8));
                run(&mut host, key);
                let got = host.outcome().and_then(Option::as_ref).expect("it answers");
                pins.read.push(Rom(*got.first_chunk().expect("eight bytes")));
            }
            Poll::Pending
        })
        .await
    }

    async fn talk(&mut self, _: &impl Permit, pulses: &mut impl Iterator<Item = Pulse>) -> Result<(), Late> {
        self.pins.borrow_mut().said.extend(pulses.take(200));
        pending().await
    }

    fn ear(&mut self) -> &mut dyn Ear {
        &mut self.ear
    }
}

fn run<J: Job>(host: &mut Host<J>, key: &mut impl Answering) {
    while let Some(slot) = host.slot() {
        let is_high = pull(&mut [&mut *key], Pull { low: slot.low, look: slot.look, rest: slot.rest });
        host.saw(if is_high { Level::High } else { Level::Low });
    }
}

type News = RefCell<VecDeque<(u32, Told<Found>)>>;

/// What lives in a `static` of the firmware.
struct Room {
    device: oxiflipper_pretend::Device,
    desks: [Desk; 2],
    pins: RefCell<Pins>,
    shelf: Cell<Option<Box<Shelf>>>,
    news: News,
}

impl Room {
    fn new() -> Self {
        Self {
            device: oxiflipper_pretend::Device::new(),
            desks: [Desk::new(), Desk::new()],
            pins: RefCell::default(),
            shelf: Cell::new(Some(Box::default())),
            news: News::default(),
        }
    }

    /// This part of the area wants it, and its code does it.
    async fn work(&self, part: u8, order: Order<Work>, stop: Rc<Stop>) {
        let Order { number, work, permit, place, .. } = order;
        let work = match work {
            Work::Ibutton(work) => work,
            // It is of the tabs, where a key goes that was saved.
            Work::Home(work) => {
                let mut tell = |found| self.news.borrow_mut().push_back((number, Told::Found(Found::Home(found))));
                let done = home::run(&mut Files::new(&self.desks[0]), &work, &System::has_screen, &mut tell).await;
                let ending = done.map_or_else(Ending::Failed, |()| Ending::Done);
                return self.news.borrow_mut().push_back((number, Told::Over(ending)));
            }
            _ => panic!("nothing else has any work"),
        };
        let mut shelf = self.shelf.take().expect("one work at a time");
        let mut contact = Wire { pins: &self.pins, ear: self.device.ear.clone() };
        let files = Files::new(&self.desks[0]);
        let mut bench = Bench { contact: &mut contact, files, clock: &self.device.clock, shelf: &mut shelf };
        let mut tell = |told: Told<_>| {
            let told = told.of(|found| Some(Found::Ibutton(found))).expect("all of them");
            self.news.borrow_mut().push_back((number, told));
        };
        let ending = match part {
            0 => bench.run(&work, place.opening, permit.as_ref(), &stop, &mut tell).await,
            _ => bench.run_copying(&work, place.opening, permit.as_ref(), &stop, &mut tell).await,
        };
        tell(Told::Over(ending));
        self.shelf.set(Some(shelf));
    }
}

/// Whoever runs the work: it asks after every key and every tick, and has one work at a time.
struct World<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    going: Option<(u32, Rc<Stop>)>,
    jobs: u32,
}

impl World<'_> {
    /// Every 10 ms, and a bit more often around a key.
    fn run(&mut self, device: &mut Device) {
        self.tasks.run_for(&self.room.device.clock, 10);
        loop {
            self.tasks.settle();
            while let Some((number, told)) = { self.room.news.borrow_mut().pop_front() } {
                let is_going = self.going.as_ref().is_some_and(|(going, _)| *going == number);
                if is_going && matches!(told, Told::Over(_)) {
                    self.going = None;
                }
                device.shell.tell(number, told);
            }
            if let Some((number, stop)) = &self.going {
                if device.shell.wants(*number) || !stop.is_wanted() {
                    return;
                }
                stop.stop();
                continue;
            }
            let begin = |_: &Ticket| {
                self.jobs += 1;
                Some(self.jobs)
            };
            let Some(order) = device.next(begin) else { return };
            self.begin(device.part, order);
        }
    }

    fn begin(&mut self, part: u8, order: Order<Work>) {
        let stop = Rc::new(Stop::new());
        self.going = Some((order.number, stop.clone()));
        self.tasks.add(self.room.work(part, order, stop));
    }
}

struct Port<'r> {
    device: Device,
    world: World<'r>,
}

impl<'r> Port<'r> {
    fn new(room: &'r Room) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let mut storage = Storage::new(room.device.card.clone());
            serve(&mut storage, &[&room.desks[0], &room.desks[1]], &room.device.clock).await
        });
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("a card") });
        tasks.settle();
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        Self { device, world: World { room, tasks, going: None, jobs: 0 } }
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Button]) {
        for key in keys {
            self.device.press_for(*key, 50, &mut |device| self.world.run(device));
        }
    }

    fn open(&mut self, name: &str, file: Option<&str>) {
        self.device.shell.open(name, file).expect("it opens");
        self.wait(700);
    }

    fn screen(&mut self) -> String {
        self.device.screen()
    }

    /// What the screen says first.
    fn says(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Lines(lines) => lines.lines.first().map(|line| line.text.to_owned()).unwrap_or_default(),
            _ => panic!("{} is no message", screen.name),
        })
    }

    /// The person holds these to the pins.
    fn hold(&mut self, keys: impl IntoIterator<Item = Held>) {
        self.world.room.pins.borrow_mut().keys = keys.into_iter().collect();
    }

    fn rom(&self) -> Rom {
        self.world.room.pins.borrow().keys[0].rom()
    }

    /// A paired program asks for it, and waits.
    fn ask(&mut self, request: &Request<'_>, milliseconds: u32) -> Result<JobFound<'_>, ProblemCode> {
        self.world.jobs += 1;
        let order = self.device.ask(self.world.jobs, request, None)?;
        // What the screen before it wanted ends first.
        if let Some((_, stop)) = self.world.going.take() {
            stop.stop();
            self.world.tasks.settle();
        }
        self.world.begin(self.device.part, order);
        self.wait(milliseconds);
        Ok(self.device.shell.found())
    }

    fn file(&self, path: &str) -> String {
        String::from_utf8(self.world.room.device.card.file(path).expect("it is there")).expect("text")
    }
}

const PATH: &str = "/ext/ibutton/Gate.ibtn";
const ON_CARD: &str = "ibutton/Gate.ibtn";

#[test]
fn a_key_is_read_saved_and_used_at_a_reader() {
    use Button::{Back, Down, Ok};
    let room = Room::new();
    room.device.card.put(ON_CARD, FILE.as_bytes());
    let mut port = Port::new(&room);
    port.open("ibutton.read", None);
    port.hold([Held::new(GATE, &[])]);
    port.wait(500);
    assert_eq!(port.screen(), "ibutton.found");

    // There is a gate already, so this is the second one.
    port.press(&[Ok, Down, Down, Down, Ok]);
    assert_eq!(port.screen(), "ibutton.saved");
    assert_eq!(port.file("ibutton/Gate 2.ibtn"), FILE);
    port.wait(1500);
    let where_it_is = ("home.cards".to_owned(), "Gate 2".to_owned());
    assert_eq!((port.screen(), port.device.selected()), where_it_is, "it goes to where the key is now");

    port.open("", Some("/ext/ibutton/Gate 2.ibtn"));
    assert_eq!(port.screen(), "ibutton.ready");
    room.pins.borrow_mut().asks = 1;
    port.wait(500);
    assert_eq!(room.pins.borrow().read, [], "it is no key before the person says so");
    port.press(&[Ok]);
    port.wait(300);
    assert_eq!((port.screen().as_str(), port.says().as_str()), ("ibutton.use", "A reader asked for it"));
    assert_eq!(room.pins.borrow().read, [GATE]);
    port.press(&[Back]);
    assert_eq!(port.screen(), "ibutton.ready");
    room.pins.borrow_mut().asks = 1;
    port.wait(500);
    assert_eq!(room.pins.borrow().read, [GATE], "Back ended it");
}

#[test]
fn a_key_with_a_wrong_check_is_only_kept_when_the_person_wants_it() {
    let wrong = Rom([0x01, 0x2F, 0x3A, 0x4B, 0x5C, 0x00, 0x00, 0x23]);
    let room = Room::new();
    let mut port = Port::new(&room);
    port.open("ibutton.read", None);
    port.hold([Held::new(wrong, &[])]);
    port.wait(800);
    assert_eq!(port.screen(), "ibutton.unsure");
    port.press(&[Button::Down, Button::Ok, Button::Ok]);
    assert_eq!(port.file("ibutton/Office.ibtn"), FILE.replace("22\n", "23\n"));
}

#[test]
fn a_key_that_talks_by_itself_is_heard_and_said() {
    let key = Cyfral([0x3A, 0x7C]);
    let room = Room::new();
    let mut port = Port::new(&room);
    port.open("ibutton.read", None);
    let mut says = key.encoder();
    for _ in 0..200 {
        room.device.ear.give(says.by_ref());
        says.again();
        port.wait(10);
    }
    assert_eq!(port.screen(), "ibutton.found");
    port.press(&[Button::Down, Button::Ok]);
    assert_eq!(port.screen(), "ibutton.use");
    let mut decoder = Decoder::new();
    let said = std::mem::take(&mut room.pins.borrow_mut().said);
    assert_eq!(said.into_iter().find_map(|pulse| decoder.feed(pulse)), Some(Key::Cyfral(key)));
}

#[test]
fn only_the_key_that_the_person_saw_is_written() {
    use Button::{Down, Ok};
    let (blank, other) = (Rom([0x01, 0, 0, 0, 0, 0, 0, 0]).corrected(), Rom([0x01, 9, 9, 9, 9, 9, 9, 0]).corrected());
    let room = Room::new();
    room.device.card.put(ON_CARD, FILE.as_bytes());
    let mut port = Port::new(&room);
    port.open("", Some(PATH));
    // The details, all that can be done with it, and to copy it.
    port.press(&[Down, Ok, Ok]);
    assert_eq!((port.screen().as_str(), port.says().as_str()), ("ibutton.copy.ready", "Put the other key"));
    port.press(&[Ok]);
    assert_eq!(port.screen(), "ibutton.copy.ready", "there is nothing to write to");

    port.hold([Held::new(GATE, &[])]);
    port.wait(800);
    assert_eq!(port.says(), "It is the same");

    port.hold([Held::blank(blank)]);
    port.wait(800);
    assert!(port.says().starts_with("It is 01 00"), "{}", port.says());
    // Another one is in its place as OK goes down, which is not what the person saw.
    port.hold([Held::blank(other)]);
    port.press(&[Ok]);
    assert_eq!((port.screen().as_str(), port.rom()), ("ibutton.copy.ready", other));

    port.hold([Held::blank(blank)]);
    port.wait(3000);
    port.press(&[Ok]);
    port.wait(300);
    assert_eq!((port.screen().as_str(), port.says().as_str(), port.rom()), ("ibutton.copy.over", "Copied", GATE));

    port.press(&[Ok]);
    port.hold([Held::new(blank, &[])]);
    port.wait(3000);
    port.press(&[Ok]);
    port.wait(1000);
    assert_eq!((port.says().as_str(), port.rom()), ("It does not change", blank));
}

/// A DS1992 with a memory that is not all the same.
fn large() -> (Rom, Vec<u8>) {
    (Rom([0x08, 1, 2, 3, 4, 5, 6, 0]).corrected(), (0..128u8).map(|at| at.wrapping_mul(7)).collect())
}

fn large_file((rom, memory): &(Rom, Vec<u8>)) -> String {
    let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!(" {byte:02X}")).collect::<String>();
    let start = "Filetype: Flipper iButton key\nVersion: 2\nProtocol: DS1992\n";
    format!("{start}Rom Data:{}\nSram Data:{}\n", hex(&rom.0), hex(memory))
}

#[test]
fn a_memory_goes_on_when_the_key_is_back() {
    use Button::{Down, Ok};
    let (first, second) = (large(), Rom([0x08, 7, 7, 7, 7, 7, 7, 0]).corrected());
    let room = Room::new();
    let mut port = Port::new(&room);
    port.open("ibutton.read", None);
    port.hold([Held::new(first.0, &first.1)]);
    port.wait(500);
    // More, and the second thing that can be done.
    port.press(&[Down, Down, Ok, Down, Ok]);
    assert_eq!(port.screen(), "ibutton.memory.ready");

    port.hold([Held::new(second, &[0; 128])]);
    port.wait(800);
    room.pins.borrow_mut().leaves_after = Some(3_000);
    port.press(&[Ok]);
    port.wait(300);
    assert_eq!(port.screen(), "ibutton.memory");
    assert!(room.pins.borrow().keys.is_empty(), "it was taken away on the way");
    port.hold([Held::new(second, &[0; 128])]);
    port.wait(800);
    assert_eq!((port.screen().as_str(), port.says().as_str()), ("ibutton.memory.over", "Memory copied"));
    assert_eq!(port.rom(), second, "its number stays");
}

#[test]
fn a_program_does_the_same_by_the_names_of_the_operations() {
    let room = Room::new();
    let mut port = Port::new(&room);
    let save = |uid, as_typed, is_numbered| {
        Request::TagSave(TagSave { path: PATH, kind: "DS1990", uid, as_typed, is_numbered })
    };
    // Without the check, which follows from the rest.
    let short = &GATE.0[..7];
    let Ok(JobFound::TagSave(saved)) = port.ask(&save(short, false, false), 300) else { panic!("it is saved") };
    assert_eq!((saved.uid, saved.is_wrong, saved.path), (&GATE.0[..], false, PATH));
    assert_eq!(port.file(ON_CARD), FILE);
    let Ok(JobFound::TagSave(saved)) = port.ask(&save(short, false, true), 300) else { panic!("it is saved") };
    assert_eq!(saved.path, "/ext/ibutton/Gate 2.ibtn");
    let mut wrong = GATE.0;
    wrong[7] ^= 1;
    assert_eq!(port.ask(&save(&wrong, false, true), 0).err(), Some(ProblemCode::Invalid));

    let room_for = Request::TagUse(TagUse { path: PATH, seconds: 1, ..TagUse::default() });
    room.pins.borrow_mut().asks = 2;
    let Ok(JobFound::TagUse(used)) = port.ask(&room_for, 1500) else { panic!("it is used") };
    assert_eq!((used.asked, room.pins.borrow().read.as_slice()), (2, &[GATE, GATE][..]));
    assert!(port.world.going.is_none(), "it ends by itself");

    port.hold([Held::blank(Rom([1, 5, 5, 5, 5, 5, 5, 0]).corrected())]);
    let over = |over| Request::TagCopy(TagCopy { path: PATH, part: TagCopyPart::Number, over, ..TagCopy::default() });
    let Ok(JobFound::TagCopy(copied)) = port.ask(&over(&GATE.0), 500) else { panic!("it is over") };
    assert_eq!(copied.end, TagCopyResultEnd::OtherCard, "that is not the one that was named");
    let Ok(JobFound::TagCopy(copied)) = port.ask(&over(&[]), 500) else { panic!("it is over") };
    assert_eq!((copied.end, copied.blank, copied.had[1]), (TagCopyResultEnd::Copied, "RW1990", 5));
    assert_eq!(port.rom(), GATE);

    let large = large();
    port.hold([Held::new(GATE, &[]), Held::new(large.0, &large.1)]);
    let search = Request::IbuttonSearch(IbuttonSearch { seconds: 0 });
    let Ok(JobFound::IbuttonSearch(all)) = port.ask(&search, 300) else { panic!("it is over") };
    let mut there: Vec<_> = all.numbers.chunks(8).collect();
    there.sort_unstable();
    assert_eq!((there.as_slice(), all.wrong), (&[&GATE.0[..], &large.0.0[..]][..], 0));
    let read = Request::TagRead(TagRead { technology: TagReadTechnology::Ibutton });
    let Ok(JobFound::TagRead(one)) = port.ask(&read, 500) else { panic!("it is read") };
    assert_eq!((one.count, one.is_wrong), (2, false));
}

#[test]
fn a_program_changes_only_what_it_read() {
    let room = Room::new();
    let mut large = large();
    room.device.card.put(ON_CARD, large_file(&large).as_bytes());
    room.device.card.put("ibutton/Old.ibtn", FILE.replace("5C", "5X").as_bytes());
    let mut port = Port::new(&room);
    let Ok(JobFound::TagFacts(facts)) = port.ask(&Request::TagFacts(TagFacts { path: PATH }), 300) else {
        panic!("it opens")
    };
    let (revision, memory) = (facts.revision, facts.memory);
    assert_eq!(memory, 128);
    let edit = |revision, contents| {
        Request::TagEdit(TagEdit { path: PATH, revision, from: 100, contents, ..TagEdit::default() })
    };
    let Ok(JobFound::TagEdit(edited)) = port.ask(&edit(revision, &[0xAA, 0xBB]), 300) else { panic!("it is saved") };
    assert_ne!(edited.revision, revision);
    large.1[100..102].copy_from_slice(&[0xAA, 0xBB]);
    assert_eq!(port.file(ON_CARD), large_file(&large));

    // Somebody else changed it since.
    assert!(port.ask(&edit(revision, &[1]), 300).is_ok());
    assert_eq!(port.screen(), "ibutton.not-saved");
    assert_eq!(port.file(ON_CARD), large_file(&large));

    let contents = Request::TagContents(TagContents { path: PATH, from: 100 });
    let Ok(JobFound::TagContents(part)) = port.ask(&contents, 300) else { panic!("it is read") };
    assert_eq!((part.from, part.total, part.contents), (100, 128, &large.1[100..]));

    port.open("", Some("/ext/ibutton/Old.ibtn"));
    assert_eq!((port.screen().as_str(), port.says().as_str()), ("ibutton.broken", "It does not open"));
}
