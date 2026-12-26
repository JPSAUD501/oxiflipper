// SPDX-License-Identifier: GPL-3.0-only

//! The area of files from the key to the blocks of the card, with keys and with a program. The card is a pretend one with
//! a real file system on it, and who does each work is what runs on the device.

use std::cell::{Cell, RefCell};
use std::future::Future as _;
use std::pin::pin;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner};
use oxiflipper_area_files::{Found as Fact, Worker};
use oxiflipper_catalog::{Found, Held, System, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_ports::{Desk, Slot, mods::Mods, serve};
use oxiflipper_pretend::{Device as Hardware, Tasks};
use oxiflipper_protocol::oxi::{Effect, FileDelete, JobFound, ProblemCode, Request, ScreenContent, ScreenRow};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{App as _, Ending, Language, OPEN, Order, Rooms, SdCard, Told};

mod device;
mod shelf;

use device::Device;
use shelf::{Item, Pretend, item};

struct Port {
    device: Device,
    world: World,
}

struct World {
    hardware: Hardware,
    mods: Pretend,
    rooms: Rooms<Held, OPEN>,
    jobs: u32,
    /// What did not end yet: it waits for a card.
    going: Option<Order<Work>>,
}

impl World {
    fn run(&mut self, device: &mut Device) {
        loop {
            if let Some(going) = self.going.take_if(|going| !device.shell.wants(going.number)) {
                device.shell.tell(going.number, Told::Over(Ending::Stopped));
            }
            let order = self.going.take().or_else(|| {
                device.shell.order(|_| {
                    self.jobs += 1;
                    Some(self.jobs)
                })
            });
            let Some(order) = order else { return };
            let (told, ending) = self.work(&order);
            for told in told {
                device.shell.tell(order.number, told);
            }
            match ending {
                Some(ending) => _ = device.shell.tell(order.number, Told::Over(ending)),
                None => return self.going = Some(order),
            }
        }
    }

    /// Does it until it ends, or until only something from outside can help.
    fn work(&mut self, order: &Order<Work>) -> (Vec<Told<Found>>, Option<Ending>) {
        let work = match &order.work {
            Work::Files(work) => work,
            Work::Mods(work) => {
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
            _ => panic!("nothing else has any work"),
        };
        let Hardware { card, clock, .. } = &self.hardware;
        let held = self.rooms.of(order.place).files();
        let (desk, runner) = (Desk::new(), Runner::<(), Fact, 4>::new());
        let (told, ending) = (RefCell::new(Vec::new()), Cell::new(None));
        let job = Job { number: order.number, effect: Effect::Reads, needs: Needs::NOTHING, work: () };
        runner.start(job).expect("nothing else goes on");
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(card.clone()));
                serve(async || storage.borrow_mut(), &[&desk], clock).await
            });
            tasks.add(async {
                // Without a card the work says so itself.
                let _ = Slot::new(&desk).mount().await;
                let (running, ()) = runner.next().await;
                let tell = running.tell();
                let worker = Worker { card: &desk, clock, stop: running.stop(), tell: &tell };
                ending.set(running.run(clock, || worker.run(work, held, order.permit.as_ref())).await);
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
        let world = World { hardware, mods: Pretend::new(), rooms: Rooms::default(), jobs: 0, going: None };
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        let mut port = Self { device, world };
        port.device.shell.favorites.fill(std::iter::empty());
        port.device.shell.open("files", None).expect("it is there");
        port.wait(500);
        port
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, key: Key) {
        // Somebody writes the favorites down at once.
        while self.device.shell.favorites.next().is_some() {
            self.device.shell.favorites.is_done();
        }
        self.device.press_for(key, 50, &mut |device| self.world.run(device));
        // What changes something waits until there was time to read it.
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
        let first = self.selected();
        let mut row = first.clone();
        while row != words {
            self.press(Key::Down);
            row = self.selected();
            assert_ne!(row, first, "there is no {words}");
        }
        self.press(Key::Ok);
    }

    /// Goes from the first letter of the keyboard to the last of the commands beside it, and presses OK there.
    fn save(&mut self) {
        [Key::Left, Key::Down, Key::Down, Key::Down, Key::Down, Key::Ok].into_iter().for_each(|key| self.press(key));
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

#[test]
fn what_goes_to_the_trash_comes_back() {
    let mut port = Port::new(&[("nfc/Casa.nfc", b"card"), ("nfc/Work.nfc", b"other")]);
    port.choose("nfc");
    port.choose("Casa.nfc");
    port.choose("Delete");
    assert_eq!(port.screen(), "files.delete");
    port.choose("To trash");
    assert_eq!((port.screen().as_str(), port.names("nfc")), ("files.deleted", vec!["Work.nfc".to_owned()]));
    port.wait(1500);
    // On what took its place.
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "Work.nfc"));

    port.press(Key::Back);
    port.choose("More");
    port.choose("Trash");
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.trash", "Casa.nfc"));
    port.press(Key::Ok);
    port.choose("Restore");
    assert_eq!(port.screen(), "files.trash.back");
    port.wait(1500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "Casa.nfc"));
    assert_eq!(port.world.hardware.card.file("nfc/Casa.nfc").as_deref(), Some(&b"card"[..]));
}

