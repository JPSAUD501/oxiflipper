// SPDX-License-Identifier: GPL-3.0-only

//! The mods on a card in memory: the list, what the person allowed, whose a folder is, and who waits for whom while one is
//! open. What opens is a made-up app that saves one file.

mod puppet;

use std::{
    cell::{Cell, RefCell},
    ops::{ControlFlow, DerefMut},
    rc::Rc,
};

use oxiflipper_calls::{Did, Event, LONGEST_CARD, VERSION, Writer};
use oxiflipper_design::{Text, Turn};
use oxiflipper_hash::sha256;
use oxiflipper_kit::{Language, Right as KitRight, Rights};
use oxiflipper_ports::{
    Desk, Permit, Slot,
    mods::{About, Among, Delete, Installed, Key, Kin, Mods, Refusal, Right, Trouble, Trust, Which},
    serve,
};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_sandbox::{
    Bell, Counters, Door, Files as _, Guest, Head, Keeper, List, Listed, Machine, Opening, Piece, Pieces, Sizes,
    Sorter, Visit, run,
};
use oxiflipper_storage::Storage;
use puppet::{Does, Mute, Outside, Puppet};

const SIZES: Sizes = Sizes { code: 40, stack: 1024, data: 8, zeros: 16, moves: 0 };

/// What a package says about itself.
#[derive(Clone, Copy)]
struct Made<'a> {
    id: &'a str,
    name: &'a str,
    folder: &'a str,
    old_folder: Option<&'a str>,
    version: &'a str,
    rights: Rights,
}

/// What comes with each of them.
const SHIPPED: (&str, &[u8]) = ("bands.txt", b"AM FM");

const RADIO: Made<'_> = Made {
    id: "radio",
    name: "Radio",
    folder: "radio",
    old_folder: None,
    version: "1.0",
    rights: Rights::NONE.with(KitRight::Radio).with(KitRight::AllFiles),
};

fn package(made: Made<'_>) -> Vec<u8> {
    let mut bytes = [0; LONGEST_CARD];
    let mut to = Writer::new(&mut bytes);
    [made.id, made.name, made.name, "Hears waves", "Ouve ondas"].into_iter().for_each(|text| to.put(text));
    to.put(9_u8);
    to.put(made.folder);
    to.put(made.old_folder);
    to.put(None::<u8>);
    [made.version, "0.1", "Someone"].into_iter().for_each(|text| to.put(text));
    [None::<&str>; 2].into_iter().for_each(|text| to.put(text));
    to.put(None::<u8>);
    to.put(made.rights.bits());
    to.put(None::<u8>);
    to.put(0_u16);
    to.put(None::<u8>);
    to.put(false);
    let length = to.finish().expect("it is short");
    let mut entry = [0; 32];
    let listed = Listed { name: SHIPPED.0, bytes: SHIPPED.1.len() as u32 }.write(&mut entry).expect("it is short");
    let list = List { bytes: SHIPPED.1.len() as u32, hash: sha256(&[SHIPPED.1]) }.write();
    let list = [&list[..], &entry[..listed]].concat();
    let mut head = Head { calls: VERSION, card: length as u16, sizes: SIZES, list: list.len() as u32, hash: [0; 32] };
    let body = [&bytes[..length], &[0x11; 48], &list].concat();
    head.hash = sha256(&[&head.write()[..Head::HASHED], &body]);
    [&head.write()[..], &body, SHIPPED.1].concat()
}

/// Opens an app that saves `it.txt` in its folder, and goes on until it is closed.
struct Fake<'a> {
    device: &'a Device,
    shell: &'a Bell,
    visit: &'a RefCell<Option<Rc<Visit<'a>>>>,
    log: &'a RefCell<Vec<String>>,
    first: &'a Cell<[u8; 32]>,
}

struct Once(Option<&'static [u8]>);

impl Pieces for Once {
    async fn next(&mut self) -> Piece<'_> {
        self.0.take().map_or(Piece::End, Piece::Bytes)
    }
}

impl Door for Fake<'_> {
    fn with<T>(&self, act: impl FnOnce(&Visit<'_>) -> T) -> Option<T> {
        let visit = self.visit.borrow().clone();
        visit.map(|visit| act(&visit))
    }
}

struct Room(Box<Sorter>);

impl core::ops::Deref for Room {
    type Target = Sorter;
    fn deref(&self) -> &Sorter {
        &self.0
    }
}

impl DerefMut for Room {
    fn deref_mut(&mut self) -> &mut Sorter {
        &mut self.0
    }
}

