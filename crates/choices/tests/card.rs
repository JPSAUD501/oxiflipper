// SPDX-License-Identifier: GPL-3.0-only

//! A card that comes from Momentum, in a device with a shell, a store and the task that has the files.

use std::cell::{Cell, RefCell};

use oxiflipper_choices::{AFTER_RESET, Choices, Guests, NAME, Said, Which, Why};
use oxiflipper_design::{Action, Content, Icon, Key, Name, Question, Text, Touch, View};
use oxiflipper_golden::{Case, open, unquote};
use oxiflipper_old_settings::{File, Old, Unusable};
use oxiflipper_ports::{Desk, Files, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_storage::{Error, Storage};
use oxiflipper_ui::{
    App, Arrival, Both, Change, Favorites, Groups, Guest, Language, Nature, NoWork, Rank, Settings, Shell, Shown,
    Stays, choice, groups, options,
};

options! {
    /// Those of the area of BadUSB.
    struct BadUsb {
        layout: Text<64> = Text::EMPTY => Both("", ""),
        by: By = By::Cable => Both("", ""),
        usb_maker: Text<31> = Text::EMPTY => Both("", ""),
        usb_product: Text<31> = Text::EMPTY => Both("", ""),
        usb_numbers: Text<8> = Text::EMPTY => Both("", ""),
        bluetooth_name: Text<19> = Text::EMPTY => Both("", ""),
        bluetooth_address: Text<12> = Text::EMPTY => Both("", ""),
        bluetooth_remember: bool = true => Both("", ""),
        bluetooth_pair: Pair = Pair::Compare => Both("", ""),
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Stays)]
enum By {
    Cable,
    Bluetooth,
}

choice!(By {
    Cable = "cable" Both("", ""),
    Bluetooth = "bluetooth" Both("", ""),
});

#[derive(Clone, Copy, PartialEq, Debug, Stays)]
enum Pair {
    Compare,
    Type,
    Accept,
}

choice!(Pair {
    Compare = "compare" Both("", ""),
    Type = "type" Both("", ""),
    Accept = "accept" Both("", ""),
});

options! {
    struct Remote {
        name: Text<19> = Text::EMPTY => Both("", ""),
    }
}

options! {
    struct Radio {
        beyond: bool = false => @person Both("", ""),
        wider: bool = false => @person Both("", ""),
    }
}

#[derive(Default)]
struct Areas {
    badusb: BadUsb,
    computer: Remote,
    subghz: Radio,
}

groups! { Areas { badusb computer subghz } }

impl App for Areas {
    type Work = NoWork;
    type Found = NoWork;
    type Picture = &'static mut oxiflipper_ui::LentPicture;
    type Home = Box<oxiflipper_ui::AtHome>;

    fn at_home(&mut self) -> Self::Home {
        Box::default()
    }

    fn nature(&self) -> Nature {
        Nature::STILL
    }

    fn show(&self, to: &mut Shown<'_>, _: &Settings, _: &Favorites) {
        to.view("test", &View::new(Name("Test"), Content::Loading("")));
    }

    fn touch(&mut self, _: Touch, _: bool, _: &mut oxiflipper_ui::Device<'_>) -> Change {
        Change::Stay
    }

    fn end(&mut self, _: &mut oxiflipper_ui::Device<'_>) -> Change {
        Change::Stay
    }

    fn stop(&mut self, _: &mut oxiflipper_ui::Device<'_>) -> Change {
        Change::Stay
    }

    fn home(&mut self, _: &mut oxiflipper_ui::Device<'_>) {}

    fn work(&self) -> Option<NoWork> {
        None
    }

    fn options(&self) -> &dyn Groups {
        self
    }

    fn options_mut(&mut self) -> Option<&mut dyn Groups> {
        Some(self)
    }
}

thread_local! {
    /// What the question that is on is about.
    static ASKED: RefCell<Vec<String>> = RefCell::default();
}

struct Comes(Rank);

impl Guest for Comes {
    fn area(&self) -> &'static str {
        "test"
    }

    fn rank(&self) -> Rank {
        self.0
    }

    fn count(&self) -> usize {
        if self.0 == Rank::Question { 2 } else { 1 }
    }

    fn show(&self, arrival: &Arrival, selected: usize, to: &mut Shown<'_>, _: Language) {
        ASKED.set(arrival.settings().map(|(name, value)| format!("{name} {value}")).collect());
        let answers = &[Action::press("No"), Action::press("Allow").commits()][2 - self.count()..];
        let thing = Name("Settings");
        let question = Question { icon: Icon::Warning, thing, words: "", by: "", answers, selected };
        to.view("comes", &View::new(thing, Content::Question(question)));
    }

    fn scene(&'static self) -> Arrival {
        Arrival::new(self)
    }
}

static NOTICE: Comes = Comes(Rank::Notice);
const GUESTS: Guests = Guests { unreadable: &NOTICE, asks: &Comes(Rank::Question), unkept: &NOTICE };

/// A device that is on. What it has in its store is there again after [`Room::restart`].
struct Room {
    device: Device,
    desks: [Desk; 2],
    shell: RefCell<Shell<Areas>>,
    choices: Choices,
    now: Cell<u32>,
    said: RefCell<Vec<String>>,
    region: RefCell<Option<Result<Option<Vec<u8>>, Error>>>,
}

impl Room {
    fn new() -> Self {
        Self::with(Device::new())
    }

    fn with(device: Device) -> Self {
        let room = Self {
            choices: Choices::new(&device.store),
            device,
            desks: [Desk::new(), Desk::new()],
            shell: RefCell::new(Shell::new(Areas::default(), Settings::default())),
            now: Cell::new(0),
            said: RefCell::default(),
            region: RefCell::default(),
        };
        Choices::bring_back(&mut room.shell.borrow_mut(), &room.device.store);
        room.wait(1000);
        room
    }

    fn restart(self) -> Self {
        Self::with(self.device)
    }

    fn turn(&self) {
        let _ = self.choices.turn(&mut self.shell.borrow_mut(), &self.device.store, Some(&GUESTS));
    }

    fn wait(&self, milliseconds: u32) {
        for _ in 0..milliseconds / 10 {
            self.now.set(self.now.get() + 10);
            let mut shell = self.shell.borrow_mut();
            shell.tick(self.now.get());
            shell.picture();
            drop(shell);
            self.turn();
        }
    }

    fn press(&self, key: Key, milliseconds: u32) {
        self.shell.borrow_mut().down(key, self.now.get());
        self.wait(milliseconds);
        self.shell.borrow_mut().up(key, self.now.get());
        self.wait(700);
    }

    fn choose(&self, name: &str, value: &str) {
        self.shell.borrow_mut().change_for_program(name, Some(value)).expect("it is a choice");
        self.wait(5000);
    }

    fn is(&self, name: &str) -> String {
        let mut now = None;
        self.shell.borrow().each_setting(&mut |group, setting| {
            if name.split_once('.') == Some((group, setting.key)) {
                now = Some(setting.now.to_owned());
            }
        });
        now.expect(name)
    }

    /// What the question that the person sees is about.
    fn asks(&self) -> Vec<String> {
        self.wait(1000);
        let is_on = self.shell.borrow_mut().look(0).name() == "test.comes";
        if is_on { ASKED.take() } else { Vec::new() }
    }

    fn hear(&self, said: Said<'_>) {
        if let Said::Region(file) = said {
            self.region.replace(Some(file.map(|file| file.map(<[u8]>::to_vec))));
        } else {
            self.said.borrow_mut().push(format!("{said:?}"));
        }
    }

    /// The tasks of the device, of which the last one ends when all is read.
    fn tasks(&self, why: Why) -> (Tasks<'_>, usize) {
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
            loop {
                self.choices.waits().await;
                let is_locked = self.shell.borrow().is_locked();
                if is_locked {
                    return;
                }
                self.turn();
            }
        });
        let reading = tasks.add(async move {
            Slot::new(&self.desks[1]).mount().await?;
            self.choices.read(&mut Files::new(&self.desks[0]), why, &|said| self.hear(said)).await
        });
        (tasks, reading)
    }

    fn read(&self, why: Why) {
        let (mut tasks, reading) = self.tasks(why);
        tasks.settle();
        assert!(tasks.is_over(reading));
        drop(tasks);
        self.wait(10);
    }

    fn put(&self, path: &str, bytes: &[u8]) {
        self.device.card.put(path, bytes);
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        self.device.card.file(path)
    }

    fn kept(&self) -> Vec<u8> {
        self.device.store.get(NAME).unwrap_or_default()
    }
}

