// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Content, Icon, Message, Picture, Touch, Turn, View};
use oxiflipper_kit::{
    About, App, Both, Card, Change, Copying, Entry, Erasing, Group, Language, NewDisk, Origin, Right, Rights, Scene,
    Walk, With,
};
use oxiflipper_stage::{Slot, Stage};

use crate::Crossed;

const ABOUT: About = About {
    id: "mover",
    name: Both { english: "Mover", portuguese: "Mover" },
    purpose: Both { english: "Moves", portuguese: "Move" },
    group: Group::Tools,
    folder: "mover",
    old_folder: None,
    origin: Origin::Behavior { source: "", authors: "" },
};

/// Does all that takes more than one call of the card, and writes down what it heard.
struct Mover {
    copying: Copying,
    erasing: Erasing,
    walk: Walk,
    disk: NewDisk,
    is_over: bool,
}

impl App for Mover {
    const ABOUT: About = ABOUT;
    const RIGHTS: Rights = Rights::NONE.with(Right::AllFiles);
    const SCENES: &'static [Scene] = &[];

    fn open(_: Option<&str>, with: &mut With<'_>) -> Self {
        let name = with.new_name("Copy");
        Self {
            copying: Copying::new("/ext/shop", name.as_str()).expect("short names"),
            erasing: Erasing::new("old").expect("a short name"),
            walk: Walk::new("/ext").expect("a short name"),
            disk: NewDisk::new("disk.img", 300_000, "", 1).expect("a size of a disk"),
            is_over: false,
        }
    }

    fn show(&self, _: Language, show: &mut dyn FnMut(&View<'_>)) {
        show(&View::new(
            "Mover",
            Content::Message(Message {
                picture: Picture::Icon(Icon::Info),
                heading: "Moves",
                body: "",
                progress: None,
            }),
        ));
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut With<'_>) -> Change {
        Change::Stay
    }

    fn back(&mut self, _: &mut With<'_>) -> Option<Change> {
        None
    }

    fn wakes(&self) -> Option<u32> {
        (!self.is_over).then_some(0)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let files = &mut *with.files;
        let mut found = String::new();
        let mut each = |folder: &str, entry: Entry<'_>| {
            found += &format!("{folder} {entry:?}\n");
            true
        };
        let has_more = self.copying.step(files).expect("a card")
            || self.erasing.step(files).expect("a card")
            || self.disk.step(files).expect("a card")
            || self.walk.step(files, 5, &mut each).expect("a card");
        if !has_more {
            found += &format!("{:?}", files.space());
            self.is_over = true;
        }
        if !found.is_empty() {
            files.shorten("log.txt", 100_000).or_else(|_| files.add("log.txt", b"")).expect("a card");
            files.add("log.txt", found.as_bytes()).expect("a card");
        }
        Change::Progress
    }
}

#[test]
fn work_in_many_pieces_crosses_as_it_is() {
    let mut slot = Slot::new(Card::In(&[]));
    for number in 0..9 {
        slot.put(&format!("old/{number}.txt"), b"old");
        slot.put(&format!("/ext/shop/{number}.txt"), &vec![number; 1000 * usize::from(number)]);
    }
    fn play<A: App + 'static>(slot: Slot) -> Slot {
        let mut stage = Stage::<A>::new(slot, Language::English, Turn::Landscape);
        while stage.app().wakes().is_some() {
            stage.wait(100);
        }
        stage.slot().clone()
    }
    let (here, crossed) = (play::<Mover>(slot.clone()), play::<Crossed<Mover>>(slot));
    // A folder of nine files, the disk and the log.
    assert_eq!(here.names().count(), 11);
    assert!(here.names().eq(crossed.names()));
    here.names().for_each(|name| assert!(here.bytes(name) == crossed.bytes(name), "{name}"));
}
