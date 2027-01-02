// SPDX-License-Identifier: GPL-3.0-only

//! The first screen with a card, from the key to the file. The card is a pretend one, and all else is what runs on the
//! device.

use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    future::Future,
    ops::ControlFlow,
};

use oxiflipper_animations::Piece;
use oxiflipper_area_home::{self as home, mine};
use oxiflipper_area_ibutton as ibutton;
use oxiflipper_area_nfc as nfc;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{About, Frame, HOLD, Key, Launch, Launcher, Line, Style, Text, Touch, Turn};
use oxiflipper_files::Place;
use oxiflipper_packs::{Bubble, Form, Size, Stay, Stood};
use oxiflipper_ports::{Desk, Files, Slot, mods::Mods, serve};
use oxiflipper_pretend::{self as pretend, Device as Chip, Tasks};
use oxiflipper_protocol::oxi::{
    ArrowKey, ArrowsSet, CrashDelete, CrashList, CrashRead, DolphinSet, DolphinSetWhat, FavoritesAdd, FavoritesList,
    FavoritesMove, FavoritesRemove, HomeOpen, LockNow, MenuList, MenuReset, ProblemCode, Reply, Request, ScreenContent,
    ShortcutKind,
};
use oxiflipper_shortcuts::{List, OLD_MENU, each, edit};
use oxiflipper_storage::{Stamp, Storage};
use oxiflipper_ui::{
    Edit, Ending, Favorites, Language, Order, SdCard, Target, Ticket, Told,
    options::{Choice as _, Number},
    settings::{LockAfter, Menu, NextOne, OpensOn},
};

use crate::device;

use device::{Device, System};

const NOW: Stamp = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 32, second: 8 };

struct Card {
    chip: Chip,
    desks: [Desk; 2],
    mods: pretend::Mods,
    jobs: u32,
    /// The key that the device is now, and until when.
    used: Option<(u32, u32)>,
}

impl Card {
    fn with(paths: impl Iterator<Item = String>) -> Self {
        let chip = Chip::new();
        paths.for_each(|path| chip.card.put(&path, b"Filetype: something"));
        let mods = pretend::Mods::many(chip.card.clone());
        Self { chip, desks: [Desk::new(), Desk::new()], mods, jobs: 0, used: None }
    }

    fn files(&self) -> Files<'_> {
        Files::new(&self.desks[0])
    }

    fn run<T>(&self, work: impl Future<Output = T>) -> T {
        let done = Cell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.chip.card.clone()));
                serve(
                    async || storage.borrow_mut(),
                    &[&self.desks[0], &self.desks[1]],
                    Box::leak(Box::default()),
                    &self.chip.clock,
                )
                .await
            });
            tasks.add(async {
                Slot::new(&self.desks[1]).mount().await.expect("a card");
                done.set(Some(work.await));
            });
            tasks.settle();
        }
        done.take().expect("it ends")
    }

    /// What whoever has the card does after every key and every tick: the lists first, and then what a screen wants.
    fn serve(&mut self, device: &mut Device) {
        for list in [List::Favorites, List::Menu] {
            while let Some(change) = kept(device, list).next().cloned() {
                self.run(edit(&mut self.files(), list, &change)).expect("room");
                kept(device, list).is_done();
            }
        }
        if let Some((number, _)) = self.used.take_if(|(_, until)| device.now >= *until) {
            device.shell.tell(number, Told::Over(Ending::Done));
        }
        let begin = |_: &Ticket| {
            self.jobs += 1;
            Some(self.jobs)
        };
        let Some(Order { number, work, .. }) = device.next(begin) else { return };
        let work = match work {
            Work::Home(_) | Work::Mine(_) => work,
            Work::Nfc(nfc::Work::Open { path }) => {
                let uid = nfc::Uid::new(&[0x04, 0x3C, 0x11, 0x52, 0x6A, 0x71, 0x80]);
                let card =
                    nfc::Unnamed { path: Some(path), revision: 1, ..nfc::Unnamed::unnamed(nfc::Kind::Type4, uid) };
                device.shell.tell(number, Told::Found(Found::Nfc(nfc::Found::Card(card))));
                device.shell.tell(number, Told::Over(Ending::Done));
                return;
            }
            // It ends by itself, which is what closes its screen.
            Work::Ibutton(ibutton::Work::Use { seconds, .. }) => {
                return self.used = Some((number, device.now + seconds * 1000));
            }
            _ => return,
        };
        let mut all = Vec::new();
        let (files, mods) = (&mut self.files(), &mut Mods::new(&self.mods));
        let has = &System::has_screen;
        let done = match &work {
            Work::Mine(work) => self.run(mine::run(files, mods, work, has, &mut |found| all.push(Found::Mine(found)))),
            Work::Home(work) => self.run(home::run(files, mods, work, has, &mut |found| all.push(Found::Home(found)))),
            _ => return,
        };
        for found in all {
            device.shell.tell(number, Told::Found(found));
        }
        device.shell.tell(number, Told::Over(done.map_or_else(Ending::Failed, |()| Ending::Done)));
    }

    /// The device with this card in, and its lists known.
    fn device(&mut self) -> Device {
        let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
        for list in [List::Favorites, List::Menu] {
            let mut all = Vec::new();
            let add = |_, target| {
                all.push(target);
                ControlFlow::Continue(())
            };
            self.run(each(&mut self.files(), list, add)).expect("a card");
            kept(&mut device, list).fill(all.into_iter());
        }
        device.wait_and(500, &mut |device| self.serve(device));
        device
    }

    /// What a paired program gets, by the same way as on the device: the card first, and then the shell.
    fn ask(
        &mut self,
        device: &mut Device,
        request: &Request<'_>,
        give: &mut dyn FnMut(Reply<'_>),
    ) -> Result<(), ProblemCode> {
        let known = home::Known {
            lists: home::Lists::of(&device.shell),
            language: Language::English,
            has: &System::has_screen,
            who: "Claude",
            when: NOW,
            room: 1 << 20,
        };
        if !self.run(home::read(&mut self.files(), request, &known, give))? {
            home::answer(&mut device.shell, request, &System::has_screen, give)?;
        }
        device.wait_and(500, &mut |device| self.serve(device));
        Ok(())
    }

    /// The names in a list, a few at a time, with its number.
    fn list(&mut self, device: &mut Device) -> (Vec<String>, u32) {
        let (mut names, mut after, mut number) = (Vec::new(), 0, 0);
        loop {
            let request = Request::FavoritesList(FavoritesList { after });
            let give = &mut |reply: Reply<'_>| {
                let Reply::FavoritesList(list) = reply else { panic!("{reply:?}") };
                names.extend(list.entries.iter().map(|entry| entry.name.to_owned()));
                (after, number) = (list.next, list.revision);
            };
            self.ask(device, &request, give).expect("a list");
            if after == 0 {
                return (names, number);
            }
        }
    }

    fn press(&mut self, device: &mut Device, keys: &[Key]) {
        keys.iter().for_each(|key| device.press_for(*key, 50, &mut |device| self.serve(device)));
    }
}

