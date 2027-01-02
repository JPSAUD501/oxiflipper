// SPDX-License-Identifier: GPL-3.0-only

//! A card from the first key to its file, to a reader and to another tag. The air, the SD card and the clock are pretend
//! ones, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::pin::pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_files::{self as files, Worker};
use oxiflipper_area_nfc::{self as nfc, Ports};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_files::parts;
use oxiflipper_known_cards::{calypso, lists::List};
use oxiflipper_nfc::blocks::{Answering, Application, Ats, Message, Work as Answer};
use oxiflipper_nfc::file::{HeadReader, Load as _};
use oxiflipper_nfc::{Technology, a, b};
use oxiflipper_ports::{Desk, Files, Near as _, Slot, serve};
use oxiflipper_pretend::{self as pretend, Small, Tasks};
use oxiflipper_protocol::oxi::{
    JobFound, NfcEdit, NfcEditAnyPassword, NfcListen, NfcOpen, NfcOpenMethod, NfcOpenResultEnd, NfcScan,
    NfcScanResultEnd, NfcSend, NfcSendHow, NfcSendResultStop, NfcUndo, PageRead, PageResultEnd, PageResultWhy,
    PageWrite, ProblemCode, Reply, Request, ScreenContent, TagContents, TagCopy, TagCopyPart, TagCopyResultEnd,
    TagCopyResultWhy, TagEdit, TagFacts, TagRead, TagReadResultMissing, TagReadResultMissingWhy, TagReadTechnology,
    TagSave, TagUse,
};
use oxiflipper_storage::{Fault, Storage};
use oxiflipper_type4::Tag;
use oxiflipper_ui::{Ending, Language, Order, Place, SdCard, Ticket, Told, Work as _, Written};
use oxiflipper_ultralight::{Card, Emulated, Loading, Model, Reading, Secret, Writing, password};

use crate::device;

use device::{Device, Held, System};

const FOX: &str = "/ext/nfc/Fox.nfc";
/// Where a card that was read waits for its name.
const DRAFT: &str = "nfc/.draft.nfc";

/// What the works find out.
#[allow(clippy::large_enum_variant, reason = "each of them is in a place of the runner")]
enum Fact {
    Nfc(nfc::Found),
    Files(files::Found),
}

impl From<nfc::Found> for Fact {
    fn from(found: nfc::Found) -> Self {
        Self::Nfc(found)
    }
}

impl From<files::Found> for Fact {
    fn from(found: files::Found) -> Self {
        Self::Files(found)
    }
}

/// What lives in a `static` of the firmware.
struct Room {
    device: pretend::Device,
    jobs: Runner<Order<Work>, Fact, 2>,
    /// The part of the area that does the next work.
    part: Cell<u8>,
    desks: [Desk; 2],
    /// Of the last job that came to its end.
    result: Cell<Option<Ending>>,
    /// The memory of the card, which the shell lends to the job, and where it is from.
    held: RefCell<Option<(Place, Held)>>,
    /// What a command of the cable does before the next job.
    typed: Cell<Option<nfc::Work>>,
}

impl Room {
    fn new() -> Self {
        let device = pretend::Device::new();
        let desks = [Desk::new(), Desk::new()];
        let (result, held, typed) = (Cell::new(None), RefCell::new(None), Cell::new(None));
        Self { device, jobs: Runner::new(), part: Cell::new(0), desks, result, held, typed }
    }

    fn put(&self, tag: Card) {
        self.device.near.put(Technology::A, chip(tag));
    }

    /// The card of a file, as far as another firmware would see it.
    fn saved(&self, path: &str) -> Option<Card> {
        let file = self.device.card.file(path)?;
        let (mut card, mut reader, mut head) = (Card::new(), HeadReader::new(), None);
        let mut loading = Loading::new(&mut card);
        parts(&file, |part| {
            if head.is_some() {
                loading.read(&part).map(drop)
            } else if let Some(found) = reader.read(&part)? {
                loading.open(&found).expect("it is of this family");
                head = Some(found);
                Ok(())
            } else {
                Ok(())
            }
        })
        .expect("it is a good file");
        loading.finish().expect("nothing is missing");
        Some(card)
    }
}

/// A tag that lives as long as the test.
fn chip(tag: Card) -> a::Chip<Emulated<'static>> {
    let tag = Box::leak(Box::new(tag));
    a::Chip::new(tag.identity, Emulated::new(tag, 7))
}

fn tag(seed: u8) -> Card {
    let mut card = Card::new();
    card.renew(Model::Ntag213, false, [seed; 6]);
    for at in card.model().user_pages().into_iter().flatten() {
        card.set(at, [seed, at as u8, 7, 1]);
    }
    card
}

fn pages(card: &Card) -> Vec<Option<[u8; 4]>> {
    card.model().user_pages().into_iter().flatten().map(|at| card.page(at)).collect()
}

/// The task that has the drivers.
async fn works(room: &Room) {
    loop {
        let (running, Order { work, permit, .. }) = room.jobs.next().await;
        let stop = running.stop();
        let pretend::Device { clock, random, near, .. } = &room.device;
        let mut near = near.clone();
        let mut lent = room.held.take().expect("the shell lends it");
        // The list that a card is chosen from.
        if let (Work::Files(work), Held::Files(held)) = (&work, &mut lent.1) {
            let worker = Worker { card: &room.desks[0], images: None, clock, stop, tell: &running.tell() };
            let ended = running.run(clock, || worker.run(room.part.get(), work, held, permit.as_ref(), None)).await;
            room.held.replace(Some(lent));
            room.result.set(ended);
            continue;
        }
        let Work::Nfc(work) = work else { panic!("nothing else has any work") };
        let Held::Nfc(held) = &mut lent.1 else { panic!("it is of another area") };
        if let Some(work) = room.typed.take() {
            let files = Files::new(&room.desks[0]);
            let ports = Ports { files, near: &mut near, clock, ticks: clock.ticks(), random };
            let nobody = Runner::<(), nfc::Found, 9>::new();
            nobody.start(Job { number: 1, effect: work.effect(), needs: Needs::NOTHING, work: () }).expect("it is new");
            let (typing, ()) = nobody.next().await;
            assert_eq!(nfc::typed_pages(&work, None, ports, held, stop, &typing.tell()).await, Ending::Done);
        }
        let ports = Ports { files: Files::new(&room.desks[0]), near: &mut near, clock, ticks: clock.ticks(), random };
        let tell = running.tell();
        let ended =
            running.run(clock, || nfc::work(room.part.get(), &work, permit.as_ref(), ports, held, stop, &tell)).await;
        room.held.replace(Some(lent));
        room.result.set(ended);
    }
}

struct Stage<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    device: Device,
    jobs: u32,
}

impl<'r> Stage<'r> {
    fn new(room: &'r Room, at: &str, about: Option<&str>) -> Self {
        Self::with(Small::default(), room, at, about)
    }

    fn with(memory: Small, room: &'r Room, at: &str, about: Option<&str>) -> Self {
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
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("there is a card") });
        tasks.add(works(room));
        tasks.settle();
        let device = Device::new(System::new(memory), Turn::Landscape, Language::English);
        let mut stage = Self { room, tasks, device, jobs: 0 };
        stage.device.shell.open(at, about).expect("there is such a screen");
        stage
    }

    fn wait(&mut self, milliseconds: u32) {
        let Self { room, tasks, device, jobs } = self;
        device.wait_and(milliseconds, &mut |device| turn(room, tasks, device, jobs));
    }

    fn press(&mut self, key: Key) {
        let Self { room, tasks, device, jobs } = self;
        device.press_for(key, 50, &mut |device| turn(room, tasks, device, jobs));
    }

    fn lose_card(&mut self) {
        let room = self.room;
        room.device.card.pull_out();
        self.tasks.add(async { Slot::new(&room.desks[1]).unmount().await });
        self.tasks.settle();
        self.device.shell.sd_card(SdCard::Missing);
    }

    fn put_card_in(&mut self) {
        let room = self.room;
        room.device.card.put_in();
        self.tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("there is a card") });
        self.tasks.settle();
        self.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    }

    /// Presses OK on the row that has these words, wherever it is.
    #[track_caller]
    fn choose(&mut self, words: &str) {
        for _ in 0..20 {
            let is_it = self.device.shell.look(0).lend(|screen| match screen.content {
                ScreenContent::Rows(rows) => {
                    rows.rows.iter().any(|row| row.is_selected && row.text.is_some_and(|text| text.text == words))
                }
                _ => false,
            });
            if is_it {
                self.press(Key::Ok);
                return self.wait(1000);
            }
            self.press(Key::Down);
        }
        let there = self.device.shell.look(0).lend(|screen| format!("{:?}", screen.content));
        panic!("{} has no row {words}: {there}", self.device.screen());
    }

    /// A paired program asks for it, and waits.
    fn ask(&mut self, request: &Request<'_>, milliseconds: u32) -> Result<JobFound<'_>, ProblemCode> {
        self.jobs += 1;
        let order = self.device.ask(self.jobs, request, None)?;
        // What the screen before it wanted ends first.
        if let Some(number) = self.room.jobs.front() {
            self.room.jobs.stop(number, Why::Person);
            self.tasks.settle();
        }
        begin(self.room, &mut self.device, order);
        self.wait(milliseconds);
        Ok(self.device.shell.found().message)
    }

    /// Every fact of a card, page by page, and the lists that were missing.
    #[track_caller]
    fn facts(&mut self, path: &str) -> (String, Vec<String>, String) {
        let (mut facts, mut missing, mut from) = (Vec::new(), String::new(), 0);
        loop {
            let found = self.ask(&Request::TagFacts(TagFacts { path, from }), 3000);
            let Ok(JobFound::TagFacts(found)) = found else { panic!("it opens: {:?}", self.device.shell.look(0)) };
            facts.extend(found.facts.lines().map(str::to_owned));
            if !missing.contains(found.missing_lists) {
                missing += found.missing_lists;
            }
            if found.next == 0 {
                return (found.name.to_owned(), facts, missing);
            }
            assert!(found.next > from, "it goes on");
            from = found.next;
        }
    }

    /// The screen that is on, and what a program reads there.
    #[track_caller]
    fn is_on(&mut self, name: &str, word: &str) {
        let words = self.device.shell.look(0).lend(|screen| format!("{:?}", screen.content));
        assert_eq!(self.device.screen(), name, "{words}");
        assert!(words.contains(word), "{words}");
    }

    /// Reads what is on the back, without the device.
    fn read_back(&self) -> Card {
        let mut near = self.room.device.near.clone();
        let clock = &self.room.device.clock;
        let mut read = pin!(async move {
            let mut card = Card::new();
            let mut reader = a::Reader::new(Reading::new(&mut card));
            near.talk(&mut reader).await.expect("the chip works");
            assert_eq!(reader.result(), Some(Ok(())));
            card
        });
        loop {
            match read.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                Poll::Ready(card) => return card,
                Poll::Pending => clock.set_time(clock.time() + 1),
            }
        }
    }
}

