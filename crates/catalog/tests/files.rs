// SPDX-License-Identifier: GPL-3.0-only

//! The area of files from the key to the blocks of the card, with keys and with a program. The card is a pretend one with
//! a real file system on it, and who does each work is what runs on the device.

use std::{
    cell::{Cell, RefCell},
    convert::Infallible,
    future::Future as _,
    mem::replace,
    pin::pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use oxiflipper_app::{Job, Needs, News, Runner};
use oxiflipper_archive::WINDOW;
use oxiflipper_area_files::{self as area, Found as Fact, Worker};
use oxiflipper_area_scripts::{Found as OfScript, Uses, Work as InScripts};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Line, Text, Turn};
use oxiflipper_ports::{Desk, ImageSlot, Slot, mods::Mods, serve};
use oxiflipper_pretend::{self as pretend, Card, Clock, Device as Hardware, Small, Tasks, run};
use oxiflipper_protocol::oxi::{
    Effect, FileCopy, FileDelete, FileMove, JobFound, OnTaken, ProblemCode, Request, ScreenContent, ScreenRow,
};
use oxiflipper_storage::{BLOCK, Block, Blocks, Fault, Storage};
use oxiflipper_ui::{App as _, Arrow, Ending, Language, Order, Permit, SdCard, Target, Told, Waited};

use crate::device;

use device::{Device, Held, System};

/// How long a part is on its way.
const LOADS_MS: u32 = 150;

struct Port {
    device: Device,
    memory: Small,
    world: World,
}

struct World {
    hardware: Hardware,
    mods: pretend::Mods,
    jobs: u32,
    /// What did not end yet: it waits for a card.
    going: Option<Order<Work>>,
    /// The scripts that began.
    scripts: Vec<String>,
}

/// The one storage engine of the device, for the card and for a disk image in it.
struct Desks {
    card: Desk,
    of_image: Desk,
    images: ImageSlot<'static>,
}

impl Desks {
    fn new() -> Self {
        Self { card: Desk::new(), of_image: Desk::new(), images: ImageSlot::new() }
    }

    async fn serve_card(&self, card: &Card, clock: &Clock) -> Infallible {
        let storage = RefCell::new(Storage::new(card.clone()));
        serve(async || storage.borrow_mut(), &[&self.card, &self.of_image], Box::leak(Box::default()), clock).await
    }

    async fn serve_image(&self, clock: &Clock) -> Infallible {
        let storage = RefCell::new(Storage::new(self.images.blocks(&self.of_image)));
        serve(async || storage.borrow_mut(), &[self.images.desk()], Box::leak(Box::default()), clock).await
    }
}

/// Each part does its own works, and refuses any other.
async fn does(
    part: u8,
    worker: &Worker<'_>,
    work: &area::Work,
    held: &mut area::Held,
    permit: Option<&Permit>,
) -> Ending {
    match part {
        0 => worker.look(work, held).await,
        1 => worker.run_errand(work, held, permit).await,
        2 => worker.run_job(work, permit).await,
        _ => worker.run_unpacking(work, permit, &mut Box::new([0; WINDOW])).await,
    }
}

impl World {
    fn run(&mut self, device: &mut Device) {
        loop {
            if let Some(going) = self.going.take_if(|going| !device.shell.wants(going.number)) {
                device.shell.tell(going.number, Told::Over(Ending::Stopped));
            }
            let order = self.going.take().or_else(|| {
                device.next(|_| {
                    self.jobs += 1;
                    Some(self.jobs)
                })
            });
            let Some(order) = order else { return };
            let mut held = device.shell.lend(order.place).expect("nobody else has it");
            let (told, ending) = self.work(device.part, &order, &mut held);
            device.shell.give_back(order.place, held);
            for told in told {
                device.shell.tell(order.number, told);
            }
            match ending {
                Some(ending) => _ = device.shell.tell(order.number, Told::Over(ending)),
                None => return self.going = Some(order),
            }
        }
    }

    /// The same, and brings the code that is waited for.
    fn run_all(&mut self, device: &mut Device, memory: &Small) {
        if let Some(how) = memory.news(device.now) {
            device.shell.arrived(how);
        }
        self.run(device);
    }

