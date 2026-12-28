// SPDX-License-Identifier: GPL-3.0-only

//! Contact keys from the button that is pressed to the wire and the card, by a person and by a program. The keys on the
//! pins, the reader and the blocks of the card are pretend ones, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::rc::Rc;

use oxiflipper_app::{Job as Errand, Needs, News as Heard, Runner};
use oxiflipper_area_files::{self as files, Worker};
use oxiflipper_area_home as home;
use oxiflipper_area_ibutton::{Bench, Shelf};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key as Button, Turn};
use oxiflipper_ibutton::{Cyfral, Decoder, Key, Rom};
use oxiflipper_ports::{Desk, Files, ImageSlot, Slot, Stop, mods::Mods, serve};
use oxiflipper_pretend::{HeldKey, Mods as Installed, Tasks};
use oxiflipper_protocol::oxi::{
    Effect, IbuttonSearch, JobFound, ProblemCode, Request, ScreenContent, TagContents, TagCopy, TagCopyPart,
    TagCopyResultEnd, TagEdit, TagFacts, TagRead, TagReadTechnology, TagSave, TagUse,
};
use oxiflipper_signal::{Decoder as _, Encoder as _};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Order, Place, Ticket, Told};

use crate::device;

use device::{Device, Held as Kept, System};

const GATE: Rom = Rom([0x01, 0x2F, 0x3A, 0x4B, 0x5C, 0x00, 0x00, 0x22]);
const FILE: &str = "Filetype: Flipper iButton key
Version: 2
Protocol: DS1990
Rom Data: 01 2F 3A 4B 5C 00 00 22
";

type News = RefCell<VecDeque<(u32, Told<Found>)>>;

/// What lives in a `static` of the firmware.
struct Room {
    device: oxiflipper_pretend::Device,
    desks: [Desk; 2],
    mods: Installed,
    shelf: Cell<Option<Box<Shelf>>>,
    /// What a work has of its area, on the way back.
    kept: Cell<Option<(Place, Kept)>>,
    news: News,
}

impl Room {
    fn new() -> Self {
        let device = oxiflipper_pretend::Device::new();
        Self {
            mods: Installed::new(device.card.clone()),
            device,
            desks: [Desk::new(), Desk::new()],
            shelf: Cell::new(Some(Box::default())),
            kept: Cell::new(None),
            news: News::default(),
        }
    }

