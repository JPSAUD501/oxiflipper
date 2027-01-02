// SPDX-License-Identifier: GPL-3.0-only

//! The home of a person while cards come and go, and what is on the card after it.

use std::cell::{Cell, RefCell};
use std::future::poll_fn;
use std::ops::ControlFlow;
use std::task::Poll;

use oxiflipper_design::{Key, Line, Text};
use oxiflipper_ports::{Desk, Files, Slot, WakerSlot, serve};
use oxiflipper_pretend::{Boxes, Device, Tasks};
use oxiflipper_services::{
    calendar::Stamp,
    record::{Cause, DEPTH, Facts, Fault, RadioCore, Record, Registers},
};
use oxiflipper_shortcuts::{Errand, Home, List, Table, Waiting, each, waits};
use oxiflipper_storage::{Error, Fault as Broken, Storage};
use oxiflipper_ui::{Arrow, AtHome, Deed, Dolphin, Favorites, Group, Target};

const HELD_UP: Arrow = Arrow { key: Key::Up, is_held: true };
/// In seconds since 1970.
const NOW: u64 = 1_790_000_000;

#[derive(Default)]
struct Room {
    device: Device,
    desks: [Desk; 2],
    boxes: Boxes,
    table: Table<Boxes>,
    /// The serial number of the one that comes next, or that there is none.
    news: Cell<Option<Option<u32>>>,
    keeper: WakerSlot,
    /// How often something else was to be done with a card.
    others: Cell<usize>,
}

#[derive(Default)]
struct Screens {
    home: Home,
    favorites: Favorites,
    at_home: AtHome,
    troubles: Vec<Error>,
}

impl Room {
    fn with(all: &[(&str, &[u8])]) -> Self {
        let boxes = Boxes::default();
        let room = Self { table: Table::new(boxes.clone()), boxes, ..Self::default() };
        all.iter().for_each(|(path, bytes)| room.device.card.put(path, bytes));
        room
    }

    /// The one that has the card, and the one that has the files of home.
    fn tasks(&self) -> Tasks<'_> {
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
            let does = async |errand: Errand<'_>| errand.run(&mut Files::new(&self.desks[0])).await;
            let also = async || self.others.set(self.others.get() + 1);
            self.table.keep(async || self.next().await, does, also).await
        });
        tasks
    }

    async fn next(&self) -> Option<u32> {
        let card = poll_fn(|cx| {
            self.keeper.register(cx.waker());
            self.news.take().map_or(Poll::Pending, Poll::Ready)
        })
        .await;
        if card.is_some() {
            Slot::new(&self.desks[1]).mount().await.expect("a card");
        }
        card
    }

    fn card(&self, serial: Option<u32>) {
        match serial {
            Some(_) => self.device.card.put_in(),
            None => self.device.card.pull_out(),
        }
        self.news.set(Some(serial));
        self.keeper.wake();
    }

    fn text(&self, path: &str) -> String {
        String::from_utf8(self.device.card.file(path).unwrap_or_default()).expect("text")
    }

    /// Does one thing with the files, without the task.
    fn files<T>(&self, work: impl AsyncFnOnce(&mut Files<'_>) -> T) -> T {
        let done = Cell::new(None);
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
            done.set(Some(work(&mut Files::new(&self.desks[0])).await));
        });
        tasks.settle();
        done.take().expect("it ends")
    }

    fn rows(&self, list: List) -> Vec<String> {
        let mut rows = Vec::new();
        let add = |_, target: Target| {
            rows.push(target.parts().1.to_owned());
            ControlFlow::Continue(())
        };
        self.files(async |files| each(files, list, add).await).expect("a card");
        rows
    }
}

impl Screens {
    fn look(&mut self, room: &Room) {
        self.troubles.extend(self.home.look(&room.table, &mut self.favorites, &mut self.at_home));
    }