    /// Does it until it ends, or until only something from outside can help.
    fn work(&mut self, part: u8, order: &Order<Work>, held: &mut Held) -> (Vec<Told<Found>>, Option<Ending>) {
        let (work, held) = match (&order.work, held) {
            (Work::Files(work), Held::Files(held)) => (work, held),
            (Work::Mods(work), _) => {
                let mut told = Vec::new();
                let tell = &mut |one: Told<_>| {
                    if let Told::Found(found) = one {
                        told.push(Told::Found(Found::Mods(found)));
                    }
                };
                let mut mods = Mods::new(&self.mods);
                let ended = pin!(work.run(&mut mods, None, tell)).poll(&mut Context::from_waker(Waker::noop()));
                let Poll::Ready(ending) = ended else { panic!("the pretend one answers at once") };
                return (told, Some(ending));
            }
            (Work::Scripts(work), _) => {
                let text = "print(1);";
                let read = [
                    OfScript::Script(Uses::default()),
                    OfScript::Text(Text::of(text)),
                    OfScript::TextEnds { from: 0, whole: text.len() as u32 },
                ];
                let told = match work {
                    InScripts::Read { .. } => read.map(|found| Told::Found(Found::Scripts(found))).into(),
                    InScripts::Run(run) => {
                        self.scripts.push(run.path.as_str().to_owned());
                        Vec::new()
                    }
                    _ => panic!("nothing asks for more of it"),
                };
                return (told, Some(Ending::Done));
            }
            _ => panic!("nothing else has any work"),
        };
        let Hardware { card, clock, .. } = &self.hardware;
        let (desks, runner) = (Desks::new(), Runner::<(), Fact, 4>::new());
        let (told, ending) = (RefCell::new(Vec::new()), Cell::new(None));
        let job = Job { number: order.number, effect: Effect::Reads, needs: Needs::NOTHING, work: () };
        runner.start(job).expect("nothing else goes on");
        {
            let mut tasks = Tasks::new();
            tasks.add(desks.serve_card(card, clock));
            tasks.add(desks.serve_image(clock));
            tasks.add(async {
                // Without a card the work says so itself.
                let _ = Slot::new(&desks.card).mount().await;
                let (running, ()) = runner.next().await;
                let tell = running.tell();
                let Desks { card, images, .. } = &desks;
                let worker = Worker { card, images: Some(images), clock, stop: running.stop(), tell: &tell };
                ending.set(running.run(clock, || does(part, &worker, work, held, order.permit.as_ref())).await);
            });
            tasks.add(async {
                loop {
                    let news = match runner.news().await.1 {
                        News::Fact(found) => Told::Found(Found::Files(found)),
                        News::Progress(at) => Told::Progress { done: at.done, total: at.total },
                        News::Ended(_) => break,
                    };
                    told.borrow_mut().push(news);
                }
            });
            tasks.settle();
        }
        (told.into_inner(), ending.take())
    }
}

impl Port {
    fn new(files: &[(&str, &[u8])]) -> Self {
        let hardware = Hardware::new();
        files.iter().for_each(|(path, bytes)| hardware.card.put(path, bytes));
        let mods = pretend::Mods::many(hardware.card.clone());
        let world = World { hardware, mods, jobs: 0, going: None, scripts: Vec::new() };
        let memory = Small::default();
        memory.most_codes(1);
        memory.takes(LOADS_MS);
        let system = System::new(memory.clone());
        let device = Device::new(system, Turn::Landscape, Language::English);
        let mut port = Self { device, memory, world };
        port.device.shell.favorites.fill(std::iter::empty());
        assert_eq!(port.device.shell.open("files", None), Err(ProblemCode::Busy));
        port.wait(LOADS_MS);
        port.device.shell.open("files", None).expect("it is there");
        port.wait(500);
        port
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run_all(device, &self.memory));
    }

    fn press(&mut self, key: Key) {
        // Somebody writes the favorites down at once.
        while self.device.shell.favorites.next().is_some() {
            self.device.shell.favorites.is_done();
        }
        self.device.press_for(key, 50, &mut |device| self.world.run_all(device, &self.memory));
        // What changes something waits until there was time to read it.
        self.wait(500);
    }

    /// A program asks again when the code was not there.
    fn order(&mut self, number: u32, request: &Request<'_>) -> Result<Order<Work>, ProblemCode> {
        let asked = self.device.ask(number, request, None);
        if asked.as_ref().err() != Some(&ProblemCode::Busy) {
            return asked;
        }
        self.wait(LOADS_MS);
        assert_eq!(self.device.shell.waited(), Some(Waited::There));
        self.device.ask(number, request, None)
    }

    fn hold(&mut self, key: Key) {
        self.device.press_for(key, 1000, &mut |device| self.world.run(device));
        self.wait(500);
    }

    fn screen(&mut self) -> String {
        self.device.screen()
    }

    /// The words of the row that is selected.
    fn selected(&mut self) -> String {
        let mut first = 0;
        loop {
            let row = self.device.shell.look(first).lend(|screen| {
                let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
                assert!((first as u32) < rows.count, "a row of {} is selected", screen.name);
                rows.rows.iter().find(|row| row.is_selected).map(|row| row.text.map_or("", |text| text.text).to_owned())
            });
            if let Some(row) = row {
                return row;
            }
            first += 5;
        }
    }

    /// Goes down to this row, and presses OK there.
    fn choose(&mut self, words: &str) {
        self.go_to(words);
        self.press(Key::Ok);
    }

    fn go_to(&mut self, words: &str) {
        let first = self.selected();
        let mut row = first.clone();
        while row != words {
            self.press(Key::Down);
            row = self.selected();
            assert_ne!(row, first, "there is no {words}");
        }
    }

    /// Goes from the first letter of the keyboard to the last of the commands beside it, and presses OK there.
    fn save(&mut self) {
        [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok].into_iter().for_each(|key| self.press(key));
    }

    /// A program asks for it, and it is done.
    fn ask(&mut self, request: &Request<'_>) -> Result<(), ProblemCode> {
        self.device.shell.acts_for("Claude");
        let order = self.order(self.world.jobs + 1, request)?;
        self.world.jobs += 1;
        self.world.going = Some(order);
        self.world.run(&mut self.device);
        Ok(())
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let mut names = self.world.hardware.card.names(folder);
        names.sort();
        names
    }
}