impl Machine for Fake<'_> {
    type Room<'a>
        = Room
    where
        Self: 'a;

    fn room(&self) -> Option<Room> {
        self.log.borrow_mut().push("made the list".into());
        Some(Room(Box::new(Sorter::EMPTY)))
    }

    fn language(&self) -> Language {
        Language::English
    }

    fn time(&self) -> u32 {
        self.device.clock.time() as u32
    }

    async fn run(&self, opening: Opening<'_>) -> Result<(), Trouble> {
        let mut memory = vec![0; opening.memory().size()];
        opening.load(&mut memory, 0x2001_0000).await?;
        let mut home = opening.home()?;
        self.first.set(*opening.allowed().to_bytes()[32..].first_chunk().expect("it is there"));
        let mut shipped = [0; SHIPPED.1.len()];
        assert_eq!(home.read("/assets/bands.txt", 0, &mut shipped).await, Ok(shipped.len()));
        assert_eq!(shipped, SHIPPED.1);
        let may = home.list("/ext/nfc", 0, &mut |_| true).await.is_ok();
        self.log.borrow_mut().push(format!("opens, and reads all: {may}"));
        home.save("it.txt", oxiflipper_kit::Over::Itself, &mut Once(Some(b"it"))).await.expect("it has room");
        let visit = Rc::new(Visit::new(self.shell, Language::English, Turn::Landscape));
        *self.visit.borrow_mut() = Some(visit.clone());
        let is_lent = Cell::new(false);
        let world = Outside { clock: &self.device.clock, is_lent: &is_lent };
        let puppet = Puppet::new(self.device.clock.clone(), |event| match event {
            Event::Back => Does::Says(Did::Closed),
            _ => Does::Says(Did::Moved),
        });
        let mut guest = Guest::new(puppet, home, Mute, Mute, visit.screen());
        let end = run(&mut guest, &visit, &world, None, 0).await;
        self.visit.borrow_mut().take();
        self.log.borrow_mut().push("closed".into());
        end.map(drop).map_err(|_| Trouble::Refused(Refusal::Broke))
    }
}

struct Allowed;
impl Permit for Allowed {}

struct Rig<'a> {
    tasks: Tasks<'a>,
    device: &'a Device,
    counters: &'a Counters,
    visit: &'a RefCell<Option<Rc<Visit<'a>>>>,
    log: &'a RefCell<Vec<String>>,
    /// The first file of the mod that opened last, from which its key is made.
    first: &'a Cell<[u8; 32]>,
}

impl<'a> Rig<'a> {
    fn settle(&mut self) {
        self.tasks.run_for(&self.device.clock, 1);
    }

    /// Asks as the screen does, and waits for the answer.
    fn ask<T: 'a>(&mut self, ask: impl AsyncFnOnce(&mut Mods<'_>) -> T + 'a) -> T {
        let done = Rc::new(RefCell::new(None));
        let (into, counters) = (done.clone(), self.counters);
        self.tasks.add(async move {
            let end = ask(&mut Mods::new(&counters.front)).await;
            *into.borrow_mut() = Some(end);
        });
        self.settle();
        done.take().expect("it was answered")
    }

    fn names(&mut self, with: &'static str) -> Vec<String> {
        self.ask(async move |mods| {
            let mut names = Vec::new();
            let mut each = |listed: oxiflipper_ports::mods::Listed| {
                names.push(format!("{}{}", listed.name.as_str(), if listed.refused.is_some() { "!" } else { "" }));
                ControlFlow::Continue(())
            };
            let of = if with.is_empty() { Among::All } else { Among::With(with) };
            let count = mods.list(of, 0, &mut each).await.expect("a list");
            assert_eq!(usize::from(count), names.len());
            names
        })
    }

    /// Opens it and does not wait. The number is that of the task that waits for its end.
    fn open(&mut self, id: &'static str, end: &'a Cell<Option<Result<(), Trouble>>>) -> usize {
        let counters = self.counters;
        let task = self.tasks.add(async move {
            end.set(Some(Mods::new(&counters.front).open(&key(id), None).await));
        });
        self.settle();
        task
    }

    fn about(&mut self, id: &'static str) -> About {
        self.ask(async move |mods| mods.about(Which::Key(&key(id))).await.expect("it is there"))
    }

    fn trust(&mut self, id: &'static str, kin: Kin) -> Result<(), Trouble> {
        self.ask(async move |mods| mods.trust(&key(id), kin).await)
    }

    fn install(&mut self, from: &'static str) -> Result<Installed, Trouble> {
        self.ask(async move |mods| mods.install(from, "", true, &mut |_, _| ()).await)
    }

    /// Opens and closes it, and gives what its key is made from.
    fn first(&mut self, id: &'static str, end: &'a Cell<Option<Result<(), Trouble>>>) -> [u8; 32] {
        self.open(id, end);
        self.back();
        assert_eq!(end.take(), Some(Ok(())));
        self.first.get()
    }

    fn back(&mut self) {
        let visit = self.visit.borrow().clone().expect("it is open");
        visit.close(self.device.clock.time() as u32);
        self.settle();
    }
}

