// SPDX-License-Identifier: GPL-3.0-only

//! The 125 kHz area from the first key to the file that stays and the blank that is written, with the real worker over a
//! pretend coil. The card, the clock and the SD card are pretend ones, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_rfid as rfid;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device as Pretend, Small, Tasks};
use oxiflipper_protocol::oxi::{
    Effect, JobFound, ProblemCode, Request, RfidAnalyze, RfidKinds, RfidRecord, RfidSend, RfidUnlock, TagCopy,
    TagCopyPart, TagCopyResultEnd, TagEdit, TagFacts, TagRead, TagReadTechnology, TagReadWay, TagSave, TagUse,
};
use oxiflipper_rfid::{Card, Encoder, Protocol};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Order, SdCard, Ticket, Told, Work as _};

use crate::device;

use device::{Device, System};

/// What lives in a `static` of the firmware.
struct Room {
    pretend: Pretend,
    /// Each with the part of the area that does it.
    jobs: Runner<(u8, Order<Work>), rfid::Found, 2>,
    desks: [Desk; 2],
    is_mounted: Cell<bool>,
    /// How the last job ended: done, or a problem, or dropped.
    ending: Cell<Option<Result<(), ProblemCode>>>,
}

/// The task that has the drivers, one job at a time.
async fn work(room: &Room) {
    loop {
        let (running, (part, Order { work, permit, .. })) = room.jobs.next().await;
        let Work::Rfid(work) = work else { panic!("it is of the 125 kHz area") };
        let (stop, tell) = (running.stop(), running.tell::<rfid::Found>());
        let mut coil = room.pretend.coil.clone();
        let clock = &room.pretend.clock;
        let ports = rfid::Ports {
            files: Files::new(&room.desks[0]),
            coil: &mut coil,
            clock,
            random: &room.pretend.random,
            permit: permit.as_ref(),
        };
        let done = match part {
            0 => running.run(clock, || rfid::work(&work, ports, stop, &tell)).await,
            1 => running.run(clock, || rfid::work_copying(&work, ports, stop, &tell)).await,
            _ => running.run(clock, || rfid::work_tools(&work, ports, stop, &tell)).await,
        };
        room.ending.set(done);
    }
}

/// The job that goes on, and how it stops.
struct Going {
    number: u32,
    why: Why,
    is_told: bool,
}

/// All that is not the shell: the device, the tasks, and the card that is held to the antenna.
struct World {
    room: &'static Room,
    tasks: Tasks<'static>,
    going: Option<Going>,
    jobs: u32,
    /// The card that the test holds to the antenna, and whether it is held only once a write has gone out.
    card: Option<(Encoder, bool)>,
    /// Whether the coil was fed in this turn already.
    fed: bool,
}

impl World {
    fn new() -> Self {
        let room: &'static Room = Box::leak(Box::new(Room {
            pretend: Pretend::new(),
            jobs: Runner::new(),
            desks: [Desk::new(), Desk::new()],
            is_mounted: Cell::new(false),
            ending: Cell::new(None),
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
        let mut world = Self { room, tasks, going: None, jobs: 0, card: None, fed: false };
        world.mount();
        world
    }

    /// The card is in the slot.
    fn mount(&mut self) {
        let room = self.room;
        room.is_mounted.set(false);
        self.tasks.add(async move {
            room.is_mounted.set(Slot::new(&room.desks[1]).mount().await.is_ok());
        });
        self.tasks.settle();
        assert!(room.is_mounted.get(), "the card is mounted");
    }

    /// A computer puts a file on the card, and the device mounts it again.
    fn put(&mut self, path: &str, text: &str) {
        self.room.pretend.card.put(path, text.as_bytes());
        self.mount();
    }

    /// The card that is held to the antenna from now on.
    fn hold(&mut self, card: Card, after_write: bool) {
        self.card = Some((card.encoder(), after_write));
    }