fn begin(room: &Room, device: &mut Device, order: Order<Work>) {
    give_back(room, device);
    let held = device.shell.lend(order.place).expect("nobody else has it");
    room.held.replace(Some((order.place, held)));
    room.part.set(device.part);
    let (number, effect) = (order.number, order.work.effect());
    room.jobs.start(Job { number, effect, needs: Needs::NOTHING, work: order }).expect("nothing else runs");
}

fn give_back(room: &Room, device: &mut Device) {
    if let Some((place, held)) = room.held.take() {
        device.shell.give_back(place, held);
    }
}

/// Ten milliseconds of the device: the shell says what it wants, and hears what came of it.
fn turn(room: &Room, tasks: &mut Tasks<'_>, device: &mut Device, jobs: &mut u32) {
    if let Some(number) = room.jobs.front().filter(|number| !device.shell.wants(*number)) {
        room.jobs.stop(number, Why::Person);
    }
    if room.jobs.front().is_none() {
        give_back(room, device);
        let number = |_: &Ticket| {
            *jobs += 1;
            Some(*jobs)
        };
        if let Some(order) = device.next(number) {
            begin(room, device, order);
        }
    }
    for _ in 0..10 {
        tasks.run_for(&room.device.clock, 1);
        while let Poll::Ready((number, news)) = room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            let told = match news {
                News::Fact(found) => Told::Found(match found {
                    Fact::Nfc(found) => Found::Nfc(found),
                    Fact::Files(found) => Found::Files(found),
                }),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(end) => Told::Over(match (end.why, room.result.take()) {
                    (None, ending) => ending.expect("it was not dropped where it was"),
                    (Some(_), _) => Ending::Stopped,
                }),
            };
            device.shell.tell(number, told);
            tasks.settle();
        }
    }
}

#[test]
fn a_tag_is_read_saved_and_used_and_what_a_reader_wrote_can_be_undone() {
    let room = Room::new();
    room.put(tag(3));
    let mut stage = Stage::new(&room, "nfc.read", None);
    stage.wait(3000);
    stage.is_on("nfc.found", "NTAG213");
    assert!(!room.device.near.is_acting(), "to read sends nothing as a card");
    stage.choose("Save");
    stage.press(Key::Ok);
    stage.wait(3000);
    let [name] = &room.device.card.names("nfc")[..] else { panic!("one card was saved") };
    let path = format!("nfc/{name}");
    let saved = room.saved(&path).expect("it is there");
    assert_eq!((saved.identity, pages(&saved)), (tag(3).identity, pages(&tag(3))));
    stage.is_on("nfc.ready", "");

    room.device.near.take_away();
    stage.press(Key::Ok);
    stage.wait(500);
    stage.is_on("nfc.use", "On");
    assert!(room.device.near.is_acting());
    room.device.near.visit(a::Reader::new(Writing::new(Box::leak(Box::new(tag(9))), None)));
    stage.wait(3000);
    // It is on for the next reader too, also while the person looks at what this one said.
    stage.is_on("nfc.use", "wrote");
    for (key, screen) in [(Key::Ok, "nfc.use"), (Key::Down, "nfc.use.log"), (Key::Ok, "nfc.use")] {
        stage.press(key);
        stage.wait(100);
        stage.is_on(screen, "");
        assert!(room.device.near.is_acting());
    }
    stage.press(Key::Back);
    stage.wait(500);
    assert!(!room.device.near.is_acting());
    // What was read is as it was, and the change is next to it.
    assert_eq!(room.saved(&path).map(|card| pages(&card)), Some(pages(&tag(3))));
    let changes = path.replace(".nfc", ".shd");
    assert_eq!(room.saved(&changes).map(|card| pages(&card)), Some(pages(&tag(9))));

    // The one that opens has what the reader wrote, until the person undoes it.
    let mut stage = Stage::new(&room, "", Some(&format!("/ext/{path}")));
    stage.wait(1000);
    stage.press(Key::Down);
    stage.is_on("nfc.details", "Changed");
    stage.press(Key::Ok);
    stage.choose("Advanced");
    stage.choose("Undo");
    stage.is_on("nfc.undo", "");
    stage.choose("Undo");
    assert!(room.saved(&changes).is_none());
    stage.wait(2000);
    stage.is_on("nfc.details", "");
}

#[test]
fn a_card_that_was_read_waits_for_the_sd_card() {
    let room = Room::new();
    room.put(tag(3));
    let mut stage = Stage::new(&room, "nfc.read", None);
    stage.wait(3000);
    stage.choose("Save");
    stage.is_on("nfc.name", "");
    stage.lose_card();
    stage.press(Key::Ok);
    stage.wait(1000);
    assert!(stage.device.screen().starts_with("sdcard."), "{}", stage.device.screen());
    stage.put_card_in();
    stage.wait(1000);
    // To save writes, so it waits for the person, who still has the card in hand.
    stage.is_on("nfc.name", "");
    assert_eq!(room.device.card.names("nfc"), [".draft.nfc"], "it has no name yet");
    stage.press(Key::Ok);
    stage.wait(1000);
    let [name] = &room.device.card.names("nfc")[..] else { panic!("one card was saved") };
    assert_eq!(room.saved(&format!("nfc/{name}")).map(|card| pages(&card)), Some(pages(&tag(3))));
}

#[test]
fn only_the_tag_that_was_there_at_ok_becomes_the_copy() {
    let room = Room::new();
    room.put(tag(3));
    let mut stage = Stage::new(&room, "nfc.read", None);
    stage.wait(3000);
    room.put(tag(5));
    stage.choose("More");
    stage.choose("Copy");
    stage.is_on("nfc.copy.ready", "");
    // It leaves as the key goes down, and another one takes its place.
    room.device.near.take_away();
    stage.press(Key::Ok);
    room.put(tag(6));
    stage.wait(2000);
    stage.is_on("nfc.copy", "");
    assert_eq!(pages(&stage.read_back()), pages(&tag(6)));
    room.put(tag(5));
    stage.wait(5000);
    stage.is_on("nfc.copy.over", "");
    let copy = stage.read_back();
    assert_eq!((copy.identity, pages(&copy)), (tag(5).identity, pages(&tag(3))));
}

/// A tag that leaves after so many more answers.
struct Leaving {
    tag: a::Chip<Emulated<'static>>,
    answers: Rc<Cell<u32>>,
}

impl oxiflipper_nfc::Card for Leaving {
    fn heard(&mut self, frame: &oxiflipper_nfc::Frame) -> oxiflipper_nfc::Reply<'_> {
        let Some(left) = self.answers.get().checked_sub(1) else { return oxiflipper_nfc::Reply::Silence };
        self.answers.set(left);
        self.tag.heard(frame)
    }

    fn field_lost(&mut self) {
        self.tag.field_lost();
    }
}

