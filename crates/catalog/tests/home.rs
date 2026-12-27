// SPDX-License-Identifier: GPL-3.0-only

//! The first screen with a card, from the key to the file. The card is a pretend one, and all else is what runs on the
//! device.

use std::{
    cell::{Cell, RefCell},
    future::Future,
    ops::ControlFlow,
};

use oxiflipper_area_home as home;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{HOLD, Key, Turn};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device as Chip, Tasks};
use oxiflipper_protocol::oxi::ScreenContent;
use oxiflipper_shortcuts::{List, each, edit};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Order, Ticket, Told, options::Number};

mod device;

use device::{Device, System};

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
        while let Some(change) = device.shell.favorites.next().cloned() {
            self.run(edit(&mut self.files(), List::Favorites, &change)).expect("room");
            device.shell.favorites.is_done();
        }
        let begin = |_: &Ticket| {
            self.jobs += 1;
            Some(self.jobs)
        };
        let Some(Order { number, work, .. }) = device.next(begin) else { return };
        let Work::Home(work) = work else { return };
        let mut all = Vec::new();
        let done = self.run(home::run(&mut self.files(), &work, &System::has_screen, &mut |found| all.push(found)));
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
