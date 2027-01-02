// SPDX-License-Identifier: GPL-3.0-only

//! The mods on a card in memory: the list, what the person allowed, whose a folder is, and who waits for whom while one is
//! open. What opens is a made-up app that saves one file.

mod puppet;

use std::{
    cell::{Cell, Ref, RefCell, RefMut},
    future::Future,
    ops::{ControlFlow, DerefMut},
    pin::pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use oxiflipper_calls::{Did, Event, Families, LONGEST_CARD, Reader, Request, VERSION, Writer, read_reply};
use oxiflipper_design::{Fact, Text, Turn};
use oxiflipper_hash::sha256;
use oxiflipper_kit::{Family, Language, Over, Right as KitRight, Rights};
use oxiflipper_nfc::Protocol;
use oxiflipper_ports::{
    Desk, Here, Permit, Slot, Stand, Stop,
    mods::{About, Among, Delete, Installed, Key, Kin, Mods, Next, Refusal, Right, Trouble, Trust, Which},
    serve,
};
use oxiflipper_pretend::{Device, Served, Tasks, run as wait, standing};
use oxiflipper_sandbox::{
    Asked, Bell, Counters, Done, Door, Guest, Head, Job, Keeper, List, Listed, Machine, Opening, Sizes, Sorter, Table,
    Tally, Visit, run,
};
use oxiflipper_storage::{Stamp, Storage};
use puppet::{Does, Memory, Mute, Outside, Puppet, answers};

const SIZES: Sizes = Sizes { code: 40, stack: 1024, data: 8, zeros: 16, moves: 0 };

/// What a package says about itself.
#[derive(Clone, Copy)]
struct Made<'a> {
    id: &'a str,
    name: &'a str,
    folder: &'a str,
    old_folder: Option<&'a str>,
    opens: &'a str,
    explains: &'a [Family],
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
    opens: "",
    explains: &[],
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
    to.put(Families::of(made.explains));
    to.put(None::<u8>);
    to.put(false);
    to.put(made.opens);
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
#[derive(Clone)]
struct Fake<'a, 'h> {
    device: &'a Device,
    shell: &'a Bell,
    visit: &'a RefCell<Option<Rc<Visit<'a>>>>,
    log: &'a RefCell<Vec<String>>,
    first: &'a Cell<[u8; 32]>,
    memory: &'a Memory,
    served: &'a Served<'a>,
    /// The keeper stands there too, and so do its errands.
    here: &'h dyn Here,
}

impl Door for Fake<'_, '_> {
    fn with<T>(&self, act: impl FnOnce(&Visit<'_>) -> T) -> Option<T> {
        let visit = self.visit.borrow().clone();
        visit.map(|visit| act(&visit))
    }
}

#[derive(Default)]
struct OnTable(RefCell<Option<Box<Asked>>>);

impl Table for OnTable {
    fn lay(&self) -> Option<RefMut<'_, Asked>> {
        *self.0.borrow_mut() = Some(Box::new(Asked::empty()));
        RefMut::filter_map(self.0.borrow_mut(), |asked| asked.as_deref_mut()).ok()
    }
    fn asked(&self) -> Option<Ref<'_, Asked>> {
        Ref::filter_map(self.0.borrow(), |asked| asked.as_deref()).ok()
    }
    fn clear(&self) {
        self.0.take();
    }
}

struct Full;

impl Table for Full {
    fn lay(&self) -> Option<RefMut<'_, Asked>> {
        None
    }
    fn asked(&self) -> Option<Ref<'_, Asked>> {
        None
    }
    fn clear(&self) {}
}