    async fn work(&self, order: Order<Work>, kept: Option<Kept>, stop: Rc<Stop>) {
        let Order { number, work, permit, place, .. } = order;
        let tell = |told| self.news.borrow_mut().push_back((number, told));
        let work = match work {
            Work::Ibutton(work) => work,
            Work::Files(work) => {
                let runner = Runner::<(), files::Found, 4>::new();
                let job = Errand { number, effect: Effect::Reads, needs: Needs::NOTHING, work: () };
                runner.start(job).expect("nothing else goes on");
                let Some(Kept::Files(mut held)) = kept else { panic!("it has a screen") };
                let held = &mut held;
                let (clock, images, ending) = (&self.device.clock, &ImageSlot::new(), Cell::new(None));
                let does = async {
                    let (running, ()) = runner.next().await;
                    let worker = Worker { card: &self.desks[0], images, clock, stop: &stop, tell: &running.tell() };
                    // The files are only here for what a key asks of them.
                    ending.set(running.run(clock, || worker.run_errand(&work, held, permit.as_ref())).await);
                };
                let hears = async {
                    loop {
                        match runner.news().await.1 {
                            Heard::Fact(found) => tell(Told::Found(Found::Files(found))),
                            Heard::Progress(at) => tell(Told::Progress { done: at.done, total: at.total }),
                            Heard::Ended(_) => break,
                        }
                    }
                };
                {
                    let (mut does, mut hears, mut is_done) = (pin!(does), pin!(hears), false);
                    poll_fn(|cx| {
                        is_done = is_done || does.as_mut().poll(cx).is_ready();
                        hears.as_mut().poll(cx)
                    })
                    .await;
                }
                self.kept.set(Some((place, Kept::Files(std::mem::take(held)))));
                return tell(Told::Over(ending.take().expect("it is over")));
            }
            // It is of the tabs, where a key goes that was saved.
            Work::Home(work) => {
                let (mut files, mut mods) = (Files::new(&self.desks[0]), Mods::new(&self.mods));
                let done = home::run(&mut files, &mut mods, &work, &System::has_screen, &mut |found| {
                    tell(Told::Found(Found::Home(found)));
                })
                .await;
                return tell(Told::Over(done.map_or_else(Ending::Failed, |()| Ending::Done)));
            }
            _ => panic!("nothing else has any work"),
        };
        let mut shelf = self.shelf.take().expect("one work at a time");
        let mut contact = self.device.contacts.clone();
        let files = Files::new(&self.desks[0]);
        let mut bench = Bench { contact: &mut contact, files, clock: &self.device.clock, shelf: &mut shelf };
        let mut say = |told: Told<_>| tell(told.of(|found| Some(Found::Ibutton(found))).expect("all of them"));
        let ending = bench.run(&work, place.opening, permit.as_ref(), &stop, &mut say).await;
        say(Told::Over(ending));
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
            if let Some((place, kept)) = self.room.kept.take() {
                device.shell.give_back(place, kept);
            }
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
            self.begin(device, order);
        }
    }

    fn begin(&mut self, device: &mut Device, order: Order<Work>) {
        let stop = Rc::new(Stop::new());
        self.going = Some((order.number, stop.clone()));
        // Only the list of the files has anything of this kind.
        let kept = matches!(order.work, Work::Files(_)).then(|| device.shell.lend(order.place)).flatten();
        self.tasks.add(self.room.work(order, kept, stop));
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
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.desks[0], &room.desks[1]],
                Box::leak(Box::default()),
                &room.device.clock,
            )
            .await
        });
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("a card") });
        tasks.settle();
        let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
        device.shell.favorites.fill(std::iter::empty());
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

    /// Goes down to this row, and presses OK there.
    fn choose(&mut self, words: &str) {
        let first = self.device.selected();
        while self.device.selected() != words {
            self.press(&[Button::Down]);
            assert_ne!(self.device.selected(), first, "there is no {words}");
        }
        self.press(&[Button::Ok]);
        self.wait(500);
    }

    /// Goes from one digit to the next, in four rows of four, and from the first one to what saves them.
    fn type_digits(&mut self, digits: &str) {
        let mut at = (0, 0);
        for digit in digits.chars() {
            let digit = digit.to_digit(16).expect("a digit");
            let to = (digit / 4, digit % 4);
            (at.0..to.0).for_each(|_| self.press(&[Button::Down]));
            (to.0..at.0).for_each(|_| self.press(&[Button::Up]));
            (at.1..to.1).for_each(|_| self.press(&[Button::Right]));
            (to.1..at.1).for_each(|_| self.press(&[Button::Left]));
            self.press(&[Button::Ok]);
            at = to;
        }
        self.press(&[Button::Left, Button::Down, Button::Ok]);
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
    fn hold(&mut self, keys: impl IntoIterator<Item = HeldKey>) {
        self.world.room.device.contacts.pins().keys = keys.into_iter().collect();
    }

    fn rom(&self) -> Rom {
        self.world.room.device.contacts.pins().keys[0].rom()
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
        self.world.begin(&mut self.device, order);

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
    port.hold([HeldKey::new(GATE, &[])]);
    port.wait(500);
    assert_eq!(port.screen(), "ibutton.found");

    // There is a gate already, so this is the second one.
    port.press(&[Ok, Down, Down, Down, Down, Ok]);
    assert_eq!(port.screen(), "ibutton.saved");
    assert_eq!(port.file("ibutton/Gate 2.ibtn"), FILE);
    port.wait(1500);
    let where_it_is = ("home.cards".to_owned(), "Gate 2".to_owned());
    assert_eq!((port.screen(), port.device.selected()), where_it_is, "it goes to where the key is now");

    port.open("", Some("/ext/ibutton/Gate 2.ibtn"));
    assert_eq!(port.screen(), "ibutton.ready");
    room.device.contacts.pins().asks = 1;
    port.wait(500);
    assert_eq!(room.device.contacts.pins().read, [], "it is no key before the person says so");
    port.press(&[Ok]);
    port.wait(300);
    assert_eq!((port.screen().as_str(), port.says().as_str()), ("ibutton.use", "A reader asked for it"));
    assert_eq!(room.device.contacts.pins().read, [GATE]);
    port.press(&[Back]);
    assert_eq!(port.screen(), "ibutton.ready");
    room.device.contacts.pins().asks = 1;
    port.wait(500);
    assert_eq!(room.device.contacts.pins().read, [GATE], "Back ended it");
}

/// Where a key is until it has a name.
const DRAFT: &str = "/ext/ibutton/.draft.ibtn";

#[test]
fn a_key_that_nobody_saved_is_still_there_later() {
    use Button::{Back, Down, Ok};
    let (room, large) = (Room::new(), large());
    let is_there = || room.device.card.file("ibutton/.draft.ibtn").is_some();
    let mut port = Port::new(&room);
    port.open("ibutton.read", None);
    port.hold([HeldKey::new(large.0, &large.1)]);
    port.wait(500);
    assert_eq!(port.screen(), "ibutton.found");
    // For a while after a program opened something, Back only takes it from the program.
    port.wait(2000);
    port.press(&[Back]);
    assert_ne!(port.screen(), "ibutton.found");

    port.open("", Some(DRAFT));
    assert_eq!(port.screen(), "ibutton.found");
    port.press(&[Ok, Down, Down, Down, Down, Ok]);
    assert_eq!((port.file(ON_CARD), is_there()), (large_file(&large), false));

    // One that is typed is no less work.
    port.open("ibutton.add", None);
    port.press(&[Ok]);
    port.type_digits("2F3A4B5C0000");
    port.wait(300);
    assert_eq!((port.screen().as_str(), port.file("ibutton/.draft.ibtn").as_str()), ("ibutton.found", FILE));
    let save = Request::TagSave(TagSave { path: "/ext/ibutton/Typed.ibtn", ..TagSave::default() });
    let std::result::Result::Ok(JobFound::TagSave(saved)) = port.ask(&save, 300) else { panic!("it is saved") };
    assert_eq!(saved.uid, GATE.0);
    assert_eq!((port.file("ibutton/Typed.ibtn").as_str(), is_there()), (FILE, false));
}

#[test]
fn a_saved_key_gets_another_name_and_goes_to_the_trash() {
    use Button::{Back, Down, Left, Ok};
    let room = Room::new();
    room.device.card.put(ON_CARD, FILE.as_bytes());
    let mut port = Port::new(&room);
    port.open("", Some(PATH));
    port.press(&[Down, Ok]);
    port.choose("Rename");
    assert_eq!(port.screen(), "files.name");
    port.press(&[Ok, Left, Down, Down, Down, Down, Ok]);
    port.wait(2000);
    assert_eq!((port.screen().as_str(), port.device.selected().as_str()), ("ibutton.edit", "Rename"));
    assert_eq!(port.file("ibutton/Gatea.ibtn"), FILE);

    // It is the same key under its new name.
    port.press(&[Back, Back, Ok]);
    room.device.contacts.pins().asks = 1;
    port.wait(300);
    assert_eq!((port.screen().as_str(), room.device.contacts.pins().read.as_slice()), ("ibutton.use", &[GATE][..]));
    port.press(&[Back, Down, Ok]);
    port.choose("Delete");
    assert_eq!(port.screen(), "files.delete");
    port.choose("To trash");
    port.wait(1500);
    assert!(room.device.card.file("ibutton/Gatea.ibtn").is_none());
    assert!(!port.screen().starts_with("ibutton."), "there is no key any more: {}", port.screen());
}

#[test]
fn a_key_with_a_wrong_check_is_only_kept_when_the_person_wants_it() {
    let wrong = Rom([0x01, 0x2F, 0x3A, 0x4B, 0x5C, 0x00, 0x00, 0x23]);
    let room = Room::new();
    let mut port = Port::new(&room);
    port.open("ibutton.read", None);
    port.hold([HeldKey::new(wrong, &[])]);
    port.wait(800);
    assert_eq!(port.screen(), "ibutton.unsure");
    port.press(&[Button::Down, Button::Ok, Button::Ok]);
    assert_eq!(port.file("ibutton/DS1990 25-12-2026 12.30.ibtn"), FILE.replace("22\n", "23\n"));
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
    let said = std::mem::take(&mut room.device.contacts.pins().said);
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

    port.hold([HeldKey::new(GATE, &[])]);
    port.wait(800);
    assert_eq!(port.says(), "It is the same");

    port.hold([HeldKey::blank(blank)]);
    port.wait(800);
    assert!(port.says().starts_with("It is 01 00"), "{}", port.says());
    // Another one is in its place as OK goes down, which is not what the person saw.
    port.hold([HeldKey::blank(other)]);
    port.press(&[Ok]);
    assert_eq!((port.screen().as_str(), port.rom()), ("ibutton.copy.ready", other));

    port.hold([HeldKey::blank(blank)]);
    port.wait(3000);
    port.press(&[Ok]);
    port.wait(300);
    assert_eq!((port.screen().as_str(), port.says().as_str(), port.rom()), ("ibutton.copy.over", "Copied", GATE));

    port.press(&[Ok]);
    port.hold([HeldKey::new(blank, &[])]);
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
    port.hold([HeldKey::new(first.0, &first.1)]);
    port.wait(500);
    // More, and the second thing that can be done.
    port.press(&[Down, Down, Ok, Down, Ok]);
    assert_eq!(port.screen(), "ibutton.memory.ready");

    port.hold([HeldKey::new(second, &[0; 128])]);
    port.wait(800);
    room.device.contacts.pins().leaves_after = Some(3_000);
    port.press(&[Ok]);
    port.wait(300);
    assert_eq!(port.screen(), "ibutton.memory");
    assert!(room.device.contacts.pins().keys.is_empty(), "it was taken away on the way");
    port.hold([HeldKey::new(second, &[0; 128])]);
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
    room.device.contacts.pins().asks = 2;
    let Ok(JobFound::TagUse(used)) = port.ask(&room_for, 1500) else { panic!("it is used") };
    assert_eq!((used.asked, room.device.contacts.pins().read.as_slice()), (2, &[GATE, GATE][..]));
    assert!(port.world.going.is_none(), "it ends by itself");

    port.hold([HeldKey::blank(Rom([1, 5, 5, 5, 5, 5, 5, 0]).corrected())]);
    let over = |over| Request::TagCopy(TagCopy { path: PATH, part: TagCopyPart::Number, over, ..TagCopy::default() });
    let Ok(JobFound::TagCopy(copied)) = port.ask(&over(&GATE.0), 500) else { panic!("it is over") };
    assert_eq!(copied.end, TagCopyResultEnd::OtherCard, "that is not the one that was named");
    let Ok(JobFound::TagCopy(copied)) = port.ask(&over(&[]), 500) else { panic!("it is over") };
    assert_eq!((copied.end, copied.blank, copied.had[1]), (TagCopyResultEnd::Copied, "RW1990", 5));
    assert_eq!(port.rom(), GATE);

    let large = large();
    port.hold([HeldKey::new(GATE, &[]), HeldKey::new(large.0, &large.1)]);
    let search = Request::IbuttonSearch(IbuttonSearch { seconds: 0 });
    let Ok(JobFound::IbuttonSearch(all)) = port.ask(&search, 300) else { panic!("it is over") };
    let mut there: Vec<_> = all.numbers.chunks(8).collect();
    there.sort_unstable();
    assert_eq!((there.as_slice(), all.wrong), (&[&GATE.0[..], &large.0.0[..]][..], 0));
    let read = Request::TagRead(TagRead { technology: TagReadTechnology::Ibutton, ..TagRead::default() });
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
    let Ok(JobFound::TagFacts(facts)) = port.ask(&Request::TagFacts(TagFacts { path: PATH, from: 0 }), 300) else {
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

    let contents = Request::TagContents(TagContents { path: PATH, from: 100, part: "" });
    let Ok(JobFound::TagContents(part)) = port.ask(&contents, 300) else { panic!("it is read") };
    assert_eq!((part.from, part.total, part.contents), (100, 128, &large.1[100..]));

    port.open("", Some("/ext/ibutton/Old.ibtn"));
    assert_eq!((port.screen().as_str(), port.says().as_str()), ("ibutton.broken", "It does not open"));
}
