// SPDX-License-Identifier: GPL-3.0-only

//! The first screen while the card comes and goes. Who keeps the card and the screens the same is what runs on the device,
//! step by step beside the screens, and the card is one of Momentum.

use std::{
    cell::{Cell, RefCell},
    future::poll_fn,
    task::Poll,
};

use oxiflipper_area_home::{self as home, mine};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Text as Name, Turn};
use oxiflipper_ports::{Desk, Files, Folder, Slot, WakerSlot, mods::Mods, serve};
use oxiflipper_pretend::{Device as Chip, Mods as Shelf, Tasks};
use oxiflipper_protocol::oxi::{ProblemCode, ScreenContent};
use oxiflipper_services::{
    Text,
    calendar::Stamp,
    record::{Cause, DEPTH, Fault, RadioCore, Record, Registers},
};
use oxiflipper_shortcuts::{Home, Often, Seldom, Table};
use oxiflipper_storage::{Error, Storage};
use oxiflipper_ui::{Ending, Language, Order, SdCard, Target, Told, settings::HomeRows};

use crate::device;

use device::{Device, System};

const FAVORITES: &str = "favorites.txt";
const MENU: &str = ".int/.mainmenu_apps.txt";

/// The hardware, and what its tasks and the screens share.
struct Room {
    chip: Chip,
    desks: [Desk; 3],
    mods: Shelf,
    table: Table,
    news: Cell<Option<Option<u32>>>,
    keeper: WakerSlot,
    asked: RefCell<Option<Work>>,
    reader: WakerSlot,
    told: RefCell<Vec<Told<Found>>>,
}

impl Default for Room {
    fn default() -> Self {
        let chip = Chip::default();
        Self {
            mods: Shelf::new(chip.card.clone()),
            chip,
            desks: Default::default(),
            table: Table::default(),
            news: Cell::default(),
            keeper: WakerSlot::default(),
            asked: RefCell::default(),
            reader: WakerSlot::default(),
            told: RefCell::default(),
        }
    }
}

impl Room {
    fn tasks(&self) -> Tasks<'_> {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(self.chip.card.clone()));
            let desks = [&self.desks[0], &self.desks[1], &self.desks[2]];
            serve(async || storage.borrow_mut(), &desks, Box::leak(Box::default()), &self.chip.clock).await
        });
        tasks.add(async {
            let next = async || self.next().await;
            let often = async |errand: Often<'_>| errand.run(&mut Files::new(&self.desks[0])).await;
            let seldom = async |errand: Seldom<'_>| errand.run(&mut Files::new(&self.desks[0])).await;
            self.table.keep(next, often, seldom, async || {}).await
        });
        tasks.add(async {
            loop {
                let work = poll_fn(|cx| {
                    self.reader.register(cx.waker());
                    self.asked.borrow_mut().take().map_or(Poll::Pending, Poll::Ready)
                })
                .await;
                let tell = |found| self.told.borrow_mut().push(Told::Found(found));
                let (mut files, mut mods) = (Files::new(&self.desks[2]), Mods::new(&self.mods));
                let has = &System::has_screen;
                let done = match work {
                    Work::Home(work) => {
                        home::run(&mut files, &mut mods, &work, has, &mut |found| tell(Found::Home(found))).await
                    }
                    Work::Mine(work) => {
                        mine::run(&mut files, &mut mods, &work, has, &mut |found| tell(Found::Mine(found))).await
                    }
                    _ => unreachable!("nobody else asks"),
                };
                self.told.borrow_mut().push(Told::Over(done.map_or_else(Ending::Failed, |()| Ending::Done)));
            }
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
            // One that went again is news of its own.
            let _ = Slot::new(&self.desks[1]).mount().await;
        }
        card
    }

    fn lines(&self, path: &str) -> Vec<String> {
        let bytes = self.chip.card.file(path).unwrap_or_default();
        String::from_utf8(bytes).expect("text").lines().map(String::from).collect()
    }
}

/// The person, the screens, and their side of the table.
struct Person<'a> {
    room: &'a Room,
    tasks: Tasks<'a>,
    device: Device,
    home: Home,
    troubles: Vec<Error>,
    works: u32,
    going: Option<u32>,
    /// How many steps the tasks do each time that the screens look, when that is not all that they can.
    steps: Option<usize>,
}

impl<'a> Person<'a> {
    fn new(room: &'a Room) -> Self {
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        let (home, troubles) = (Home::default(), Vec::new());
        let mut person = Self { room, tasks: room.tasks(), device, home, troubles, works: 0, going: None, steps: None };
        person.card(Some(1));
        person.wait(1_000);
        person
    }

    fn card(&mut self, serial: Option<u32>) {
        match serial {
            Some(_) => self.room.chip.card.put_in(),
            None => self.room.chip.card.pull_out(),
        }
        self.room.news.set(Some(serial));
        self.room.keeper.wake();
        self.device.shell.sd_card(match serial {
            Some(serial) => SdCard::Ready { serial, has_trash: false },
            None => SdCard::Missing,
        });
    }