#[test]
fn a_folder_with_more_than_there_is_room_for_is_whole_and_in_order() {
    let names: Vec<_> = (1..=300).rev().map(|number| format!("subghz/Gate {number}.sub")).collect();
    let mut port = Port::new(&names.iter().map(|name| (name.as_str(), &b""[..])).collect::<Vec<_>>());
    port.choose("subghz");
    for number in 1..=300 {
        assert_eq!(port.selected(), format!("Gate {number}.sub"));
        port.press(Key::Down);
    }
    assert_eq!(port.selected(), "More");
    // Its end is far from what is at hand after the first row.
    port.press(Key::Down);
    assert_eq!(port.selected(), "Gate 1.sub");
    port.press(Key::Up);
    port.press(Key::Up);
    assert_eq!(port.selected(), "Gate 300.sub");
}

/// What is not here yet comes once the program went there, and nothing is opened by that.
#[test]
fn a_program_reads_a_long_folder_whole() {
    let files: Vec<_> = (1..=300).map(|number| format!("subghz/Gate {number}.sub")).collect();
    let mut port = Port::new(&files.iter().map(|name| (name.as_str(), &b""[..])).collect::<Vec<_>>());
    port.choose("subghz");
    let (mut names, mut count) = (Vec::new(), usize::MAX);
    while names.len() < count {
        let coming = port.device.shell.look(names.len()).lend(|screen| {
            let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
            count = rows.count as usize;
            let here = rows.rows.iter().take_while(|row| !row.is_coming);
            names.extend(here.filter_map(|row| row.text).map(|text| text.text.to_owned()));
            rows.rows.iter().find(|row| row.is_coming).map(|row| row.node)
        });
        if let Some(node) = coming {
            port.device.shell.choose(0, node).expect("it goes there");
            port.wait(500);
            let is_here = port.device.shell.look(names.len()).lend(
                |screen| matches!(screen.content, ScreenContent::Rows(rows) if rows.rows.iter().any(|row| !row.is_coming)),
            );
            assert!(is_here, "nothing came after {:?}", names.last());
        }
    }
    let all: Vec<_> = (1..=300).map(|number| format!("Gate {number}.sub")).chain(["More".to_owned()]).collect();
    assert_eq!((names, port.screen().as_str()), (all, "files.list"));
}

#[test]
fn what_goes_to_the_trash_comes_back() {
    let mut port =
        Port::new(&[("lfrfid/Casa.rfid", b"card"), ("lfrfid/Casa.shd", b"shadow"), ("lfrfid/Work.rfid", b"other")]);
    port.choose("lfrfid");
    port.choose("Casa.rfid");
    port.choose("Delete");
    assert_eq!(port.screen(), "files.delete");
    port.choose("To trash");
    assert_eq!((port.screen().as_str(), port.names("lfrfid")), ("files.deleted", vec!["Work.rfid".to_owned()]));
    port.wait(1500);
    // On what took its place.
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "Work.rfid"));

    port.press(Key::Back);
    port.choose("More");
    port.choose("Trash");
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.trash", "Casa.rfid"));
    port.press(Key::Ok);
    port.choose("Restore");
    assert_eq!(port.screen(), "files.trash.back");
    port.wait(1500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "Casa.rfid"));
    assert_eq!(port.world.hardware.card.file("lfrfid/Casa.rfid").as_deref(), Some(&b"card"[..]));
    assert_eq!(port.world.hardware.card.file("lfrfid/Casa.shd").as_deref(), Some(&b"shadow"[..]));
}

/// The code for the question, and then that of the copy, is on a card that is out. The person goes on from where they
/// were, with what was read before, and what they said yes to is done.
#[test]
fn what_needs_other_code_waits_for_the_card_and_goes_on() {
    let mut port = Port::new(&[("nfc/Casa.nfc", b"card"), ("nfc/Work.nfc", b"other")]);
    let choose_without_card = |port: &mut Port, words| {
        port.world.hardware.card.pull_out();
        port.memory.has_card(false);
        port.choose(words);
        let failed = port.device.shell.loading().and_then(|loading| loading.failed);
        assert_eq!(failed, Some(ProblemCode::NoCard));
        port.world.hardware.card.put_in();
        port.memory.has_card(true);
        port.press(Key::Ok);
    };
    port.choose("nfc");
    port.choose("Casa.nfc");
    choose_without_card(&mut port, "Delete");
    assert_eq!(port.screen(), "files.delete");
    port.choose("Keep");
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.item", "Delete"));

    port.choose("Copy");
    port.press(Key::Back);
    choose_without_card(&mut port, "Copy here");
    port.wait(1500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "Casa.nfc"));
    assert_eq!(port.world.hardware.card.file("Casa.nfc").as_deref(), Some(&b"card"[..]));
}