/// A file with pictures of eight dots by one, each with the number of its place.
fn slides(count: u8) -> Vec<u8> {
    let mut file = vec![b'h', b'd', b'g', b'r', 1, 8, 1, count];
    (0..count).for_each(|number| file.extend([2, 0, 0, number]));
    file
}

const PICTURES: &str = ".int/.slideshow";
const UNTOLD: &str = "update/.untold";

impl Card {
    /// The device starts, and the first start was over long ago.
    fn start(&mut self) -> Device {
        let mut device = self.device();
        device.shell.settings.home.start = Number::near(i32::MAX);
        device.shell.welcome();
        device.wait_and(500, &mut |device| self.serve(device));
        device
    }

    fn updated(&self, result: &str) {
        let last = format!(
            "Filetype: Oxiflipper last update\nVersion: 1\nPackage: Oxiflipper 0.2\nFolder: update/new\nResult: {result}\n"
        );
        self.chip.card.put("update/.last", last.as_bytes());
        self.chip.card.put(UNTOLD, b"");
    }
}

fn kept(device: &mut Device, list: List) -> &mut Favorites {
    match list {
        List::Favorites => &mut device.shell.favorites,
        List::Menu => &mut device.shell.home.menu,
    }
}

/// What the row says that OK is for, when it is this one or one of the next.
fn selected(device: &mut Device, from: usize) -> String {
    device.shell.look(from).lend(|screen| match screen.content {
        ScreenContent::Rows(rows) => {
            let row = rows.rows.iter().find(|row| row.is_selected).and_then(|row| row.text);
            row.map_or_else(String::new, |text| text.text.to_owned())
        }
        _ => String::new(),
    })
}

#[test]
fn home_opens_on_what_can_be_read_until_there_is_a_favorite() {
    let mut card = Card::with(["infrared/TV.ir"].map(String::from).into_iter());
    for (favorites, first) in [("", "home.read"), ("/ext/infrared/TV.ir\n", "home.favorites")] {
        card.chip.card.put("favorites.txt", favorites.as_bytes());
        let mut device = card.device();
        assert_eq!(device.screen(), first);
        card.press(&mut device, &[Key::Left, Key::Back]);
        assert_eq!(device.screen(), first, "Back leads there from another tab");
        card.press(&mut device, &[Key::Back]);
        assert_eq!(device.screen(), "mine.arrows");
    }
}

#[test]
fn a_new_device_teaches_back_and_leads_to_what_there_is_to_do() {
    for (has_things, last, then) in
        [(false, "mine.start.nothing", "home.read"), (true, "mine.start.kept", "home.favorites")]
    {
        let mut card = Card::with(has_things.then(|| "infrared/TV.ir".to_owned()).into_iter());
        if has_things {
            card.chip.card.put("favorites.txt", b"/ext/infrared/TV.ir\n");
        }
        let mut device = card.device();
        device.shell.settings.home.start = Number::near(0);
        device.shell.welcome();
        device.wait_and(500, &mut |device| card.serve(device));
        card.press(&mut device, &[Key::Ok; 5]);
        assert_eq!(device.screen(), "mine.start.back");
        // Doing what it says is what ends it.
        device.press_for(Key::Back, HOLD, &mut |device| card.serve(device));
        assert_eq!(device.screen(), "quick");
        card.press(&mut device, &[Key::Back]);
        assert_eq!(device.screen(), last);
        card.press(&mut device, &[Key::Ok]);
        assert_eq!((device.screen().as_str(), device.shell.settings.home.start), (then, Number::near(i32::MAX)));
    }
}

/// With names for which there is memory for all rows of a window, and with the longest that can be opened.
#[test]
fn a_long_shelf_goes_by_whole_and_in_order() {
    goes_by_a_shelf("");
    goes_by_a_shelf(&"x".repeat(220));
}

fn goes_by_a_shelf(rest: &str) {
    // No folder has them in their order, and a capital letter gives no other place.
    let path = |number: usize| match number {
        _ if number.is_multiple_of(2) => format!("infrared/Remote {number:02}{rest}.ir"),
        _ => format!("infrared/remote {number:02}{rest}.ir"),
    };
    let folders = ["infrared/assets/tv.ir", "infrared/Upstairs/Fan.ir"].map(String::from);
    let mut card = Card::with((0..40).map(|number| path(number * 7 % 40)).chain(folders));
    let mut device = card.device();
    card.press(&mut device, &[Key::Right, Key::Right]);
    assert_eq!(device.screen(), "home.remotes");
    let is_at = |device: &mut Device, number: usize| {
        let shown = selected(device, number).to_lowercase();
        let name = number.checked_sub(1).map_or("upstairs".into(), |number| format!("remote {number:02}"));
        assert!(shown.starts_with(&name), "{shown} is not {name}");
    };
    for number in 0..=40 {
        is_at(&mut device, number);
        card.press(&mut device, &[Key::Down]);
    }
    let jobs = card.jobs;
    device.wait_and(500, &mut |device| card.serve(device));
    assert_eq!(card.jobs, jobs, "what is there is not read again");
    // The remotes that come with it end the tab. Then it goes round, and back the same way.
    let is_at_the_end = |device: &mut Device| assert_eq!(selected(device, 41), "Universal remote");
    is_at_the_end(&mut device);
    card.press(&mut device, &[Key::Down]);
    is_at(&mut device, 0);
    card.press(&mut device, &[Key::Up]);
    is_at_the_end(&mut device);
    for number in (0..=40).rev() {
        card.press(&mut device, &[Key::Up]);
        is_at(&mut device, number);
    }
}