fn key(id: &str) -> Key {
    Key::Mod(Text::of(id))
}

fn with_card(
    fill: impl FnOnce(&Device),
    test: impl for<'a> FnOnce(&mut Rig<'a>, &'a Cell<Option<Result<(), Trouble>>>),
) {
    let device = Device::new();
    device.card.put("nfc/Casa.nfc", b"card");
    fill(&device);
    let (desk, person) = (Desk::new(), Desk::new());
    let desks = [&desk, &person];
    let storage = RefCell::new(Storage::new(device.card.clone()));
    let (counters, shell) = (Counters::new(), Bell::new());
    let (visit, log, end) = (RefCell::new(None), RefCell::default(), Cell::new(None));
    let first = Cell::default();
    let mut tasks = Tasks::new();
    tasks.add(serve(async || storage.borrow_mut(), &desks, Box::leak(Box::default()), &device.clock));
    tasks.add(async { Slot::new(desks[1]).mount().await.expect("a card") });
    tasks.settle();
    let machine = Fake { device: &device, shell: &shell, visit: &visit, log: &log, first: &first };
    let mut keeper = Keeper::new(&counters, &desk, &device.clock, [7; 32], machine);
    tasks.add(async {
        loop {
            counters.wanted().await;
            keeper.serve().await;
        }
    });
    test(&mut Rig { tasks, device: &device, counters: &counters, visit: &visit, log: &log, first: &first }, &end);
}

#[test]
fn the_list_has_each_mod_once_by_name_and_is_made_again_only_for_a_change() {
    let old = package(Made { name: "Zebra", ..RADIO });
    let fill = |device: &Device| {
        let mut cut = package(Made { id: "cut", name: "Cut", ..RADIO });
        cut.truncate(90);
        device.card.put("apps/Tools/zebra.oxi", &old);
        device.card.put("apps/Tools/cut.oxi", &cut);
        device.card.put("apps/Games/snake.oxi", &package(Made { id: "snake", name: "snake", ..RADIO }));
        device.card.put("apps/Games/Snake.save", b"not one");
        device.card.put("apps/hello.js", b"print(1)");
        device.card.put("apps_data/radio/old.txt", b"12345");
    };
    with_card(fill, |rig, _| {
        assert_eq!(rig.names(""), ["cut!", "hello", "snake", "Zebra"]);
        assert_eq!(rig.names("SNA"), ["snake"]);
        assert_eq!(rig.log.take(), ["made the list"]);
        let mut folders = rig.ask(async |mods| {
            let mut folders = Vec::new();
            mods.folders(&mut |folder| folders.push(folder.to_owned())).await.expect("folders");
            folders
        });
        folders.sort();
        assert_eq!(folders, ["Games", "Tools"]);
        // Its files count too.
        let bytes = rig.ask(async |mods| {
            let mut bytes = 0;
            let each = &mut |listed: oxiflipper_ports::mods::Listed| {
                bytes = listed.bytes;
                ControlFlow::Break(())
            };
            assert_eq!(mods.list(Among::All, 3, each).await, Ok(4));
            bytes
        });
        assert_eq!(bytes as usize, old.len() + 5);
        // Another file, and then the same mod in two of them.
        rig.device.card.put("apps/Tools/zebra.oxi", &package(Made { name: "An aerial", ..RADIO }));
        rig.device.card.put("apps/Games/copy.oxi", &package(Made { name: "An aerial", ..RADIO }));
        assert_eq!(rig.names(""), ["An aerial", "cut!", "hello", "snake"]);
    });
}