#[test]
fn a_copy_that_was_cut_says_which_pages_are_new() {
    let room = Room::new();
    room.put(tag(3));
    let mut stage = Stage::new(&room, "nfc.read", None);
    stage.wait(3000);
    let answers = Rc::new(Cell::new(u32::MAX));
    room.device.near.put(Technology::A, Leaving { tag: chip(tag(5)), answers: answers.clone() });
    stage.choose("More");
    stage.choose("Copy");
    answers.set(30);
    stage.press(Key::Ok);
    stage.wait(3000);
    stage.is_on("nfc.copy", "Put it back");
    stage.press(Key::Back);
    stage.wait(200);
    answers.set(u32::MAX);
    let new = pages(&stage.read_back()).iter().zip(pages(&tag(3))).take_while(|(is, new)| **is == *new).count();
    assert!((1..30).contains(&new), "{new}");
    stage.is_on("nfc.copy.over", &format!("Pages 4 to {} are new", 3 + new));

    // The next try goes on with it.
    stage.press(Key::Ok);
    stage.wait(1000);
    stage.press(Key::Ok);
    stage.wait(5000);
    stage.is_on("nfc.copy.over", "Copied");
    assert_eq!(pages(&stage.read_back()), pages(&tag(3)));
}

#[test]
fn a_card_that_nobody_saved_waits_and_nothing_takes_its_place_without_a_question() {
    let room = Room::new();
    room.put(tag(3));
    let mut stage = Stage::new(&room, "nfc", None);
    stage.wait(500);
    stage.choose("Read a card");
    stage.wait(3000);
    stage.press(Key::Back);
    stage.is_on("nfc.home", "Unsaved");
    stage.press(Key::Ok);
    stage.wait(100);
    stage.is_on("nfc.found", "NTAG213");
    room.put(tag(5));
    stage.choose("More");
    stage.choose("Read again");
    stage.is_on("nfc.losing", "Save");
    stage.press(Key::Back);
    stage.wait(3000);
    stage.is_on("nfc.more", "");
    stage.choose("Read again");
    stage.choose("Save");
    stage.is_on("nfc.name", "");
    stage.press(Key::Ok);
    stage.wait(3000);
    let [name] = &room.device.card.names("nfc")[..] else { panic!("one card was saved") };
    assert_eq!(room.saved(&format!("nfc/{name}")).map(|card| pages(&card)), Some(pages(&tag(3))));
}

#[test]
fn after_a_card_is_deleted_the_list_that_it_was_in_is_there_again() {
    let room = Room::new();
    for name in ["Ant", "Bee", "Cat"] {
        room.device.card.put(&format!("nfc/{name}.nfc"), &recorded("nfc/files", "Mifare DESFire"));
    }
    let mut stage = Stage::new(&room, "nfc", None);
    stage.choose("Saved ones");
    stage.choose("Bee.nfc");
    // Its details, their menu, and the last row there.
    for key in [Key::Down, Key::Ok, Key::Up, Key::Ok] {
        stage.press(key);
    }
    stage.is_on("files.delete", "To trash");
    stage.choose("To trash");
    stage.wait(2000);
    assert_eq!(room.device.card.names("nfc"), ["Ant.nfc", "Cat.nfc"]);
    // On the one that took its place.
    stage.press(Key::Ok);
    stage.wait(1000);
    stage.is_on("nfc.ready", "");
    let title = stage.device.shell.look(0).lend(|screen| format!("{:?}", screen.title));
    assert!(title.contains("Cat"), "{title}");
    stage.press(Key::Back);
    stage.is_on("nfc.home", "");
}

#[test]
fn a_card_that_nobody_saved_is_still_there_after_a_restart() {
    let room = Room::new();
    room.put(tag(3));
    let mut stage = Stage::new(&room, "nfc", None);
    stage.wait(500);
    stage.choose("Read a card");
    stage.wait(3000);
    stage.is_on("nfc.found", "NTAG213");
    room.device.near.take_away();
    assert_eq!(room.saved(DRAFT).map(|card| pages(&card)), Some(pages(&tag(3))));

    let mut stage = Stage::new(&room, "", Some("/ext/nfc/.draft.nfc"));
    stage.wait(2000);
    stage.is_on("nfc.found", "NTAG213");
    stage.choose("Save");
    stage.is_on("nfc.name", "");
    stage.press(Key::Ok);
    stage.wait(3000);
    stage.is_on("nfc.ready", "");
    let [name] = &room.device.card.names("nfc")[..] else { panic!("it has one file, with its name") };
    assert!(!name.starts_with('.'), "{name}");
    let saved = room.saved(&format!("nfc/{name}")).expect("it opens");
    assert_eq!((saved.identity, pages(&saved)), (tag(3).identity, pages(&tag(3))));
}

#[test]
fn a_card_that_may_go_leaves_nothing_and_the_next_one_takes_its_place() {
    let room = Room::new();
    room.put(tag(3));
    let mut stage = Stage::new(&room, "nfc", None);
    stage.wait(500);
    stage.choose("Read a card");
    stage.wait(3000);
    room.device.near.take_away();
    stage.choose("More");
    stage.choose("Read again");
    stage.is_on("nfc.losing", "Save");
    assert!(room.saved(DRAFT).is_some(), "nobody answered yet");
    stage.press(Key::Down);
    stage.press(Key::Ok);
    stage.wait(1000);
    stage.is_on("nfc.read", "");
    assert_eq!(room.device.card.names("nfc"), [""; 0]);
    room.put(tag(5));
    stage.wait(3000);
    stage.is_on("nfc.found", "NTAG213");
    assert_eq!(room.saved(DRAFT).map(|card| pages(&card)), Some(pages(&tag(5))));
}

#[test]
fn an_sd_card_that_leaves_in_the_middle_never_has_half_a_card() {
    let read = |room: &Room, seed: u8, writes: Option<usize>| {
        room.put(tag(seed));
        let mut stage = Stage::new(room, "nfc.read", None);
        if let Some(writes) = writes {
            room.device.card.fail_after(writes, Fault::Gone);
        }
        stage.wait(3000);
        stage.is_on("nfc.found", "NTAG213");
    };
    let [old, new] = [3, 5].map(|seed| pages(&tag(seed)));
    let mut is_whole = false;
    for writes in 0..200 {
        let room = Room::new();
        read(&room, 3, None);
        read(&room, 5, Some(writes));
        room.device.card.heal();
        // Whatever is there opens, and is one of the two.
        let there = room.saved(DRAFT).map(|card| pages(&card));
        is_whole = there.as_ref() == Some(&new);
        assert!(is_whole || there.is_none() || there.as_ref() == Some(&old), "after {writes}");
        if is_whole {
            break;
        }
    }
    assert!(is_whole, "it is written when nothing fails");
}

#[test]
fn what_a_reader_wrote_is_kept_once_the_sd_card_is_back() {
    let room = Room::new();
    room.put(tag(3));
    let mut stage = Stage::new(&room, "nfc.read", None);
    stage.wait(3000);
    stage.choose("Save");
    stage.press(Key::Ok);
    stage.wait(3000);
    stage.is_on("nfc.ready", "");
    room.device.near.take_away();
    stage.press(Key::Ok);
    stage.wait(500);
    stage.lose_card();
    room.device.near.visit(a::Reader::new(Writing::new(Box::leak(Box::new(tag(9))), None)));
    stage.wait(3000);
    assert!(!room.device.near.is_acting());
    stage.is_on("sdcard.missing", "");
    stage.put_card_in();
    stage.wait(1000);
    stage.press(Key::Ok);
    stage.wait(1000);
    stage.is_on("nfc.use", "wrote");
    let names = room.device.card.names("nfc");
    let changes = names.iter().find(|name| name.ends_with(".shd")).expect("the change has a file");
    assert_eq!(room.saved(&format!("nfc/{changes}")).map(|card| pages(&card)), Some(pages(&tag(9))));
}

#[test]
fn what_a_password_opens_goes_to_the_file_of_the_card() {
    let room = Room::new();
    room.put(figure());
    let mut stage = Stage::new(&room, "nfc.read", None);
    stage.wait(3000);
    stage.choose("Save");
    stage.press(Key::Ok);
    stage.wait(3000);
    stage.is_on("nfc.ready", "");
    stage.press(Key::Down);
    stage.press(Key::Ok);
    stage.choose("Read all");
    stage.choose("Amiibo");
    stage.is_on("nfc.open.ready", "");
    stage.press(Key::Ok);
    stage.wait(3000);
    stage.is_on("nfc.open.over", "All of it");
    let names = room.device.card.names("nfc");
    let [whole, part] = [".shd", ".nfc"].map(|end| {
        let name = names.iter().find(|name| name.ends_with(end)).expect("both are there");
        room.saved(&format!("nfc/{name}")).expect("it opens")
    });
    assert!(whole.is_whole() && !part.is_whole());
}

/// Its last pages are closed, and the password is made from its number.
fn figure() -> Card {
    let mut figure = tag(3);
    let uid = figure.identity.uid.bytes().try_into().expect("they have seven");
    let settings = figure.model().settings().expect("it has some");
    figure.set(settings, [0, 0, 0, 4]);
    figure.set(settings + 1, [0x80, 5, 0, 0]);
    figure.set(settings + 2, password::amiibo(&uid));
    figure.set(settings + 3, [0x80, 0x80, 0, 0]);
    figure
}