/// The bytes that Momentum's own code read or wrote there.
fn momentum(file: File, case: &str) -> Vec<u8> {
    let (name, is_text) = match file {
        File::Keys => ("keys", false),
        File::Bluetooth => ("bluetooth", false),
        File::Modules => ("modules", false),
        File::Notification => ("notification", false),
        File::Desktop => ("desktop", false),
        File::Power => ("power", false),
        File::Infrared => ("infrared", false),
        File::Backlight => ("backlight", false),
        File::Momentum => ("momentum", true),
        File::Name => ("name", true),
        File::RadioLimits => ("radio-limits", true),
    };
    recorded(name, case, |case| if is_text { unquote(case.get("file")) } else { case.hex("file") })
}

fn recorded(name: &str, case: &str, bytes: impl Fn(&Case) -> Vec<u8>) -> Vec<u8> {
    let golden = open(&format!("old-settings/{name}"));
    bytes(golden.cases().iter().find(|one| one.name() == case).expect(case))
}

const CHANGED: &str = "all is changed";

fn card_of_momentum(room: &Room) {
    for file in File::ALL {
        room.put(file.path(), &momentum(file, if file == File::Name { "a name" } else { CHANGED }));
    }
}

const LAYOUT: &str = "badusb/assets/layouts/pt-BR.kl";