    /// Until nothing more happens.
    fn settle(&mut self, room: &Room, tasks: &mut Tasks<'_>) {
        for _ in 0..12 {
            tasks.settle();
            self.look(room);
        }
    }
}

fn place(name: &str) -> Target {
    Target::Place(Text::whole(name).expect("it fits"))
}

fn thing(path: &str) -> Target {
    Target::Thing(Line::of(path))
}

#[test]
fn what_the_person_chose_comes_with_the_card_and_goes_back_to_it() {
    let room = Room::with(&[("favorites.txt", b"/ext/nfc/Office.nfc\n/ext/subghz/Gate.sub\n")]);
    let (mut screens, mut tasks) = (Screens::default(), room.tasks());
    screens.settle(&room, &mut tasks);
    assert_eq!(screens.favorites.add(place("nfc"), None).ok(), None, "nothing can be kept without a card");

    room.card(Some(1));
    screens.settle(&room, &mut tasks);
    assert_eq!((screens.favorites.count(), screens.at_home.menu.count(), room.others.get()), (2, 9, 1));

    // Faster than the card.
    screens.favorites.add(place("infrared.learn"), Some(1)).expect("room");
    screens.favorites.moved(&Line::of("/ext/nfc"), &Line::of("/ext/nfc/old"), true).expect("room");
    screens.at_home.menu.remove_row(0).expect("a row");
    screens.at_home.arrows.set(HELD_UP, Some(place("home.cards")));
    screens.at_home.dolphin.did(Deed::Read(Group::Nfc), NOW);
    screens.settle(&room, &mut tasks);
    // The rows of what was in a folder are known again only when the file was read.
    assert_eq!(screens.favorites.row(&thing("/ext/nfc/old/Office.nfc")), Some(0));
    assert_eq!(screens.troubles, []);
    drop(tasks);

    let expected = ["/ext/nfc/old/Office.nfc", "infrared.learn", "/ext/subghz/Gate.sub"];
    assert_eq!(room.rows(List::Favorites), expected);
    assert_eq!(room.rows(List::Menu)[0], "mods.games");
    // Another start.
    let mut again = Screens::default();
    let mut tasks = room.tasks();
    room.card(Some(1));
    again.settle(&room, &mut tasks);
    assert_eq!(again.at_home.arrows.get(HELD_UP), Some(&place("home.cards")));
    assert_eq!(again.at_home.dolphin, screens.at_home.dolphin);
}

#[test]
fn without_the_card_the_rest_goes_on_and_only_that_card_gets_it() {
    let room = Room::with(&[("favorites.txt", b"/ext/nfc/Office.nfc\n")]);
    let (mut screens, mut tasks) = (Screens::default(), room.tasks());
    room.card(Some(1));
    screens.at_home.dolphin.did(Deed::Read(Group::Nfc), NOW);
    screens.settle(&room, &mut tasks);
    let first = room.device.card.file(".int/.dolphin.state").expect("a card without one gets that of the device");

    room.card(None);
    screens.settle(&room, &mut tasks);
    assert!(!screens.favorites.is_there() && !screens.at_home.menu.is_there());
    screens.at_home.dolphin.did(Deed::Saved(Group::Nfc), NOW);
    screens.at_home.arrows.set(HELD_UP, Some(place("nfc")));
    screens.settle(&room, &mut tasks);

    room.card(Some(1));
    screens.settle(&room, &mut tasks);
    assert_eq!((screens.favorites.count(), screens.at_home.dolphin.points()), (1, 6));
    assert_eq!(screens.at_home.arrows.get(HELD_UP), Some(&place("nfc")));
    assert_ne!(room.device.card.file(".int/.dolphin.state").as_ref(), Some(&first));

    // Another card has its own, and what waited for the first is not for it.
    room.card(None);
    screens.settle(&room, &mut tasks);
    screens.at_home.dolphin.did(Deed::Saved(Group::Rfid), NOW);
    room.device.card.put_in();
    room.device.card.put(".int/.dolphin.state", &first);
    room.card(Some(2));
    screens.settle(&room, &mut tasks);
    assert_eq!(screens.at_home.dolphin.points(), 3);
    assert_eq!(room.device.card.file(".int/.dolphin.state"), Some(first));
    assert_eq!(screens.troubles, []);
}