#[test]
fn the_password_of_a_figure_opens_its_tag() {
    let room = Room::new();
    room.put(figure());
    let mut stage = Stage::new(&room, "nfc.unlock.list", None);
    stage.wait(1000);
    stage.choose("Amiibo");
    stage.wait(3000);
    stage.is_on("nfc.open.ready", "");
    stage.press(Key::Ok);
    stage.wait(3000);
    stage.is_on("nfc.open.over", "");
}

#[test]
fn a_broken_file_says_what_is_wrong_in_it() {
    let room = Room::new();
    room.device
        .card
        .put("nfc/Fox.nfc", b"Filetype: Flipper NFC device\nVersion: 4\nDevice type: NTAG/Ultralight\nUID: 04");
    let mut stage = Stage::new(&room, "", Some(FOX));
    stage.wait(3000);
    stage.is_on("nfc.broken", "");
}

#[test]
fn a_program_makes_a_tag_changes_it_and_puts_it_on_another_one() {
    let room = Room::new();
    let mut stage = Stage::new(&room, "nfc", None);
    let uid = [4, 1, 2, 3, 4, 5, 6];
    let save =
        |is_numbered| Request::TagSave(TagSave { path: FOX, kind: "NTAG213", uid: &uid, as_typed: false, is_numbered });
    let Ok(JobFound::TagSave(made)) = stage.ask(&save(false), 300) else { panic!("it is saved") };
    assert_eq!((made.path, made.kind, made.uid, made.memory), (FOX, "NTAG213", &uid[..], 180));
    let first = made.revision;
    let Ok(JobFound::TagSave(made)) = stage.ask(&save(true), 300) else { panic!("it is saved") };
    assert_eq!((made.path, made.revision), ("/ext/nfc/Fox 2.nfc", first), "the same card has the same number");

    let edit = |revision, from, contents| {
        Request::TagEdit(TagEdit { path: FOX, revision, from, contents, ..TagEdit::default() })
    };
    // As it leaves the factory, and from the middle of one page to the middle of the next.
    let Ok(JobFound::TagEdit(edited)) = stage.ask(&edit(first, 18, &[7, 8, 9]), 300) else { panic!("it is saved") };
    let second = edited.revision;
    assert_ne!(second, first);
    let contents = Request::TagContents(TagContents { path: FOX, from: 16, part: "" });
    let Ok(JobFound::TagContents(part)) = stage.ask(&contents, 300) else { panic!("it is read") };
    assert_eq!((part.from, part.total, &part.contents[..6]), (16, 180, &[1, 3, 7, 8, 9, 3][..]));
    // Somebody else changed it since, and nobody may write over its number.
    for wrong in [edit(first, 18, &[1]), edit(second, 0, &[1])] {
        assert!(!matches!(stage.ask(&wrong, 300), Ok(JobFound::TagEdit(_))));
        let Ok(JobFound::TagFacts(facts)) = stage.ask(&Request::TagFacts(TagFacts { path: FOX, from: 0 }), 300) else {
            panic!("it opens")
        };
        assert_eq!(facts.revision, second);
    }

    // A figure and a tag of another kind are not what it was told to write to.
    let copy = |over| Request::TagCopy(TagCopy { path: FOX, part: TagCopyPart::Memory, over, ..TagCopy::default() });
    let to = tag(5);
    let number = to.identity.uid;
    room.put(to);
    let Ok(JobFound::TagCopy(copied)) = stage.ask(&copy(&uid), 3000) else { panic!("it is over") };
    assert_eq!((copied.end, copied.had), (TagCopyResultEnd::OtherCard, number.bytes()));
    assert_eq!(pages(&stage.read_back()), pages(&tag(5)));
    let Ok(JobFound::TagCopy(copied)) = stage.ask(&copy(number.bytes()), 5000) else { panic!("it is over") };
    assert_eq!((copied.end, copied.written), (TagCopyResultEnd::Copied, 180));
    let written = stage.read_back();
    assert_eq!((written.identity.uid, written.page(4)), (number, Some([1, 3, 7, 8])));

    let read = Request::TagRead(TagRead { technology: TagReadTechnology::Nfc, ..TagRead::default() });
    let Ok(JobFound::TagRead(found)) = stage.ask(&read, 3000) else { panic!("it is read") };
    assert_eq!((found.kind, found.read, found.total, found.id.len()), ("NTAG213", 45, 45, 14));

    let undo = |revision| Request::NfcUndo(NfcUndo { path: FOX, revision });
    let Ok(JobFound::NfcUndo(facts)) = stage.ask(&undo(second), 300) else { panic!("it is as it was") };
    assert_eq!(facts.revision, first);
}

/// Momentum's ending in capitals, as an old computer writes it, opens too.
#[test]
fn a_change_goes_beside_the_card_however_its_ending_is_written() {
    const BEAR: &str = "/ext/nfc/BEAR.NFC";
    let room = Room::new();
    let mut stage = Stage::new(&room, "nfc", None);
    save_as_program(&mut stage, false).expect("it is saved");
    let fox = room.device.card.file("nfc/Fox.nfc").expect("it is there");
    room.device.card.put("nfc/BEAR.NFC", &fox);
    let edit = Request::TagEdit(TagEdit { path: BEAR, revision: 0, from: 18, contents: &[7], ..TagEdit::default() });
    assert!(matches!(stage.ask(&edit, 300), Ok(JobFound::TagEdit(_))));
    assert_eq!(room.device.card.file("nfc/BEAR.NFC").as_ref(), Some(&fox));
    assert_eq!(room.saved("nfc/BEAR.shd").and_then(|card| card.page(4)), Some([1, 3, 7, 12]));
    let undo = Request::NfcUndo(NfcUndo { path: BEAR, revision: 0 });
    assert!(matches!(stage.ask(&undo, 300), Ok(JobFound::NfcUndo(_))));
    assert!(room.saved("nfc/BEAR.shd").is_none());
}

#[test]
fn a_new_card_never_gets_the_changes_of_one_that_is_gone() {
    let room = Room::new();
    let mut stage = Stage::new(&room, "nfc", None);
    save_as_program(&mut stage, false).expect("it is saved");
    let fox = room.device.card.file("nfc/Fox.nfc").expect("it is there");

    // Somebody took only the card away, on a computer.
    let room = Room::new();
    room.device.card.put("nfc/Fox.shd", &fox);
    let mut stage = Stage::new(&room, "nfc", None);
    assert_eq!(save_as_program(&mut stage, false), None);
    assert_eq!(save_as_program(&mut stage, true).as_deref(), Some("/ext/nfc/Fox 2.nfc"));
    assert_eq!(room.device.card.names("nfc"), ["Fox.shd", "Fox 2.nfc"]);
}

/// Where the new card went, unless its name was taken.
fn save_as_program(stage: &mut Stage<'_>, is_numbered: bool) -> Option<String> {
    let uid = &[4, 1, 2, 3, 4, 5, 6];
    let save = Request::TagSave(TagSave { path: FOX, kind: "NTAG213", uid, as_typed: false, is_numbered });
    if let Ok(JobFound::TagSave(made)) = stage.ask(&save, 300) { Some(made.path.to_owned()) } else { None }
}

#[test]
fn a_program_is_a_card_for_as_long_as_it_says() {
    let room = Room::new();
    let mut stage = Stage::new(&room, "nfc", None);
    let number = [4, 1, 2, 3, 4, 5, 6];
    let be = Request::TagUse(TagUse { path: "", kind: "NTAG213", uid: &number, seconds: 2 });
    room.device.near.visit(a::Reader::new(Reading::new(Box::leak(Box::new(Card::new())))));
    let Ok(JobFound::TagUse(used)) = stage.ask(&be, 1500) else { panic!("it goes on") };
    assert_eq!(used.asked, 1);
    assert!(room.device.near.is_acting());
    stage.wait(1500);
    assert!(!room.device.near.is_acting(), "it ends by itself");
}

/// The code that opens the file and the code that is the card come one after the other, with room for only one.
#[test]
fn a_saved_card_is_used_by_code_that_comes_late() {
    let (room, memory) = (Room::new(), Small::default());
    let mut stage = Stage::with(memory.clone(), &room, "nfc", None);
    let uid = [4, 1, 2, 3, 4, 5, 6];
    let save = TagSave { path: FOX, kind: "NTAG213", uid: &uid, as_typed: false, is_numbered: false };
    let Ok(JobFound::TagSave(_)) = stage.ask(&Request::TagSave(save), 300) else { panic!("it is saved") };
    let be = Request::TagUse(TagUse { path: FOX, seconds: 2, ..TagUse::default() });
    memory.waits();
    // The SD card is gone when one of the two is to come, or it stays.
    for gone_at in [Some(0), Some(1), None] {
        memory.forget();
        assert!(matches!(stage.ask(&be, 0), Err(ProblemCode::Busy)), "the code for the request is on its way");
        stage.device.shell.arrived(memory.ends());
        stage.ask(&be, 300).expect("its code is there");
        let number = stage.jobs;
        for at in 0..=gone_at.unwrap_or(1) {
            assert!(stage.device.shell.is_unfinished(number) && !room.device.near.is_acting());
            memory.has_card(gone_at != Some(at));
            stage.device.shell.arrived(memory.ends());
            stage.wait(300);
        }
        assert_eq!(room.device.near.is_acting(), gone_at.is_none());
        stage.wait(2500);
        if gone_at.is_none() {
            // It is not a card any more, and the screen that tells about the card comes back.
            stage.device.shell.arrived(memory.ends());
            stage.wait(300);
        }
        assert!(!stage.device.shell.is_unfinished(number) && !room.device.near.is_acting());
        assert_eq!(matches!(stage.device.shell.found().message, JobFound::TagUse(_)), gone_at.is_none());
        memory.has_card(true);
    }
}

