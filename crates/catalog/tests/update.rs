// SPDX-License-Identifier: GPL-3.0-only

//! The screens of update with whoever does their work, on a pretend device with real files. After the restart the updater
//! runs too, on a pretend chip, so what each leaves for the other is what the other reads.

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use common::{Flipper, made_up, ours, package};
use device::{Device, System};
use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_update::{self as update, Doing};
use oxiflipper_bundle::Parts;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_hash::sha256;
use oxiflipper_modules::{Build, Lengths, Listed, Manifest, Needed, Record};
use oxiflipper_packages::{Asker, Own, Ports};
use oxiflipper_ports::{self as ports, CHOSEN, Charge, Desk, Files, Slot, Stand, machine::Deed, serve};
use oxiflipper_pretend::{Device as Pretend, Tasks, standing};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, SettingsRestore, SettingsRestoreResult, SettingsSave,
    SettingsSaveResult, UpdateCheck, UpdateInstall, UpdateList, UpdateListResult, UpdateRepair, UpdateRepairResult,
};
use oxiflipper_rescue::PAGE;
use oxiflipper_storage::Storage;
use oxiflipper_trash::{Who, read, restore};
use oxiflipper_ui::{Ending, Language, Order, Reply, Ticket, Told, Work as _, Yes};
use oxiflipper_update::{OWN, Workspace};

use crate::common;
use crate::device;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const NEW: &str = "/ext/update/new/update.fuf";

/// What lives in a `static` of the firmware.
struct Room {
    pretend: Pretend,
    jobs: Runner<Order<Work>, update::Found, 2>,
    desks: [Desk; 2],
    ending: Cell<Option<Ending>>,
    needed: Cell<Needed>,
}

impl Room {
    fn new(pretend: &Pretend) -> &'static Self {
        let (desks, needed) = ([Desk::new(), Desk::new()], Cell::new(Needed::NOTHING));
        let room = Self { pretend: pretend.clone(), jobs: Runner::new(), desks, ending: Cell::new(None), needed };
        Box::leak(Box::new(room))
    }
}

/// The task that has the drivers.
async fn worker(room: &'static Room) {
    loop {
        let (running, Order { work, permit, .. }) = room.jobs.next().await;
        let Work::Update(work) = work else { panic!("nothing else has any work") };
        let running = Rc::new(running);
        let job = running.clone();
        let works = standing(move |here| {
            let Pretend { clock, battery, machine, store, .. } = &room.pretend;
            let program = permit.as_ref().and_then(|permit| permit.program()).map(|name| name.as_str());
            let permit = permit.as_ref().map(|permit| permit as &dyn ports::Permit);
            let own = Own { store, chosen: store };
            let ports = Ports { card: &room.desks[0], clock, battery, machine, needed: room.needed.get(), own };
            let (here, tell, asker) = (Stand::new(here, job.stop()), &job.tell(), Asker { permit, program });
            update::work(&work, Doing { ports, asker, here, tell }, &mut Box::new(Workspace::new()))
        });
        room.ending.set(running.run(&room.pretend.clock, || works).await);
    }
}

struct Stage {
    room: &'static Room,
    tasks: Tasks<'static>,
    device: Device,
    number: u32,
    ended: Option<Ending>,
}