#[test]
fn the_cards_and_the_keys_are_on_one_shelf_and_each_opens_where_it_belongs() {
    let files = ["nfc/Office.nfc", "nfc/Notes.txt", "nfc/assets/Codes.nfc", "lfrfid/Casa.rfid", "ibutton/Door.ibtn"];
    let mut card = Card::with(files.map(String::from).into_iter());
    let mut device = card.device();
    card.press(&mut device, &[Key::Right; 3]);
    let names: Vec<_> = device.rows().into_iter().map(|(name, _)| name).collect();
    assert_eq!(
        (device.screen().as_str(), names),
        ("home.cards", ["Casa", "Door", "Office", "Card tools"].map(String::from).to_vec())
    );
    for area in ["rfid", "ibutton", "nfc"] {
        card.press(&mut device, &[Key::Ok]);
        assert_eq!(device.screen().split('.').next(), Some(area));
        card.press(&mut device, &[Key::Back, Key::Down]);
    }
}

#[test]
fn a_favorite_whose_file_is_gone_can_be_put_away_and_brought_back() {
    let mut card = Card::with(["infrared/TV.ir", "nfc/Office.nfc"].map(String::from).into_iter());
    let theirs = "/ext/infrared/TV.ir\n/ext/subghz/Gate.sub\n/ext/nfc/Office.nfc\n";
    card.chip.card.put("favorites.txt", theirs.as_bytes());
    let mut device = card.device();
    let text =
        |card: &Card| String::from_utf8(card.chip.card.file("favorites.txt").expect("it is there")).expect("text");

    // Held, it would send. There is nothing to send, so it only says that.
    card.press(&mut device, &[Key::Down]);
    device.press_for(Key::Ok, HOLD, &mut |device| card.serve(device));
    assert_eq!(device.screen(), "mine.gone");
    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.screen(), "mine.removed");
    assert_eq!(text(&card), "/ext/infrared/TV.ir\n/ext/nfc/Office.nfc\n");
    card.press(&mut device, &[Key::Ok]);
    assert_eq!((device.screen().as_str(), selected(&mut device, 0).as_str()), ("home.favorites", "Gate"));
    assert_eq!(text(&card), theirs);
}

#[test]
fn a_signal_used_from_the_favorites_closes_after_the_time_that_was_chosen() {
    let mut card = Card::with(std::iter::once("subghz/Gate.sub".to_owned()));
    card.chip.card.put("favorites.txt", b"/ext/subghz/Gate.sub\n");
    let mut device = card.device();
    device.shell.settings.files.closes_after = Number::near(2);
    device.press_for(Key::Ok, HOLD + 500, &mut |device| card.serve(device));
    assert_eq!(device.screen(), "subghz.gate");
    device.wait_and(2_000, &mut |device| card.serve(device));
    assert_eq!(device.screen(), "home.favorites");
    // It does not close while the key sends.
    device.press_for(Key::Ok, HOLD, &mut |device| card.serve(device));
    device.shell.down(Key::Ok, device.now);
    device.wait_and(3_000, &mut |device| card.serve(device));
    assert_eq!(device.screen(), "subghz.gate");
}

#[test]
fn a_card_or_a_key_from_the_favorites_is_there_for_the_time_that_was_chosen() {
    let used = [("nfc/Office.nfc", "nfc.use"), ("lfrfid/Casa.rfid", "rfid.use"), ("ibutton/Door.ibtn", "ibutton.use")];
    for (path, screen) in used {
        let mut card = Card::with(std::iter::once(path.to_owned()));
        card.chip.card.put("favorites.txt", format!("/ext/{path}\n").as_bytes());
        let mut device = card.device();
        device.shell.settings.files.closes_after = Number::near(5);
        device.press_for(Key::Ok, HOLD, &mut |device| card.serve(device));
        device.wait_and(4_000, &mut |device| card.serve(device));
        assert_eq!(device.screen(), screen);
        device.wait_and(1_500, &mut |device| card.serve(device));
        assert_eq!(device.screen(), "home.favorites", "after {screen}");
    }
}

