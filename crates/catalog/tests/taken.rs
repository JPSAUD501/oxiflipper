// SPDX-License-Identifier: GPL-3.0-only

//! A card that comes from Momentum, in front of the person: the settings of all areas, the screens that say what the card
//! brought, and what they answer. The device and the card are pretend ones, and all else is what runs on the real one.

use std::cell::{Cell, RefCell};
use std::future::poll_fn;
use std::task::Poll;

use oxiflipper_area_settings as settings;
use oxiflipper_catalog::Found;
use oxiflipper_choices::{Choices, Guests, Why};
use oxiflipper_design::{Key, Touch, Turn};
use oxiflipper_golden::{open, unquote};
use oxiflipper_old_settings::File;
use oxiflipper_packages::Own;
use oxiflipper_ports::{Desk, Files, PlainFiles, Slot, Stand, Stop, serve};
use oxiflipper_pretend::{Device, Heap, Served, Tasks};
use oxiflipper_protocol::oxi::{self, ScreenContent};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{
    App, Arrival, By, Change, Favorites, Groups, Language, Nature, Settings, Shell, Shown, Ticket,
    options::{Group, Kind, Place, Setting, Unset},
};

type System = oxiflipper_catalog::System<Heap>;

const GUESTS: Guests = Guests { unreadable: &settings::UNREADABLE, asks: &settings::ASKS, unkept: &settings::UNKEPT };

/// What the files of a Momentum with all of it changed are here, a line for each.
const MOMENTUM: &str = include_str!("../../choices/tests/momentum.txt");

/// The bytes that Momentum's own code wrote there when all was changed.
fn momentum(file: File) -> Vec<u8> {
    let (name, case) = match file {
        File::Keys => ("keys", ALL),
        File::Bluetooth => ("bluetooth", ALL),
        File::Modules => ("modules", ALL),
        File::Notification => ("notification", ALL),
        File::Desktop => ("desktop", ALL),
        File::Power => ("power", ALL),
        File::Infrared => ("infrared", ALL),
        File::Backlight => ("backlight", ALL),
        File::Momentum => ("momentum", ALL),
        File::Name => ("name", "a name"),
        File::RadioLimits => ("radio-limits", ALL),
    };
    let golden = open(&format!("old-settings/{name}"));
    let case = golden.cases().iter().find(|one| one.name() == case).expect(case);
    let is_text = matches!(file, File::Momentum | File::Name | File::RadioLimits);
    if is_text { unquote(case.get("file")) } else { case.hex("file") }
}

const ALL: &str = "all is changed";

/// All areas, on a device where nobody but the person may change any setting of theirs. So a card has more to ask than one
/// question has room for.
#[derive(Default)]
struct Careful(System);

impl Groups for Careful {
    fn groups(&self) -> &'static [Group] {
        self.0.options().groups()
    }

    fn each(&self, give: &mut dyn FnMut(&'static str, &Setting<'_>)) {
        self.0.options().each(&mut |group, setting| {
            let asks = System::words_of(&format!("{group}.{}", setting.key));
            give(group, &Setting { is_only_for_person: true, asks, ..*setting });
        });
    }

    fn find(&self, name: &str, give: &mut dyn FnMut(&Setting<'_>)) {
        let asks = System::words_of(name);
        self.0.options().find(name, &mut |setting| give(&Setting { is_only_for_person: true, asks, ..*setting }));
    }

    fn put(&mut self, place: Place, to: Option<&str>, by: By) -> Result<(), Unset> {
        self.0.options_mut().expect("it has some").put(place, to, by)
    }
}

impl App for Careful {
    type Work = Ticket;
    type Found = Found;
    type Picture = <System as App>::Picture;
    type Home = <System as App>::Home;

    fn at_home(&mut self) -> Self::Home {
        self.0.at_home()
    }

    fn nature(&self) -> Nature {
        self.0.nature()
    }

    fn show(&self, to: &mut Shown<'_>, settings: &Settings, favorites: &Favorites) {
        self.0.show(to, settings, favorites);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, device: &mut oxiflipper_ui::Device<'_>) -> Change {
        self.0.touch(touch, is_ok, device)
    }

    fn end(&mut self, device: &mut oxiflipper_ui::Device<'_>) -> Change {
        self.0.end(device)
    }

    fn stop(&mut self, device: &mut oxiflipper_ui::Device<'_>) -> Change {
        self.0.stop(device)
    }