#[test]
fn a_mod_opens_after_a_yes_to_its_very_file_and_has_only_the_rights_that_it_was_given() {
    let fill = |device: &Device| device.card.put("apps/radio.oxi", &package(RADIO));
    with_card(fill, |rig, end| {
        let about = |rig: &mut Rig<'_>| rig.device.card.file("apps/radio.oxi").is_some();
        assert!(about(rig));
        let trust = |mods: Rc<RefCell<Option<Trust>>>| {
            async move |all: &mut Mods<'_>| {
                let about = all.about(Which::Path("/ext/apps/radio.oxi")).await.expect("it is there");
                *mods.borrow_mut() = Some(about.trust);
                (about.rights.get(Right::Radio), about.rights.get(Right::Pins))
            }
        };
        let seen = Rc::new(RefCell::new(None));
        assert_eq!(rig.ask(trust(seen.clone())), (Some(false), None));
        assert_eq!(seen.take(), Some(Trust::Unknown));
        rig.open("radio", end);
        assert_eq!(end.take(), Some(Err(Trouble::Unsigned)));
        assert_eq!(
            rig.ask(async |mods| mods.allow(&key("radio"), Right::AllFiles, true).await),
            Err(Trouble::Unsigned)
        );

        assert_eq!(rig.ask(async |mods| mods.trust(&key("radio"), Kin::Another).await), Ok(()));
        rig.log.take();
        rig.open("radio", end);
        rig.back();
        assert_eq!(
            (end.take(), rig.log.take()),
            (Some(Ok(())), vec!["opens, and reads all: false".into(), "closed".into()])
        );
        assert_eq!(rig.device.card.file("apps_data/radio/it.txt").as_deref(), Some(&b"it"[..]));

        assert_eq!(rig.ask(async |mods| mods.allow(&key("radio"), Right::AllFiles, true).await), Ok(()));
        rig.open("radio", end);
        rig.back();
        assert_eq!(rig.log.take()[0], "opens, and reads all: true");

        // The next version is another file.
        rig.device.card.put("apps/radio.oxi", &package(Made { version: "1.1", ..RADIO }));
        assert_eq!(rig.ask(trust(seen.clone())), (Some(false), None));
        end.set(None);
        rig.open("radio", end);
        assert_eq!(end.take(), Some(Err(Trouble::Unsigned)));
    });
}

#[test]
fn a_folder_belongs_to_the_mod_that_was_allowed_first() {
    let thief = Made { id: "thief", name: "Thief", folder: "RADIO", ..RADIO };
    let fill = |device: &Device| {
        device.card.put("apps/radio.oxi", &package(RADIO));
        device.card.put("apps/thief.oxi", &package(thief));
        device.card.put("apps/none.oxi", &package(Made { id: "none", folder: "..", ..RADIO }));
    };
    with_card(fill, |rig, end| {
        for id in ["radio", "thief"] {
            assert_eq!(rig.ask(async move |mods| mods.trust(&key(id), Kin::Another).await), Ok(()));
            rig.open(id, end);
            rig.back();
            assert_eq!(end.take(), Some(Ok(())));
        }
        assert_eq!(rig.device.card.names("apps_data"), ["radio", "RADIO-2"]);
        let refused = Err(Trouble::Refused(Refusal::Damaged));
        assert_eq!(rig.ask(async |mods| mods.trust(&key("none"), Kin::Another).await), refused);

        // Its folder stays its own while the files are there.
        let how = Delete { is_for_good: false, keeps_files: true };
        rig.ask(async move |mods| mods.delete(&key("radio"), how, &Allowed, &mut |_, _| ()).await).expect("a number");
        rig.open("thief", end);
        rig.back();
        assert_eq!(rig.device.card.names("apps_data"), ["radio", "RADIO-2"]);

        // Somebody else wrote what the person is said to have allowed.
        end.set(None);
        let mut allowed = rig.device.card.file(".mods/allowed").expect("it is there");
        *allowed.last_mut().expect("the seal") ^= 1;
        rig.device.card.put(".mods/allowed", &allowed);
        rig.open("thief", end);
        assert_eq!(end.take(), Some(Err(Trouble::Unsigned)));
    });
}