/// The trash shows whole paths, and a few long ones are more than there is room for at once.
#[test]
fn each_thing_in_the_trash_can_be_gone_to() {
    let folder = "/ext/A folder with a long name inside/of another one with a longer name/that has";
    let files: Vec<_> = (10..30)
        .flat_map(|number| {
            let name = format!("the record of the day number {number}.txt");
            let record = format!("Filetype: Oxiflipper trash\nVersion: 1\nName: {name}\nWas in: {folder}\n");
            [(format!(".trash/{number}/{name}"), String::new()), (format!(".trash/{number}-0.txt"), record)]
        })
        .chain([("notes/a.txt".to_owned(), String::new())])
        .collect();
    let mut port = Port::new(&files.iter().map(|(path, file)| (path.as_str(), file.as_bytes())).collect::<Vec<_>>());
    port.choose("More");
    port.choose("Trash");
    let first = port.selected();
    let mut seen = vec![first.clone()];
    loop {
        port.press(Key::Down);
        let row = port.selected();
        if row == first {
            break;
        }
        seen.push(row);
    }
    for number in 10..30 {
        assert!(seen.iter().any(|row| row.contains(&format!("number {number}"))), "{number}: {seen:?}");
    }
}

#[test]
fn a_copy_never_takes_the_place_of_what_has_its_name() {
    let mut port = Port::new(&[("badusb/olá.txt", b"new"), ("notes/Olá.txt", b"old")]);
    port.choose("badusb");
    port.choose("olá.txt");
    port.choose("Copy");
    // The search for another place begins where it is.
    let titled = port.device.shell.look(0).lend(|screen| format!("{:?}", screen.title));
    assert!(port.screen() == "files.place" && titled.contains("badusb"), "{titled}");
    port.press(Key::Back);
    port.choose("notes");
    port.choose("Copy here");
    assert_eq!(port.screen(), "files.name");
    let title = port.device.shell.look(0).lend(|screen| format!("{:?}", screen.content));
    assert!(title.contains("olá 2.txt") && title.contains("Name in use"), "{title}");
    assert_eq!(port.names("notes"), ["Olá.txt"]);
    port.save();
    assert_eq!(port.screen(), "files.job");
    port.wait(1500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "olá 2.txt"));
    let file = |path| port.world.hardware.card.file(path);
    assert_eq!((file("notes/Olá.txt"), file("notes/olá 2.txt")), (Some(b"old".into()), Some(b"new".into())));
}

#[test]
fn a_search_finds_files_and_folders_and_what_it_found_says_all_about_itself() {
    let files = ["asset_packs/Cool/a.txt", "notas/Crachá.txt", "notas/Lista.txt", "subghz/Cabana/a.sub"];
    let mut port = Port::new(&files.map(|path| (path, &b"abc"[..])));
    port.choose("More");
    port.choose("Find");
    [Key::Right, Key::Right, Key::Ok, Key::Left, Key::Left].into_iter().for_each(|key| port.press(key));
    port.save();
    let rows = |port: &mut Port, first| {
        port.device.shell.look(first).lend(|screen| {
            let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
            let row = |row: &ScreenRow<'_>| (row.text.map_or("", |text| text.text).to_owned(), row.value.to_owned());
            rows.rows.iter().map(row).collect::<Vec<_>>()
        })
    };
    let pair = |name: &str, value: &str| (name.to_owned(), value.to_owned());
    // First where things are saved. The packs of pictures are nobody's files.
    let found = [pair("Cabana", "subghz"), pair("Crachá.txt", "notas"), pair("New search", "")];
    assert_eq!((port.screen().as_str(), rows(&mut port, 0)), ("files.found", found.to_vec()));

    port.choose("Crachá.txt");
    port.choose("Details");
    let all = [rows(&mut port, 0), rows(&mut port, 5)].concat();
    // From RFC 1321.
    let facts = [("Folder", "/ext/notas"), ("Type", "Text"), ("Size", "3 B")];
    for (name, value) in facts.into_iter().chain([("MD5", "900150983cd24fb0d6963f7d28e17f72")]) {
        assert!(all.contains(&pair(name, value)), "{name} in {all:?}");
    }
    [Key::Back, Key::Back].into_iter().for_each(|key| port.press(key));
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.found", "Crachá.txt"));
}

