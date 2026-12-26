// SPDX-License-Identifier: GPL-3.0-only

//! The first screen with a card, from the key to the file. The card is a pretend one, and all else is what runs on the
//! device.

use std::{cell::Cell, future::Future, ops::ControlFlow};

use oxiflipper_area_home as home;
use oxiflipper_catalog::{Found, System, Work};
use oxiflipper_design::{HOLD, Key, Text, Turn};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device as Chip, Tasks};
use oxiflipper_protocol::oxi::ScreenContent;
use oxiflipper_shortcuts::{List, OLD_MENU, each, edit};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Favorites, Language, Order, SdCard, Target, Told, options::Number};

mod device;

use device::Device;

struct Card {
    chip: Chip,
    desks: [Desk; 2],
    jobs: u32,
}

impl Card {
    fn with(paths: impl Iterator<Item = String>) -> Self {
        let chip = Chip::new();
        paths.for_each(|path| chip.card.put(&path, b"Filetype: something"));
        Self { chip, desks: [Desk::new(), Desk::new()], jobs: 0 }
    }

    fn files(&self) -> Files<'_> {
        Files::new(&self.desks[0])
    }

    fn run<T>(&self, work: impl Future<Output = T>) -> T {
        let done = Cell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let mut storage = Storage::new(self.chip.card.clone());
                serve(&mut storage, &[&self.desks[0], &self.desks[1]], &self.chip.clock).await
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
        let begin = |_: &Work| {
            self.jobs += 1;
            Some(self.jobs)
        };
        let Some(Order { number, work, .. }) = device.shell.order(begin) else { return };
        let Work::Home(work) = work else { return };
        let mut all = Vec::new();
        let done = self.run(home::run(&mut self.files(), &work, &System::has_screen, &mut |found| all.push(found)));
        for found in all {
            device.shell.tell(number, Told::Found(Found::Home(found)));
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
fn a_long_shelf_goes_by_whole_and_in_order() {
    // No folder has them in their order, and a capital letter gives no other place.
    let path = |number: usize| match number {
        _ if number.is_multiple_of(2) => format!("infrared/Remote {number:02}.ir"),
        _ => format!("infrared/remote {number:02}.ir"),
    };
    let folders = ["infrared/assets/tv.ir", "infrared/Upstairs/Fan.ir"].map(String::from);
    let mut card = Card::with((0..40).map(|number| path(number * 7 % 40)).chain(folders));
    let mut device = card.device();
    card.press(&mut device, &[Key::Right]);
    assert_eq!(device.screen(), "home.remotes");
    let is_at = |device: &mut Device, number: usize| {
        let name = number.checked_sub(1).map_or("upstairs".into(), |number| format!("remote {number:02}"));
        assert_eq!(selected(device, number).to_lowercase(), name);
    };
    for number in 0..=40 {
        is_at(&mut device, number);
        card.press(&mut device, &[Key::Down]);
    }
    // It goes round, and back the same way.
    is_at(&mut device, 0);
    for number in (0..=40).rev() {
        card.press(&mut device, &[Key::Up]);
        is_at(&mut device, number);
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
    assert_eq!(device.screen(), "home.gone");
    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.screen(), "home.removed");
    assert_eq!(text(&card), "/ext/infrared/TV.ir\n/ext/nfc/Office.nfc\n");
    card.press(&mut device, &[Key::Ok]);
    assert_eq!((device.screen().as_str(), selected(&mut device, 0).as_str()), ("home.favorites", "Gate"));
    assert_eq!(text(&card), theirs);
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
        device.shell.open("home.edit.menu", None).expect("a screen");
        device.wait_and(500, &mut |device| card.serve(device));
    };
    let first = menu(&mut card, &mut device);

    // An action, which goes to the end.
    edits(&mut card, &mut device);
    card.press(&mut device, &[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(device.screen(), "home.edit.action");
    let added = device.selected();
    card.press(&mut device, &[Key::Ok]);
    assert_eq!((device.screen().as_str(), device.selected()), ("home.edit.menu", added.clone()));

    // Carried to the first place, over the end of the list: one further up is the last one again.
    card.press(&mut device, &[Key::Ok, Key::Ok]);
    assert_eq!(device.screen(), "home.edit.move");
    first.iter().for_each(|_| card.press(&mut device, &[Key::Up]));
    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.selected(), added);
    // The one after it goes away.
    card.press(&mut device, &[Key::Down, Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(device.screen(), "home.removed");
    let without: Vec<_> = [&added].into_iter().chain(&first[1..]).cloned().collect();
    assert_eq!(menu(&mut card, &mut device), without);

    edits(&mut card, &mut device);
    card.press(&mut device, &[Key::Up, Key::Ok]);
    assert_eq!(device.screen(), "home.edit.reset");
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
    assert_eq!(device.screen(), "home.news");
    // It is there for whoever turned the device off before the end.
    assert!(card.chip.card.file(UNTOLD).is_some());

    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.screen(), "home.news.picture");
    let first = device.shell.draw().clone();
    card.press(&mut device, &[Key::Right]);
    assert!(device.shell.draw().clone() != first);
    card.press(&mut device, &[Key::Left]);
    assert!(device.shell.draw().clone() == first);
    card.press(&mut device, &[Key::Ok, Key::Right]);
    assert_eq!(device.screen(), "home.news.picture");
    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.screen(), "home.favorites");

    device.wait_and(500, &mut |device| card.serve(device));
    assert!([UNTOLD, PICTURES].iter().all(|path| card.chip.card.file(path).is_none()));
    assert_eq!(card.start().screen(), "home.favorites");
}

#[test]
fn a_file_of_pictures_that_is_broken_is_nothing_to_show() {
    let whole = slides(2);
    let short = whole[..whole.len() - 1].to_vec();
    for file in [b"something else".to_vec(), whole[..7].to_vec(), slides(0), whole[..8].to_vec()] {
        let mut card = Card::with([].into_iter());
        card.chip.card.put(PICTURES, &file);
        assert_eq!(card.start().screen(), "home.favorites");
        assert_eq!(card.chip.card.file(PICTURES), None);
    }
    // It ends where the file does.
    let mut card = Card::with([].into_iter());
    card.chip.card.put(PICTURES, &short);
    let mut device = card.start();
    assert_eq!(device.screen(), "home.news.picture");
    card.press(&mut device, &[Key::Ok]);
    assert_eq!(device.screen(), "home.favorites");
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
    for (result, screen) in [("done", "home.favorites"), ("failed", "home.news.failed")] {
        let mut card = Card::with([].into_iter());
        card.updated(result);
        let mut device = card.device();
        device.shell.welcome();
        assert_eq!(device.screen(), "home.start.language");
        card.press(&mut device, &[Key::Back]);
        device.wait_and(500, &mut |device| card.serve(device));
        assert_eq!(device.screen(), screen);
    }
}