    /// A blank chip is held to the antenna, which answers writes and the direct read, in the place of a card that only
    /// replays a fixed signal.
    fn hold_chip(&mut self, chip: impl Into<oxiflipper_pretend::Chip>) {
        self.card = None;
        self.room.pretend.coil.hold(chip);
    }

    fn begin(&mut self, part: u8, order: Order<Work>) {
        let number = order.number;
        let effect = order.work.effect();
        let why = if effect > Effect::Listens { Why::LetGo } else { Why::Person };
        self.room
            .jobs
            .start(Job { number, effect, needs: Needs::RFID, work: (part, order) })
            .expect("nothing else runs");
        self.going = Some(Going { number, why, is_told: false });
    }

    /// Does all that there is to do now.
    fn run(&mut self, device: &mut Device) {
        self.room.pretend.clock.set_time(device.now.into());
        self.fed = false;
        loop {
            if self.going.is_none() {
                let begin = |_: &Ticket| {
                    self.jobs += 1;
                    Some(self.jobs)
                };
                let Some(order) = device.order(begin) else { return };
                self.begin(device.part, order);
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
        if !device.shell.wants(number) {
            if !has_job {
                device.shell.tell(number, Told::Over(Ending::Stopped));
                self.going = None;
                return true;
            }
            if !std::mem::replace(&mut going.is_told, true) {
                self.room.jobs.stop(number, going.why);
            }
        }
        match self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready((_, News::Fact(found))) => {
                device.shell.tell(number, Told::Found(Found::Rfid(found)));
            }
            Poll::Ready((_, News::Progress(progress))) => {
                device.shell.tell(number, Told::Progress { done: progress.done, total: progress.total });
            }
            Poll::Ready((_, News::Ended(_))) => {
                let ending = match self.room.ending.take() {
                    Some(Ok(())) => Ending::Done,
                    Some(Err(code)) => Ending::Failed(code),
                    None => Ending::Stopped,
                };
                device.shell.tell(number, Told::Over(ending));
                self.going = None;
            }
            Poll::Pending => {
                self.feed();
                return self.tasks.step();
            }
        }
        true
    }

    /// Holds the card to the antenna once per turn, so the worker reads a steady stream as the clock moves on.
    fn feed(&mut self) {
        if self.fed {
            return;
        }
        let coil = &self.room.pretend.coil;
        let Some((encoder, after_write)) = &mut self.card else { return };
        if !coil.is_energized() || (*after_write && coil.writes().iter().all(|write| write.gaps.is_empty())) {
            return;
        }
        let batch: Vec<Pulse> = encoder.by_ref().take(64).collect();
        coil.present(batch);
        self.fed = true;
    }
}

/// Whoever runs the work: it asks after every key and every tick.
struct Port {
    device: Device,
    world: World,
}

impl Port {
    fn new() -> Self {
        Self::with(Small::default())
    }

    fn with(memory: Small) -> Self {
        let device = Device::new(System::new(memory), Turn::Landscape, Language::English);
        Self { device, world: World::new() }
    }

    fn run(&mut self) {
        self.world.run(&mut self.device);
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            self.device.press_for(*key, 50, &mut |device| self.world.run(device));
        }
    }

    fn open(&mut self, screen: &str, path: Option<&str>) {
        self.device.shell.open(screen, path).expect("it opens");
        self.run();
    }

    fn screen(&mut self) -> String {
        self.device.screen()
    }

    /// Gets to the row with these words and presses OK on it.
    fn choose(&mut self, words: &str) {
        let rows = self.device.rows();
        let at = rows.iter().position(|(_, is_selected)| *is_selected).expect("a row is selected");
        let to = rows.iter().position(|(row, _)| row == words).unwrap_or_else(|| panic!("{words} is not in {rows:?}"));
        let key = if to < at { Key::Up } else { Key::Down };
        (0..to.abs_diff(at)).for_each(|_| self.press(&[key]));
        self.press(&[Key::Ok]);
    }