    fn home(&mut self, device: &mut oxiflipper_ui::Device<'_>) {
        self.0.home(device);
    }

    fn work(&self) -> Option<Ticket> {
        None
    }

    fn options(&self) -> &dyn Groups {
        self
    }

    fn options_mut(&mut self) -> Option<&mut dyn Groups> {
        Some(self)
    }
}

/// A device that is on, with what its store had.
struct Room<A: App> {
    device: Device,
    desks: [Desk; 2],
    shell: RefCell<Shell<A>>,
    choices: Choices,
    language: Language,
    now: Cell<u32>,
}

impl<A: App + Default> Room<A> {
    fn new(language: Language) -> Self {
        let room = Self::with(Device::new(), language);
        for file in File::ALL {
            room.device.card.put(file.path(), &momentum(file));
        }
        room
    }

    fn with(device: Device, language: Language) -> Self {
        let mut shell = Shell::new(A::default(), Settings::new(language, Turn::Landscape));
        Choices::bring_back(&mut shell, &device.store);
        shell.start_up(0);
        let room = Self {
            choices: Choices::new(&device.store),
            device,
            desks: [Desk::new(), Desk::new()],
            shell: RefCell::new(shell),
            language,
            now: Cell::new(0),
        };
        room.wait(3_000);
        room
    }

    fn restart(self) -> Self {
        Self::with(self.device, self.language)
    }

    fn turn(&self) {
        self.choices.turn(&mut self.shell.borrow_mut(), &self.device.store, Some(&GUESTS)).expect("there is room");
    }

    fn wait(&self, milliseconds: u32) {
        for _ in 0..milliseconds / 10 {
            self.now.set(self.now.get() + 10);
            self.shell.borrow_mut().tick(self.now.get());
            self.turn();
        }
    }

    fn press(&self, keys: &[Key]) {
        for key in keys {
            self.shell.borrow_mut().down(*key, self.now.get());
            self.wait(50);
            self.shell.borrow_mut().up(*key, self.now.get());
            self.wait(400);
        }
        // What came of an answer is there for a moment.
        self.wait(2_000);
    }

    fn screen(&self) -> String {
        self.wait(1_000);
        self.shell.borrow_mut().look(0).name().to_owned()
    }

    /// The rows of the screen as a program reads them, each with its value.
    fn rows(&self) -> Vec<(String, String)> {
        let mut all = Vec::new();
        loop {
            let count = self.shell.borrow_mut().look(all.len()).lend(|screen| {
                let ScreenContent::Rows(rows) = screen.content else { panic!("{} has no rows", screen.name) };
                let text = |text: &Option<oxi::Text<'_>>| text.as_ref().map_or("", |text| text.text).to_owned();
                all.extend(rows.rows.iter().map(|row| (text(&row.text), row.value.to_owned())));
                rows.count as usize
            });
            if all.len() >= count {
                return all;
            }
        }
    }

    /// How many settings the question is about that the person sees, and what its details say. There is none without one.
    fn asked(&self) -> Option<Vec<(String, String)>> {
        if self.screen() != "settings.card.asks" {
            return None;
        }
        self.press(&[Key::Down, Key::Ok]);
        assert_eq!(self.screen(), "settings.card.asks.details");
        let rows = self.rows();
        self.press(&[Key::Back]);
        assert_eq!(self.screen(), "settings.card.asks");
        Some(rows)
    }

    /// From the row of the details, where Back leads to.
    fn says(&self, is_yes: bool) {
        self.press(if is_yes { &[Key::Down, Key::Ok] } else { &[Key::Back] });
    }

    fn is(&self, name: &str) -> Option<(String, bool)> {
        let mut found = None;
        self.shell.borrow().each_setting(&mut |group, setting| {
            if name.split_once('.') == Some((group, setting.key)) {
                found = Some((setting.now.to_owned(), setting.is_only_for_person));
            }
        });
        found
    }

    /// Whether each setting that the card has a value for has it, in the order of the files. Those are for the person.
    fn has(&self, is_only_for_person: bool) -> Vec<bool> {
        let lines = MOMENTUM.lines().filter_map(|line| line.split_once(": "));
        let settings = lines.filter_map(|(name, value)| {
            let (now, person) = self.is(name).unwrap_or_else(|| panic!("there is no {name}"));
            (person == is_only_for_person).then_some(now == value)
        });
        settings.collect()
    }