impl Stage {
    fn new(room: &'static Room) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async move {
            let storage = RefCell::new(Storage::new(room.pretend.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.desks[0], &room.desks[1]],
                Box::leak(Box::default()),
                &room.pretend.clock,
            )
            .await
        });
        tasks.add(worker(room));
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        let mut stage = Self { room, tasks, device, number: 0, ended: None };
        stage.mount();
        stage
    }

    fn mount(&mut self) {
        let room = self.room;
        self.tasks.add(async move { assert!(Slot::new(&room.desks[1]).mount().await.is_ok()) });
        self.tasks.settle();
    }

    /// Does all that there is to do in this moment.
    fn run(&mut self, device: &mut Device) {
        let Self { room, tasks, number, .. } = self;
        loop {
            if room.jobs.front().is_some_and(|number| !device.shell.wants(number)) {
                room.jobs.stop(*number, Why::Person);
            }
            let begin = |_: &Ticket| {
                room.jobs.front().is_none().then(|| {
                    *number += 1;
                    *number
                })
            };
            if let Some(order) = device.next(begin) {
                start(room, order);
            }
            tasks.settle();
            let Poll::Ready((number, news)) = room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) else {
                return;
            };
            let told = match news {
                News::Fact(found) => Told::Found(Found::Update(found)),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(_) => {
                    let ending = room.ending.take().unwrap_or(Ending::Stopped);
                    self.ended = Some(ending);
                    Told::Over(ending)
                }
            };
            device.shell.tell(number, told);
        }
    }

    fn with(&mut self, act: impl FnOnce(&mut Device, &mut dyn FnMut(&mut Device))) {
        let mut device =
            std::mem::replace(&mut self.device, Device::new(System::default(), Turn::Landscape, Language::English));
        act(&mut device, &mut |device| {
            // The time of the shell goes on by itself.
            let clock = &self.room.pretend.clock;
            clock.set_time(clock.time() + 10);
            self.run(device);
        });
        self.device = device;
    }

    fn wait(&mut self, milliseconds: u32) {
        self.with(|device, meanwhile| device.wait_and(milliseconds, meanwhile));
    }

    fn press(&mut self, keys: &[Key]) {
        // It is never as fast as a double tap.
        self.wait(1_000);
        for key in keys {
            self.with(|device, meanwhile| device.press_for(*key, 50, meanwhile));
            self.wait(1_000);
        }
    }

    fn open(&mut self, name: &str) -> String {
        self.device.shell.open(name, None).expect("it opens");
        self.wait(1_000);
        self.device.screen()
    }

    /// Does what a program asks for, and gives how it ended. What it found is with the shell then.
    fn ask(&mut self, request: &Request<'_>) -> Ending {
        self.number += 1;
        let yes =
            request.operation().filter(|operation| operation.needs_yes()).map(|operation| self.say_yes(operation));
        let order = self.device.ask(self.number, request, yes).expect("it is taken");
        start(self.room, order);
        self.ended = None;
        // Longer than it waits for the device to start again.
        for _ in 0..100 {
            self.wait(1_000);
            if let Some(ending) = self.ended.take() {
                return ending;
            }
        }
        panic!("it goes on and on")
    }

    fn say_yes(&mut self, operation: Operation) -> Yes {
        self.device.shell.come_for(operation, "oxi", "Oxiflipper 0.2").expect("there is a question for it");
        self.press(&[Key::Down, Key::Ok]);
        let Some((_, Reply::Yes(yes))) = self.device.shell.reply(|_| true) else { panic!("it was a yes") };
        yes
    }

    fn found(&self) -> JobFound<'_> {
        self.device.shell.found().message
    }
}

fn start(room: &Room, order: Order<Work>) {
    let (number, effect) = (order.number, order.work.effect());
    room.jobs.start(Job { number, effect, needs: Needs::NOTHING, work: order }).expect("nothing else runs");
}

/// A Flipper with a card, and the same card in a device for the screens.
fn flipper() -> (Flipper, Pretend) {
    let flipper = Flipper::new(&ours(2, PAGE));
    let pretend = Pretend { card: flipper.card.clone(), ..Pretend::new() };
    (flipper, pretend)
}

fn newer() -> BTreeMap<String, Vec<u8>> {
    // Two pictures of eight dots.
    let pictures = Some(b"hdgr\x01\x08\x01\x02\x02\0\0\xff\x02\0\0\x0f".to_vec());
    let news = [Some("A new snake.\n".to_owned()), None];
    Parts { news, pictures, ..package(Some(&ours(3, 2 * PAGE)), &[("apps/snake.txt", "a snake")]) }.files()
}