#[test]
fn a_favorite_stays_one_under_another_name_and_in_a_new_folder() {
    let mut port = Port::new(&[("nfc/Casa.nfc", b"card"), ("nfc/Casa.shd", b"shadow")]);
    // The menu and an arrow lead there too.
    let thing = |path| Target::Thing(Line::of(path));
    let held_up = Arrow { key: Key::Up, is_held: true };
    port.device.shell.home.menu.fill([thing("/ext/nfc/Casa.nfc")].into_iter());
    port.device.shell.home.arrows.set(held_up, Some(thing("/ext/nfc/Casa.nfc")));
    let is_favorite = |port: &mut Port| {
        while port.selected() != "Favorite" {
            port.press(Key::Down);
        }
        let look = port.device.shell.look(3);
        look.lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows.iter().any(|row| row.is_selected && row.value == "on"),
            _ => false,
        })
    };
    port.choose("nfc");
    port.choose("Casa.nfc");
    port.choose("Favorite");
    assert!(is_favorite(&mut port));
    port.choose("Rename");
    port.press(Key::Ok);
    port.save();
    assert_eq!(port.screen(), "files.name.saved");
    port.wait(1500);
    assert_eq!((port.screen().as_str(), is_favorite(&mut port)), ("files.item", true));
    assert_eq!(port.names("nfc"), ["Casaa.nfc", "Casaa.shd"]);
    assert_eq!(port.device.shell.home.menu.row(&thing("/ext/nfc/Casaa.nfc")), Some(0));
    assert_eq!(port.device.shell.home.arrows.get(held_up), Some(&thing("/ext/nfc/Casaa.nfc")));

    port.choose("Move to");
    port.press(Key::Back);
    assert_eq!(port.screen(), "files.place");
    port.choose("New folder");
    port.press(Key::Ok);
    port.save();
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.place", "Move here"));
    port.press(Key::Ok);
    port.wait(1500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "Casaa.nfc"));
    port.press(Key::Ok);
    assert!(is_favorite(&mut port));
    assert_eq!((port.names("nfc").len(), port.names("A")), (0, vec!["Casaa.nfc".to_owned(), "Casaa.shd".to_owned()]));
}

#[test]
fn a_script_keeps_its_keyboard_under_another_name() {
    let kept = "Filetype: Oxiflipper Script Keyboards\nVersion: 1\n/a.txt: pt-BR\n/b.txt: de-DE\n";
    let list = "badusb/.oxi.keyboards";
    let mut port = Port::new(&[("badusb/a.txt", b"STRING a"), ("badusb/b.txt", b""), (list, kept.as_bytes())]);
    port.choose("badusb");
    port.choose("a.txt");
    port.choose("Rename");
    port.press(Key::Ok);
    port.save();
    port.wait(1500);
    assert_eq!(port.names("badusb"), [".oxi.keyboards", "aa.txt", "b.txt"]);
    let now = port.world.hardware.card.file(list).expect("it is there");
    let now = String::from_utf8(now).expect("text");
    assert_eq!(now, kept.replace("/a.txt: pt-BR\n", "") + "/aa.txt: pt-BR\n");
}

#[test]
fn a_card_that_is_pulled_out_is_asked_for_and_the_list_is_there_when_it_is_back() {
    let mut port = Port::new(&[("infrared/TV.ir", b"tv")]);
    port.world.hardware.card.pull_out();
    port.device.shell.sd_card(SdCard::Missing);
    port.choose("infrared");
    assert_eq!(port.screen(), "sdcard.missing");
    port.world.hardware.card.put_in();
    port.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    port.wait(500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "TV.ir"));
}

#[test]
fn a_folder_shows_as_the_options_say() {
    let mut port = Port::new(&[(".int/level", b"1"), ("notes/b/deep.txt", b"b"), ("notes/a.txt", b"a")]);
    let rows = |port: &mut Port| port.device.rows().into_iter().map(|(words, _)| words).collect::<Vec<_>>();
    // From the folder to the options and back, with these keys there.
    let change = |port: &mut Port, words, times| {
        port.choose("More");
        port.choose("Options");
        port.choose(words);
        (1..times).for_each(|_| port.press(Key::Ok));
        port.press(Key::Back);
        while port.screen() != "files.list" {
            port.press(Key::Back);
        }
    };
    let title = |port: &mut Port| {
        port.device.shell.look(0).lend(|screen| screen.title.map(|title| title.text.to_owned())).unwrap_or_default()
    };
    assert_eq!(rows(&mut port), ["notes", "More"]);
    change(&mut port, "Hidden", 1);
    assert_eq!(rows(&mut port), [".int", "notes", "More"]);
    port.choose(".int");
    assert_eq!(rows(&mut port), ["level", "More"]);
    port.press(Key::Back);

    port.choose("notes");
    assert_eq!(
        (title(&mut port).as_str(), rows(&mut port)),
        ("notes", ["b", "a.txt", "More"].map(String::from).into())
    );
    change(&mut port, "Order", 1);
    assert_eq!(rows(&mut port), ["a.txt", "b", "More"]);
    for shown in ["notes", "notes", "Files"] {
        change(&mut port, "In the title", 1);
        assert_eq!(title(&mut port), shown);
    }
}