#[test]
fn an_open_mod_stays_for_who_comes_back_and_goes_for_who_asks_for_something_else() {
    let fill = |device: &Device| {
        device.card.put("apps/radio.oxi", &package(RADIO));
        device.card.put("apps/other.oxi", &package(Made { id: "other", folder: "other", ..RADIO }));
    };
    with_card(fill, |rig, end| {
        for id in ["radio", "other"] {
            assert_eq!(rig.ask(async move |mods| mods.trust(&key(id), Kin::Another).await), Ok(()));
        }
        rig.log.take();
        let waits = rig.open("radio", end);
        let counters = rig.counters;
        let said = Rc::new(Cell::new(None));
        let into = said.clone();
        rig.tasks.add(async move { into.set(Some(Mods::new(&counters.asked).open(&key("other"), None).await)) });
        rig.settle();
        assert_eq!(said.take(), Some(Err(Trouble::Busy)));

        // The person goes to another area, and it closes there.
        rig.tasks.drop(waits);
        rig.settle();
        assert_eq!(rig.log.borrow().len(), 1);
        rig.open("radio", end);
        assert_eq!((rig.log.borrow().len(), end.take()), (1, None));
        rig.back();
        assert_eq!(end.take(), Some(Ok(())));
        let waits = rig.open("radio", end);
        rig.tasks.drop(waits);
        rig.settle();
        rig.back();
        rig.log.take();
        rig.open("radio", end);
        assert_eq!((rig.log.borrow().len(), end.take()), (0, Some(Ok(()))));

        // Another one takes its place.
        let waits = rig.open("radio", end);
        rig.tasks.drop(waits);
        rig.settle();
        rig.open("other", end);
        let reads = "opens, and reads all: false";
        assert_eq!(rig.log.take(), [reads, "closed", reads]);
        rig.back();
        assert_eq!(end.take(), Some(Ok(())));
    });
}

#[test]
fn an_older_version_leaves_its_files_to_the_new_one_and_nothing_else_can_be_taken() {
    let fill = |device: &Device| {
        device.card.put("qrcodes/site.qrcode", b"code");
        let old = |id, old| package(Made { id, folder: id, old_folder: Some(old), ..RADIO });
        device.card.put("apps/qr.oxi", &old("qr", "qrcodes"));
        device.card.put("apps/bad.oxi", &old("bad", "nfc"));
    };
    with_card(fill, |rig, end| {
        for id in ["qr", "bad"] {
            assert_eq!(rig.ask(async move |mods| mods.trust(&key(id), Kin::Another).await), Ok(()));
            rig.open(id, end);
            rig.back();
        }
        assert_eq!(rig.device.card.names("apps_data/qr"), ["site.qrcode", "it.txt"]);
        assert_eq!(rig.device.card.names("apps_data/bad"), ["it.txt"]);
        assert!(rig.device.card.file("nfc/Casa.nfc").is_some());
    });
}

#[test]
fn a_mod_is_installed_over_the_one_from_before_and_deleted_with_its_files() {
    let new = package(Made { version: "2.0", ..RADIO });
    let fill = |device: &Device| {
        device.card.put("apps/Tools/old name.oxi", &package(RADIO));
        device.card.put("Download/Radio.oxi", &new);
        device.card.put("Download/bad.oxi", &new[..new.len() - 1]);
        device.card.put("apps_data/radio/it.txt", b"it");
    };
    let install = |from: &'static str, is_unsigned| {
        async move |mods: &mut Mods<'_>| mods.install(from, "Radio", is_unsigned, &mut |_, _| ()).await
    };
    with_card(fill, |rig, end| {
        assert_eq!(rig.ask(install("/ext/Download/Radio.oxi", false)), Err(Trouble::Unsigned));
        let damaged = Err(Trouble::Refused(Refusal::Damaged));
        assert_eq!(rig.ask(install("/ext/Download/bad.oxi", true)), damaged);
        assert_eq!(rig.device.card.names("apps/Tools"), ["old name.oxi"]);

        let (id, version, replaced) = (Text::of("radio"), Text::of("2.0"), Some(Text::of("1.0")));
        let installed = rig.ask(install("/ext/Download/Radio.oxi", true));
        assert_eq!(installed, Ok(Installed { id, version, replaced }));
        assert_eq!(rig.device.card.file("apps/Radio/Radio.oxi"), Some(new.clone()));
        assert_eq!(rig.device.card.names("apps/Tools"), [""; 0]);
        assert_eq!(rig.device.card.names(".trash/1"), ["old name.oxi"]);
        // Whoever installed it said that it may open.
        rig.open("radio", end);
        rig.back();
        assert_eq!(end.take(), Some(Ok(())));

        let how = Delete { is_for_good: false, keeps_files: false };
        let deleted = rig.ask(async move |mods| mods.delete(&key("radio"), how, &Allowed, &mut |_, _| ()).await);
        assert_eq!(deleted, Ok(Some(3)));
        assert_eq!(rig.device.card.names(".trash/2"), ["radio"]);
        assert_eq!(rig.names(""), [""; 0]);
    });
}