    fn file(&self, path: &str) -> Option<String> {
        self.world.room.pretend.card.file(path).map(|bytes| String::from_utf8(bytes).expect("it is text"))
    }
}

fn a_card() -> Card {
    Card::new(Protocol::Em4100, &[0x12, 0x34, 0x56, 0x78, 0x9A]).expect("a valid EM4100")
}

#[test]
fn a_card_is_read_from_the_coil_and_saved_to_a_file() {
    let mut port = Port::new();
    port.world.hold(a_card(), false);
    // The first screen of the area listens for a card.
    port.open("rfid.read", None);
    // The field settles and the card is read.
    port.wait(4000);
    // What was read, its name, and then saved.
    port.press(&[Key::Ok]);
    port.wait(500);
    port.press(&[Key::Ok]);
    // The card is on the SD card, and the screen says so before it goes back to the card.
    port.wait(800);
    assert_eq!(port.screen(), "rfid.saved", "{}", port.screen());
    port.wait(1500);
    let file = port.file("lfrfid/EM4100 25-12-2026 12.30.rfid").expect("the card is on the SD card");
    assert!(file.contains("Key type: EM4100"), "{file}");
    assert!(file.contains("Data: 12 34 56 78 9A"), "{file}");
}

#[test]
fn a_card_that_was_read_waits_for_the_sd_card_and_is_saved_then() {
    let mut port = Port::new();
    port.world.hold(a_card(), false);
    port.open("rfid.read", None);
    port.wait(4000);
    port.press(&[Key::Ok]);
    port.wait(500);
    port.world.room.pretend.card.pull_out();
    port.device.shell.sd_card(SdCard::Missing);
    port.press(&[Key::Ok]);
    port.wait(800);
    assert!(port.screen().starts_with("sdcard."), "{}", port.screen());

    port.world.room.pretend.card.put_in();
    port.world.mount();
    port.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    port.wait(500);
    assert_eq!(port.screen(), "rfid.name");
    port.press(&[Key::Ok]);
    port.wait(800);
    assert!(port.has("lfrfid/EM4100 25-12-2026 12.30.rfid"), "{}", port.screen());
}

/// The battery is empty, or the person leaves: it is offered again, until it is saved or let go.
#[test]
fn a_card_that_was_read_and_not_saved_waits() {
    const DRAFT: &str = "lfrfid/.draft.rfid";
    let read = || {
        let mut port = Port::new();
        port.open("rfid", None);
        port.wait(500);
        assert!(!port.has(DRAFT), "there is no card");
        port.world.hold(a_card(), false);
        port.choose("Read a card");
        port.wait(4000);
        port.world.card = None;
        assert_eq!(port.screen(), "rfid.found");
        port
    };
    let draft = read().file(DRAFT).expect("it is on the SD card, and nobody left yet");
    let after_a_restart = || {
        let mut port = Port::new();
        port.world.put(DRAFT, &draft);
        port.open("rfid", None);
        port
    };
    let after_leaving = || {
        let mut port = read();
        port.press(&[Key::Back; 4]);
        assert!(port.screen().starts_with("home."), "{}", port.screen());
        port.open("rfid", None);
        port
    };
    for mut port in [after_a_restart(), after_leaving()] {
        port.wait(500);
        assert_eq!(port.screen(), "rfid.home");
        port.choose("Unsaved");
        port.wait(500);
        port.press(&[Key::Ok]);
        port.wait(500);
        port.press(&[Key::Ok]);
        port.wait(2500);
        let file = port.file("lfrfid/EM4100 25-12-2026 12.30.rfid").expect("it is saved");
        assert!(file.contains("Data: 12 34 56 78 9A"), "{file}");
        assert!(!port.has(DRAFT));
    }
    for mut port in [after_a_restart(), after_leaving()] {
        port.wait(500);
        port.choose("Unsaved");
        port.wait(500);
        port.press(&[Key::Down, Key::Down, Key::Ok]);
        port.choose("Forget it");
        port.wait(500);
        assert_eq!(port.screen(), "rfid.home");
        assert!(!port.has(DRAFT));
        assert!(port.device.rows().iter().all(|(row, _)| row != "Unsaved"), "{:?}", port.device.rows());
    }
}