#[test]
fn the_menu_is_put_together_and_comes_back_as_it_came() {
    let mut card = Card::with(["infrared/TV.ir"].map(String::from).into_iter());
    let mut device = card.device();
    let menu = |card: &mut Card, device: &mut Device| {
        device.shell.open("home.more", None).expect("a screen");
        device.wait_and(500, &mut |device| card.serve(device));
        device.rows().into_iter().map(|(name, _)| name).collect::<Vec<_>>()
    };
    let edits = |card: &mut Card, device: &mut Device| {
        device.shell.open("mine.edit.menu", None).expect("a screen");
        device.wait_and(500, &mut |device| card.serve(device));
    };
    let first = menu(&mut card, &mut device);

    // An action, which goes to the end.
    edits(&mut card, &mut device);
    card.press(&mut device, &[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(device.screen(), "mine.edit.action");
    let added = device.selected();
    card.press(&mut device, &[Key::Ok]);
    assert_eq!((device.screen().as_str(), device.selected()), ("mine.edit.menu", added.clone()));

    // Carried to the first place, over the end of the list: one further up is the last one again.
    card.press(&mut device, &[Key::Ok, Key::Ok]);
    assert_eq!(device.screen(), "mine.edit.move");
    first.iter().for_each(|_| card.press(&mut device, &[Key::Up]));
    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.selected(), added);
    // The one after it goes away.
    card.press(&mut device, &[Key::Down, Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(device.screen(), "mine.removed");
    let without: Vec<_> = [&added].into_iter().chain(&first[1..]).cloned().collect();
    assert_eq!(menu(&mut card, &mut device), without);

    edits(&mut card, &mut device);
    card.press(&mut device, &[Key::Up, Key::Ok]);
    assert_eq!(device.screen(), "mine.edit.reset");
    card.press(&mut device, &[Key::Down, Key::Ok]);
    assert_eq!(menu(&mut card, &mut device), first);
    let old = String::from_utf8(card.chip.card.file(OLD_MENU).expect("it is kept")).expect("text");
    let old = old.lines().find_map(|line| line.strip_prefix("Menu: "));
    assert!(old.is_some_and(|first| first.starts_with("action ")), "{old:?}");
}

#[test]
fn favorites_that_need_no_card_are_there_without_one() {
    let mut card = Card::with(["infrared/TV.ir"].map(String::from).into_iter());
    card.chip.card.put("favorites.txt", b"/ext/infrared/TV.ir\n");
    let mut device = card.device();
    device.shell.favorites.add(Target::Place(Text::of("files")), None).expect("room");
    device.shell.favorites.add(Target::Action(Text::of("clock")), Some(0)).expect("room");
    device.wait_and(500, &mut |device| card.serve(device));
    card.chip.card.pull_out();
    device.shell.sd_card(SdCard::Missing);
    device.wait_and(3000, &mut |_| {});
    let rows: Vec<_> = device.rows().into_iter().map(|(name, _)| name).collect();
    assert_eq!((device.screen().as_str(), rows), ("home.favorites", vec!["Clock".into(), "Files".into()]));
    device.press_for(Key::Ok, 50, &mut |_| {});
    assert_eq!(device.screen(), "home.clock");
}

#[test]
fn what_an_update_brought_comes_once() {
    let mut card = Card::with([].into_iter());
    card.updated("done");
    card.chip.card.put("update/new/news.en.txt", b"A new snake.\n");
    card.chip.card.put(PICTURES, &slides(3));
    let mut device = card.start();
    assert_eq!(device.screen(), "mine.news");
    // It is there for whoever turned the device off before the end.
    assert!(card.chip.card.file(UNTOLD).is_some());

    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.screen(), "mine.news.picture");
    let first = device.shell.draw().clone();
    card.press(&mut device, &[Key::Right]);
    assert!(device.shell.draw().clone() != first);
    card.press(&mut device, &[Key::Left]);
    assert!(device.shell.draw().clone() == first);
    card.press(&mut device, &[Key::Ok, Key::Right]);
    assert_eq!(device.screen(), "mine.news.picture");
    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.screen(), "home.read");

    device.wait_and(500, &mut |device| card.serve(device));
    assert!([UNTOLD, PICTURES].iter().all(|path| card.chip.card.file(path).is_none()));
    assert_eq!(card.start().screen(), "home.read");
}

#[test]
fn a_file_of_pictures_that_is_broken_is_nothing_to_show() {
    let whole = slides(2);
    let short = whole[..whole.len() - 1].to_vec();
    for file in [b"something else".to_vec(), whole[..7].to_vec(), slides(0), whole[..8].to_vec()] {
        let mut card = Card::with([].into_iter());
        card.chip.card.put(PICTURES, &file);
        assert_eq!(card.start().screen(), "home.read");
        assert_eq!(card.chip.card.file(PICTURES), None);
    }
    // It ends where the file does.
    let mut card = Card::with([].into_iter());
    card.chip.card.put(PICTURES, &short);
    let mut device = card.start();
    assert_eq!(device.screen(), "mine.news.picture");
    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.screen(), "home.read");
}

#[test]
fn the_pictures_of_the_introduction_of_momentum_go_by_and_the_device_turns_off_for_nobody() {
    let mut card = Card::with([].into_iter());
    card.chip.card.put(PICTURES, &slides(7));
    let mut device = card.start();
    device.shell.has.turn_off = true;
    let number = |device: &mut Device| {
        let frame = device.shell.draw();
        (0..8).filter(|bit| frame.is_dark(60 + bit, 31) || frame.is_dark(60 + bit, 32)).map(|bit| 1 << bit).sum::<u32>()
    };
    assert_eq!(number(&mut device), 0);
    card.press(&mut device, &[Key::Right, Key::Up]);
    assert_eq!(number(&mut device), 2);
    device.wait_and(10_000, &mut |device| card.serve(device));
    assert_eq!(number(&mut device), 5);
    device.wait_and(59 * 60_000, &mut |device| card.serve(device));
    assert!(!device.shell.is_off());
    device.wait_and(2 * 60_000, &mut |device| card.serve(device));
    assert!(device.shell.is_off());
    // Nobody saw the end of it.
    assert!(card.chip.card.file(PICTURES).is_some());
}

#[test]
fn an_update_that_did_not_work_is_told_after_the_first_start_and_one_that_did_is_not() {
    for (result, screen) in [("done", "home.read"), ("failed", "mine.news.failed")] {
        let mut card = Card::with([].into_iter());
        card.updated(result);
        let mut device = card.device();
        device.shell.welcome();
        device.wait_and(500, &mut |device| card.serve(device));
        card.press(&mut device, &[Key::Ok]);
        assert_eq!(device.screen(), "mine.start.language");
        card.press(&mut device, &[Key::Back]);
        device.wait_and(500, &mut |device| card.serve(device));
        assert_eq!(device.screen(), screen);
    }
}