#[test]
fn a_program_reads_what_a_reader_asked_while_it_is_a_card() {
    let room = Room::new();
    let mut stage = Stage::new(&room, "nfc", None);
    let mut log = String::new();
    let mut give = |reply: Written<Reply<'_>>| {
        let Reply::NfcLog(found) = reply.message else { panic!("it is the log") };
        log = found.log.to_owned();
    };
    assert!(!stage.device.shell.answer(&Request::NfcLog, &mut give), "nothing is a card yet");
    let number = [4, 1, 2, 3, 4, 5, 6];
    let be = Request::TagUse(TagUse { path: "", kind: "NTAG213", uid: &number, seconds: 0 });
    room.device.near.visit(a::Reader::new(Reading::new(Box::leak(Box::new(Card::new())))));
    let _ = stage.ask(&be, 1500);
    assert!(stage.device.shell.answer(&Request::NfcLog, &mut give));
    // The chip lets itself be chosen, and nobody hears of that.
    assert!(log.starts_with("R 0.0 ms 60 ") && log.contains(" ms 3A 00 1F") && !log.contains(','), "{log}");
}

#[test]
fn a_program_opens_a_tag_and_risks_it_only_when_it_says_so() {
    let room = Room::new();
    room.put(figure());
    let mut stage = Stage::new(&room, "nfc", None);
    let open = |may_lock| Request::NfcOpen(NfcOpen { method: NfcOpenMethod::Amiibo, may_lock, ..NfcOpen::default() });
    // What says how many wrong ones it takes is closed too.
    let Ok(JobFound::NfcOpen(found)) = stage.ask(&open(false), 3000) else { panic!("it is over") };
    assert_eq!((found.end, found.password.len()), (NfcOpenResultEnd::Risky, 4));
    assert!(found.read < found.total);
    let Ok(JobFound::NfcOpen(found)) = stage.ask(&open(true), 3000) else { panic!("it is over") };
    assert_eq!((found.end, found.read), (NfcOpenResultEnd::Opened, found.total));
    room.device.near.take_away();
    let Ok(JobFound::NfcOpen(found)) = stage.ask(&open(true), 31_000) else { panic!("it is over") };
    assert_eq!(found.end, NfcOpenResultEnd::NoCardThere);
}

#[test]
fn a_program_hears_the_password_that_a_reader_says() {
    let room = Room::new();
    let mut stage = Stage::new(&room, "nfc", None);
    let uid = [4, 1, 2, 3, 4, 5, 6];
    let save = TagSave { path: FOX, kind: "NTAG213", uid: &uid, as_typed: false, is_numbered: false };
    assert!(stage.ask(&Request::TagSave(save), 300).is_ok());
    let secret = Secret::Password([1, 2, 3, 4]);
    let reading = Reading::new(Box::leak(Box::new(Card::new()))).open_with(secret);
    room.device.near.visit(a::Reader::new(reading));
    let listen = Request::NfcListen(NfcListen { path: FOX, seconds: 5 });
    let Ok(JobFound::NfcListen(found)) = stage.ask(&listen, 3000) else { panic!("it is over") };
    assert_eq!(found.password, [1, 2, 3, 4]);
    let _ = stage.ask(&listen, 3000);
    assert!(room.device.near.is_acting());
    stage.wait(3000);
    assert!(!room.device.near.is_acting(), "it ends by itself");
}

#[test]
fn a_program_writes_one_page_and_nothing_that_stays_for_ever_by_mistake() {
    use {PageResultEnd as End, PageResultWhy as Why};
    let room = Room::new();
    let to = figure();
    let number = to.identity.uid;
    let right = password::amiibo(&number.bytes().try_into().expect("they have seven"));
    let closed = to.model().settings().expect("it has some");
    room.put(to);
    let mut stage = Stage::new(&room, "nfc", None);
    let mut write = |page, password: &[u8], over: &[u8], for_good| {
        let request = PageWrite { page, contents: &[9, 8, 7, 6], password, for_good, over };
        let Ok(JobFound::PageWrite(found)) = stage.ask(&Request::PageWrite(request), 3000) else {
            panic!("it is over")
        };
        (found.end, found.why, found.contents.to_vec())
    };
    assert_eq!(write(10, &[], &[], false), (End::NoChange, Why::Password, vec![]));
    assert_eq!(write(10, &right, &[4, 9, 9, 9, 9, 9, 9], false), (End::OtherCard, Why::NotSaid, vec![]));
    for page in [3, closed.into()] {
        assert_eq!(write(page, &right, &[], false), (End::NoChange, Why::ForGood, vec![]));
    }
    assert_eq!(write(300, &right, &[], true), (End::NoChange, Why::NoSuchPage, vec![]));
    assert_eq!(write(10, &right, number.bytes(), false), (End::Done, Why::NotSaid, vec![9, 8, 7, 6]));
    assert_eq!(write(10, &right, &[], false).0, End::Same);

    let read = |page| Request::PageRead(PageRead { page });
    let Ok(JobFound::PageRead(found)) = stage.ask(&read(10), 3000) else { panic!("it is over") };
    assert_eq!((found.end, found.why), (End::NoChange, Why::Password));
    let Ok(JobFound::PageRead(found)) = stage.ask(&read(3), 3000) else { panic!("it is over") };
    assert_eq!((found.end, Some(found.contents)), (End::Done, tag(3).page(3).as_ref().map(|page| &page[..])));

    // A whole card goes there with the same password.
    let save = TagSave { path: FOX, kind: "NTAG213", uid: number.bytes(), as_typed: false, is_numbered: false };
    assert!(stage.ask(&Request::TagSave(save), 300).is_ok());
    let copy =
        |password| Request::TagCopy(TagCopy { path: FOX, part: TagCopyPart::Memory, password, ..TagCopy::default() });
    let Ok(JobFound::TagCopy(copied)) = stage.ask(&copy(&[]), 5000) else { panic!("it is over") };
    assert_eq!((copied.end, copied.why), (TagCopyResultEnd::NoChange, TagCopyResultWhy::Password));
    let Ok(JobFound::TagCopy(copied)) = stage.ask(&copy(&right), 5000) else { panic!("it is over") };
    assert_eq!(copied.end, TagCopyResultEnd::Copied);
}

#[test]
fn a_program_finds_all_that_a_card_is_and_talks_to_it() {
    let room = Room::new();
    let identity = a::Identity { uid: a::Uid::Four([8, 1, 2, 3]), atqa: [0x00, 0x04], sak: 0x20 };
    let ats = Ats::new(&[0x07, 0x75, 0x77, 0x81, 0x02, 0x04, 0x09]).expect("it is whole");
    room.device.near.put(Technology::A, a::Chip::new(identity, Answering::new(ats, TMoney)));
    let mut stage = Stage::new(&room, "nfc", None);
    let scan = Request::NfcScan(NfcScan { seconds: 2 });
    let Ok(JobFound::NfcScan(found)) = stage.ask(&scan, 5000) else { panic!("it is over") };
    assert_eq!(found.speaks, "ISO14443-4A 08010203");

    let send = |commands, how| Request::NfcSend(NfcSend { commands, how, ..NfcSend::default() });
    let ask = send("00A4040007D4100000030001 904c000004", NfcSendHow::Commands);
    let Ok(JobFound::NfcSend(found)) = stage.ask(&ask, 3000) else { panic!("it is over") };
    assert_eq!((found.stop, found.answers, found.total), (NfcSendResultStop::None, "9000\n000030399000", 2));

    room.put(tag(3));
    let Ok(JobFound::NfcSend(found)) = stage.ask(&ask, 3000) else { panic!("it is over") };
    assert_eq!((found.stop, found.uid), (NfcSendResultStop::OtherKind, tag(3).identity.uid.bytes()));
    let frames = send("3004 3005", NfcSendHow::FramesA);
    let Ok(JobFound::NfcSend(found)) = stage.ask(&frames, 3000) else { panic!("it is over") };
    let lines: Vec<_> = found.answers.lines().map(|line| (line.len(), &line[..8])).collect();
    assert_eq!((found.stop, &lines[..]), (NfcSendResultStop::None, &[(32, "03040701"), (32, "03050701")][..]));
    for wrong in ["", "3", "30 0G", "01 02 03 04 05 06 07 08 09"] {
        assert_eq!(stage.ask(&send(wrong, NfcSendHow::FramesA), 100), Err(ProblemCode::Invalid));
    }
}