/// The blocks of a disk image.
#[derive(Clone)]
struct Disk(Rc<RefCell<Vec<Block>>>);

impl Disk {
    /// One of 1 MB with this file in it.
    fn image_with(path: &str, bytes: &[u8]) -> Vec<u8> {
        let disk = Self(Rc::new(RefCell::new(vec![[0; BLOCK]; 2048])));
        let mut computer = Storage::new(disk.clone());
        run(async {
            computer.format("DISK", 1, &mut |_| {}).await?;
            let mut save = computer.save(path).await?;
            save.write(bytes).await?;
            save.finish().await?;
            computer.unmount().await
        })
        .expect("room for it");
        disk.0.borrow().concat()
    }

    fn file_in(image: &[u8], path: &str) -> Option<Vec<u8>> {
        let disk = Self(Rc::new(RefCell::new(image.as_chunks().0.to_vec())));
        let mut computer = Storage::new(disk);
        run(async {
            computer.mount().await.expect("a disk");
            let mut file = computer.open(path).await.ok()?;
            let mut bytes = vec![0; file.size() as usize];
            computer.read(&mut file, 0, &mut bytes).await.expect("the whole file");
            Some(bytes)
        })
    }
}

impl Blocks for Disk {
    async fn start(&mut self) -> Result<(), Fault> {
        Ok(())
    }

    fn count(&self) -> u32 {
        self.0.borrow().len() as u32
    }

    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        into.copy_from_slice(&self.0.borrow()[first as usize..][..into.len()]);
        Ok(())
    }

    async fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        self.0.borrow_mut()[first as usize..][..from.len()].copy_from_slice(from);
        Ok(())
    }

    async fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        self.0.borrow_mut()[first as usize..][..count as usize].fill([0; BLOCK]);
        Ok(())
    }
}

#[test]
fn a_disk_image_is_a_folder_that_things_go_into_and_out_of() {
    const PACK: &[u8] = include_bytes!("../../update/tests/momentum/package/resources.tar.gz");
    let image = Disk::image_with("LEIAME.TXT", b"old");
    let files = [("Old.img", &image[..]), ("nfc/Casa.nfc", b"card"), ("bad.img", b"nothing"), ("pack.tgz", PACK)];
    let mut port = Port::new(&files);
    port.choose("Old.img");
    port.choose("Open");
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "LEIAME.TXT"));
    port.choose("LEIAME.TXT");
    port.choose("Copy");
    port.choose("nfc");
    port.choose("Copy here");
    port.wait(1500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "LEIAME.TXT"));
    assert_eq!(port.world.hardware.card.file("nfc/LEIAME.TXT").as_deref(), Some(&b"old"[..]));

    port.press(Key::Up);
    port.choose("Casa.nfc");
    port.choose("Move to");
    port.press(Key::Back);
    port.choose("Old.img");
    port.choose("Move here");
    port.wait(1500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "Casa.nfc"));
    let file = |port: &Port| Disk::file_in(&port.world.hardware.card.file("Old.img").expect("the image"), "Casa.nfc");
    assert_eq!((file(&port).as_deref(), port.names("nfc")), (Some(&b"card"[..]), vec!["LEIAME.TXT".to_owned()]));

    // There is no trash in it.
    port.choose("Casa.nfc");
    port.choose("Delete");
    port.go_to("Delete");
    // A press is not enough for what nothing brings back.
    port.press(Key::Ok);
    assert_eq!(port.screen(), "files.delete");
    port.hold(Key::Ok);
    port.wait(1500);
    assert_eq!((port.selected().as_str(), file(&port)), ("LEIAME.TXT", None));
    port.press(Key::Back);
    assert_eq!(port.selected(), "Old.img");
    port.choose("pack.tgz");
    port.choose("Unpack");
    port.choose("Old.img");
    port.choose("Unpack here");
    port.wait(1500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "pack"));
    let image = port.world.hardware.card.file("Old.img").expect("the image");
    let remote = Disk::file_in(&image, "pack/infrared/assets/tv.ir");
    assert_eq!(remote, Some(b"Filetype: IR library file\nVersion: 1\n# Model\n".repeat(40)));
    port.press(Key::Back);
    port.choose("bad.img");
    port.choose("Open");
    assert_eq!(port.screen(), "files.not-read");
}