#[test]
fn a_saved_card_is_copied_to_a_blank_and_read_back() {
    let mut port = Port::new();
    port.world
        .put("lfrfid/Source.rfid", "Filetype: Flipper RFID key\nVersion: 1\nKey type: EM4100\nData: 12 34 56 78 9A\n");
    // The blank answers only once a write has gone out to it.
    port.world.hold(a_card(), true);
    // Open the saved card.
    port.open("", Some("/ext/lfrfid/Source.rfid"));
    port.wait(1000);
    // Its facts, then its menu, then the copy.
    port.press(&[Key::Down]);
    port.wait(500);
    port.press(&[Key::Ok]);
    port.wait(500);
    port.choose("Copy");
    port.wait(500);
    // Start the copy, and let it write a blank and read it back.
    port.press(&[Key::Ok]);
    port.wait(8000);
    let writes = port.world.room.pretend.coil.writes();
    let image = a_card().t5577().expect("a reader hears it");
    let gaps: Vec<Pulse> = image.write(None, None).expect("it fits").collect();
    assert!(writes.iter().any(|write| write.gaps == gaps), "a T5577 write went out: {writes:?}");
    assert!(port.screen().starts_with("rfid.copy"), "{}", port.screen());
}

/// The card that was read is in no file, so it is only in the memory that both parts share.
#[test]
fn a_card_that_was_read_is_copied_by_code_that_comes_late() {
    let memory = Small::default();
    let mut port = Port::with(memory.clone());
    let comes = |port: &mut Port| {
        port.device.shell.arrived(memory.ends());
        port.wait(500);
    };
    port.world.hold(a_card(), false);
    port.open("rfid.read", None);
    port.wait(4000);
    port.press(&[Key::Down, Key::Down, Key::Ok]);
    assert_eq!(port.screen(), "rfid.more");
    // The blank answers only once a write has gone out to it.
    port.world.hold(a_card(), true);
    memory.waits();
    port.choose("Copy");
    // No key does anything to the menu while the code is on its way, and then the SD card is gone.
    port.press(&[Key::Down]);
    port.world.room.pretend.card.pull_out();
    port.device.shell.sd_card(SdCard::Missing);
    memory.has_card(false);
    comes(&mut port);
    assert_eq!(port.screen(), "opening.no-card");
    port.world.room.pretend.card.put_in();
    port.world.mount();
    memory.has_card(true);
    port.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    comes(&mut port);
    assert_eq!(port.screen(), "rfid.copy.ready");
    port.press(&[Key::Ok]);
    port.wait(8000);
    assert_eq!(port.screen(), "rfid.copy.over");
    let writes = port.world.room.pretend.coil.writes();
    let image = a_card().t5577().expect("a reader hears it");
    let gaps: Vec<Pulse> = image.write(None, None).expect("it fits").collect();
    assert!(writes.iter().any(|write| write.gaps == gaps), "a T5577 write went out: {writes:?}");
    port.press(&[Key::Back]);
    comes(&mut port);
    assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("rfid.more", "Copy"));
}

impl Port {
    /// Whether a file is on the SD card, by its path under the folder of the area. Works for the binary `.raw` files too.
    fn has(&self, path: &str) -> bool {
        self.world.room.pretend.card.file(path).is_some()
    }

    /// Starts a recording of the card that is held: to the recordings list, the Record row, then start.
    fn start_recording(&mut self) {
        self.world.hold(a_card(), false);
        self.open("rfid.recordings", None);
        self.wait(500);
        // The first row of the list makes a new recording, and then OK starts it.
        self.press(&[Key::Ok]);
        self.wait(200);
        self.press(&[Key::Ok]);
    }
}