#[test]
fn a_card_from_momentum_is_taken_over_once() {
    let room = Room::new();
    card_of_momentum(&room);
    room.read(Why::Card);
    for (name, value) in
        [("display.dark", "on"), ("speaker.volume", "70"), ("files.order", "by_name"), ("connection.bluetooth", "on")]
    {
        assert_eq!(room.is(name), value, "{name}");
    }
    assert_eq!(room.said.borrow().as_slice(), [""; 0]);

    // It is kept, and the person can take something back for good, also while the card still asks for the rest.
    let asks = room.asks();
    let room = room.restart();
    assert_eq!((room.is("files.order"), room.asks()), ("by_name".to_owned(), Vec::new()));
    room.choose("files.order", "folders_first");
    room.read(Why::Card);
    assert_eq!((room.is("files.order"), room.asks()), ("folders_first".to_owned(), asks));
    room.press(Key::Ok, 50);
    let room = room.restart();
    room.read(Why::Card);
    assert_eq!((room.is("files.order"), room.is("display.dark")), ("folders_first".to_owned(), "on".to_owned()));
}

#[test]
fn what_was_chosen_here_stays_and_what_was_never_chosen_there_does_not_come() {
    let room = Room::new();
    room.choose("speaker.volume", "35");
    card_of_momentum(&room);
    // As on a new device with Momentum, whose way to show the path is not ours.
    let mut writing = Old::of_new_device(File::Momentum);
    if let Old::Momentum(options) = &mut writing {
        options.is_dark = true;
    }
    let (mut bytes, mut piece) = (Vec::new(), [0; 64]);
    let mut writing = writing.writing();
    while let count @ 1.. = writing.fill(&mut piece) {
        bytes.extend_from_slice(&piece[..count]);
    }
    room.put(File::Momentum.path(), &bytes);
    room.read(Why::Card);
    assert_eq!(room.is("speaker.volume"), "35");
    assert_eq!((room.is("display.dark"), room.is("files.path")), ("on".to_owned(), "folder".to_owned()));
}