#[test]
fn a_program_puts_the_favorites_in_order_and_the_person_sees_it() {
    let paths = ["infrared/TV.ir", "nfc/Office.nfc", "subghz/Gate.sub", "infrared/Fan.ir"];
    let mut card = Card::with(paths.map(String::from).into_iter());
    card.chip.card.put("favorites.txt", b"/ext/infrared/TV.ir\n/ext/nfc/Office.nfc\n/ext/subghz/Gate.sub\n");
    let mut device = card.device();
    let nothing = &mut |_: Reply<'_>| {};
    let (names, before) = card.list(&mut device);
    assert_eq!(names, ["TV", "Office", "Gate"]);

    let add = |to| Request::FavoritesAdd(FavoritesAdd { kind: ShortcutKind::Thing, to, at: 1 });
    assert_eq!(card.ask(&mut device, &add("/ext/infrared/None.ir"), nothing), Err(ProblemCode::NotFound));
    assert_eq!(card.ask(&mut device, &add("infrared/Fan.ir"), nothing), Err(ProblemCode::Invalid));
    card.ask(&mut device, &add("/ext/infrared/Fan.ir"), nothing).expect("room");
    let shift = |revision| Request::FavoritesMove(FavoritesMove { id: 3, to_id: 0, revision });
    assert_eq!(card.ask(&mut device, &shift(before), nothing), Err(ProblemCode::Changed));
    let (names, now) = card.list(&mut device);
    assert_eq!(names, ["Fan", "TV", "Office", "Gate"]);
    card.ask(&mut device, &shift(now), nothing).expect("it is there");
    let (_, now) = card.list(&mut device);
    let remove = Request::FavoritesRemove(FavoritesRemove { id: 2, revision: now });
    card.ask(&mut device, &remove, nothing).expect("it is there");

    let rows: Vec<_> = device.rows().into_iter().map(|(name, _)| name).collect();
    assert_eq!(
        (device.screen().as_str(), rows),
        ("home.favorites", ["Gate", "Fan", "Office"].map(String::from).into())
    );
    let theirs = card.chip.card.file("favorites.txt").expect("it is there");
    assert_eq!(theirs, b"/ext/subghz/Gate.sub\n/ext/infrared/Fan.ir\n/ext/nfc/Office.nfc\n");
}

/// The menu is there without a card, and stays as it is.
#[test]
fn a_program_can_read_the_menu_without_a_card_and_not_change_it() {
    let mut card = Card::with(core::iter::empty());
    let mut device = card.device();
    device.shell.home.menu.forget();
    let mut menu = (Vec::new(), 0);
    let list = Request::MenuList(MenuList { after: 6 });
    let give = &mut |reply: Reply<'_>| {
        let Reply::MenuList(list) = reply else { panic!("{reply:?}") };
        menu = (list.entries.iter().map(|entry| entry.to.to_owned()).collect(), list.revision);
        assert_eq!(list.next, 0);
    };
    card.ask(&mut device, &list, give).expect("a menu");
    assert_eq!(menu.0, ["pins", "login", "settings"]);
    let reset = Request::MenuReset(MenuReset { revision: menu.1 });
    assert_eq!(card.ask(&mut device, &reset, &mut |_| {}), Err(ProblemCode::NoCard));
}

#[test]
fn a_program_opens_things_and_sends_nothing() {
    let mut card = Card::with(["subghz/Gate.sub", "infrared/TV.ir"].map(String::from).into_iter());
    let mut device = card.device();
    let mut open = |kind, to: &str| {
        let mut screen = String::new();
        let give = &mut |reply: Reply<'_>| {
            let Reply::HomeOpen(result) = reply else { panic!("{reply:?}") };
            screen = result.screen.to_owned();
        };
        card.ask(&mut device, &Request::HomeOpen(HomeOpen { kind, to }), give)?;
        assert!(!device.shell.may_send(), "{to}");
        Ok(screen)
    };
    assert_eq!(open(ShortcutKind::Place, "home.cards").as_deref(), Ok("home.cards"));
    assert_eq!(open(ShortcutKind::Action, "clock").as_deref(), Ok("home.clock"));
    assert!(open(ShortcutKind::Thing, "/ext/subghz/Gate.sub").is_ok_and(|screen| screen.starts_with("subghz.")));
    assert!(open(ShortcutKind::Folder, "/ext/infrared").is_ok_and(|screen| screen.starts_with("files")));
    assert_eq!(open(ShortcutKind::Action, "lock"), Err(ProblemCode::Invalid));
    assert_eq!(open(ShortcutKind::Place, "nowhere"), Err(ProblemCode::NotFound));
}

#[test]
fn a_program_locks_sets_an_arrow_and_the_dolphin() {
    let mut card = Card::with(core::iter::empty());
    let mut device = card.device();
    let nothing = &mut |_: Reply<'_>| {};
    let arrow = ArrowsSet { key: ArrowKey::Down, is_held: true, kind: ShortcutKind::Action, to: "clock" };
    card.ask(&mut device, &Request::ArrowsSet(arrow), nothing).expect("it is one");
    device.shell.open("home.dolphin", None).expect("a screen");
    device.wait_and(500, &mut |_| {});
    device.press_for(Key::Down, HOLD, &mut |_| {});
    assert_eq!(device.screen(), "home.clock");

    // At the end of its level it waits.
    let points = Request::DolphinSet(DolphinSet { what: DolphinSetWhat::Points, number: 200 });
    card.ask(&mut device, &points, nothing).expect("as many as it can have");
    let give = &mut |reply: Reply<'_>| {
        let Reply::DolphinGoUp(dolphin) = reply else { panic!("{reply:?}") };
        assert_eq!((dolphin.level, dolphin.points), (3, 201));
    };
    card.ask(&mut device, &Request::DolphinGoUp, give).expect("it is ready");
    assert_eq!(card.ask(&mut device, &Request::DolphinGoUp, nothing), Err(ProblemCode::Invalid));

    // Nobody chose a passcode.
    let lock = |keys_only| Request::LockNow(LockNow { keys_only, turn_off: false });
    assert_eq!(card.ask(&mut device, &lock(false), nothing), Err(ProblemCode::Invalid));
    card.ask(&mut device, &lock(true), nothing).expect("its keys");
    assert!(device.shell.is_locked());
    assert_eq!(card.ask(&mut device, &points, nothing), Err(ProblemCode::Locked));
    card.ask(&mut device, &Request::LockOpen, nothing).expect("the link let it come this far");
    assert!(!device.shell.is_locked());
}