#[test]
fn whoever_asks_hears_that_there_is_no_memory_for_it() {
    let counters = Counters::new(&Full, &Full);
    let mut mods = Mods::new(&counters.asked);
    let folders = pin!(mods.folders(&mut |_| {})).poll(&mut Context::from_waker(Waker::noop()));
    assert_eq!(folders, Poll::Ready(Err(Trouble::NoRoom)));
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

impl Machine for Fake<'_, '_> {
    type Room<'a>
        = Room
    where
        Self: 'a;

    fn room(&self) -> Option<Room> {
        self.log.borrow_mut().push("made the list".into());
        Some(Room(Box::new(Sorter::EMPTY)))
    }

    async fn errand(&self, job: Job<'_>) -> Option<Result<Done, Trouble>> {
        Some(job.perform(self.here))
    }

    fn language(&self) -> Language {
        Language::English
    }

    fn time(&self) -> u32 {
        self.device.clock.time() as u32
    }

    async fn run(&self, opening: &Opening<'_>) -> Result<Option<Next>, Trouble> {
        if let Some(name) = opening.explains() {
            return self.explain(opening, name).await.map(|()| None);
        }
        let mut memory = vec![0; opening.memory().size()];
        opening.load(self.served, &mut memory, 0x2001_0000).await?;
        self.first.set(*opening.allowed().to_bytes()[32..].first_chunk().expect("it is there"));
        let file = opening.file();
        let requests = [
            Request::List { folder: "/ext/nfc", from: 0 },
            Request::Read { name: "/assets/bands.txt", from: 0, most: 16 },
            Request::Save { name: "it.txt", over: Over::Itself },
            Request::Piece(b"it"),
            Request::Keep,
            Request::Size { name: file.unwrap_or("it.txt") },
        ];
        let heard = answers(opening.home()?, self.served, &requests).await;
        let may = heard[0][0] == 0;
        self.log.borrow_mut().push(format!("opens, and reads all: {may}"));
        assert_eq!(heard[1], [&[0], SHIPPED.1].concat());
        assert_eq!(heard[2..5], [[0]; 3], "it saves");
        if let Some(file) = file {
            self.log.borrow_mut().push(format!("with {file}, of {} bytes", size(&heard[5])));
        }
        let visit = Rc::new(Visit::new(self.shell, self.memory, Language::English, Turn::Landscape, opening.rights()));
        *self.visit.borrow_mut() = Some(visit.clone());
        let is_lent = Cell::new(false);
        let world = Outside { clock: &self.device.clock, is_lent: &is_lent };
        let puppet = Puppet::new(self.device.clock.clone(), |event| match event {
            Event::Back => Does::Says(Did::Closed),
            _ => Does::Says(Did::Moved),
        });
        let mut guest = Guest::new(puppet, opening.home()?, self.served, Mute, Mute, visit.screen(), visit.window());
        let end = run(&mut guest, &visit, &world, opening.file(), 0).await;
        self.visit.borrow_mut().take();
        self.log.borrow_mut().push("closed".into());
        let end = end.map_err(|_| Trouble::Refused(Refusal::Broke))?;
        Ok(end.map(|next| Next { file: next.file, comes_back: next.comes_back }))
    }
}

impl Fake<'_, '_> {
    async fn explain(&self, opening: &Opening<'_>, name: &str) -> Result<(), Trouble> {
        self.log.borrow_mut().push(format!("asks {}", opening.id()));
        let size = size(&answers(opening.home()?, self.served, &[Request::Size { name }]).await[0]);
        match opening.id() {
            "breaks" => return Err(Trouble::Refused(Refusal::Broke)),
            "knows" => {
                let mut facts = [0; 64];
                let mut to = Writer::new(&mut facts);
                to.put(Fact::new("Bytes", &size.to_string()));
                let length = to.finish().expect("it is short");
                opening.tell(&facts[..length]).await;
            }
            _ => {}
        }
        Ok(())
    }
}

/// What the card says to an app that may know how large a file is.
fn size(answer: &[u8]) -> u32 {
    let mut from = Reader::new(answer);
    assert_eq!(read_reply(&mut from), Ok(Ok(())));
    from.take().expect("a size")
}

struct Allowed;
impl Permit for Allowed {}

type Ended = Cell<Option<Result<Option<Next>, Trouble>>>;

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
    fn open(&mut self, id: &'static str, end: &'a Ended) -> usize {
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
    fn first(&mut self, id: &'static str, end: &'a Ended) -> [u8; 32] {
        self.open(id, end);
        self.back();
        assert_eq!(end.take(), Some(Ok(None)));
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

/// It is there until the end of all tests, because whoever has a stack of its own may have nothing that goes before it.
fn lasting<T>(one: T) -> &'static T {
    Box::leak(Box::new(one))
}

fn with_card(fill: impl FnOnce(&Device), test: impl for<'a> FnOnce(&mut Rig<'a>, &'a Ended)) {
    let device = lasting(Device::new());
    device.card.put("nfc/Casa.nfc", b"card");
    fill(device);
    let desks = lasting([Desk::new(), Desk::new()]);
    let (desk, person) = (&desks[0], &desks[1]);
    let storage = lasting(RefCell::new(Storage::new(device.card.clone())));
    let (counters, shell, memory) = (
        lasting(Counters::new(lasting(OnTable::default()), lasting(OnTable::default()))),
        lasting(Bell::new()),
        lasting(Memory::default()),
    );
    let (visit, log, first) = (lasting(RefCell::new(None)), lasting(RefCell::default()), lasting(Cell::default()));
    let end = lasting(Cell::new(None));
    let served = lasting(Served::new(async move {
        serve(async || storage.borrow_mut(), &[desk, person], Box::leak(Box::default()), &device.clock).await
    }));
    let mut tasks = Tasks::new();
    tasks.add(served.task());
    tasks.add(async { Slot::new(person).mount().await.expect("a card") });
    tasks.settle();
    tasks.add(standing(move |here| {
        let machine = Fake { device, shell, visit, log, first, memory, served, here };
        let mut keeper = Keeper::new(counters, desk, &device.clock, Tally::open(&device.store, [7; 32]), machine);
        let keeps = async {
            loop {
                counters.wanted().await;
                keeper.serve().await;
            }
        };
        let stop = Stop::new();
        Stand::new(here, &stop).wait(keeps)
    }));
    test(&mut Rig { tasks, device, counters, visit, log, first }, end);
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
fn of_two_files_with_the_same_mod_the_newer_one_counts() {
    let write = |device: &Device, path: &str, year, made| {
        let mut computer = Storage::new(device.card.clone());
        wait(async {
            computer.mount().await?;
            computer.set_now(Stamp { year, ..Stamp::EARLIEST });
            let mut saving = computer.save(path).await?;
            saving.write(&package(made)).await?;
            saving.finish().await?;
            computer.unmount().await
        })
        .expect("it has room");
    };
    let (old, new) = (Made { name: "Old", ..RADIO }, Made { name: "New", ..RADIO });
    let fill = |device: &Device| {
        device.card.put("apps/Tools/other.oxi", &package(Made { id: "other", name: "Other", ..RADIO }));
        write(device, "apps/Tools/a.oxi", 2026, new);
        write(device, "apps/Tools/b.oxi", 2025, old);
    };
    with_card(fill, |rig, _| {
        assert_eq!(rig.names(""), ["New", "Other"]);
        write(rig.device, "apps/Tools/b.oxi", 2027, old);
        assert_eq!(rig.names(""), ["Old", "Other"]);
    });
}

#[test]
fn a_mod_is_offered_for_the_files_that_it_opens_and_reads_the_one_that_was_chosen() {
    let fill = |device: &Device| {
        device.card.put("apps/radio.oxi", &package(Made { opens: ".wav\nnfc/*.nfc", ..RADIO }));
        device.card.put("apps/other.oxi", &package(Made { id: "other", opens: ".wave", ..RADIO }));
    };
    with_card(fill, |rig, _| {
        for (path, count) in [("/ext/nfc/Casa.nfc", 1), ("/ext/Music/A.WAV", 1), ("/ext/Casa.nfc", 0)] {
            let list = async move |mods: &mut Mods<'_>| {
                mods.list(Among::Opening(path), 0, &mut |_| ControlFlow::Continue(())).await
            };
            assert_eq!(rig.ask(list), Ok(count), "{path}");
        }
        rig.ask(async |mods| mods.trust(&key("radio"), Kin::Another).await).expect("it is whole");
        rig.log.take();
        let counters = rig.counters;
        rig.tasks.add(async move {
            _ = Mods::new(&counters.front).open(&key("radio"), Some("/ext/nfc/Casa.nfc")).await;
        });
        rig.settle();
        assert_eq!(rig.log.take(), ["opens, and reads all: false", "with /ext/nfc/Casa.nfc, of 4 bytes"]);
    });
}

#[test]
fn a_card_is_explained_by_the_first_mod_that_knows_it_and_that_the_person_allowed() {
    let fill = |device: &Device| {
        for id in ["asleep", "breaks", "knows", "later", "other"] {
            let explains: &[Family] = if id == "other" { &[Family::Slix] } else { &[Family::Desfire, Family::Emv] };
            let bytes = package(Made { id, name: id, folder: id, explains, ..RADIO });
            device.card.put(&format!("apps/{id}.oxi"), &bytes);
        }
    };
    with_card(fill, |rig, _| {
        for id in ["breaks", "knows", "later", "other"] {
            rig.ask(async move |mods| mods.trust(&key(id), Kin::Another).await).expect("it is whole");
        }
        for (protocol, facts, asked) in [
            (Protocol::Desfire, &["Bytes: 4"][..], &["asks breaks", "asks knows"][..]),
            (Protocol::Slix, &[], &["asks other"]),
            (Protocol::Felica, &[], &[]),
        ] {
            rig.log.take();
            let heard = rig.ask(async move |mods| {
                let mut heard = Vec::new();
                let tell = &mut |fact: Fact<'_>| heard.push(format!("{}: {}", fact.name, fact.value));
                let is_known = mods.explain(protocol, "/ext/nfc/Casa.nfc", tell).await;
                assert_eq!(is_known, Ok(!heard.is_empty()));
                heard
            });
            assert_eq!(heard, facts);
            assert_eq!(rig.log.take(), asked);
        }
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
            (Some(Ok(None)), vec!["opens, and reads all: false".into(), "closed".into()])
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
            assert_eq!(end.take(), Some(Ok(None)));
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

        // Somebody puts back the file from before the person took something back.
        let allow =
            |is_allowed| async move |mods: &mut Mods<'_>| mods.allow(&key("thief"), Right::AllFiles, is_allowed).await;
        rig.ask(allow(true)).expect("it is there");
        let before = rig.device.card.file(".mods/allowed").expect("it is there");
        rig.ask(allow(false)).expect("it is there");
        let after = rig.device.card.file(".mods/allowed").expect("it is there");
        rig.device.card.put(".mods/allowed", &before);
        end.set(None);
        rig.open("thief", end);
        assert_eq!(end.take(), Some(Err(Trouble::Unsigned)));
        rig.device.card.put(".mods/allowed", &after);

        // Somebody else wrote what the person is said to have allowed.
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
        assert_eq!(end.take(), Some(Ok(None)));
        let waits = rig.open("radio", end);
        rig.tasks.drop(waits);
        rig.settle();
        rig.back();
        rig.log.take();
        rig.open("radio", end);
        assert_eq!((rig.log.borrow().len(), end.take()), (0, Some(Ok(None))));

        // Another one takes its place.
        let waits = rig.open("radio", end);
        rig.tasks.drop(waits);
        rig.settle();
        rig.open("other", end);
        let reads = "opens, and reads all: false";
        assert_eq!(rig.log.take(), [reads, "closed", reads]);
        rig.back();
        assert_eq!(end.take(), Some(Ok(None)));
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
        assert_eq!(end.take(), Some(Ok(None)));

        let how = Delete { is_for_good: false, keeps_files: false };
        let deleted = rig.ask(async move |mods| mods.delete(&key("radio"), how, &Allowed, &mut |_, _| ()).await);
        assert_eq!(deleted, Ok(Some(2)));
        assert_eq!(rig.device.card.names("apps_data"), [""; 0]);
        // It is one thing in there, and comes back as one.
        let mut names = rig.device.card.names(".trash/2");
        names.sort();
        assert_eq!(names, ["Radio.oxi", "radio"]);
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
