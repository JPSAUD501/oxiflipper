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
use oxiflipper_ports::{self as ports, Desk, Files, Near as _, Slot, serve};
use oxiflipper_pretend::{self as pretend, Tasks};
use oxiflipper_protocol::oxi::{ProblemCode, ScreenContent};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, OPEN, Order, Permit, Rooms, Told, Work as _};
use oxiflipper_ultralight::{Card, Emulated, Loading, Model, Reading, Writing, password};

mod device;

use device::Device;

const FOX: &str = "/ext/nfc/Fox.nfc";

/// The yes of the shell, for the ports.
struct Yes(#[allow(dead_code, reason = "it is only there so that nobody makes one without a yes")] Permit);

impl ports::Permit for Yes {}

/// What lives in a `static` of the firmware.
struct Room {
    device: pretend::Device,
    jobs: Runner<Order<Work>, nfc::Found, 2>,
    desks: [Desk; 2],
    /// Of the last job that came to its end.
    result: Cell<Option<Result<(), ProblemCode>>>,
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
        let (stop, tell, permit) = (running.stop(), running.tell(), permit.map(Yes));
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

/// Ten milliseconds of the device: the shell says what it wants, and hears what came of it.
fn turn(room: &Room, tasks: &mut Tasks<'_>, device: &mut Device, jobs: &mut u32) {
    if let Some(number) = room.jobs.front().filter(|number| !device.shell.wants(*number)) {
        room.jobs.stop(number, Why::Person);
    }
    if room.jobs.front().is_none() {
        let begin = |_: &Work| {
            *jobs += 1;
            Some(*jobs)
        };
        if let Some(order) = device.shell.order(begin) {
            let (number, effect) = (order.number, order.work.effect());
            room.jobs.start(Job { number, effect, needs: Needs::NOTHING, work: order }).expect("nothing else runs");
        }
    }
    for _ in 0..10 {
        tasks.run_for(&room.device.clock, 1);
        while let Poll::Ready((number, news)) = room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            let told = match news {
                News::Fact(found) => Told::Found(Found::Nfc(found)),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(end) => Told::Over(match (end.why, room.result.take()) {
                    (None, Some(Ok(()))) => Ending::Done,
                    (None, Some(Err(code))) => Ending::Failed(code),
                    (None, None) => panic!("it was dropped where it was"),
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