#[test]
fn a_program_reads_the_records_of_problems_and_puts_one_in_the_trash() {
    let mut card = Card::with(core::iter::empty());
    let registers = "20001F40 00000000 0801A2C4 00000001 20003A10 00000000 00000004 00000000 00000000 20003A58";
    for day in 1..=15 {
        let name = home::crash_name(Stamp { day, ..NOW });
        let text = format!("Reason: stack {day}\nRegisters: {registers}\n");
        card.chip.card.put(&format!("oxiflipper/crashes/{}", name.as_str()), text.as_bytes());
    }
    let mut device = card.device();
    let (mut dates, mut after) = (Vec::new(), 0);
    loop {
        let list = Request::CrashList(CrashList { after });
        let give = &mut |reply: Reply<'_>| {
            let Reply::CrashList(list) = reply else { panic!("{reply:?}") };
            dates.extend(list.crashes.iter().map(|crash| (crash.number, crash.date.to_owned())));
            after = list.next;
        };
        card.ask(&mut device, &list, give).expect("a card");
        if after == 0 {
            break;
        }
    }
    let all: Vec<_> = (1..=15).map(|number| (number, format!("2026-12-{:02} 14:32", 16 - number))).collect();
    assert_eq!(dates, all);

    let mut facts = Vec::new();
    let give = &mut |reply: Reply<'_>| {
        let Reply::CrashRead(read) = reply else { panic!("{reply:?}") };
        facts = read.facts.iter().map(|fact| (fact.name.to_owned(), fact.value.to_owned())).collect();
    };
    card.ask(&mut device, &Request::CrashRead(CrashRead { number: 8 }), give).expect("it is there");
    assert_eq!(facts[0], ("Reason".to_owned(), "stack 8".to_owned()));
    let whole: Vec<_> = facts[1..].iter().map(|(_, value)| value.as_str()).collect();
    assert_eq!(whole.join(" "), registers);

    let delete = Request::CrashDelete(CrashDelete { number: 15 });
    card.ask(&mut device, &delete, &mut |_| {}).expect("it is there");
    assert_eq!(card.ask(&mut device, &delete, &mut |_| {}), Err(ProblemCode::NotFound));
}

#[test]
fn a_mod_in_a_list_has_the_name_from_its_package() {
    let mut card = Card::with(std::iter::empty());
    // The second one is not on the card, so nobody knows more than its id.
    for (at, id) in ["game 01", "snake", "game 00"].into_iter().enumerate() {
        let add = Edit::Add { at, target: Target::Mod(Text::of(id)) };
        card.run(edit(&mut card.files(), List::Favorites, &add)).expect("room");
    }
    let names = card.device().rows().into_iter().map(|(name, _)| name);
    assert_eq!(names.collect::<Vec<_>>(), ["Game 01", "snake", "Game 00"]);
}

/// A page of the style with the most names, and the places at both ends of a window that is read again.
/// Holding OK is only to look at the dolphin, so the words are as they were when the thumb lets go.
#[test]
fn a_held_ok_moves_the_portrait_and_a_press_says_how_it_grows() {
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    device.shell.open("mine.passport", None).expect("a screen");
    device.wait_and(500, &mut |_| {});
    let points = |device: &mut Device| {
        device.shell.look(0).lend(|screen| {
            let ScreenContent::Lines(lines) = screen.content else { panic!("{} has no lines", screen.name) };
            lines.lines.iter().map(|line| line.text.to_owned()).collect::<Vec<_>>()
        })
    };
    let of_level = points(&mut device);
    let (mut pictures, mut frame) = (HashSet::new(), Frame::new());
    device.press_for(Key::Ok, HOLD + 1_000, &mut |device| {
        if device.shell.show_on(&mut frame) {
            // The left part has the dolphin, and the bar with its glint is under it.
            let dots = (16..44).flat_map(|y| (0..36).map(move |x| (x, y)));
            pictures.insert(dots.map(|(x, y)| frame.is_dark(x, y)).collect::<Vec<_>>());
        }
    });
    assert!(pictures.len() > 5, "{}", pictures.len());
    assert_eq!(points(&mut device), of_level);
    device.press_for(Key::Ok, 50, &mut |_| {});
    assert_eq!(device.screen(), "mine.passport.grows");
    device.press_for(Key::Back, 50, &mut |_| {});
    assert_eq!(device.screen(), "mine.passport");
}

#[test]
fn every_arrow_moves_in_every_style_of_the_menu_and_the_other_one_goes_back() {
    let mut card = Card::with(std::iter::empty());
    for (menu, turn) in Menu::ALL.iter().flat_map(|menu| Turn::ALL.map(|turn| (*menu, turn))) {
        if menu == Menu::Tabs {
            continue;
        }
        let mut device = Device::new(System::default(), turn, Language::English);
        device.shell.settings.look.menu = menu;
        device.shell.settings.home.knows_arrows = true;
        device.wait_and(500, &mut |device| card.serve(device));
        card.press(&mut device, &[Key::Ok]);
        assert_eq!(device.screen(), "mine.menu");
        // That one is upright however the device is held, and so are the arrows for whoever looks at it.
        let seen = |key| if menu == Menu::Vertical { turn.key(Turn::Portrait.pressed(key)) } else { key };
        for (there, back) in [(Key::Down, Key::Up), (Key::Right, Key::Left)].map(|(a, b)| (seen(a), seen(b))) {
            let from = device.selected();
            card.press(&mut device, &[there]);
            assert_ne!(device.selected(), from, "{there:?}, {menu:?}, {turn:?}");
            card.press(&mut device, &[back]);
            assert_eq!(device.selected(), from, "{there:?} and {back:?}, {menu:?}, {turn:?}");
        }
    }
}