#[test]
fn a_person_installs_a_new_version_and_is_told_how_it_went() {
    let (mut flipper, pretend) = flipper();
    flipper.put("new", &newer());
    let room = Room::new(&pretend);
    let mut stage = Stage::new(room);
    assert_eq!(stage.open("update"), "update.ready");

    pretend.battery.set(Charge { percent: Some(10), is_charging: false });
    stage.press(&[Key::Ok]);
    assert_eq!(stage.device.screen(), "update.battery");
    pretend.battery.set(Charge { percent: Some(10), is_charging: true });
    stage.wait(1_000);
    assert_eq!(stage.device.screen(), "update.ready");
    assert_eq!(pretend.machine.deeds(), []);
    stage.press(&[Key::Ok]);
    assert_eq!(stage.device.screen(), "update.install");
    assert_eq!(pretend.machine.deeds(), [Deed::Install]);
    assert_eq!(pretend.card.file(".fupdate").as_deref(), Some(NEW.as_bytes()));

    // The device starts again.
    drop(stage);
    flipper.update().expect("it is installed");
    assert!(flipper.chip.has_firmware(&ours(3, 2 * PAGE)));
    let room = Room::new(&pretend);
    let mut stage = Stage::new(room);
    assert_eq!(stage.open("update.done"), "update.done");
    // A sentence with a picture, and a picture alone. Neither key leaves before the last one was seen.
    stage.press(&[Key::Ok, Key::Right, Key::Right, Key::Left, Key::Ok]);
    assert_eq!(stage.device.screen(), "update.news");
    assert_eq!(stage.ask(&Request::UpdateLast), Ending::Done);
    let JobFound::UpdateLast(last) = stage.found() else { panic!("it is about the last update") };
    assert_eq!((last.result, last.to, last.from), ("done", "Oxiflipper 0.2", VERSION));
    assert_eq!((last.date, last.by_program, last.problem), ("2026-12-25 12:30", false, None));
}

#[test]
fn a_program_checks_and_installs_a_package() {
    let (flipper, pretend) = flipper();
    let mut damaged = newer();
    damaged.get_mut("firmware.dfu").expect("a firmware")[400] ^= 1;
    flipper.put("bad", &damaged);
    flipper.put("new", &newer());
    let room = Room::new(&pretend);
    let mut stage = Stage::new(room);

    assert_eq!(stage.ask(&Request::UpdateList(UpdateList { newest: VERSION })), Ending::Done);
    let packages = format!("/ext/update/bad/update.fuf\tOxiflipper 0.2\n{NEW}\tOxiflipper 0.2\n");
    let list = UpdateListResult { version: VERSION, packages: &packages, has_more: false };
    assert_eq!(stage.found(), JobFound::UpdateList(list));

    let bad = "/ext/update/bad/update.fuf";
    let mut check = |path| {
        assert_eq!(stage.ask(&Request::UpdateCheck(UpdateCheck { path })), Ending::Done);
        let JobFound::UpdateCheck(found) = stage.found() else { panic!("it is about a package") };
        (found.fits, found.name.to_owned(), found.problem.map(|problem| format!("{problem:?}")))
    };
    assert_eq!(check(NEW), (true, "Oxiflipper 0.2".to_owned(), None));
    let (fits, _, problem) = check(bad);
    let problem = problem.expect("something is wrong");
    assert!(!fits && problem.contains("damaged") && problem.contains("firmware.dfu"), "{problem}");

    // It has to say that it may be unsigned.
    let ask = |path, may_be_unsigned| Request::UpdateInstall(UpdateInstall { path, may_be_unsigned });
    assert_eq!(stage.ask(&ask(NEW, false)), Ending::Failed(ProblemCode::Refused));
    assert_eq!(stage.ask(&ask(bad, true)), Ending::Done);
    let JobFound::UpdateInstall(found) = stage.found() else { panic!("it is about a package") };
    assert!(found.problem.is_some());
    assert_eq!((pretend.machine.deeds(), pretend.card.file(".fupdate")), (vec![], None));
    // This device goes on after it was told to start again, and nothing waits for the next start then.
    assert_eq!(stage.ask(&ask(NEW, true)), Ending::Failed(ProblemCode::Failed));
    assert_eq!(pretend.card.file(".fupdate"), None);
    assert_eq!(pretend.machine.deeds(), [Deed::Install]);
    let asked = String::from_utf8(pretend.card.file("update/.asked").expect("who asked")).expect("a text");
    assert!(asked.contains("By: program"), "{asked}");
}