/// The id, the name and the folder are what anybody can write.
#[test]
fn only_the_person_hands_the_folder_and_the_key_to_a_newer_version() {
    let newer = package(Made { version: "2.0", ..RADIO });
    let copy = package(Made { version: "6.6", ..RADIO });
    let fill = |device: &Device| {
        device.card.put("apps/radio.oxi", &package(RADIO));
        device.card.put("Download/radio.oxi", &newer);
    };
    let delete = |is_for_good| Delete { is_for_good, keeps_files: false };
    with_card(fill, |rig, end| {
        assert_eq!(rig.trust("radio", Kin::Newer), Err(Trouble::Unsigned));
        assert_eq!(rig.trust("radio", Kin::Another), Ok(()));
        let first = rig.first("radio", end);
        rig.device.card.put("apps_data/radio/log.txt", b"1 2 3");

        // A program brings the next version. It cannot say what it is.
        assert!(rig.install("/ext/Download/radio.oxi").is_ok());
        rig.open("radio", end);
        assert_eq!(end.take(), Some(Err(Trouble::Unsigned)));
        let about = rig.about("radio");
        assert_eq!((about.before, about.file_bytes), (Some(Text::of("Radio")), None));
        assert_eq!(rig.trust("radio", Kin::Newer), Ok(()));
        assert_eq!(rig.first("radio", end), first);
        let about = rig.about("radio");
        assert_eq!((about.before, about.folder.as_str(), about.file_bytes), (None, "radio", Some(7)));

        // Somebody else's says the same of itself. It neither gets nor deletes the files.
        rig.device.card.put("apps/radio.oxi", &copy);
        assert_eq!(rig.trust("radio", Kin::Another), Ok(()));
        assert_ne!(rig.first("radio", end), first);
        assert_eq!(rig.device.card.names("apps_data"), ["radio", "radio-2"]);
        let gone = rig.ask(async move |mods| mods.delete(&key("radio"), delete(true), &Allowed, &mut |_, _| ()).await);
        assert_eq!(gone, Ok(None));
        assert_eq!(rig.device.card.names("apps_data"), ["radio"]);

        // From the trash it comes back to its folder and its key, after a yes.
        rig.device.card.put("apps/radio.oxi", &newer);
        let gone = rig.ask(async move |mods| mods.delete(&key("radio"), delete(false), &Allowed, &mut |_, _| ()).await);
        assert!(gone.is_ok());
        rig.device.card.put("apps/radio.oxi", &newer);
        rig.open("radio", end);
        assert_eq!(end.take(), Some(Err(Trouble::Unsigned)));
        assert_eq!(rig.trust("radio", Kin::Another), Ok(()));
        assert_eq!((rig.first("radio", end), rig.about("radio").folder.as_str()), (first, "radio"));
    });
}

#[test]
fn an_update_that_fails_leaves_the_one_from_before_as_it_was() {
    let fill = |device: &Device| {
        device.card.put("apps/radio.oxi", &package(RADIO));
        device.card.put("Download/radio.oxi", &package(Made { version: "2.0", ..RADIO }));
        device.card.put("apps/Tools", b"not a folder");
    };
    with_card(fill, |rig, end| {
        assert_eq!(rig.trust("radio", Kin::Another), Ok(()));
        let first = rig.first("radio", end);
        let into =
            async |mods: &mut Mods<'_>| mods.install("/ext/Download/radio.oxi", "Tools", true, &mut |_, _| ()).await;
        assert!(rig.ask(into).is_err());
        assert_eq!(rig.device.card.file("apps/radio.oxi"), Some(package(RADIO)));
        assert_eq!(rig.first("radio", end), first);
    });
}

#[test]
fn a_file_that_the_card_lost_hides_no_other_one_and_can_go() {
    let fill = |device: &Device| {
        ["a", "lost", "z"].into_iter().for_each(|id| {
            device.card.put(&format!("apps/{id}.oxi"), &package(Made { id, name: id, folder: id, ..RADIO }));
        });
        device.card.lose(b"LOST    OXI");
    };
    with_card(fill, |rig, _| {
        assert_eq!(rig.names(""), ["a", "lost!", "z"]);
        let how = Delete { is_for_good: false, keeps_files: false };
        let gone = rig.ask(async move |mods| mods.delete(&key("lost"), how, &Allowed, &mut |_, _| ()).await);
        assert_eq!(gone, Ok(None));
        assert_eq!(rig.names(""), ["a", "z"]);
    });
}