#[test]
fn a_recording_is_made_in_both_halves_and_kept() {
    let mut port = Port::new();
    port.start_recording();
    // Both halves, five seconds each after the field settles.
    port.wait(13000);
    assert!(port.has("lfrfid/Recording 25-12-2026 12.30.ask.raw"), "the first half is on the card");
    assert!(port.has("lfrfid/Recording 25-12-2026 12.30.psk.raw"), "the second half is on the card");
    assert_ne!(port.screen(), "rfid.not.recorded", "it did not fail");
}

#[test]
fn a_recording_stopped_in_the_second_half_keeps_nothing() {
    let mut port = Port::new();
    port.start_recording();
    // Far enough that the first half is whole and the second one is under way.
    port.wait(7000);
    assert!(port.has("lfrfid/Recording 25-12-2026 12.30.ask.raw"), "the first half was written");
    // Back stops it, and nothing half done is kept.
    port.press(&[Key::Back]);
    port.wait(1500);
    assert!(!port.has("lfrfid/Recording 25-12-2026 12.30.ask.raw"), "the first half is taken away");
    assert!(!port.has("lfrfid/Recording 25-12-2026 12.30.psk.raw"), "the second half is taken away");
    assert_eq!(port.screen(), "rfid.record.ready", "it goes back to the ready screen: {}", port.screen());
}