    fn wait(&mut self, milliseconds: u32) {
        self.does(|device, meanwhile| device.wait_and(milliseconds, meanwhile));
    }

    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            self.does(|device, meanwhile| device.press_for(*key, 50, meanwhile));
        }
    }

    fn does(&mut self, act: impl FnOnce(&mut Device, &mut dyn FnMut(&mut Device))) {
        let Self { room, tasks, device, home, troubles, works, going, steps } = self;
        act(device, &mut |device| {
            let shell = &mut device.shell;
            troubles.extend(home.look(&room.table, &mut shell.favorites, &mut shell.home));
            for told in room.told.take() {
                let Some(number) = *going else { continue };
                if matches!(told, Told::Over(_)) {
                    *going = None;
                }
                shell.tell(number, told);
            }
            let begin = |_: &_| {
                *works += 1;
                Some(*works)
            };
            if going.is_none()
                && let Some(Order { number, work, .. }) = device.next(begin)
            {
                if matches!(work, Work::Home(_) | Work::Mine(_)) {
                    *going = Some(number);
                    room.asked.replace(Some(work));
                    room.reader.wake();
                } else {
                    // Nobody has a radio here.
                    device.shell.tell(number, Told::Over(Ending::Stopped));
                }
            }
            match steps {
                Some(steps) => _ = (0..*steps).take_while(|_| tasks.step()).count(),
                None => tasks.settle(),
            }
        });
    }

    fn names(&mut self) -> Vec<String> {
        self.device.rows().into_iter().map(|(name, _)| name).collect()
    }
}

/// Things, an app that is an area here, an app of the card, and arrows of its own.
fn momentum() -> Room {
    let mut room = Room::default();
    room.mods = Shelf::many(room.chip.card.clone());
    let files: [(&str, &[u8]); 7] = [
        (FAVORITES, b"/ext/infrared/TV.ir\n/app:u2f/U2F Token\n/ext/nfc/Office.nfc\n/ext/subghz/Gone.sub\n"),
        (MENU, b"MenuAppList Version 1\nSub-GHz\nNFC\nInfrared\nU2F\nsnake_game\n"),
        (".int/.desktop_keybinds.txt", b"PressUp: Lock Menu\nPressDown: Archive\nHoldUp: Sub-GHz\n"),
        ("infrared/TV.ir", b"Filetype: IR signals file"),
        ("infrared/Fan.ir", b"Filetype: IR signals file"),
        ("nfc/Office.nfc", b"Filetype: Flipper NFC device"),
        ("subghz/.heard", b"Gate"),
    ];
    files.iter().for_each(|(path, bytes)| room.chip.card.put(path, bytes));
    room
}

#[test]
fn a_card_from_momentum_is_at_home_and_what_changes_goes_back_to_it() {
    let room = momentum();
    let mut person = Person::new(&room);
    assert_eq!(person.names(), ["TV", "Login key", "Office", "Gone"]);
    person.press(&[Key::Left]);
    assert_eq!(person.names(), ["Card or tag", "Gate", "Remote", "Contact key", "Signals heard"]);
    // It was thrown away meanwhile, so it does not wait any more.
    let heard = Folder::new("subghz").path(".heard").expect("a name");
    let desk = &room.desks[1];
    person.tasks.add(async move { Files::new(desk).delete(heard).await.expect("it is there") });
    // Learning ends at once without a receiver, and the person is back.
    person.press(&[Key::Down, Key::Down, Key::Ok]);
    assert_eq!((person.device.screen().as_str(), person.names().len()), ("home.read", 4));

    person.device.shell.open("mine.edit.favorites", None).expect("it is there");
    person.wait(500);
    person.press(&[Key::Down]);
    assert_eq!(person.device.selected(), "TV");
    person.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(person.device.screen(), "mine.removed");
    assert_eq!(room.lines(FAVORITES), ["/app:u2f/U2F Token", "/ext/nfc/Office.nfc", "/ext/subghz/Gone.sub"]);
    assert_eq!(room.lines(MENU).len(), 6);
    assert_eq!(person.troubles, []);
}

#[test]
fn a_card_that_goes_at_any_step_leaves_a_whole_list_and_no_change_behind() {
    let before = momentum().lines(FAVORITES);
    let mut after = before.clone();
    after.rotate_left(1);
    for steps in 0..2_000 {
        let room = momentum();
        let mut person = Person::new(&room);
        person.device.shell.favorites.shift(0, 3).expect("there are four");
        person.device.shell.home.menu.remove_row(0).expect("a row");
        person.steps = Some(1);
        person.wait(steps * 10);
        let shell = &person.device.shell;
        let is_over = shell.favorites.next().is_none() && shell.home.menu.next().is_none();
        person.card(None);
        person.steps = None;
        person.wait(500);
        assert!(!person.device.shell.favorites.is_there(), "after {steps} steps");
        assert_eq!(person.names(), ["Login key"], "it needs no card");
        person.press(&[Key::Right, Key::Right, Key::Right]);
        assert_eq!((person.device.screen().as_str(), person.names()[0].as_str()), ("home.more", "Mods"));
        person.press(&[Key::Left, Key::Left, Key::Left]);

        person.card(Some(1));
        person.wait(500);
        let shell = &person.device.shell;
        assert!(shell.favorites.next().is_none() && shell.home.menu.next().is_none(), "after {steps} steps");
        let names = person.names();
        let is_changed = names == ["Login key", "Office", "Gone", "TV"];
        assert!(is_changed || names == ["TV", "Login key", "Office", "Gone"], "after {steps} steps: {names:?}");
        let theirs = room.lines(FAVORITES);
        assert!(theirs == after || theirs == before, "after {steps} steps: {theirs:?}");
        assert_eq!(person.troubles, [], "after {steps} steps");
        if is_over {
            assert!(is_changed && theirs == after && steps > 20, "after {steps} steps");
            return;
        }
    }
    panic!("it never came to its end");
}