#[test]
fn the_files_of_this_version_are_put_back_and_those_of_the_person_go_to_the_trash() {
    let (flipper, pretend) = flipper();
    let files = [("apps/snake.txt", "a snake"), ("apps/clock.txt", "a clock"), ("music/a.txt", "a song")];
    let parts = Parts { info: format!("Oxiflipper {VERSION}"), ..package(None, &files) };
    flipper.put("mine", &parts.files());
    pretend.card.put("apps/clock.txt", b"my clock");
    pretend.card.put("music/a.txt", b"a song");
    let room = Room::new(&pretend);
    let back = Rc::new(RefCell::new(None));
    let mut stage = Stage::new(room);

    assert_eq!(stage.open("update.repair"), "update.repair");
    assert_eq!(pretend.card.file("apps/snake.txt"), None);
    stage.press(&[Key::Ok]);
    assert_eq!(stage.device.screen(), "update.repair.changed");
    assert_eq!(pretend.card.file("apps/snake.txt").as_deref(), Some(&b"a snake"[..]));
    assert_eq!(pretend.card.file("apps/clock.txt").as_deref(), Some(&b"my clock"[..]));
    let ask = |replaces_changed| Request::UpdateRepair(UpdateRepair { replaces_changed });
    assert_eq!(stage.ask(&ask(false)), Ending::Done);
    let names = "/ext/apps/clock.txt\n";
    assert_eq!(stage.device.screen(), "update.repair.changed");
    let left = UpdateRepairResult { back: 0, changed: 1, names, parts: 0, parts_missing: 0 };
    assert_eq!(stage.found(), JobFound::UpdateRepair(left));

    stage.press(&[Key::Down, Key::Down, Key::Ok]);
    assert_eq!(stage.device.screen(), "update.repair.done");
    assert_eq!(pretend.card.file("apps/clock.txt").as_deref(), Some(&b"a clock"[..]));

    // It is in the trash as Files has it, so it can come back from there.
    let found = back.clone();
    stage.tasks.add(async move {
        let mut files = Files::new(&room.desks[1]);
        let kept = read(&mut files, 1).await.expect("it is the first one");
        *found.borrow_mut() = Some((kept, restore(&mut files, 1).await.expect("it comes back").path));
    });
    stage.tasks.settle();
    let (kept, path) = back.take().expect("it was read");
    assert_eq!((kept.who, kept.when), (Who::Person, Some(ports::Clock::date(&pretend.clock))));
    let path = path.as_str().strip_prefix("/ext/apps/").expect("where it was");
    assert_eq!(pretend.card.file(&format!("apps/{path}")).as_deref(), Some(&b"my clock"[..]));
}