#[test]
fn files_with_the_names_of_older_firmwares_get_those_of_today() {
    let room = Room::new();
    let notification = momentum(File::Notification, CHANGED);
    room.put(".config/notification.settings", &notification);
    room.put(".config/momentum_settings.txt", b"dark_mode: true\n");
    room.put(".config/xtreme_settings.txt", b"dark_mode: false\n");
    room.put(".config/bt.keys", b"keys");
    room.read(Why::Card);
    assert_eq!((room.is("speaker.volume"), room.is("display.dark")), ("70".to_owned(), "on".to_owned()));
    assert_eq!(room.file(".int/.notification.settings"), Some(notification));
    assert_eq!(room.file(".int/.bt.keys").as_deref(), Some(&b"keys"[..]));
    // The place was taken, so nobody loses this one.
    assert_eq!(room.device.card.names(".config"), ["xtreme_settings.txt"]);

    let room = Room::new();
    room.put(".config/bt.keys", b"keys");
    room.read(Why::Card);
    assert!(!room.device.card.names("").contains(&".config".to_owned()));
}

#[test]
fn a_file_that_cannot_be_read_is_put_aside_and_the_others_count() {
    let room = Room::new();
    card_of_momentum(&room);
    let damaged = momentum(File::Notification, "another sum");
    let other = momentum(File::Desktop, "another kind");
    room.put(File::Notification.path(), &damaged);
    room.put(".int/.notification.settings.old1", b"from another time");
    room.put(File::Desktop.path(), &other);
    room.put(Which::Remote.path(), b"nothing that anybody wrote");
    room.read(Why::Card);

    assert_eq!((room.is("display.dark"), room.is("speaker.volume")), ("on".to_owned(), "100".to_owned()));
    assert_eq!(room.file(File::Notification.path()), None);
    assert_eq!(room.file(".int/.notification.settings.old2"), Some(damaged));
    // It is of another firmware, that looks for it there.
    assert_eq!(room.file(File::Desktop.path()), Some(other));
    assert!(room.file("apps_data/hid_ble/.bt_hid.cfg.old1").is_some());
    let unusable = |path: &'static str, why, aside| format!("{:?}", Said::Unusable { path, why, aside });
    assert_eq!(
        room.said.borrow().as_slice(),
        [
            unusable(File::Notification.path(), Some(Unusable::Damaged), Some(".int/.notification.settings.old2")),
            unusable(File::Desktop.path(), Some(Unusable::OtherKind), None),
            unusable(Which::Remote.path(), None, Some("apps_data/hid_ble/.bt_hid.cfg.old1")),
        ]
    );
}

/// The card is pulled out after any step, and put in again.
#[test]
fn a_card_that_goes_halfway_is_taken_over_when_it_comes_again() {
    let whole = {
        let room = Room::new();
        card_of_momentum(&room);
        room.put(".config/bt.keys", b"keys");
        room.read(Why::Card);
        room.kept()
    };
    let mut steps = 0;
    loop {
        let room = Room::new();
        card_of_momentum(&room);
        room.put(".config/bt.keys", b"keys");
        let (mut tasks, reading) = room.tasks(Why::Card);
        let is_over = (0..steps).any(|_| !tasks.step());
        room.device.card.pull_out();
        tasks.settle();
        assert!(tasks.is_over(reading), "{steps}");
        drop(tasks);
        room.device.card.put_in();
        room.read(Why::Card);
        assert_eq!(room.kept(), whole, "{steps}");
        assert_eq!(room.file(".int/.bt.keys").as_deref(), Some(&b"keys"[..]), "{steps}");
        if is_over {
            break;
        }
        steps += 7;
    }
}