#[test]
fn a_program_changes_what_a_saved_card_answers_and_nothing_that_it_does_not_have() {
    let room = Room::new();
    let mut stage = Stage::new(&room, "nfc", None);
    let uid = [4, 1, 2, 3, 4, 5, 6];
    let save = TagSave { path: FOX, kind: "NTAG213", uid: &uid, as_typed: false, is_numbered: false };
    let Ok(JobFound::TagSave(made)) = stage.ask(&Request::TagSave(save), 300) else { panic!("it is saved") };
    let edit = NfcEdit { path: FOX, revision: made.revision, ..NfcEdit::default() };
    assert_eq!(stage.ask(&Request::NfcEdit(edit), 300), Err(ProblemCode::Invalid));
    let wrong = NfcEdit { any_password: NfcEditAnyPassword::Yes, ..edit };
    assert!(!matches!(stage.ask(&Request::NfcEdit(wrong), 300), Ok(JobFound::NfcEdit(_))));
    let right = NfcEdit { answers: &[0x03, 0x44, 0x20], ..edit };
    let Ok(JobFound::NfcEdit(_)) = stage.ask(&Request::NfcEdit(right), 300) else { panic!("it is changed") };
    let identity = room.saved("nfc/Fox.shd").expect("it opens").identity;
    assert_eq!((identity.atqa, identity.sak, identity.uid.bytes()), ([0x03, 0x44], 0x20, &uid[..]));
}

/// A program names no file for it, and the person can still save it.
#[test]
fn a_program_goes_on_with_the_last_card_that_was_read() {
    let room = Room::new();
    room.put(tag(5));
    let mut stage = Stage::new(&room, "nfc", None);
    let read = Request::TagRead(TagRead { technology: TagReadTechnology::Nfc, ..TagRead::default() });
    assert!(matches!(stage.ask(&read, 3000), Ok(JobFound::TagRead(_))));
    let (_, facts, _) = stage.facts("");
    has(&facts, &["technical.sak 00", "technical.memory 180 bytes", "technical.signature No"]);
    // What needs a screen of its own comes in between.
    let scan = Request::NfcScan(NfcScan { seconds: 1 });
    room.device.near.take_away();
    let Ok(JobFound::NfcScan(found)) = stage.ask(&scan, 3000) else { panic!("it is over") };
    assert_eq!((found.end, found.speaks), (NfcScanResultEnd::NoCardThere, ""));
    let contents = Request::TagContents(TagContents { from: 16, ..TagContents::default() });
    let Ok(JobFound::TagContents(part)) = stage.ask(&contents, 300) else { panic!("it is read") };
    assert_eq!((part.total, &part.contents[..4]), (180, &[5, 4, 7, 1][..]));

    let save = |path| Request::TagSave(TagSave { path, ..TagSave::default() });
    assert!(stage.ask(&save("/ext/lfrfid/Fox.rfid"), 300).is_err());
    let Ok(JobFound::TagSave(saved)) = stage.ask(&save(FOX), 300) else { panic!("it is saved") };
    assert_eq!((saved.path, saved.uid), (FOX, tag(5).identity.uid.bytes()));
    assert_eq!(room.saved("nfc/Fox.nfc").map(|card| pages(&card)), Some(pages(&tag(5))));
    assert_eq!(stage.ask(&save("/ext/nfc/Other.nfc"), 300), Err(ProblemCode::NotFound), "it is saved already");
    let Ok(JobFound::TagFacts(facts)) = stage.ask(&Request::TagFacts(TagFacts::default()), 300) else {
        panic!("it is still the last one")
    };
    assert_eq!(facts.path, FOX);

    // A command has the memory for a while, and the card is there again after it.
    room.put(tag(7));
    let read = nfc::Work::read(nfc::As::Best);
    room.typed.set(Some(read));
    let Ok(JobFound::TagContents(part)) = stage.ask(&contents, 3000) else { panic!("it is read") };
    assert_eq!((room.typed.take(), &part.contents[..4]), (None, &[5, 4, 7, 1][..]));
}

/// What a tag with a password does not give is named, as its number and with the reason.
#[test]
fn a_program_hears_which_pages_are_missing() {
    let room = Room::new();
    let tag = figure();
    let first = tag.settings().expect("it has some").first_guarded;
    room.put(tag);
    let mut stage = Stage::new(&room, "nfc", None);
    let read = Request::TagRead(TagRead { technology: TagReadTechnology::Nfc, ..TagRead::default() });
    let Ok(JobFound::TagRead(found)) = stage.ask(&read, 3000) else { panic!("it is read") };
    assert_eq!(found.missing.len(), 8);
    let first = TagReadResultMissing { part: first.into(), why: TagReadResultMissingWhy::NoKey };
    assert_eq!(found.missing.first(), Some(&first));
}

/// Every place of a card with places of its own, from the card itself down to the bytes.
#[test]
fn a_program_goes_through_the_places_of_a_card() {
    let places = |golden, name, parts: &[&str]| {
        let room = Room::new();
        room.device.card.put("nfc/Fox.nfc", &recorded(golden, name));
        let mut stage = Stage::new(&room, "nfc", None);
        let mut told = Vec::new();
        for part in parts {
            let (mut lines, mut from) = (Vec::new(), 0);
            loop {
                let request = Request::TagContents(TagContents { path: FOX, from, part });
                let Ok(JobFound::TagContents(found)) = stage.ask(&request, 300) else { panic!("there is a {part}") };
                lines.extend(found.parts.lines().map(str::to_owned));
                if !found.contents.is_empty() {
                    lines.push(format!("{:02X?}", found.contents));
                }
                if found.next == 0 {
                    break;
                }
                assert!(found.next > from, "it goes on");
                from = found.next;
            }
            told.push(lines);
        }
        told
    };
    let told = places("nfc/files", "Mifare DESFire", &["", "0", "0.1", "0.3", "0.3.1"]);
    assert_eq!(told[0], ["0 app 010203 files=6 key_type=des keys=2", "1 app F48440 files=0 key_type=des keys=1"]);
    assert_eq!(told[1].len(), 6);
    assert_eq!(told[1][0], "0.0 file 1 data 8 bytes ciphered read=anyone write=key0 both=key0 change=key0");
    // It has nothing to read, so all there is of it is its line.
    assert_eq!(told[2], [told[1][1].as_str()]);
    assert!(told[2][0].ends_with(" needs_key"));
    assert_eq!(told[3], ["0.3.0 record 4 bytes", "0.3.1 record 4 bytes"]);
    assert_eq!(told[4], ["[05, 06, 07, 08]"]);
    let told = places("apps/metroflip", "octopus: 0", &["", "0"]);
    assert_eq!(told[0], ["0 system 8008 services=1"]);
    assert_eq!(told[1], ["0.0 area 0000", "0.1 service 0117 value 16 bytes"]);
}

/// The file of a recorded case. Most have only the lines that are not as in the last whole one.
fn recorded(golden: &str, name: &str) -> Vec<u8> {
    let golden = oxiflipper_golden::open(golden);
    let mut whole = Vec::new();
    for case in golden.cases() {
        if case.find("file").is_some() {
            whole = case.quoted("file");
        }
        if case.name() == name {
            let whole = String::from_utf8(whole).expect("it is text");
            let changed = |line: &str| {
                let is_it = |with: &&str| {
                    with.split_once(": ").map(|(key, _)| key) == line.split_once(": ").map(|(key, _)| key)
                };
                case.all("with").find(is_it).unwrap_or(line).to_owned() + "\n"
            };
            return whole.lines().map(changed).collect::<String>().into_bytes();
        }
    }
    panic!("nobody recorded {name}")
}

/// Puts a list where the names are looked for.
fn put_list(room: &Room, list: List, name: &str) {
    let bytes = std::fs::read(format!("{}/../../protocols/cards/lists/{name}", env!("CARGO_MANIFEST_DIR")));
    room.device.card.put(list.path().trim_start_matches("/ext/"), &bytes.expect("it is here"));
}

fn has(facts: &[String], wanted: &[&str]) {
    let is_missing = |fact: &&&str| facts.iter().filter(|line| line == *fact).count() != 1;
    let missing: Vec<_> = wanted.iter().filter(is_missing).collect();
    assert!(missing.is_empty(), "{missing:?} of {facts:#?}");
}

#[test]
fn a_card_for_transport_says_its_money_and_its_trips() {
    let room = Room::new();
    let card = recorded("nfc-cards/cards", "clipper: the first stations of BART");
    room.device.card.put("nfc/Fox.nfc", &card);
    let mut stage = Stage::new(&room, "", Some(FOX));
    stage.wait(3000);
    stage.is_on("nfc.details", "Clipper");
    stage.is_on("nfc.details", "USD 12.34");
    stage.press(Key::Ok);
    stage.choose("Advanced");
    stage.choose("History");
    stage.is_on("nfc.contents", "BART");
    stage.choose("BART");
    stage.is_on("nfc.part", "Colma");
    for screen in ["nfc.contents", "nfc.inside"] {
        stage.press(Key::Back);
        stage.is_on(screen, "");
    }

    let (name, facts, missing) = stage.facts(FOX);
    assert_eq!((name.as_str(), missing.as_str()), ("Clipper", ""));
    let trip = ["use.1.operator BART", "use.1.fare 2.15 USD", "use.1.on Colma", "use.1.off Daly City"];
    has(&facts, &["balance 12.34 USD", "serial 1234567890"]);
    has(&facts, &trip);
    has(&facts, &["use.16.off San Leandro"]);
}