#[test]
fn a_copy_never_takes_the_place_of_what_has_its_name() {
    let mut port = Port::new(&[("badusb/olá.txt", b"new"), ("notes/Olá.txt", b"old")]);
    port.choose("badusb");
    port.choose("olá.txt");
    port.choose("Copy");
    assert_eq!(port.screen(), "files.place");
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
    let found = [pair("Cabana", "/ext/subghz"), pair("Crachá.txt", "/ext/notas"), pair("Find more", "")];
    assert_eq!((port.screen().as_str(), rows(&mut port, 0)), ("files.found", found.to_vec()));

    port.choose("Crachá.txt");
    port.choose("Details");
    let all = [rows(&mut port, 0), rows(&mut port, 5)].concat();
    // From RFC 1321.
    let facts = [("Name", "Crachá.txt"), ("Folder", "/ext/notas"), ("Type", "Text"), ("Size", "3 B")];
    for (name, value) in facts.into_iter().chain([("MD5", "900150983cd24fb0d6963f7d28e17f72")]) {
        assert!(all.contains(&pair(name, value)), "{name} in {all:?}");
    }
    [Key::Back, Key::Back].into_iter().for_each(|key| port.press(key));
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.found", "Crachá.txt"));
}

#[test]
fn a_favorite_stays_one_under_another_name_and_in_a_new_folder() {
    let mut port = Port::new(&[("nfc/Casa.nfc", b"card"), ("nfc/Casa.shd", b"shadow")]);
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

    port.choose("Move to");
    port.choose("New folder");
    port.press(Key::Ok);
    port.save();
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.place", "Put here"));
    port.press(Key::Ok);
    port.wait(1500);
    assert_eq!((port.screen().as_str(), port.selected().as_str()), ("files.list", "Casaa.nfc"));
    port.press(Key::Ok);
    assert!(is_favorite(&mut port));
    assert_eq!((port.names("nfc").len(), port.names("A")), (0, vec!["Casaa.nfc".to_owned(), "Casaa.shd".to_owned()]));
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
fn a_file_of_a_mod_opens_with_whoever_is_installed() {
    let mut port = Port::new(&[("som.wav", b"RIFF"), ("subghz/playlist/Casa.txt", b"sub: a")]);
    let opened = |port: &Port| port.world.mods.opened.take();
    port.choose("som.wav");
    port.choose("Open");
    let said = port.device.shell.look(0).lend(|screen| format!("{:?}", screen.content));
    assert!(port.screen() == "files.no-mod" && said.contains("WAV Player"), "{said}");
    port.press(Key::Back);

    let player = |name, files| Item { files, ..item("Media", name) };
    port.world.mods.items.borrow_mut().push(player("One", &[".wav"]));
    port.choose("Open");
    assert_eq!((opened(&port), port.screen().as_str()), (vec!["One with /ext/som.wav".into()], "files.item"));

    port.world.mods.items.borrow_mut().push(player("Two", &["subghz/playlist/*.txt", ".WAV"]));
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
    let opened = |port: &Port| port.world.mods.opened.take();
    port.choose("Casa.odd");
    port.choose("Open");
    assert_eq!((opened(&port).len(), port.screen().as_str()), (0, "files.problem"));
    port.press(Key::Back);

    port.world.mods.items.borrow_mut().push(Item { files: &[".odd", ".ir"], ..item("Media", "Odd") });
    port.choose("Open");
    assert_eq!((opened(&port), port.screen().as_str()), (vec!["Odd with /ext/Casa.odd".into()], "files.item"));
    port.press(Key::Back);
    ["infrared", "TV.ir", "Open with"].into_iter().for_each(|row| port.choose(row));
    assert_eq!((opened(&port), port.screen().as_str()), (vec!["Odd with /ext/infrared/TV.ir".into()], "files.item"));
}

#[test]
fn a_program_deletes_with_a_way_back_and_hears_its_number() {
    let mut port = Port::new(&[("nfc/Casa.nfc", b"card")]);
    let mut delete = |path| {
        let number = port.world.jobs + 1;
        let request = Request::FileDelete(FileDelete { path, for_good: false });
        port.device.shell.acts_for("Claude");
        let order = port.device.shell.ask(number, &request, None)?;
        port.world.jobs = number;
        port.world.going = Some(order);
        port.world.run(&mut port.device);
        let found = match port.device.shell.app().found() {
            JobFound::FileDelete(result) => Some(result.number),
            _ => None,
        };
        Ok::<_, ProblemCode>(found)
    };
    let id = delete("/ext/nfc/Casa.nfc").expect("it is there").expect("it went");
    assert_eq!(delete("/ext"), Err(ProblemCode::Protected));
    assert!(port.names("nfc").is_empty());
    assert!(port.names(".trash").contains(&id.to_string()));
    let records = port.names(".trash").into_iter().filter(|name| name.contains("."));
    let mut records = records.filter_map(|name| port.world.hardware.card.file(&format!(".trash/{name}")));
    assert!(records.any(|record| String::from_utf8_lossy(&record).contains("Who: Claude")));
}