#[test]
fn a_person_puts_typing_in_the_menu_by_the_name_that_they_know() {
    let mut card = Card::with(std::iter::empty());
    card.run(edit(&mut card.files(), List::Menu, &Edit::Add { at: 0, target: Target::Place(Text::of("badusb")) }))
        .expect("room");
    let mut device = card.device();
    device.shell.open("home.more", None).expect("a screen");
    device.wait_and(500, &mut |device| card.serve(device));
    assert_eq!(device.selected(), "BadUSB");
    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.screen(), "badusb");
}

#[test]
fn each_place_of_a_long_menu_opens_what_it_says() {
    opens_each_place("");
    opens_each_place(&"x".repeat(220));
}

fn opens_each_place(folder: &str) {
    const ROWS: usize = 41;
    let path = |row: usize| format!("/ext/subghz/{folder}/Gone {row:02}.sub").replace("//", "/");
    let mut card = Card::with(std::iter::empty());
    for at in 0..9 {
        card.run(edit(&mut card.files(), List::Menu, &Edit::Remove { at: 8 - at })).expect("room");
    }
    for at in 0..ROWS {
        let target = Target::Thing(Line::of(&path(at)));
        card.run(edit(&mut card.files(), List::Menu, &Edit::Add { at, target })).expect("room");
    }
    for (menu, style, turn) in [
        (Menu::Compact, Style::Compact, Turn::Landscape),
        (Menu::Compact, Style::Compact, Turn::Portrait),
        (Menu::Vertical, Style::Vertical, Turn::Landscape),
    ] {
        let mut device = Device::new(System::default(), turn, Language::English);
        device.shell.settings.look.menu = menu;
        device.shell.settings.home.knows_arrows = true;
        device.wait_and(500, &mut |device| card.serve(device));
        card.press(&mut device, &[Key::Ok]);
        assert_eq!(device.screen(), "mine.menu");
        // No file of them is there, so each says which one it is.
        let mut opened = Vec::new();
        let (count, mut selected) = (ROWS + 4, 0);
        for place in 0..count {
            loop {
                let (launch, about) = (&|_: usize, _: &mut dyn FnMut(Launch<'_>)| {}, About::default());
                let launcher = Launcher { style, count, selected, launch, open: "", empty: "", about };
                let Some((key, _)) = launcher.way(place, turn) else { break };
                selected = launcher.step(Touch::Press(key), turn);
                card.press(&mut device, &[key]);
            }
            card.press(&mut device, &[Key::Ok]);
            opened.push(
                device
                    .shell
                    .look(0)
                    .lend(|screen| screen.title.map_or_else(String::new, |title| title.text.to_owned())),
            );
            let from = device.screen();
            card.press(&mut device, &[Key::Back]);
            assert_eq!(device.screen(), "mine.menu", "Back from {from} at {place}");
        }
        let rows = (1..ROWS).map(|row| format!("Gone {row:02}"));
        let first = ["Gone 00", "Favorites", "Read", "Remotes", "Cards"].map(String::from);
        assert_eq!(opened, first.into_iter().chain(rows).collect::<Vec<_>>(), "{menu:?}, {turn:?}");
        card.press(&mut device, &[Key::Back]);
        assert_eq!(device.screen(), "home.dolphin");
    }
}

#[test]
fn the_dolphin_plays_from_the_card_and_goes_on_where_it_stood() {
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    let ready = SdCard::Ready { serial: 1, has_trash: false };
    let play = |order: Option<Order<Work>>| match order {
        Some(Order { number, work: Work::Home(home::Work::Play(play)), .. }) => Some((number, play)),
        _ => None,
    };
    let home = &mut device.shell.settings.home;
    (home.opens_on, home.knows_arrows) = (OpensOn::Dolphin, true);
    device.shell.sd_card(SdCard::Missing);
    device.press_for(Key::Back, 50, &mut |_| {});
    assert_eq!(device.screen(), "home.dolphin");
    assert!(device.shell.order(|_| Some(1)).is_none(), "there is nothing to play from");
    device.shell.sd_card(ready);
    let (number, first) = play(device.next(|_| Some(1))).expect("there is a card");
    assert_eq!((first.goes_on, first.pace.stay), (None, Stay::AsItSays));

    let stood = Stood { step: 7, rests_for: 900, ends_in: Some(60_000) };
    for piece in [Piece::Begins(Text::of("Waves")), Piece::Shows { is_other: true, speaks: false, stood }] {
        device.shell.tell(number, Told::Found(Found::Home(piece.into())));
    }
    assert!(device.shell.change(number).is_none(), "where it stands is no other work");
    // Any key wakes it, and what is set for it counts at once.
    device.shell.settings.look.next = NextOne::Minute;
    device.press_for(Key::Back, 50, &mut |_| {});
    let (_, now) = play(device.change(number)).expect("it goes on with other values");
    assert_eq!((now.pressed, now.pace.stay), (first.pressed + 1, Stay::Seconds(60)));

    // The clock is over it.
    device.press_for(Key::Left, 50, &mut |_| {});
    assert_eq!(device.screen(), "home.clock");
    assert!(!device.shell.wants(number));
    device.shell.tell(number, Told::Over(Ending::Stopped));
    device.press_for(Key::Back, 50, &mut |_| {});
    let (number, again) = play(device.next(|_| Some(2))).expect("it is there again");
    assert_eq!(
        again.goes_on.map(|paused| (paused.name.as_str().to_owned(), paused.stood)),
        Some(("Waves".into(), stood))
    );

    // A card that is pulled out ends it, and the next one may have other files.
    device.shell.tell(number, Told::Over(Ending::Failed(oxiflipper_protocol::oxi::ProblemCode::NoCard)));
    device.shell.sd_card(SdCard::Missing);
    assert!(device.shell.order(|_| Some(3)).is_none());
    device.shell.sd_card(ready);
    let (_, new) = play(device.next(|_| Some(3))).expect("there is a card");
    assert_eq!(new.goes_on, None);
}

/// It is a picture and not news, so nothing about it lights the device, and in the dark there is nothing to do.
#[test]
fn the_dolphin_moves_behind_the_lock_when_the_person_wants_it_and_sees_it() {
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    device.shell.lock();
    // It has to be held to open the device, so this is only for the light.
    let light = |device: &mut Device| device.press_for(Key::Back, 50, &mut |_| {});
    let begins = |device: &mut Device, number| device.shell.order_beside(|_, _| Some(number)).is_some();
    let give = |device: &mut Device, number, piece: Piece| {
        device.shell.tell(number, Told::Found(Found::Home(piece.into())));
    };
    light(&mut device);
    assert!(!begins(&mut device, 1), "nobody asked for it");
    device.shell.settings.lock_shows.dolphin = true;
    assert!(begins(&mut device, 1));
    let shows = || Piece::Shows { is_other: true, speaks: false, stood: Stood::default() };
    device.wait_and(40_000, &mut |device| give(device, 1, shows()));
    assert!(!device.shell.is_lit() && !device.shell.wants(1) && !begins(&mut device, 2));
    device.shell.tell(1, Told::Over(Ending::Stopped));
    assert!(!device.shell.is_lit() && device.shell.is_locked());

    // It stands still, and is there all the same.
    device.shell.settings.lock_shows.motion = false;
    light(&mut device);
    assert!(begins(&mut device, 2) && device.shell.wants(2));
    let size = Size::new(128, 64).expect("it is the whole display");
    give(&mut device, 2, Piece::Size { size, form: Form::Wide, stays: false });
    give(&mut device, 2, shows());
    assert!(!device.shell.wants(2));
    device.shell.tell(2, Told::Over(Ending::Stopped));
    light(&mut device);
    assert!(!begins(&mut device, 3) && device.shell.is_lit());
}

/// What the bubble of the dolphin says, line by line.
fn bubble(device: &mut Device) -> Vec<(String, bool)> {
    device.shell.look(0).lend(|screen| match screen.content {
        ScreenContent::Lines(said) => {
            said.lines.iter().map(|line| (line.text.to_owned(), line.is_from_outside)).collect()
        }
        _ => Vec::new(),
    })
}

#[test]
fn the_dolphin_says_that_our_files_are_missing_and_ok_goes_to_put_them_back() {
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    let home = &mut device.shell.settings.home;
    (home.opens_on, home.knows_arrows) = (OpensOn::Dolphin, true);
    let ready = SdCard::Ready { serial: 1, has_trash: false };
    device.shell.sd_card(ready);
    device.shell.condition.as_mut().expect("it is known").has_our_files = Some(false);
    let said = bubble(&mut device);
    assert!(!said.is_empty());
    device.press_for(Key::Ok, 50, &mut |_| {});
    assert_eq!(device.screen(), "update.repair");
    // It was said, so OK is for the menu again until another card goes in.
    device.press_for(Key::Back, 50, &mut |_| {});
    assert_eq!((device.screen().as_str(), bubble(&mut device)), ("home.dolphin", Vec::new()));
    device.shell.sd_card(SdCard::Missing);
    device.shell.sd_card(ready);
    device.wait_and(home::SAYS_FOR + 100, &mut |_| {});
    assert_eq!(bubble(&mut device), said);
}

#[test]
fn a_program_reads_the_bubble_of_an_animation_which_makes_no_other_screen() {
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    let home = &mut device.shell.settings.home;
    (home.opens_on, home.knows_arrows) = (OpensOn::Dolphin, true);
    device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    device.press_for(Key::Back, 50, &mut |_| {});
    let order = device.shell.order(|_| Some(1)).expect("there is a card");
    let revision = device.shell.revision();
    let text = oxiflipper_packs::Text::new("Hi!\nI swim").expect("it has room");
    let bubble_of = Bubble { slot: 0, x: 0, y: 0, text, tail: None, first: 0, last: 0, next: Place::START };
    let shows = Piece::Shows { is_other: false, speaks: true, stood: Stood::default() };
    for piece in [Piece::Bubble(Some(bubble_of)), shows] {
        device.shell.tell(order.number, Told::Found(Found::Home(piece.into())));
    }
    assert_eq!(bubble(&mut device), [("Hi!".to_owned(), true), ("I swim".to_owned(), true)]);
    assert_eq!(device.shell.revision(), revision);
}

/// Back goes to the styles again only while the person is still choosing.
#[test]
fn a_style_of_the_menu_can_be_tried_and_the_next_one_chosen() {
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    let press = |device: &mut Device, key| {
        device.press_for(key, 50, &mut |_| {});
        device.wait_and(500, &mut |_| {});
    };
    device.shell.settings.lock.after = LockAfter::Never;
    assert!(device.shell.open("look.menus", None).is_ok());
    device.wait_and(1_000, &mut |_| {});
    for style in [Menu::Dsi, Menu::List] {
        press(&mut device, Key::Down);
        press(&mut device, Key::Ok);
        assert_eq!((device.shell.settings.look.menu, device.screen()), (style, "mine.menu".to_owned()));
        press(&mut device, Key::Right);
        press(&mut device, Key::Back);
        assert_eq!(device.screen(), "look.menus");
    }
    press(&mut device, Key::Ok);
    device.wait_and(70_000, &mut |_| {});
    // The first one lights the display.
    press(&mut device, Key::Back);
    press(&mut device, Key::Back);
    assert_eq!(device.screen(), "home.dolphin");
}