/// The values are those of the other firmware and of Metroflip, which are beside these files.
#[test]
fn what_is_on_each_card_has_its_name() {
    const CARDS: &str = "nfc-cards/cards";
    const TICKETS: &str = "apps/metroflip";
    let cases: [(&str, &str, &str, &[&str]); 14] = [
        (CARDS, "all_in_one: a type A", "All-In-One", &["trips_left 12", "number 2172267083"]),
        (CARDS, "sonicare: a white one", "Philips Sonicare", &["color white", "time_used 12345 s"]),
        (CARDS, "trt: sold once", "TRT", &["balance 5.00 CNY", "sold 2024-05-17T08:45"]),
        (
            CARDS,
            "ventra: one ride by train",
            "Ventra",
            &[
                "state expired",
                "trips_left 0",
                "valid_until 2023-11-14T23:40",
                "latest 2024-02-12",
                "use.1.type train",
                "use.1.place 4F2C",
            ],
        ),
        (CARDS, "itso: a card", "ITSO", &["number 633597012345678901", "valid_until 2025-10-01"]),
        (CARDS, "myki: a card", "myki", &["number 308425123456780"]),
        (
            CARDS,
            "opal: a card",
            "Opal",
            &["balance 23.45 AUD", "last_use 2025-03-05T08:05", "trips_this_week 3", "count 1042", "transport train"],
        ),
        (
            CARDS,
            "mykey: a whole history that starts in the middle",
            "MyKey",
            &["balance 635.35 EUR", "serial 1A2B3C4D", "made 2019-09-25", "count 300", "use.4.balance 585.35 EUR"],
        ),
        (CARDS, "aic: of Sega", "Aime", &["access_code 50135242584145664415", "serial 012345678901"]),
        (
            TICKETS,
            "intertic: a tram in Angers",
            "",
            &["trips_left 7", "valid_until 2025-10-01", "city Angers", "use.1.line 11407", "use.1.at 2023-12-23T17:37"],
        ),
        (
            TICKETS,
            "octopus: 1234",
            "Octopus",
            &["balance_if_before_october_2017 88.40 HKD", "balance_if_since_october_2017 73.40 HKD"],
        ),
        (TICKETS, "nol: a card", "nol", &["number 1234567890"]),
        (TICKETS, "tmobilitat: a card", "T-mobilitat", &["number 287454020"]),
        (CARDS, "all_in_one: a type that nobody knows", "All-In-One", &["number 2172267083"]),
    ];
    for (golden, case, wanted, facts) in cases {
        let room = Room::new();
        room.device.card.put("nfc/Fox.nfc", &recorded(golden, case));
        let mut stage = Stage::new(&room, "nfc", None);
        let (name, found, missing) = stage.facts(FOX);
        assert!(wanted.is_empty() || name == wanted, "{case}: {name}");
        assert_eq!(missing, "", "{case}");
        has(&found, facts);
    }

    // The first trip that Metroflip recorded, in a card that has the history of Japan where the other one has its money.
    let room = Room::new();
    put_list(&room, List::Japan, "suica.csv");
    let card = String::from_utf8(recorded(TICKETS, "octopus: 0")).expect("it is text");
    let trip = "16 01 00 00 31 53 01 07 01 37 1B 00 00 00 0F 00";
    let card = card.replace("0117", "090F").replace("00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00", trip);
    room.device.card.put("nfc/Fox.nfc", card.replace("8008", "0003").as_bytes());
    let (_, facts, missing) = Stage::new(&room, "nfc", None).facts(FOX);
    assert_eq!(missing, "");
    has(&facts, &["balance 27 JPY", "use.1.at 2024-10-19", "use.1.type train"]);
    has(&facts, &["use.1.on Shinagawa, East Tokaido", "use.1.off Numazu, Central Tokaido"]);
}

/// The first payment is one of 123.45 in Brazil, as the card says it.
#[test]
fn a_bank_card_names_its_money_and_says_what_was_paid() {
    let file = String::from_utf8(recorded("nfc/files", "EMV")).expect("it is text");
    let file = file.replace("Country code: 00 76", "Country code: 76 00").replace("code: 09 86", "code: 86 09");
    let paid = "Transaction 1: 01 03 00 00 00 01 23 45 09 86 00 76 26 12 24 18 30 59\n";
    let room = Room::new();
    room.device.card.put("nfc/Fox.nfc", format!("{file}{paid}").as_bytes());
    let (_, facts, missing) = Stage::new(&room, "nfc", None).facts(FOX);
    has(&facts, &["country 76", "currency 986", "use.1.amount 123.45", "use.1.at 2026-12-24T18:30"]);
    let lists = [List::Countries, List::Currencies];
    assert_eq!(missing.lines().collect::<Vec<_>>(), lists.map(List::path));

    for (list, name) in lists.into_iter().zip(["country_code.nfc", "currency_code.nfc"]) {
        put_list(&room, list, name);
    }
    let (_, facts, missing) = Stage::new(&room, "nfc", None).facts(FOX);
    assert_eq!(missing, "");
    has(&facts, &["country BRA", "currency BRL", "use.1.currency BRL", "use.1.country BRA"]);

    room.device.card.put("nfc/Fox.nfc", file.as_bytes());
    let (_, facts, _) = Stage::new(&room, "nfc", None).facts(FOX);
    has(&facts, &["history empty"]);
}

#[test]
fn each_record_and_each_block_is_looked_at_by_itself() {
    let inside = |golden, name| {
        let room = Box::leak(Box::new(Room::new()));
        room.device.card.put("nfc/Fox.nfc", &recorded(golden, name));
        let mut stage = Stage::new(room, "", Some(FOX));
        stage.wait(3000);
        stage.press(Key::Down);
        stage.press(Key::Ok);
        stage.choose("Advanced");
        stage.choose("Contents");
        stage
    };
    let mut stage = inside("nfc/files", "Mifare DESFire");
    for row in ["010203", "File 4"] {
        stage.choose(row);
    }
    stage.is_on("nfc.part", "2 of ");
    stage.press(Key::Ok);
    stage.wait(100);
    stage.is_on("nfc.contents", "01 02 03 04");
    stage.choose("Record 2");
    stage.is_on("nfc.data", "05 06 07 08");

    let mut stage = inside("nfc/captures", "Felica");
    stage.is_on("nfc.contents", "All of it");
    stage.choose("S_PAD1");
    stage.is_on("nfc.part", "11 22 33");
    stage.is_on("nfc.part", "Flags");
}

/// A card of Paris, which tells its records to whoever asks for them.
struct Calypso {
    memory: calypso::Memory,
    file: Option<calypso::File>,
}

impl Application for Calypso {
    fn chosen(&mut self) {
        self.file = None;
    }

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Answer {
        match *command {
            [0x94, 0xA4, 0x00, 0x00, 0x02, high, low, 0x00] => {
                let id = u16::from_be_bytes([high, low]);
                self.file = calypso::File::ALL.into_iter().find(|file| file.id() == id);
                answer.extend(&[0x90, 0x00]);
            }
            [0x94, 0xB2, record, 0x04, 0x1D] => {
                let place = self.file.map(|file| calypso::Place { file, record });
                match place.and_then(|place| self.memory.get(place)) {
                    Some(record) => {
                        answer.extend(&record[..]);
                        answer.extend(&[0x90, 0x00]);
                    }
                    None => answer.extend(&[0x6A, 0x83]),
                }
            }
            _ => answer.extend(&[0x6D, 0x00]),
        }
        Answer::Done
    }

    fn resume(&mut self, _: &mut Message) -> Answer {
        Answer::Silence
    }
}

/// Reads what is on the back and gives it a name. The path of its file comes back.
fn read_and_save(stage: &mut Stage<'_>, known: &str) -> String {
    stage.wait(5000);
    stage.is_on("nfc.found", known);
    // Nothing of it is asked again.
    stage.room.device.near.take_away();
    stage.choose("Save");
    stage.press(Key::Ok);
    stage.wait(3000);
    let [name] = &stage.room.device.card.names("nfc")[..] else { panic!("one card was saved") };
    format!("/ext/nfc/{name}")
}