#[test]
fn both_firmwares_have_the_same_options_of_badusb() {
    let path = Which::BadUsb.path();
    let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).expect("text");
    let file = recorded("badusb", CHANGED, |case| unquote(case.get("saved")));

    let room = Room::new();
    room.put(LAYOUT, &[0; 256]);
    room.put(path, &file);
    room.read(Why::Card);
    let have =
        ["layout", "by", "usb_numbers", "bluetooth_address", "bluetooth_remember", "bluetooth_pair", "usb_maker"];
    let have = have.map(|key| room.is(&format!("badusb.{key}")));
    assert_eq!(have, ["pt-BR", "bluetooth", "046DC52B", "C60504030201", "off", "type", "Acme"]);
    assert_eq!(room.file(path).as_ref(), Some(&file));

    // Something is chosen here, and Momentum finds it.
    room.choose("badusb.usb_maker", "Oxi");
    room.read(Why::Changed);
    assert_eq!(text(&room.file(path).expect("a file")), text(&file).replace("Acme", "Oxi"));

    // Something is chosen there.
    let room = room.restart();
    let theirs = text(&file).replace("interface: 1", "interface: 0");
    room.put(path, theirs.as_bytes());
    room.read(Why::Card);
    assert_eq!((room.is("badusb.usb_maker"), room.is("badusb.by")), ("Acme".to_owned(), "cable".to_owned()));

    // Both without the other, and what was chosen here counts.
    room.choose("badusb.usb_product", "Mouse");
    room.put(path, theirs.replace("Keyboard 104", "Tablet").as_bytes());
    room.read(Why::Card);
    assert_eq!(room.is("badusb.usb_product"), "Mouse");
    assert_eq!(text(&room.file(path).expect("a file")), theirs.replace("Keyboard 104", "Mouse"));
}

#[test]
fn the_first_name_of_the_remote_makes_the_file() {
    let room = Room::new();
    room.read(Why::Card);
    assert_eq!(room.file(Which::Remote.path()), None);
    room.choose("computer.name", "Sofa remote");
    room.read(Why::Changed);
    let saved = recorded("remote", "a name", |case| unquote(case.get("saved")));
    assert_eq!(room.file(Which::Remote.path()), Some(saved));

    // Without the layout that a file names it is the usual one, as in Momentum.
    room.put(Which::BadUsb.path(), &recorded("badusb", CHANGED, |case| unquote(case.get("saved"))));
    room.read(Why::Card);
    assert_eq!((room.is("badusb.layout"), room.is("badusb.usb_maker")), (String::new(), "Acme".to_owned()));
}

#[test]
fn what_only_the_person_may_change_waits_for_a_yes() {
    for (keys, value) in [(&[Key::Down, Key::Ok][..], "on"), (&[Key::Ok], "off"), (&[Key::Back], "off")] {
        let room = Room::new();
        card_of_momentum(&room);
        room.read(Why::Card);
        assert_eq!(room.asks().len(), 7);
        assert_eq!((room.is("lock.usb"), room.is("subghz.beyond")), ("off".to_owned(), "off".to_owned()));
        keys.iter().for_each(|key| room.press(*key, 50));
        room.wait(3000);
        assert_eq!((room.is("lock.usb"), room.is("subghz.beyond")), (value.to_owned(), value.to_owned()));
        assert_eq!(room.asks(), [""; 0]);
        let room = room.restart();
        room.read(Why::Card);
        assert_eq!((room.is("subghz.beyond"), room.asks().len()), (value.to_owned(), 0));
    }
}

#[test]
fn a_locked_device_takes_nothing_until_it_is_open() {
    let room = Room::new();
    card_of_momentum(&room);
    room.shell.borrow_mut().lock();
    let (mut tasks, reading) = room.tasks(Why::Card);
    tasks.settle();
    room.wait(1000);
    tasks.settle();
    assert!(!tasks.is_over(reading));
    assert_eq!((room.is("display.dark"), room.kept()), ("off".to_owned(), Vec::new()));

    room.press(Key::Back, 500);
    assert!(!room.shell.borrow().is_locked());
    while !tasks.is_over(reading) {
        room.wait(10);
        tasks.settle();
    }
    assert_eq!(room.is("display.dark"), "on");
}