#[test]
fn a_change_for_one_card_is_never_written_to_another() {
    let room = Room::with(&[("favorites.txt", b"/ext/nfc/Office.nfc\n")]);
    let (mut screens, mut tasks) = (Screens::default(), room.tasks());
    room.card(Some(1));
    screens.settle(&room, &mut tasks);
    for steps in 0..60 {
        screens.favorites.remove_row(0).expect("a row");
        screens.look(&room);
        for _ in 0..steps {
            tasks.step();
        }
        // It is out for so short that the screens do not notice.
        room.card(None);
        tasks.settle();
        room.device.card.put_in();
        let theirs = b"/ext/nfc/Other.nfc\n/ext/nfc/Home.nfc\n";
        for path in ["favorites.txt", "oxiflipper/home.txt"] {
            room.device.card.put(path, if path == "favorites.txt" { theirs } else { b"" });
        }
        room.card(Some(steps));
        screens.settle(&room, &mut tasks);
        assert_eq!(room.text("favorites.txt").as_bytes(), theirs, "after {steps} steps");
        assert_eq!((screens.favorites.count(), screens.favorites.next()), (2, None));
    }
}

#[test]
fn what_finds_no_room_goes_there_as_soon_as_there_is_some() {
    let room = Room::with(&[("favorites.txt", b"/ext/nfc/Office.nfc\n")]);
    let (mut screens, mut tasks) = (Screens::default(), room.tasks());
    room.boxes.set_full(true);
    room.card(Some(1));
    screens.settle(&room, &mut tasks);
    assert!(!screens.favorites.is_there());
    room.boxes.set_full(false);
    screens.settle(&room, &mut tasks);
    assert_eq!(screens.favorites.count(), 1);

    room.boxes.set_full(true);
    screens.favorites.add(place("nfc"), None).expect("room");
    screens.at_home.arrows.set(HELD_UP, Some(place("nfc")));
    screens.settle(&room, &mut tasks);
    assert_eq!(room.text("favorites.txt"), "/ext/nfc/Office.nfc\n");
    room.boxes.set_full(false);
    screens.settle(&room, &mut tasks);
    assert_eq!((room.rows(List::Favorites).len(), screens.favorites.next()), (2, None));
    assert!(room.text("oxiflipper/home.txt").contains(": place nfc\n"));
    assert_eq!(screens.troubles, []);
}

#[test]
fn what_the_card_does_not_take_is_said_and_the_list_is_as_the_card_has_it() {
    let room = Room::with(&[("favorites.txt", b"/ext/nfc/Office.nfc\n")]);
    let (mut screens, mut tasks) = (Screens::default(), room.tasks());
    room.card(Some(1));
    screens.settle(&room, &mut tasks);

    room.device.card.fail_after(0, Broken::Damaged);
    screens.favorites.add(place("nfc"), None).expect("room");
    screens.at_home.dolphin.did(Deed::Read(Group::Nfc), NOW);
    screens.settle(&room, &mut tasks);
    assert_eq!(screens.troubles.len(), 2, "each is said once: {:?}", screens.troubles);
    assert_eq!(screens.favorites.row(&place("nfc")), None);

    room.device.card.heal();
    screens.favorites.add(place("nfc"), None).expect("room");
    screens.at_home.dolphin.did(Deed::Read(Group::Nfc), NOW);
    screens.settle(&room, &mut tasks);
    assert_eq!((screens.troubles.len(), screens.favorites.count()), (2, 2));
    let state = room.device.card.file(".int/.dolphin.state").expect("it is there");
    assert!(state.ends_with(&screens.at_home.dolphin.write()) && state.len() == 8 + Dolphin::SIZE);
}