/// A part that this firmware would not load is no file of the person, so nobody is asked about it.
#[test]
fn the_parts_and_pieces_of_the_firmware_are_put_back_without_a_question() {
    let (flipper, pretend) = flipper();
    let (good, other) = ("the part of this build", "the part of another");
    let files = [
        ("apps/snake.txt", "a snake"),
        ("oxiflipper/parts/nfc.mod", good),
        ("oxiflipper/parts/rfid.mod", other),
        ("oxiflipper/parts/theme.piece", good),
    ];
    let parts = Parts { info: format!("Oxiflipper {VERSION}"), ..package(None, &files) };
    flipper.put("mine", &parts.files());
    pretend.card.put("apps/snake.txt", b"a snake");
    pretend.card.put("oxiflipper/parts/nfc.mod", b"half of a part");
    let none = Lengths::new(0, 0, 0, 0).expect("it is short");
    let listed = |name| Listed::new(name, &sha256(&[good.as_bytes()]), none);
    let modules = |modules: Vec<Listed>| Manifest { build: Build([1; 16]), lent: &[], modules: modules.leak() };
    let pieces = vec![Record { listed: listed("theme.piece"), work: 0 }].leak();
    let room = Room::new(&pretend);
    let needed = Needed { modules: modules(vec![listed("nfc.mod")]), build: Build([2; 16]), pieces };
    room.needed.set(needed);

    let mut stage = Stage::new(room);
    let ask = Request::UpdateRepair(UpdateRepair { replaces_changed: false });
    assert_eq!(stage.ask(&ask), Ending::Done);
    let done = UpdateRepairResult { back: 3, changed: 0, names: "", parts: 2, parts_missing: 0 };
    assert_eq!(stage.found(), JobFound::UpdateRepair(done));
    assert_eq!(pretend.card.file("oxiflipper/parts/nfc.mod").as_deref(), Some(good.as_bytes()));
    assert!(!pretend.card.names("").contains(&".trash".to_owned()));
    assert_eq!(pretend.card.file("oxiflipper/parts/theme.piece").as_deref(), Some(good.as_bytes()));
    drop(stage);

    // The package is of this version, and was not made with this firmware.
    room.needed.set(Needed { modules: modules(vec![listed("nfc.mod"), listed("rfid.mod")]), ..needed });
    let mut stage = Stage::new(room);
    assert_eq!(stage.open("update.repair"), "update.repair");
    stage.press(&[Key::Ok]);
    assert_eq!(stage.device.screen(), "update.repair.parts");
}

#[test]
fn settings_are_saved_before_others_take_their_place() {
    let (_, pretend) = flipper();
    let made = made_up(7, 0, 3000);
    pretend.card.put(".int/.bt.settings", &made);
    pretend.store.put(CHOSEN, b"what was chosen");
    let room = Room::new(&pretend);
    let mut stage = Stage::new(room);

    assert_eq!(stage.open("update.backup"), "update.backup");
    stage.press(&[Key::Ok]);
    assert_eq!(stage.device.screen(), "update.backup.saved");
    pretend.card.put(".int/.bt.settings", b"changed");
    pretend.store.put(CHOSEN, b"another choice");
    stage.mount();
    // Back to the list, and the copy in it, and yes.
    stage.press(&[Key::Ok, Key::Down, Key::Ok, Key::Down, Key::Ok]);
    assert_eq!(stage.device.screen(), "update.backup.restored");
    assert_eq!(pretend.card.file(".int/.bt.settings"), Some(made));
    // Whoever has the settings reads those of the copy, and not those that were saved right before it.
    let own = |text: &str| pretend.card.file(OWN).is_some_and(|own| own[5..].starts_with(text.as_bytes()));
    assert!(own("what was chosen"));
    assert_eq!(pretend.store.restored(), 1);

    // A copy never takes the place of another one.
    let (first, second) = ("/ext/backup/settings-2026-12-25.tar", "/ext/backup/settings-2026-12-25 (2).tar");
    let save = |path| Request::SettingsSave(SettingsSave { path });
    assert_eq!(stage.ask(&save(first)), Ending::Failed(ProblemCode::Exists));
    assert_eq!(stage.ask(&save("/ext/mine.tar")), Ending::Done);
    let saved = SettingsSaveResult { path: "/ext/mine.tar", bytes: 512 + 3072 + 1024 + 1024 };
    assert_eq!(stage.found(), JobFound::SettingsSave(saved));
    assert_eq!(stage.ask(&Request::SettingsRestore(SettingsRestore { path: second })), Ending::Done);
    assert_eq!(pretend.card.file(".int/.bt.settings").as_deref(), Some(&b"changed"[..]));
    assert!(own("another choice"));
    let restored = SettingsRestoreResult { files: 2, saved: "/ext/backup/settings-2026-12-25 (3).tar" };
    assert_eq!(stage.found(), JobFound::SettingsRestore(restored));
}