impl Port {
    /// A paired program asks for an operation and waits for it to end, then reads its result before the screen it opened
    /// goes. It drives the device until the job is over, up to `max_ms`.
    fn ask(&mut self, request: &Request<'_>, max_ms: u32) -> Result<JobFound<'_>, ProblemCode> {
        self.world.jobs += 1;
        let order = self.device.ask(self.world.jobs, request, None)?;
        self.world.begin(self.device.part, order);
        let step = 100;
        for _ in 0..max_ms / step {
            self.wait(step);
            if self.world.going.is_none() {
                break;
            }
        }
        Ok(self.device.shell.found())
    }
}

const NUMBER: [u8; 5] = [0x12, 0x34, 0x56, 0x78, 0x9A];
const SOURCE: &str = "Filetype: Flipper RFID key\nVersion: 1\nKey type: EM4100\nData: 12 34 56 78 9A\n";

#[test]
fn a_program_reads_the_card_on_the_coil() {
    let mut port = Port::new();
    port.world.hold(a_card(), false);
    let request = Request::TagRead(TagRead { technology: TagReadTechnology::Rfid, way: TagReadWay::AnyWay });
    let JobFound::TagRead(result) = port.ask(&request, 6000).expect("it reads") else { panic!("not a read") };
    assert_eq!(result.id, "123456789A");
    assert_eq!(result.kind, "EM4100");

    // It names no card, so it means this one, until somebody saved it.
    let facts = Request::TagFacts(TagFacts::default());
    let JobFound::TagFacts(facts) = port.ask(&facts, 1000).expect("it is there") else { panic!("not the facts") };
    assert_eq!((facts.path, facts.uid), ("", &[0x12, 0x34, 0x56, 0x78, 0x9A][..]));
    let save = |path| Request::TagSave(TagSave { path, ..TagSave::default() });
    for (path, is_saved) in [("/ext/lfrfid/Gate.rfid", true), ("/ext/lfrfid/Other.rfid", false)] {
        assert_eq!(matches!(port.ask(&save(path), 1000), Ok(JobFound::TagSave(_))), is_saved);
        port.wait(1500);
    }
    assert!(port.has("lfrfid/Gate.rfid"));
}

/// The program has its card. The person has theirs only there.
#[test]
fn a_card_that_a_program_reads_takes_no_other_ones_place() {
    const DRAFT: &str = "lfrfid/.draft.rfid";
    let request = Request::TagRead(TagRead { technology: TagReadTechnology::Rfid, way: TagReadWay::AnyWay });
    let theirs = SOURCE.replace("12 34 56 78 9A", "01 02 03 04 05");
    for (before, after) in [(None, SOURCE), (Some(&theirs), theirs.as_str())] {
        let mut port = Port::new();
        if let Some(before) = before {
            port.world.put(DRAFT, before);
        }
        port.world.hold(a_card(), false);
        let JobFound::TagRead(result) = port.ask(&request, 6000).expect("it reads") else { panic!("not a read") };
        assert_eq!(result.id, "123456789A");
        port.wait(500);
        let bytes = |file: &str| file.lines().find(|line| line.starts_with("Data")).map(str::to_owned);
        assert_eq!(port.file(DRAFT).as_deref().and_then(bytes), bytes(after));
    }
}

#[test]
fn a_program_saves_a_card_to_a_file() {
    let mut port = Port::new();
    let request = Request::TagSave(TagSave {
        path: "/ext/lfrfid/Agent.rfid",
        kind: "EM4100",
        uid: &NUMBER,
        as_typed: false,
        is_numbered: false,
    });
    let JobFound::TagSave(result) = port.ask(&request, 3000).expect("it saves") else { panic!("not a save") };
    assert_eq!(result.path, "/ext/lfrfid/Agent.rfid");
    assert!(port.has("lfrfid/Agent.rfid"), "the file is on the card");
}

#[test]
fn a_program_takes_a_free_number_when_the_name_is_taken() {
    let mut port = Port::new();
    port.world.put("lfrfid/Home/Agent.rfid", SOURCE);
    let request = Request::TagSave(TagSave {
        path: "/ext/lfrfid/Home/Agent.rfid",
        kind: "EM4100",
        uid: &NUMBER,
        as_typed: false,
        is_numbered: true,
    });
    let JobFound::TagSave(result) = port.ask(&request, 3000).expect("it saves") else { panic!("not a save") };
    assert_eq!(result.path, "/ext/lfrfid/Home/Agent 2.rfid", "it is the next free name");
    assert!(port.has("lfrfid/Home/Agent 2.rfid"));
}

#[test]
fn a_program_edits_the_number_of_a_saved_card() {
    let mut port = Port::new();
    port.world.put("lfrfid/Source.rfid", SOURCE);
    let number = [0xAA, 0xBB, 0xCC, 0xDD, 0xEE];
    let request = Request::TagEdit(TagEdit {
        path: "/ext/lfrfid/Source.rfid",
        revision: 0,
        uid: &number,
        as_typed: true,
        from: 0,
        contents: &[],
    });
    let JobFound::TagEdit(result) = port.ask(&request, 3000).expect("it edits") else { panic!("not an edit") };
    assert_eq!(result.uid, &number);
    let file = port.file("lfrfid/Source.rfid").expect("still there");
    assert!(file.contains("Data: AA BB CC DD EE"), "{file}");
}

#[test]
fn a_program_copies_a_card_to_a_blank() {
    let mut port = Port::new();
    port.world.hold(a_card(), true);
    let request = Request::TagCopy(TagCopy {
        path: "",
        kind: "EM4100",
        uid: &NUMBER,
        part: TagCopyPart::Number,
        over: &[],
        password: &[],
        lock: &[],
    });
    let JobFound::TagCopy(result) = port.ask(&request, 10000).expect("it copies") else { panic!("not a copy") };
    assert_eq!(result.end, TagCopyResultEnd::Copied);
    assert!(!port.world.room.pretend.coil.writes().is_empty(), "a write went out");
}

#[test]
fn a_program_counts_a_reader_while_it_is_a_card() {
    let mut port = Port::new();
    port.world.room.pretend.coil.set_reader(true);
    let request = Request::TagUse(TagUse { path: "", kind: "EM4100", uid: &NUMBER, seconds: 1 });
    let JobFound::TagUse(result) = port.ask(&request, 3000).expect("it is a card") else { panic!("not a use") };
    assert_eq!(result.asked, 1, "the reader was felt once");
}

#[test]
fn a_program_unlock_finds_no_card() {
    let mut port = Port::new();
    let request = Request::RfidUnlock(RfidUnlock { passwords: &[], and_known: false, over: &[] });
    let JobFound::RfidUnlock(result) = port.ask(&request, 4000).expect("it answers") else { panic!("not an unlock") };
    assert_eq!(result.end, TagCopyResultEnd::NoCardThere);
}

#[test]
fn a_program_unlock_reads_the_persons_password_file() {
    let mut port = Port::new();
    port.world.hold(a_card(), false);
    // A comment and a blank line are nothing; one line is no password and is passed over; three are passwords.
    port.world.put("lfrfid/passwords.txt", "# the gate\n51243648\nnot a password\n0x01020304\n\nFFFFFFFF\n");
    let request = Request::RfidUnlock(RfidUnlock { passwords: &[], and_known: true, over: &[] });
    let JobFound::RfidUnlock(result) = port.ask(&request, 6000).expect("it answers") else { panic!("not an unlock") };
    assert_eq!(result.skipped, 1, "the one line that is no password was passed over");
}

/// The eight blocks of a T5577 that is this card.
fn t5577_blocks(card: &Card) -> [u32; 8] {
    let image = card.t5577().expect("a T5577");
    let mut blocks = [0; 8];
    blocks[..image.blocks().len()].copy_from_slice(image.blocks());
    blocks
}

#[test]
fn a_locked_t5577_is_unlocked_by_its_password() {
    use oxiflipper_pretend::T5577;

    let mut port = Port::new();
    let password = [0x51, 0x24, 0x36, 0x48];
    port.world.hold_chip(T5577::new(t5577_blocks(&a_card())).with_password(u32::from_be_bytes(password)));
    // The password is given, so it is the first one tried: the direct read that follows proves the card opened.
    let request = Request::RfidUnlock(RfidUnlock { passwords: &password, and_known: false, over: &[] });
    let JobFound::RfidUnlock(result) = port.ask(&request, 8000).expect("it answers") else { panic!("not an unlock") };
    assert_eq!(result.end, TagCopyResultEnd::Copied, "it opened");
    assert_eq!(result.password, &password, "it says which one opened it");
    assert!(result.kept_number, "and it is still the card that it was");
}

/// The number that comes back says nothing about a password when the card had it before.
#[test]
fn a_password_is_said_to_be_on_a_card_only_when_it_took_it() {
    use oxiflipper_pretend::{Chip, T5577};

    const OLD: [u8; 4] = [1, 2, 3, 4];
    const NEW: [u8; 4] = [5, 6, 7, 8];
    for (said, end, has) in [(&[][..], TagCopyResultEnd::NoChange, OLD), (&OLD, TagCopyResultEnd::Copied, NEW)] {
        let locked_with = |password| T5577::new(t5577_blocks(&a_card())).with_password(u32::from_be_bytes(password));
        let mut port = Port::new();
        port.world.hold_chip(locked_with(OLD));
        let request = Request::TagCopy(TagCopy {
            path: "",
            kind: "EM4100",
            uid: &NUMBER,
            part: TagCopyPart::Number,
            over: &NUMBER,
            password: said,
            lock: &NEW,
        });
        let JobFound::TagCopy(result) = port.ask(&request, 30_000).expect("it ends") else { panic!("not a copy") };
        assert_eq!(result.end, end);
        let Some(Chip::T5577(chip)) = port.world.room.pretend.coil.chip() else { panic!("it is still there") };
        assert_eq!(chip.blocks(), locked_with(has).blocks());
    }
}

#[test]
fn a_card_that_has_no_password_is_left_as_it_is() {
    use oxiflipper_pretend::T5577;

    let mut port = Port::new();
    port.world.hold_chip(T5577::new(t5577_blocks(&a_card())));
    let request = Request::RfidUnlock(RfidUnlock { passwords: &[], and_known: false, over: &[] });
    let JobFound::RfidUnlock(result) = port.ask(&request, 6000).expect("it answers") else { panic!("not an unlock") };
    // It answered the direct read before anything was written, so nothing was done.
    assert_eq!(result.end, TagCopyResultEnd::Same, "it was already open");
    assert!(result.password.is_empty(), "no password opened it");
}

#[test]
fn a_program_records_and_sends_a_recording() {
    let mut port = Port::new();
    port.world.hold(a_card(), false);
    let record = Request::RfidRecord(RfidRecord { path: "", seconds: 2, way: TagReadWay::Most });
    let JobFound::RfidRecord(result) = port.ask(&record, 9000).expect("it records") else { panic!("not a record") };
    assert_eq!(result.path, "/ext/lfrfid/Recording 25-12-2026 12.30");
    assert!(result.pulses > 0, "it kept some waves");
    assert!(port.has("lfrfid/Recording 25-12-2026 12.30.ask.raw"), "the file is on the card");
    // Let the record screen go before the next operation opens over it.
    port.wait(1500);

    // A reader's field is there to receive what is sent, so the pulses go out and the time passes.
    port.world.room.pretend.coil.set_reader(true);
    let send = Request::RfidSend(RfidSend { path: "/ext/lfrfid/Recording 25-12-2026 12.30.ask.raw", seconds: 1 });
    let JobFound::RfidSend(result) = port.ask(&send, 4000).expect("it sends") else { panic!("not a send") };
    assert!(result.played > 0, "it played for a while");
}

#[test]
fn a_send_that_no_reader_hears_ends_in_time() {
    let mut port = Port::new();
    port.world.hold(a_card(), false);
    let path = "/ext/lfrfid/Gate.ask.raw";
    port.ask(&Request::RfidRecord(RfidRecord { path, seconds: 2, way: TagReadWay::Most }), 9000).expect("it records");
    port.wait(1500);

    port.ask(&Request::RfidSend(RfidSend { path, seconds: 1 }), 1500).expect("it sends");
    assert!(port.world.going.is_none(), "its time is over");
    port.wait(1500);

    port.ask(&Request::RfidSend(RfidSend { path, seconds: 0 }), 1500).expect("it sends");
    assert!(port.world.room.pretend.coil.is_loading(), "it waits for a reader");
    port.press(&[Key::Back]);
    assert!(!port.world.room.pretend.coil.is_loading(), "Back ends it at once");
}

#[test]
fn a_program_finds_the_card_in_a_recording() {
    let mut port = Port::new();
    port.world.hold(a_card(), false);
    let path = "/ext/lfrfid/Gate.ask.raw";
    let record = Request::RfidRecord(RfidRecord { path, seconds: 2, way: TagReadWay::Most });
    port.ask(&record, 9000).expect("it records");
    assert!(port.has("lfrfid/Gate.ask.raw"), "it has the name that the program gave");
    port.wait(1500);

    let analyze = Request::RfidAnalyze(RfidAnalyze { path });
    let JobFound::RfidAnalyze(result) = port.ask(&analyze, 3000).expect("it analyzes") else { panic!("not analyze") };
    assert!(result.waves > 0, "it measured the waves");
    assert_eq!(result.kind, "EM4100", "it found the card");
}

#[test]
fn a_program_lists_the_card_kinds() {
    let mut port = Port::new();
    let request = Request::RfidKinds(RfidKinds { from: 0 });
    let JobFound::RfidKinds(result) = port.ask(&request, 1000).expect("it lists") else { panic!("not kinds") };
    assert_eq!(result.total, 25, "all the kinds are counted");
    assert_eq!(result.kinds.first().expect("a kind").name, "EM4100");
}