#[test]
fn a_card_of_paris_is_asked_while_it_is_there_and_its_stations_come_from_the_list() {
    let mut loading = calypso::Loading::default();
    parts::<oxiflipper_files::Error>(&recorded("apps/metroflip-calypso", "navigo: a card in the air"), |part| {
        loading.read(&part).map(drop)
    })
    .expect("it opens");
    let memory = loading.finish().expect("it is a card");
    let identity = b::Identity { uid: [1, 2, 3, 4], application: [0; 4], protocol: [0, 0x71, 0x71] };
    let room = Room::new();
    let card = Answering::new(Ats::default(), Calypso { memory, file: None });
    room.device.near.put(Technology::B, b::Chip::new(identity, card));
    let mut stage = Stage::new(&room, "nfc.read", None);
    let path = read_and_save(&mut stage, "Navigo");

    let (name, facts, missing) = stage.facts(&path);
    assert_eq!((name.as_str(), missing.as_str()), ("Navigo", List::Paris.path()));
    has(&facts, &["valid_until 2027-02-13", "ticket.1.ticket Navigo Mois", "ticket.2.trips_left 7"]);
    let stations =
        |facts: &[String]| facts.iter().filter(|fact| fact.contains(".station ")).cloned().collect::<Vec<_>>();
    let numbers = stations(&facts);
    assert!(numbers.len() >= 3 && !numbers.iter().any(|station| station.contains("Odeon")), "{numbers:?}");

    // The person hears once which one it is.
    let mut stage = Stage::new(&room, "", Some(&path));
    stage.wait(3000);
    stage.is_on("nfc.details", "13/02/2027");
    stage.press(Key::Ok);
    stage.choose("Advanced");
    stage.choose("History");
    stage.choose("Metro");
    let told = [0, 5, 10].map(|first| stage.device.shell.look(first).lend(|screen| format!("{:?}", screen.content)));
    let told = told.concat();
    assert_eq!(told.matches("navigo.csv").count(), 1, "{told}");

    put_list(&room, List::Paris, "navigo.csv");
    let (_, facts, missing) = stage.facts(&path);
    assert_eq!(missing, "");
    has(&facts, &["use.1.station Odeon", "use.1.sector Cite"]);
}

/// A card of South Korea, which only tells its balance.
struct TMoney;

impl Application for TMoney {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Answer {
        answer.extend(match command {
            [0x00, 0xA4, 0x04, 0x00, 0x07, 0xD4, 0x10, ..] => &[0x90, 0x00][..],
            [0x90, 0x4C, ..] => &[0x00, 0x00, 0x30, 0x39, 0x90, 0x00],
            _ => &[0x6A, 0x82],
        });
        Answer::Done
    }

    fn resume(&mut self, _: &mut Message) -> Answer {
        Answer::Silence
    }
}

#[test]
fn a_card_that_only_says_its_balance_keeps_it_in_its_file() {
    let room = Room::new();
    let identity = a::Identity { uid: a::Uid::Four([8, 1, 2, 3]), atqa: [0x00, 0x04], sak: 0x20 };
    let ats = Ats::new(&[0x07, 0x75, 0x77, 0x81, 0x02, 0x04, 0x09]).expect("it is whole");
    room.device.near.put(Technology::A, a::Chip::new(identity, Answering::new(ats, TMoney)));
    let mut stage = Stage::new(&room, "nfc.read", None);
    let path = read_and_save(&mut stage, "KRW 12,345");
    let (name, facts, _) = stage.facts(&path);
    assert_eq!((name.as_str(), facts[0].as_str()), ("T-money", "balance 12345 KRW"));
}

/// The number and the signature are those of a real tag, which Proxmark3 publishes with the key of NXP.
#[test]
fn a_tag_says_who_made_it_and_whether_nxp_signed_its_number() {
    let sample = include_str!("../../../protocols/ultralight/samples/Rickroll.nfc");
    let signed = "8B 76 05 2E E4 2F 55 67 BE B5 32 38 B3 E3 F9 95 07 07 C0 DC C9 56 B5 C5 EF CF DB 70 9B 2D 82 B3";
    let with = |uid: &str, signature: &str| {
        let room = Room::new();
        let card = sample.replace("04 4F 58 49 46 4C 80", uid).replace(&["00"; 32].join(" "), signature);
        room.device.card.put("nfc/Fox.nfc", card.as_bytes());
        room
    };
    let signature = |room: &Room| {
        let (_, facts, _) = Stage::new(room, "nfc", None).facts(FOX);
        has(&facts, &["link https://youtu.be/dQw4w9WgXcQ"]);
        facts.into_iter().find_map(|fact| fact.strip_prefix("signature ").map(str::to_owned))
    };
    assert_eq!(signature(&with("04 4F 58 49 46 4C 80", &["00"; 32].join(" "))), None);
    assert_eq!(signature(&with("04 E1 0C DA 99 3C 80", signed)).as_deref(), Some("nxp"));
    assert_eq!(signature(&with("04 E1 0C DA 99 3C 81", signed)).as_deref(), Some("does_not_match"));

    let room = with("1E 4F 58 49 46 4C 80", signed);
    // A file that says that it is something else is as good as none.
    room.device.card.put("nfc/assets/vendors.nfc", b"Filetype: Something else\nVersion: 1\n30: Somebody\n");
    let mut stage = Stage::new(&room, "", Some(FOX));
    stage.wait(3000);
    stage.press(Key::Down);
    let told =
        [0, 5].map(|first| stage.device.shell.look(first).lend(|screen| format!("{:?}", screen.content))).concat();
    assert!(told.contains("vendors.nfc") && !told.contains("Somebody"), "{told}");
    put_list(&room, List::Makers, "vendors.nfc");
    let mut stage = Stage::new(&room, "", Some(FOX));
    stage.wait(3000);
    stage.press(Key::Down);
    stage.is_on("nfc.details", "Magellan Techno");
}

/// A tag of type 4 with a message this long, for as long as the test lives.
fn type_4(length: usize) -> a::Chip<Answering<oxiflipper_type4::Emulated<'static, 'static>>> {
    let tag = Box::leak(Box::new(Tag::new(vec![0; 4000].leak())));
    tag.renew([1, 2, 3, 4, 5, 6]);
    tag.write_message(|bytes| {
        bytes[..length].fill(0);
        length
    });
    a::Chip::new(tag.identity, Answering::new(tag.ats.clone(), oxiflipper_type4::Emulated::new(tag)))
}

#[test]
fn a_card_that_is_larger_than_its_room_says_so_and_so_does_its_file() {
    let room = Room::new();
    room.device.near.put(Technology::A, type_4(3000));
    let mut stage = Stage::new(&room, "nfc.read", None);
    let path = read_and_save(&mut stage, "Type 4");
    let file = room.device.card.file(path.trim_start_matches("/ext/")).expect("it is there");
    let file = String::from_utf8(file).expect("a file is text");
    assert!(file.contains("had no room for the rest") && file.contains("message size: 3000"), "{file}");
    has(&stage.facts(&path).1, &["rest no_room"]);

    let mut stage = Stage::new(&room, "", Some(&path));
    stage.wait(3000);
    stage.press(Key::Down);
    stage.is_on("nfc.details", "No room for it");
    stage.press(Key::Ok);
    stage.choose("Copy");
    stage.is_on("nfc.copy.ready", "No room for all of it");
    stage.press(Key::Ok);
    stage.is_on("nfc.copy.ready", "No room for all of it");
}

/// A DESFire with nothing on it, which counts what it is told to make.
struct Empty {
    made: &'static Cell<u32>,
    /// It says what it is in three parts.
    parts: u8,
}

impl Application for Empty {
    fn chosen(&mut self) {}

    fn command(&mut self, command: &[u8], answer: &mut Message) -> Answer {
        self.parts = if command.starts_with(&[0x90, 0xAF]) { self.parts + 1 } else { 0 };
        answer.extend(match command {
            [0x90, 0xAF, ..] if self.parts == 2 => &[4, 9, 8, 7, 6, 5, 0x80, 1, 2, 3, 4, 5, 0x20, 0x20, 0x91, 0x00][..],
            [0x90, 0x60 | 0xAF, ..] => &[0x04, 0x01, 0x01, 0x01, 0x00, 0x18, 0x05, 0x91, 0xAF],
            [0x90, 0x5A, ..] => &[0x91, 0x00],
            [0x90, 0xCA | 0xCD, ..] => {
                self.made.set(self.made.get() + 1);
                &[0x91, 0x00]
            }
            _ => &[0x6A, 0x82],
        });
        Answer::Done
    }

    fn resume(&mut self, _: &mut Message) -> Answer {
        Answer::Silence
    }
}

#[test]
fn an_empty_desfire_is_prepared_only_after_a_yes() {
    let room = Room::new();
    room.device.near.put(Technology::A, type_4(20));
    let mut stage = Stage::new(&room, "nfc.read", None);
    stage.wait(3000);
    stage.is_on("nfc.found", "Type 4");

    let made: &'static Cell<u32> = Box::leak(Box::default());
    let identity = a::Identity { uid: a::Uid::Seven([4, 9, 8, 7, 6, 5, 0x80]), atqa: [0x03, 0x44], sak: 0x20 };
    let ats = Ats::new(&[0x06, 0x75, 0x77, 0x81, 0x02, 0x80]).expect("it is whole");
    room.device.near.put(Technology::A, a::Chip::new(identity, Answering::new(ats, Empty { made, parts: 0 })));
    stage.choose("More");
    stage.choose("Copy");
    for answer in ["No", "Prepare"] {
        stage.wait(1000);
        stage.is_on("nfc.copy.ready", "");
        stage.press(Key::Ok);
        stage.wait(5000);
        stage.is_on("nfc.copy.over", "It has no place for it");
        stage.press(Key::Ok);
        stage.is_on("nfc.copy.prepare", "DESFire");
        assert_eq!(made.get(), 0);
        stage.wait(1000);
        stage.choose(answer);
    }
    stage.wait(5000);
    assert!(made.get() > 0);
}