    /// The task that has the card, from when it is in until it goes. The last one ends when all of it was read.
    fn card(&self) -> (Tasks<'_>, usize) {
        self.card_for(Why::Card)
    }

    fn card_for(&self, why: Why) -> (Tasks<'_>, usize) {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(self.device.card.clone()));
            serve(async || storage.borrow_mut(), &self.desks.each_ref(), Box::leak(Box::default()), &self.device.clock)
                .await
        });
        tasks.add(async {
            loop {
                self.choices.waits().await;
                self.turn();
            }
        });
        let reading = tasks.add(async move {
            Slot::new(&self.desks[1]).mount().await?;
            self.choices.read(&mut Files::new(&self.desks[0]), why, &|_| {}).await
        });
        (tasks, reading)
    }

    fn read(&self) {
        self.read_for(Why::Card);
    }

    fn read_for(&self, why: Why) {
        let (mut tasks, reading) = self.card_for(why);
        tasks.settle();
        assert!(tasks.is_over(reading));
    }

    fn all(&self) -> Vec<(String, String)> {
        let mut all = Vec::new();
        self.shell.borrow().each_setting(&mut |group, setting| {
            all.push((format!("{group}.{}", setting.key), setting.now.to_owned()));
        });
        all
    }

    /// Everything that was set is as on a new device, and each switch that was not is the other way round.
    fn set_otherwise(&self) {
        let mut others = Vec::new();
        self.shell.borrow().each_setting(&mut |group, setting| {
            let other = match setting.kind {
                _ if setting.now != setting.first => setting.first,
                Kind::Switch => {
                    if setting.now == "on" {
                        "off"
                    } else {
                        "on"
                    }
                }
                _ => return,
            };
            others.push((format!("{group}.{}", setting.key), other.to_owned()));
        });
        others.iter().for_each(|(name, value)| self.shell.borrow_mut().bring_back(name, value));
        // What is brought back came from the store, so only a choice has it all kept.
        self.shell.borrow_mut().change_for_program("speaker.volume", Some("45")).expect("it is a choice");
        self.wait(3_000);
    }

    fn pull_out(&self) {
        self.device.card.pull_out();
        self.choices.card_is_gone();
        self.turn();
    }
}

#[test]
fn a_card_from_momentum_is_in_use_after_one_yes() {
    for language in [Language::English, Language::Portuguese] {
        let room = Room::<System>::new(language);
        room.read();
        assert!(room.has(false).iter().all(|has| *has), "what anybody may change needs no answer");
        assert_eq!(room.has(true), [false; 7]);

        let asked = room.asked().expect("a question");
        let theme = if language == Language::English { "Theme" } else { "Tema" };
        assert_eq!((asked.len(), &asked[0]), (7, &(theme.to_owned(), "Watch Dogs".to_owned())));
        room.says(true);
        assert_eq!((room.has(true), room.asked()), (vec![true; 7], None));

        let room = room.restart();
        room.read();
        assert_eq!(room.asked(), None);
        assert!([false, true].iter().all(|person| room.has(*person).iter().all(|has| *has)));
    }
}

/// The device starts again after each answer, and the next question is about the ones that nobody saw yet.
#[test]
fn an_answer_is_for_what_the_person_saw_and_the_rest_comes_next() {
    for language in [Language::English, Language::Portuguese] {
        let mut room = Room::<Careful>::new(language);
        room.read();
        // What is the same on a new device of ours is nothing to ask.
        let before = room.has(true);
        let count = before.iter().filter(|has| !**has).count();
        assert!(count > Arrival::MOST_SETTINGS);
        let after = |answers: &[bool]| {
            let mut answers = answers.iter();
            before.iter().map(|has| *has || answers.next().is_some_and(|is_yes| *is_yes)).collect::<Vec<_>>()
        };
        let mut answers = Vec::new();
        for is_yes in [false, true].into_iter().cycle() {
            let Some(asked) = room.asked() else { break };
            assert!((1..=Arrival::MOST_SETTINGS).contains(&asked.len()) && asked.iter().all(|(name, _)| name != "?"));
            room.says(is_yes);
            answers.extend(vec![is_yes; asked.len()]);
            assert_eq!(room.has(true), after(&answers));
            if is_yes {
                room = room.restart();
            }
            room.read();
        }
        assert_eq!(answers.len(), count);
        let room = room.restart();
        room.read();
        assert_eq!((room.has(true), room.asked()), (after(&answers), None));
    }
}

