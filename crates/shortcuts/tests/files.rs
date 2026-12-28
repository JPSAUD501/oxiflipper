// SPDX-License-Identifier: GPL-3.0-only

//! The files that the other firmware wrote, and what it finds in them after a change made here.

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::ops::ControlFlow;

use oxiflipper_design::{Key, Line, Text};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_shortcuts::{List, bring, each, edit, keep_arrows};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Arrow, Edit, Target};

struct Room {
    device: Device,
    desks: [Desk; 2],
}

impl Room {
    fn with(all: &[(&str, &[u8])]) -> Self {
        let device = Device::new();
        all.iter().for_each(|(path, bytes)| device.card.put(path, bytes));
        Self { device, desks: [Desk::new(), Desk::new()] }
    }

    fn files(&self) -> Files<'_> {
        Files::new(&self.desks[0])
    }

    fn run<T>(&self, work: impl Future<Output = T>) -> T {
        let done = Cell::new(None);
        {
            let mut tasks = Tasks::new();
            tasks.add(async {
                let storage = RefCell::new(Storage::new(self.device.card.clone()));
                serve(
                    async || storage.borrow_mut(),
                    &[&self.desks[0], &self.desks[1]],
                    Box::leak(Box::default()),
                    &self.device.clock,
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

    fn rows(&self, list: List) -> Vec<String> {
        let mut rows = Vec::new();
        let add = |_, target: Target| {
            let (kind, to) = target.parts();
            rows.push(format!("{kind} {to}"));
            ControlFlow::Continue(())
        };
        self.run(each(&mut self.files(), list, add)).expect("a card");
        rows
    }

    fn edit(&self, list: List, change: &Edit) {
        self.run(edit(&mut self.files(), list, change)).expect("room");
    }

    fn text(&self, path: &str) -> String {
        String::from_utf8(self.device.card.file(path).expect("it is there")).expect("text")
    }
}

fn place(name: &str) -> Target {
    Target::Place(Text::whole(name).expect("it fits"))
}

#[test]
fn favorites_go_between_both_firmwares() {
    let theirs = b"/ext/nfc/Office.nfc\n/app:u2f/U2F Token\r\n\n/ext/subghz/Gate.sub";
    let room = Room::with(&[("favorites.txt", theirs)]);
    room.edit(List::Favorites, &Edit::Add { at: 1, target: place("infrared.learn") });
    room.edit(List::Favorites, &Edit::Shift { from: 3, to: 0 });
    assert_eq!(room.text("favorites.txt"), "/ext/subghz/Gate.sub\n/ext/nfc/Office.nfc\n/app:u2f/U2F Token\n");

    room.device.card.put("favorites.txt", b"/app:u2f/U2F Token\n/ext/nfc/Office.nfc\n/ext/nfc/New.nfc\n");
    let rows = room.rows(List::Favorites);
    let expected = ["place login", "thing /ext/nfc/Office.nfc", "place infrared.learn", "thing /ext/nfc/New.nfc"];
    assert_eq!(rows, expected);

    let [from, to] = ["/ext/nfc", "/ext/nfc/old"].map(Line::of);
    room.edit(List::Favorites, &Edit::Moved { from, to });
    assert_eq!(room.text("favorites.txt"), "/app:u2f/U2F Token\n/ext/nfc/old/Office.nfc\n/ext/nfc/old/New.nfc\n");
}

#[test]
fn a_menu_of_before_is_found_by_its_names_of_then() {
    let room = Room::with(&[(".config/xtreme_menu.txt", b"MenuAppList Version 0\nSubGHz\nRFID\nsnake_game\nApps\n")]);
    room.run(bring(&mut room.files())).expect("a card");
    let expected = [
        "place subghz.signals",
        "place computer",
        "place rfid",
        "mod snake_game",
        "place mods",
        "place mods.games",
        "place files",
    ];
    assert_eq!(room.rows(List::Menu), expected);
    room.edit(List::Menu, &Edit::Remove { at: 3 });
    room.edit(List::Menu, &Edit::Remove { at: 5 });
    assert_eq!(room.text(".int/.mainmenu_apps.txt"), "MenuAppList Version 1\nSub-GHz\n125 kHz RFID\nApps\n");
    let expected = ["place subghz.signals", "place computer", "place rfid", "place mods", "place mods.games"];
    assert_eq!(room.rows(List::Menu), expected);
}

#[test]
fn an_arrow_that_the_other_firmware_has_no_words_for_is_ours_alone() {
    let mut old = vec![0; 8 + 8 * 64];
    old[8..15].copy_from_slice(b"Archive");
    old[8 + 64..8 + 64 + 6].copy_from_slice(b"SubGHz");
    old[2] = old[8..].iter().fold(0, |sum: u8, byte| sum.wrapping_add(*byte));
    [old[0], old[1]] = [0x14, 1];
    let room = Room::with(&[(".int/.desktop.keybinds", &old)]);
    let arrow = |key, is_held| Arrow { key, is_held };

    let mut arrows = room.run(bring(&mut room.files())).expect("a card").arrows;
    assert_eq!(arrows.get(arrow(Key::Up, false)), Some(&place("files")));
    assert_eq!(arrows.get(arrow(Key::Down, false)), Some(&place("subghz.signals")));
    assert_eq!(arrows.get(arrow(Key::Left, true)), None);

    arrows.set(arrow(Key::Up, false), Some(place("home.read")));
    arrows.set(arrow(Key::Left, true), Some(place("nfc")));
    room.run(keep_arrows(&mut room.files(), &arrows)).expect("room");
    let theirs = room.text(".int/.desktop_keybinds.txt");
    assert!(
        theirs.starts_with("PressUp: Archive\nPressDown: Sub-GHz\n") && theirs.ends_with("HoldLeft: NFC\n"),
        "{theirs}"
    );
    let arrows = room.run(bring(&mut room.files())).expect("a card").arrows;
    assert_eq!(arrows.get(arrow(Key::Up, false)), Some(&place("home.read")));
}