#[test]
fn a_copy_waits_for_the_card_and_goes_on_with_it() {
    let (one, two) = (vec![1; 40_000], vec![2; 40_000]);
    let files = [("nfc/1.nfc", &one[..]), ("nfc/2.nfc", &two)];
    let file = |port: &Port, path| port.world.hardware.card.file(path);
    let port = copy_with_the_card_out(&files, "/ext/new");
    assert_eq!((file(&port, "new/1.nfc"), file(&port, "new/2.nfc")), (Some(one.clone()), Some(two.clone())));

    let image = Disk::image_with("a", b"");
    let port = copy_with_the_card_out(&[files[0], files[1], ("a.img", &image)], "/ext/a.img/new");
    let image = file(&port, "a.img").expect("the image");
    assert_eq!((Disk::file_in(&image, "new/1.nfc"), Disk::file_in(&image, "new/2.nfc")), (Some(one), Some(two)));
}

/// A program copies "nfc" to this place. The card goes out in the middle, and is back later.
fn copy_with_the_card_out(files: &[(&str, &[u8])], to: &str) -> Port {
    let mut port = Port::new(files);
    let request = FileCopy { path: "/ext/nfc", to, on_taken: OnTaken::Refuse };
    let order = port.order(100, &Request::FileCopy(request)).expect("it is there");
    let part = port.device.part;
    let shell = &mut port.device.shell;
    let Work::Files(work) = &order.work else { panic!("it is a work of files") };

    let hardware = port.world.hardware.clone();
    let Hardware { card, clock, .. } = &hardware;
    let (desks, runner) = (Desks::new(), Runner::<(), Fact, 4>::new());
    let (told, ending) = (RefCell::new(Vec::new()), Cell::new(None));
    let job = Job { number: 100, effect: Effect::Reads, needs: Needs::NOTHING, work: () };
    runner.start(job).expect("nothing else goes on");
    let mut tasks = Tasks::new();
    tasks.add(desks.serve_card(card, clock));
    tasks.add(desks.serve_image(clock));
    tasks.add(async {
        Slot::new(&desks.card).mount().await.expect("a card");
        // In the second file.
        card.fail_after(120, Fault::Gone);
        let (running, ()) = runner.next().await;
        let tell = running.tell();
        let Desks { card, images, .. } = &desks;
        let worker = Worker { card, images: Some(images), clock, stop: running.stop(), tell: &tell };
        let mut held = area::Held::default();
        ending.set(running.run(clock, || does(part, &worker, work, &mut held, order.permit.as_ref())).await);
    });
    tasks.add(async {
        loop {
            match runner.news().await.1 {
                News::Fact(found) => told.borrow_mut().push(Told::Found(Found::Files(found))),
                News::Progress(_) => {}
                News::Ended(_) => break,
            }
        }
    });
    let mut hear = |ending: Option<Ending>| {
        for told in told.take().into_iter().chain(ending.map(Told::Over)) {
            shell.tell(100, told);
        }
        shell.look(0).lend(|screen| format!("{:?}", screen.content))
    };
    tasks.run_for(clock, 5000);
    assert_eq!(ending.get(), None);
    let out = hear(None);
    assert!(out.contains("SD card taken out") && out.contains("Put it back"), "{out}");

    card.heal();
    tasks.add(async { Slot::new(&desks.card).mount().await.map(drop).expect("the card is back") });
    tasks.run_for(clock, 1000);
    assert_eq!(ending.get(), Some(Ending::Done));
    let done = hear(ending.get());
    assert!(done.contains("Copied"), "{done}");
    drop(tasks);
    port
}

#[test]
fn a_file_of_a_mod_opens_with_whoever_is_installed() {
    let mut port = Port::new(&[("som.wav", b"RIFF"), ("subghz/playlist/Casa.txt", b"sub: a")]);
    let mut seen = 0;
    let mut opened = |port: &Port| {
        let all = port.world.mods.opened();
        all[replace(&mut seen, all.len())..].to_vec()
    };
    port.choose("som.wav");
    port.choose("Open");
    let said = port.device.shell.look(0).lend(|screen| format!("{:?}", screen.content));
    assert!(port.screen() == "files.no-mod" && said.contains("WAV Player"), "{said}");
    port.press(Key::Back);

    port.world.mods.put_for("Media", "One", &[".wav"]);
    port.choose("Open");
    assert_eq!((opened(&port), port.screen().as_str()), (vec!["One with /ext/som.wav".into()], "files.item"));

    port.world.mods.put_for("Media", "Two", &["subghz/playlist/*.txt", ".WAV"]);
    port.choose("Open");
    assert_eq!((opened(&port).len(), port.screen().as_str(), port.selected().as_str()), (0, "mods.with", "One"));
    port.choose("Two");
    assert_eq!((opened(&port), port.screen().as_str()), (vec!["Two with /ext/som.wav".into()], "files.item"));
    port.press(Key::Back);
    ["subghz", "playlist", "Casa.txt", "Open"].into_iter().for_each(|row| port.choose(row));
    assert_eq!(opened(&port), ["Two with /ext/subghz/playlist/Casa.txt"]);
}