/// The card is pulled out after any step, also after the question came, and nothing that only the person may change is as the
/// card says. Then it is put in again.
#[test]
fn a_card_that_goes_takes_its_question_with_it() {
    let mut steps = 0;
    loop {
        let room = Room::<System>::new(if steps % 2 == 0 { Language::English } else { Language::Portuguese });
        let (mut tasks, reading) = room.card();
        let is_over = (0..steps).any(|_| !tasks.step());
        if is_over {
            assert_eq!(room.screen(), "settings.card.asks");
        }
        tasks.drop(reading);
        room.pull_out();
        tasks.settle();
        drop(tasks);
        assert_ne!(room.screen(), "settings.card.asks", "{steps}");
        room.says(true);
        room.wait(5_000);
        assert_eq!((room.has(true), room.asked()), (vec![false; 7], None), "{steps}");

        room.device.card.put_in();
        if is_over {
            // Another card, that has one thing to ask.
            for file in File::ALL {
                room.device.card.put(file.path(), b"");
            }
            room.device.card.put(File::Momentum.path(), b"allow_locked_rpc_usb: true\n");
        }
        room.read();
        assert_eq!(room.asked().map(|asked| asked.len()), Some(if is_over { 1 } else { 7 }), "{steps}");
        room.says(true);
        assert_eq!(room.is("lock.usb").map(|(now, _)| now).as_deref(), Some("on"));
        assert_eq!(room.is("subghz.beyond").map(|(now, _)| now).as_deref(), Some(if is_over { "off" } else { "on" }));
        if is_over {
            break;
        }
        steps += 11;
    }
}

#[test]
fn the_person_reads_where_each_damaged_file_is_now() {
    for language in [Language::English, Language::Portuguese] {
        let room = Room::<System>::new(language);
        let mut damaged = momentum(File::Notification);
        damaged.pop();
        room.device.card.put(File::Notification.path(), &damaged);
        room.device.card.put(".int/.notification.settings.old1", b"from another time");
        room.device.card.put("apps_data/hid_ble/.bt_hid.cfg", b"nothing either");
        room.read();
        // Somebody can wait for the answer to a question, so it comes first.
        assert!(room.asked().is_some());
        room.says(false);
        let mut places = Vec::new();
        while room.screen() == "settings.card.unreadable" {
            room.press(&[Key::Down]);
            places.push(room.rows().remove(0).1);
            room.press(&[Key::Back, Key::Ok]);
        }
        // A program gets the middle of a long one shortened, and the display has all of it.
        assert_eq!(places, ["/ext/.int/.noti….settings.old2", "/ext/apps_data/…t_hid.cfg.old1"]);
        assert_eq!(room.device.card.file(".int/.notification.settings.old2"), Some(damaged));
        assert_eq!(room.device.card.file(File::Notification.path()), None);
        assert_eq!(room.is("display.dark").map(|(now, _)| now).as_deref(), Some("on"), "the others count");
    }
}

/// The copy is made in the moment after the last choice, and the device starts again after each answer.
fn comes_back<A: App + Default>(questions: usize) {
    let mut room = Room::<A>::new(Language::English);
    room.read();
    while room.asked().is_some() {
        room.says(true);
        room.read();
    }
    room.shell.borrow_mut().change_for_program("speaker.volume", Some("35")).expect("it is a choice");
    let set = room.all();
    let (mut tasks, _) = room.card();
    tasks.settle();
    let served = Served::new(poll_fn(|_| {
        tasks.settle();
        Poll::<()>::Pending
    }));
    let (own, stop) = (Own { store: &room.device.store, chosen: &room.choices }, Stop::new());
    assert!(own.leave(PlainFiles::new(&room.desks[1], Stand::new(&served, &stop))).is_ok());
    drop(served);
    drop(tasks);

    room.set_otherwise();
    assert_ne!(room.all(), set);
    room.read_for(Why::Restored);
    let mut asked = 0;
    while room.asked().is_some() {
        room.says(true);
        asked += 1;
        room = room.restart();
        room.read();
    }
    assert!(asked >= questions, "{asked} questions");
    assert_eq!(room.all(), set);
    // It counts once, and the files of Momentum beside it do not count again.
    room.set_otherwise();
    let other = room.all();
    let room = room.restart();
    room.read();
    assert_eq!((room.all(), room.asked()), (other, None));
}

#[test]
fn a_copy_brings_back_all_that_was_set_and_nothing_else() {
    comes_back::<System>(1);
    comes_back::<Careful>(3);
}
