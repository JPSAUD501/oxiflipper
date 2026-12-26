// SPDX-License-Identifier: GPL-3.0-only

//! A card from the first key to its file, to a reader and to another tag. The air, the SD card and the clock are pretend
//! ones, and all else is what runs on the device.

use std::cell::Cell;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_nfc::{self as nfc, Ports};
use oxiflipper_catalog::{Found, Held, System, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_files::parts;
use oxiflipper_nfc::file::{HeadReader, Load as _};
use oxiflipper_nfc::{Technology, a};
use oxiflipper_ports::{Desk, Files, Near as _, Slot, serve};
use oxiflipper_pretend::{self as pretend, Tasks};
use oxiflipper_protocol::oxi::{
    JobFound, NfcUndo, ProblemCode, Request, ScreenContent, TagContents, TagCopy, TagCopyPart, TagCopyResultEnd,
    TagEdit, TagFacts, TagRead, TagReadTechnology, TagSave, TagUse,
};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, OPEN, Order, Rooms, SdCard, Told, Work as _};
use oxiflipper_ultralight::{Card, Emulated, Loading, Model, Reading, Writing, password};

mod device;

use device::Device;

const FOX: &str = "/ext/nfc/Fox.nfc";

/// What lives in a `static` of the firmware.
struct Room {
    device: pretend::Device,
    jobs: Runner<Order<Work>, nfc::Found, 2>,
    desks: [Desk; 2],
    /// Of the last job that came to its end.
    result: Cell<Option<Ending>>,
}

impl Room {
    fn new() -> Self {
        let device = pretend::Device::new();
        Self { device, jobs: Runner::new(), desks: [Desk::new(), Desk::new()], result: Cell::new(None) }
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
    let mut rooms = Rooms::<Held, OPEN>::default();
    loop {
        let (running, Order { work, permit, place, .. }) = room.jobs.next().await;
        let Work::Nfc(work) = work else { panic!("nothing else has any work") };
        let (stop, tell, permit) = (running.stop(), running.tell(), permit);
        let pretend::Device { clock, random, near, .. } = &room.device;
        let mut near = near.clone();
        let ports = Ports { files: Files::new(&room.desks[0]), near: &mut near, clock, random };
        let held = rooms.of(place).nfc();
        let ended = running.run(clock, || nfc::work(&work, permit.as_ref(), ports, held, stop, &tell)).await;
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
        let mut tasks = Tasks::new();
        tasks.add(async {
            let mut storage = Storage::new(room.device.card.clone());
            serve(&mut storage, &[&room.desks[0], &room.desks[1]], &room.device.clock).await
        });
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("there is a card") });
        tasks.add(works(room));
        tasks.settle();
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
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
        panic!("{} has no row {words}", self.device.screen());
    }

    /// A paired program asks for it, and waits.
    fn ask(&mut self, request: &Request<'_>, milliseconds: u32) -> Result<JobFound<'_>, ProblemCode> {
        self.jobs += 1;
        let order = self.device.shell.ask(self.jobs, request, None)?;
        // What the screen before it wanted ends first.
        if let Some(number) = self.room.jobs.front() {
            self.room.jobs.stop(number, Why::Person);
            self.tasks.settle();
        }
        begin(self.room, order);
        self.wait(milliseconds);
        Ok(self.device.shell.found())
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

fn begin(room: &Room, order: Order<Work>) {
    let (number, effect) = (order.number, order.work.effect());
    room.jobs.start(Job { number, effect, needs: Needs::NOTHING, work: order }).expect("nothing else runs");
}

/// Ten milliseconds of the device: the shell says what it wants, and hears what came of it.
fn turn(room: &Room, tasks: &mut Tasks<'_>, device: &mut Device, jobs: &mut u32) {
    if let Some(number) = room.jobs.front().filter(|number| !device.shell.wants(*number)) {
        room.jobs.stop(number, Why::Person);
    }
    if room.jobs.front().is_none() {
        let number = |_: &Work| {
            *jobs += 1;
            Some(*jobs)
        };
        if let Some(order) = device.shell.order(number) {
            begin(room, order);
        }
    }
    for _ in 0..10 {
        tasks.run_for(&room.device.clock, 1);
        while let Poll::Ready((number, news)) = room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            let told = match news {
                News::Fact(found) => Told::Found(Found::Nfc(found)),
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
    stage.is_on("nfc.use", "");
    assert!(room.device.near.is_acting());
    room.device.near.visit(a::Reader::new(Writing::new(Box::leak(Box::new(tag(9))), None)));
    stage.wait(3000);
    // It is on for the next reader too, also while the person looks at what this one said.
    stage.is_on("nfc.use", "");
    for screen in ["nfc.use.log", "nfc.use"] {
        stage.press(Key::Ok);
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
    stage.choose("Inside");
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
    assert!(!room.device.card.names("").contains(&"nfc".to_owned()), "nothing was saved yet");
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

#[test]
fn the_password_of_a_figure_opens_its_tag() {
    let mut figure = tag(3);
    let uid = figure.identity.uid.bytes().try_into().expect("they have seven");
    let settings = figure.model().settings().expect("it has some");
    figure.set(settings, [0, 0, 0, 4]);
    figure.set(settings + 1, [0x80, 5, 0, 0]);
    figure.set(settings + 2, password::amiibo(&uid));
    figure.set(settings + 3, [0x80, 0x80, 0, 0]);
    let room = Room::new();
    room.put(figure);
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
    let contents = Request::TagContents(TagContents { path: FOX, from: 16 });
    let Ok(JobFound::TagContents(part)) = stage.ask(&contents, 300) else { panic!("it is read") };
    assert_eq!((part.from, part.total, &part.contents[..6]), (16, 180, &[1, 3, 7, 8, 9, 3][..]));
    // Somebody else changed it since, and nobody may write over its number.
    for wrong in [edit(first, 18, &[1]), edit(second, 0, &[1])] {
        assert!(!matches!(stage.ask(&wrong, 300), Ok(JobFound::TagEdit(_))));
        let Ok(JobFound::TagFacts(facts)) = stage.ask(&Request::TagFacts(TagFacts { path: FOX }), 300) else {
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

    let read = Request::TagRead(TagRead { technology: TagReadTechnology::Nfc });
    let Ok(JobFound::TagRead(found)) = stage.ask(&read, 3000) else { panic!("it is read") };
    assert_eq!((found.kind, found.read, found.total, found.id.len()), ("NTAG213", 45, 45, 14));

    let undo = |revision| Request::NfcUndo(NfcUndo { path: FOX, revision });
    let Ok(JobFound::NfcUndo(facts)) = stage.ask(&undo(second), 300) else { panic!("it is as it was") };
    assert_eq!(facts.revision, first);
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