#[test]
fn each_tab_is_on_its_row_after_a_restart() {
    let room = momentum();
    let mut person = Person::new(&room);
    person.press(&[Key::Down, Key::Down]);
    assert_eq!(person.device.shell.settings.home_rows, HomeRows::default(), "the flash is not written at each key");
    person.wait(2_000);
    assert_eq!(person.device.shell.settings.home_rows, HomeRows::new([0, 2, 0, 0, 0, 0]));
    person.press(&[Key::Right, Key::Down, Key::Ok, Key::Back]);
    let rows = person.device.shell.settings.home_rows;
    assert_eq!(rows, HomeRows::new([0, 2, 1, 0, 0, 0]));
    drop(person);

    room.told.take();
    let mut device = Device::new(System::default(), Turn::Landscape, Language::English);
    device.shell.settings.home_rows = rows;
    let (home, troubles) = (Home::default(), Vec::new());
    let mut person =
        Person { room: &room, tasks: room.tasks(), device, home, troubles, works: 0, going: None, steps: None };
    // A key before the card was read changes nothing.
    person.press(&[Key::Down]);
    person.card(Some(1));
    person.wait(500);
    assert_eq!(person.device.selected(), "Office");
    person.press(&[Key::Right]);
    assert_eq!(person.device.selected(), "TV");
}

#[test]
fn a_menu_of_more_than_a_hundred_rows_is_whole() {
    let menu = |count: usize| {
        let rows: String = (0..count).map(|row| format!("app_{row:03}\n")).collect();
        format!("MenuAppList Version 1\n{rows}")
    };
    let apps = |room: &Room| room.lines(MENU).iter().filter(|line| line.starts_with("app_")).count();
    let room = momentum();
    room.chip.card.put(MENU, menu(180).as_bytes());
    let mut person = Person::new(&room);
    person.press(&[Key::Right, Key::Right, Key::Right]);
    let count = person.names().len();
    // The last one is right before the first.
    person.press(&[Key::Up]);
    let last = person.device.shell.look(count - 1).lend(|screen| {
        let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
        rows.rows[0].text.map(|text| text.text.to_owned())
    });
    assert_eq!(last.as_deref(), Some("app_179"));
    let last = Target::Mod(Name::of("app_179"));
    assert!(person.device.shell.home.menu.remove(&last).is_ok_and(|row| row.is_some()));
    person.wait(500);
    assert_eq!(apps(&room), 179);

    // What has no room here is not lost in the file.
    let room = momentum();
    room.chip.card.put(MENU, menu(300).as_bytes());
    let mut person = Person::new(&room);
    assert_eq!(person.device.shell.home.menu.remove_row(0), Err(ProblemCode::TooLong));
    person.device.shell.favorites.shift(0, 1).expect("the other list is not long");
    person.wait(500);
    assert_eq!(apps(&room), 300);
}

/// Whoever starts the device writes it. What comes after the registers is for a developer.
#[test]
fn home_knows_each_line_of_the_report_of_a_crash() {
    let room = momentum();
    let record = Record {
        cause: Cause::Fault(Fault { status: 0x82, address: Some(0x10) }),
        uptime: 11_525,
        stack_left: 41_216,
        registers: Registers { general: [1; 13], stack: 2, caller: 3, at: 4, status: 5 },
        trail: [0; DEPTH],
        version: Text::from_format(format_args!("0.1.0")),
        build: 0x1a2b_3c4d,
        place: Text::EMPTY,
        message: Text::EMPTY,
        doing: Text::from_format(format_args!("infrared.send")),
        memory_left: Some(1_001_009),
        radio_core: RadioCore::Running,
    };
    let when = Stamp { year: 2026, month: 12, day: 25, hour: 14, minute: 2, second: 7 };
    {
        let mut tasks = room.tasks();
        tasks.add(async {
            Slot::new(&room.desks[1]).mount().await.expect("a card");
            Seldom::Crash(&record, when).run(&mut Files::new(&room.desks[2])).await.expect("room");
        });
        tasks.settle();
    }
    let lines = room.lines("oxiflipper/crashes/2026-12-25 14-02-07.txt");
    let known: Vec<_> = lines.iter().map_while(|line| home::Fact::of(line.split_once(':')?.0)).collect();
    assert_eq!(known, home::Fact::ALL);
}