fn facts(cause: Cause) -> Facts<'static> {
    Facts {
        cause,
        uptime: 3 * 3600 + 12 * 60 + 5,
        stack_left: 41_216,
        registers: Registers {
            general: core::array::from_fn(|at| at as u32),
            stack: 0x2000_ff00,
            caller: 0x0800_1235,
            at: 0x0801_a2c4,
            status: 0x2100_0000,
        },
        trail: core::array::from_fn(|at| if at < 9 { 0x0800_0101 } else { 0 }),
        version: "0.1.0",
        build: 0,
        place: "",
        message: "",
        doing: "infrared.send",
        memory_left: Some(1_001_009),
        radio_core: RadioCore::Running,
    }
}

#[test]
fn the_report_of_a_crash_has_the_lines_that_home_shows() {
    let room = Room::default();
    let when = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 2, second: 7 };
    let kept = |record: &Record| {
        room.files(async |files| Errand::Crash(record, when).run(files).await).expect("a card");
        assert_eq!(room.device.card.names("oxiflipper/crashes"), ["2026-12-25 14-02-07.txt"]);
        room.text("oxiflipper/crashes/2026-12-25 14-02-07.txt")
    };
    let mut record = Record::EMPTY;
    let mut written = |facts: &Facts<'_>| {
        record.write(facts);
        kept(&record)
    };
    assert_eq!(
        written(&facts(Cause::Fault(Fault { status: 0x82, address: Some(0x10) }))),
        "Doing: infrared.send\n\
         Reason: went through a null pointer, status 0x00000082, address 0x00000010\n\
         Where: 0801a2c4\n\
         Version of the firmware: 0.1.0\n\
         On for: 3 h 12 min\n\
         Stack left: 41,216\n\
         Memory free: 1,001,009\n\
         Bluetooth core: running\n\
         Registers: 00000000 00000001 00000002 00000003 00000004 00000005 00000006 00000007 00000008 00000009 \
         0000000a 0000000b\n\
         R12, stack, caller, place, status: 0000000c 2000ff00 08001235 0801a2c4 21000000\n\
         Callers: 08000101 08000101 08000101 08000101 08000101 08000101 08000101 08000101\n\
         Callers: 08000101\n"
    );
    let place = "0001a2c4 infrared-saving";
    let panic = Facts { place, build: 0x1a2b_3c4d, trail: [0; DEPTH], uptime: 59, ..facts(Cause::Panic) };
    assert!(written(&panic).starts_with(
        "Doing: infrared.send\nReason: panic\nWhere: 0001a2c4 infrared-saving\n\
         Version of the firmware: 0.1.0, build 1a2b3c4d\n"
    ));
    // What an older version kept can be of more than one line, and would else be read as a line of its own.
    let (message, place) = ("no room\r\nStack left: none\n", "areas/home/src/lib.rs:88");
    let older = Facts { message, place, build: 0, ..panic };
    assert!(written(&older).starts_with(
        "Doing: infrared.send\nReason: no room  Stack left: none \nWhere: areas/home/src/lib.rs:88\n\
         Version of the firmware: 0.1.0\n"
    ));
    record.write_silent_hang("0.1.0");
    let silent = kept(&record);
    assert_eq!(silent.lines().count(), 2, "{silent}");
}

#[test]
fn what_waits_to_be_saved_is_found_in_one_go() {
    let room = Room::with(&[("infrared/.draft.ir", b""), ("lfrfid/.draft.rfid", b"a card"), ("subghz/.heard", b"1")]);
    let found = room.files(async |files| waits(files).await).expect("a card");
    let there: Vec<_> =
        Waiting::ALL.into_iter().zip(found).filter_map(|(one, is_there)| is_there.then_some(one)).collect();
    assert_eq!(there, [Waiting::Heard, Waiting::Rfid]);
}