#[test]
fn a_mod_opens_a_kind_that_nobody_here_knows_and_one_that_has_an_area() {
    let mut port = Port::new(&[("Casa.odd", b"1"), ("infrared/TV.ir", b"tv")]);
    port.choose("Casa.odd");
    port.choose("Open");
    assert_eq!((port.world.mods.opened().len(), port.screen().as_str()), (0, "files.problem"));
    port.press(Key::Back);

    port.world.mods.put_for("Media", "Odd", &[".odd", ".ir"]);
    port.choose("Open");
    let mut opened = vec!["Odd with /ext/Casa.odd".to_owned()];
    assert_eq!((port.world.mods.opened(), port.screen().as_str()), (opened.clone(), "files.item"));
    port.press(Key::Back);
    ["infrared", "TV.ir", "Open with"].into_iter().for_each(|row| port.choose(row));
    opened.push("Odd with /ext/infrared/TV.ir".into());
    assert_eq!((port.world.mods.opened(), port.screen().as_str()), (opened, "files.item"));
}

#[test]
fn a_script_is_marked_as_one_and_runs_from_where_it_is() {
    let mut port = Port::new(&[("apps/Tools/lamp.js", b"print(1);")]);
    ["apps", "Tools", "lamp.js"].into_iter().for_each(|row| port.choose(row));
    port.choose("Details");
    let said = port.device.shell.look(0).lend(|screen| format!("{:?}", screen.content));
    assert!(said.contains("Script"), "{said}");
    port.press(Key::Back);
    port.choose("Open");
    assert_eq!((port.screen().as_str(), port.world.scripts.len()), ("scripts.script", 0));
    port.wait(1000);
    port.press(Key::Ok);
    assert_eq!(port.world.scripts, ["/ext/apps/Tools/lamp.js"]);
}

#[test]
fn a_program_deletes_with_a_way_back_and_hears_its_number() {
    let mut port = Port::new(&[("nfc/Casa.nfc", b"card"), (".int/nfc/Casa.nfc", b"old")]);
    let mut delete = |path| {
        port.ask(&Request::FileDelete(FileDelete { path, for_good: false }))?;
        let found = match port.device.shell.app().found() {
            JobFound::FileDelete(result) => Some(result.number),
            _ => None,
        };
        Ok::<_, ProblemCode>(found)
    };
    let id = delete("/ext/nfc/Casa.nfc").expect("it is there").expect("it went");
    assert_eq!(delete("/ext"), Err(ProblemCode::Protected));
    assert!(delete("/int/nfc/Casa.nfc").is_ok_and(|number| number.is_some()));
    assert!(port.names("nfc").is_empty() && port.names(".int/nfc").is_empty());
    assert!(port.names(".trash").contains(&id.to_string()));
    let records = port.names(".trash").into_iter().filter(|name| name.contains("."));
    let mut records = records.filter_map(|name| port.world.hardware.card.file(&format!(".trash/{name}")));
    assert!(records.any(|record| String::from_utf8_lossy(&record).contains("Who: Claude")));
}

#[test]
fn a_program_that_moves_or_replaces_never_takes_more_away_than_it_puts_there() {
    let image = Disk::image_with("a", b"");
    let files = [("d.img", &image[..]), ("nfc/a.nfc", b"card"), ("nfc/a.shd", b"shadow"), ("nfc/b/c.nfc", b"other")];
    let mut port = Port::new(&files);
    let file = |port: &Port, path: &str| port.world.hardware.card.file(path);
    // Under a name that makes it another kind of thing, its other file stays where it is.
    let (path, on_taken) = ("/ext/nfc/a.nfc", OnTaken::Refuse);
    let request = FileMove { path, to: "/ext/d.img/a.bak", on_taken, merge: false };
    port.ask(&Request::FileMove(request)).expect("it can be asked");
    let image = file(&port, "d.img").expect("the image");
    assert_eq!(Disk::file_in(&image, "a.bak").as_deref(), Some(&b"card"[..]));
    assert_eq!(
        (file(&port, path.trim_start_matches("/ext/")), port.names("nfc")),
        (None, vec!["a.shd".into(), "b".into()])
    );

    // The one to be replaced is the thing itself, or has it.
    let on_taken = OnTaken::Replace;
    for (path, to) in [("/ext/nfc/a.shd", "/ext/NFC/A.shd"), ("/ext/nfc/b/c.nfc", "/ext/NFC")] {
        port.ask(&Request::FileCopy(FileCopy { path, to, on_taken })).expect("it can be asked");
        port.ask(&Request::FileMove(FileMove { path, to, on_taken, merge: false })).expect("it can be asked");
    }
    let shadow = file(&port, "nfc/a.shd");
    assert_eq!((shadow.as_deref(), port.names("")), (Some(&b"shadow"[..]), vec!["d.img".into(), "nfc".into()]));
    assert_eq!(file(&port, "nfc/b/c.nfc").as_deref(), Some(&b"other"[..]));
}