#[test]
fn a_restore_counts_where_it_brings_something_else() {
    let room = Room::new();
    card_of_momentum(&room);
    room.read(Why::Card);
    room.wait(1000);
    room.press(Key::Back, 50);
    room.choose("speaker.volume", "35");
    // The update puts back the same files each time.
    room.read(Why::Restored);
    assert_eq!(room.is("speaker.volume"), "35");

    let mut old = Old::of_new_device(File::Notification);
    if let Old::Notification(notification) = &mut old {
        notification.volume = oxiflipper_old_settings::Percent::new(50).expect("it is less than all");
    }
    let mut bytes = [0; 64];
    let length = old.writing().fill(&mut bytes);
    room.put(File::Notification.path(), &bytes[..length]);
    room.read(Why::Restored);
    assert_eq!(room.is("speaker.volume"), "50");
}

#[test]
fn after_a_reset_nothing_old_comes_back() {
    let room = Room::new();
    card_of_momentum(&room);
    room.device.store.put(NAME, AFTER_RESET);
    let room = room.restart();
    room.read(Why::Card);
    assert_eq!((room.is("display.dark"), room.asks().len()), ("off".to_owned(), 0));
}

/// What was kept before the settings had a form of their own.
#[test]
fn a_text_from_before_is_still_read() {
    let old = "Filetype: Oxiflipper settings\nVersion: 1\nold_settings: 0badcafe\nremote_file: 00000000\n\
               display.dark: on\nspeaker.volume: 35\nlock.after: 10min\n\
               computer.name: Sofa: remote\nnobody.knows: it";
    let device = Device::new();
    device.store.put(NAME, old);
    let room = Room::with(device);
    let is_as_it_was = |room: &Room| {
        let names = ["display.dark", "speaker.volume", "lock.after", "computer.name"];
        assert_eq!(names.map(|name| room.is(name)), ["on", "35", "10min", "Sofa: remote"]);
    };
    is_as_it_was(&room);
    room.choose("display.dark", "off");
    room.choose("display.dark", "on");
    assert!(room.kept().len() < 80, "it is not a text any more");
    let room = room.restart();
    is_as_it_was(&room);
    // A card was taken over already, so nothing of this one comes.
    card_of_momentum(&room);
    room.device.store.put(NAME, old.replace("0badcafe", "00000000"));
    let room = room.restart();
    room.read(Why::Card);
    assert_eq!(room.is("files.order"), "folders_first");
}

#[test]
fn what_has_no_room_yet_is_kept_a_moment_later() {
    let room = Room::new();
    room.device.store.set_busy(true);
    room.choose("speaker.volume", "35");
    assert_eq!(room.kept(), []);
    room.device.store.set_busy(false);
    room.wait(10);
    assert_eq!(room.restart().is("speaker.volume"), "35");
}

#[test]
fn a_store_that_fails_says_so_once() {
    let room = Room::new();
    let has_visit = |room: &Room| room.shell.borrow_mut().look(0).name() == "test.comes";
    room.wait(3000);
    assert!(!has_visit(&room));
    room.device.store.set_failing(true);
    room.choose("speaker.volume", "35");
    assert!(has_visit(&room));
    room.press(Key::Back, 50);
    room.choose("speaker.volume", "40");
    assert!(!has_visit(&room), "it was said");
    room.device.store.set_failing(false);
    room.wait(100);
    room.device.store.set_failing(true);
    room.wait(3000);
    assert!(has_visit(&room), "it is another time");
}

#[test]
fn the_region_is_the_one_of_the_card_that_is_in() {
    let room = Room::new();
    room.read(Why::Card);
    assert_eq!(*room.region.borrow(), Some(Ok(None)));
    room.put(".int/.region_data", b"\x0a\x02BR");
    room.read(Why::Card);
    assert_eq!(*room.region.borrow(), Some(Ok(Some(b"\x0a\x02BR".to_vec()))));
    // Part of a file could be a country with fewer bands, and none could be another country.
    room.put(".int/.region_data", &[1; 500]);
    room.read(Why::Card);
    assert_eq!(*room.region.borrow(), Some(Err(Error::TooLarge)));
}
