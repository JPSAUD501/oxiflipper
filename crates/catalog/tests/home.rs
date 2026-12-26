// SPDX-License-Identifier: GPL-3.0-only

//! The first screen with a card, from the key to the file. The card is a pretend one, and all else is what runs on the
//! device.

use std::{
    cell::{Cell, RefCell},
    future::Future,
    ops::ControlFlow,
};

use oxiflipper_animations::Piece;
use oxiflipper_area_home as home;
use oxiflipper_catalog::{Found, System, Work};
use oxiflipper_design::{About, HOLD, Key, Launch, Launcher, Line, Style, Text, Touch, Turn};
use oxiflipper_files::Place;
use oxiflipper_packs::{Bubble, Stay, Stood};
use oxiflipper_ports::{Desk, Files, Slot, mods::Mods, serve};
use oxiflipper_pretend::{Device as Chip, Tasks};
use oxiflipper_protocol::oxi::ScreenContent;
use oxiflipper_shortcuts::{List, each, edit};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{
    Edit, Ending, Language, Order, SdCard, Target, Told,
    settings::{Menu, NextOne, OpensOn},
};

mod device;
mod shelf;

use device::Device;
use shelf::Pretend;

struct Card {
    chip: Chip,
    desks: [Desk; 2],
    mods: Pretend,
    jobs: u32,
}

impl Card {
    fn with(paths: impl Iterator<Item = String>) -> Self {
        let chip = Chip::new();
        paths.for_each(|path| chip.card.put(&path, b"Filetype: something"));
        Self { chip, desks: [Desk::new(), Desk::new()], mods: Pretend::new(), jobs: 0 }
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
                serve(async || storage.borrow_mut(), &[&self.desks[0], &self.desks[1]], &self.chip.clock).await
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
        while let Some(change) = device.shell.favorites.next().cloned() {
            self.run(edit(&mut self.files(), List::Favorites, &change)).expect("room");
            device.shell.favorites.is_done();
        }
        let begin = |_: &Work| {
            self.jobs += 1;
            Some(self.jobs)
        };
        let Some(Order { number, work, .. }) = device.shell.order(begin) else { return };
        let Work::Home(work) = work else { return };
        let mut all = Vec::new();
        let (files, mods) = (&mut self.files(), &mut Mods::new(&self.mods));
        let done = self.run(home::run(files, mods, &work, &System::has_screen, &mut |found| all.push(found)));
        for found in all {
            device.shell.tell(number, Told::Found(Found::Home(found)));
        }
        device.shell.tell(number, Told::Over(done.map_or_else(Ending::Failed, |()| Ending::Done)));
    }

    /// The device with this card in, and its favorites known.
    fn device(&mut self) -> Device {
        let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
        let mut favorites = Vec::new();
        let add = |_, target| {
            favorites.push(target);
            ControlFlow::Continue(())
        };
        self.run(each(&mut self.files(), List::Favorites, add)).expect("a card");
        device.shell.favorites.fill(favorites.into_iter());
        device.wait_and(500, &mut |device| self.serve(device));
        device
    }

    fn press(&mut self, device: &mut Device, keys: &[Key]) {
        keys.iter().for_each(|key| device.press_for(*key, 50, &mut |device| self.serve(device)));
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
    let mut card = Card::with((0..40).map(|number| path(number * 7 % 40)));
    let mut device = card.device();
    card.press(&mut device, &[Key::Right]);
    assert_eq!(device.screen(), "home.remotes");
    let is_at = |device: &mut Device, number: usize| {
        assert_eq!(selected(device, number).to_lowercase(), format!("remote {number:02}"));
    };
    for number in 0..40 {
        is_at(&mut device, number);
        card.press(&mut device, &[Key::Down]);
    }
    // It goes round, and back the same way.
    is_at(&mut device, 0);
    for number in (0..40).rev() {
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
#[test]
fn each_place_of_a_long_menu_opens_what_it_says() {
    const ROWS: usize = 41;
    let path = |row: usize| format!("/ext/subghz/Gone {row:02}.sub");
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
        assert_eq!(device.screen(), "home.menu");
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
            assert_eq!(device.screen(), "home.menu", "Back from {from} at {place}");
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
    let (number, first) = play(device.shell.order(|_| Some(1))).expect("there is a card");
    assert_eq!((first.goes_on, first.pace.stay), (None, Stay::AsItSays));

    let stood = Stood { step: 7, rests_for: 900, ends_in: Some(60_000) };
    for piece in [Piece::Begins(Text::of("Waves")), Piece::Shows { is_other: true, speaks: false, stood }] {
        device.shell.tell(number, Told::Found(Found::Home(piece.into())));
    }
    assert!(device.shell.change(number).is_none(), "where it stands is no other work");
    // Any key wakes it, and what is set for it counts at once.
    device.shell.settings.look.next = NextOne::Minute;
    device.press_for(Key::Back, 50, &mut |_| {});
    let (_, now) = play(device.shell.change(number)).expect("it goes on with other values");
    assert_eq!((now.pressed, now.pace.stay), (first.pressed + 1, Stay::Seconds(60)));

    // The clock is over it.
    device.press_for(Key::Left, 50, &mut |_| {});
    assert_eq!(device.screen(), "home.clock");
    assert!(!device.shell.wants(number));
    device.shell.tell(number, Told::Over(Ending::Stopped));
    device.press_for(Key::Back, 50, &mut |_| {});
    let (number, again) = play(device.shell.order(|_| Some(2))).expect("it is there again");
    assert_eq!(
        again.goes_on.map(|paused| (paused.name.as_str().to_owned(), paused.stood)),
        Some(("Waves".into(), stood))
    );

    // A card that is pulled out ends it, and the next one may have other files.
    device.shell.tell(number, Told::Over(Ending::Failed(oxiflipper_protocol::oxi::ProblemCode::NoCard)));
    device.shell.sd_card(SdCard::Missing);
    assert!(device.shell.order(|_| Some(3)).is_none());
    device.shell.sd_card(ready);
    let (_, new) = play(device.shell.order(|_| Some(3))).expect("there is a card");
    assert_eq!(new.goes_on, None);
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
    let said = [("Files", false), ("missing", false), ("OK repairs", false)].map(|(line, is)| (line.to_owned(), is));
    assert_eq!(bubble(&mut device), said);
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
