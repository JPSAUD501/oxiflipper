// SPDX-License-Identifier: GPL-3.0-only

//! What scripts do with files, on a pretend card with a real file system on it. Momentum's own checks of its modules, in
//! `momentum`, and its examples run as they are.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_scripts::engine::{AtHand, Console, Drivers, Engine, PATHS, Ports};
use oxiflipper_area_scripts::{END, Found, Refusal, Run, Said, Uses, Work, Wrong};
use oxiflipper_design::Line;
use oxiflipper_ports::{Desk, Files, Here, ImageSlot, Slot, Stand, serve};
use oxiflipper_pretend::{Device, Tasks, run, standing};
use oxiflipper_script_library::code;
use oxiflipper_storage::{BLOCK, Block, Blocks, Fault, Storage};
use oxiflipper_ui::{Ending, Language, Work as _};

struct Room {
    device: Device,
    jobs: Runner<Work, Found, 2>,
    card: Desk,
    slot: Desk,
    of_image: Desk,
    images: ImageSlot<'static>,
    ending: Cell<Option<Ending>>,
    console: Console,
}

impl Room {
    /// One for each test, which has it for as long as it runs.
    fn new() -> &'static Self {
        Box::leak(Box::new(Self {
            device: Device::new(),
            jobs: Runner::new(),
            card: Desk::new(),
            slot: Desk::new(),
            of_image: Desk::new(),
            images: ImageSlot::new(),
            ending: Cell::new(None),
            console: Console::default(),
        }))
    }

    fn file(&self, path: &str) -> Option<String> {
        self.device.card.file(path).map(|bytes| String::from_utf8(bytes).expect("a text"))
    }

    /// What is in a folder, or nothing when there is none.
    fn names(&self, folder: &str) -> Vec<String> {
        let (above, name) = folder.rsplit_once('/').unwrap_or(("", folder));
        let is_there = self.device.card.names(above).iter().any(|one| one == name);
        if is_there { self.device.card.names(folder) } else { Vec::new() }
    }
}

/// What the engine asks by itself: chance, and a clock that stands still.
static CHIP: oxiflipper_script::Device =
    oxiflipper_script::Device { random: || 4, now: || Some(1_798_292_730_007), ahead: |_| 0 };

/// The task of the device that has the scripts.
async fn works(room: &'static Room) {
    let machine = AtHand::<{ 48 * 1024 }, { 16 * 1024 }>::new(|part| code(part.file()));
    let engine = Rc::new(RefCell::new(Engine::new(machine, &CHIP, vec![0; 8 * 1024].leak())));
    let Device { clock, battery, random, person, .. } = &room.device;
    loop {
        let (running, work) = room.jobs.next().await;
        let (running, engine) = (Rc::new(running), engine.clone());
        let job = running.clone();
        let does = move |here: &dyn Here| {
            let (changes, here) = (job.changes(), Stand::new(here, job.stop()));
            let mut ports = Ports {
                files: Files::new(&room.card),
                images: &room.images,
                clock,
                paths: PATHS,
                battery,
                random,
                person,
                name: "Oxi",
                language: Language::English,
                console: &room.console,
                here,
                drivers: Drivers::default(),
            };
            engine.borrow_mut().work(&work, &mut ports, &|| changes.take(), &job.tell())
        };
        room.ending.set(running.run(clock, || standing(does)).await);
    }
}

struct Stage {
    room: &'static Room,
    tasks: Tasks<'static>,
    number: u32,
    found: Vec<Found>,
}

const SCRIPT: &str = "/ext/apps/Scripts/x.js";

impl Stage {
    fn new(room: &'static Room, source: &str, files: &[(&str, &[u8])]) -> Self {
        room.device.card.put("apps/Scripts/x.js", source.as_bytes());
        for (path, bytes) in files {
            room.device.card.put(path, bytes);
        }
        let mut tasks = Tasks::new();
        let clock = &room.device.clock;
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.card, &room.slot, &room.of_image],
                Box::leak(Box::default()),
                clock,
            )
            .await
        });
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.images.blocks(&room.of_image)));
            serve(async || storage.borrow_mut(), &[room.images.desk()], Box::leak(Box::default()), clock).await
        });
        tasks.add(works(room));
        let mut stage = Self { room, tasks, number: 0, found: Vec::new() };
        stage.mount();
        stage
    }

    fn mount(&mut self) {
        let room = self.room;
        self.tasks.add(async { Slot::new(&room.slot).mount().await.expect("it is a card") });
        self.tasks.settle();
    }

    fn start(&mut self, work: Work) {
        self.number += 1;
        self.found.clear();
        let job = Job { number: self.number, effect: work.effect(), needs: Needs::NOTHING, work };
        self.room.jobs.start(job).expect("nothing else runs");
    }

    fn look(&mut self) -> bool {
        let before = self.found.len();
        while let Poll::Ready((_, news)) = self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            if let News::Fact(fact) = news {
                self.found.push(fact);
            }
        }
        self.found.len() > before
    }

    fn wait(&mut self, milliseconds: u64) {
        let clock = &self.room.device.clock;
        let end = clock.time() + milliseconds;
        loop {
            self.tasks.settle();
            if self.look() {
                continue;
            }
            match clock.next().filter(|next| *next <= end) {
                Some(next) => clock.set_time(next),
                None if clock.time() < end => clock.set_time(end),
                None => return,
            }
        }
    }

    /// Begins the script, or goes on with it.
    fn begin(&mut self, is_new: bool) {
        self.start(Work::Run(Run {
            path: Line::of(SCRIPT),
            turn: self.number + 1,
            is_new,
            is_sure: false,
            uses: Uses::default(),
            said: Said::default(),
            typed: Line::default(),
            look: END,
        }));
    }

    fn pause(&mut self) {
        self.room.jobs.stop(self.number, Why::Person);
        self.wait(0);
        assert_eq!(self.room.ending.take(), Some(Ending::Stopped));
    }

    #[track_caller]
    fn is_over(&mut self) {
        self.wait(60_000);
        assert!(self.room.jobs.front().is_none(), "it never ends");
        self.room.ending.take().expect("it ended");
    }

    /// The last line that it printed, and how it ended.
    #[track_caller]
    fn ends(&mut self) -> (String, Option<Wrong>) {
        self.is_over();
        let wrong = self.found.iter().find_map(|found| match found {
            Found::Wrong(wrong) => Some(wrong.clone()),
            _ => None,
        });
        self.start(Work::Printed { from: END });
        self.is_over();
        let pieces = self.found.iter().filter_map(|found| match found {
            Found::Text(piece) => Some(piece.as_str()),
            _ => None,
        });
        (pieces.collect(), wrong)
    }
}

/// Runs one script to its end. What it printed is all that it has to say.
#[track_caller]
fn prints(room: &'static Room, source: &str, files: &[(&str, &[u8])]) -> String {
    let mut stage = Stage::new(room, source, files);
    stage.begin(true);
    let (printed, wrong) = stage.ends();
    if let Some(wrong) = wrong {
        panic!("line {}: {:?} {}, after {printed:?}", wrong.line, wrong.why, wrong.about.as_str());
    }
    printed
}

#[test]
fn what_momentum_checks_of_its_modules_is_so() {
    for source in [
        include_str!("momentum/basic.js"),
        include_str!("momentum/event_loop.js"),
        include_str!("momentum/math.js"),
        include_str!("momentum/storage.js"),
    ] {
        // Its suite is there with a folder for this.
        assert_eq!(prints(Room::new(), source, &[(".tmp/there", b"")]), "");
    }
}

#[test]
fn a_check_that_fails_says_what_it_found() {
    for (source, about) in [
        ("require('tests').assert_eq(1, 2);", "expected 1, found 2"),
        ("require('tests').assert_eq('a', 1);", "type mismatch (expected string, result number)"),
        ("require('tests').fail('not here');", "not here"),
    ] {
        let room = Room::new();
        let mut stage = Stage::new(room, source, &[]);
        stage.begin(true);
        let wrong = stage.ends().1.expect("it is wrong");
        assert_eq!((wrong.why, wrong.about.as_str()), (Refusal::Check.fault(), about));
    }
}

#[test]
fn the_examples_print_what_they_do_in_momentum() {
    let example = include_str!("../../../crates/script/tests/scripts/modules/storage.js");
    let printed = prints(Room::new(), example, &[]);
    let wanted = "File exists: false\nWriting...\nFile exists: true\nReading...\nHello World!\nRemoving...\nDone";
    assert_eq!(printed, wanted);
    let example = include_str!("../../../crates/script/tests/scripts/modules/path.js");
    let printed = prints(Room::new(), example, &[("apps/Scripts/math.js", b"")]);
    assert_eq!(printed.lines().last(), Some("math.js exist here."));
}

const SAVES: &str = "
let storage = require('storage');
let file = storage.openFile('/ext/notes.txt', 'w', 'create_always');
for (let i = 0; i < 100; i++) file.write('new line ' + i + '\\n');
";

/// What [`SAVES`] writes.
fn saved() -> String {
    (0..100).map(|line| format!("new line {line}\n")).collect()
}

#[test]
fn a_file_is_saved_whole_or_is_as_it_was() {
    let files: [(&str, &[u8]); 1] = [("notes.txt", b"old")];
    // It says that it is done, or forgets to.
    for end in ["file.close();", "", "file = undefined;"] {
        let room = Room::new();
        prints(room, &format!("{SAVES}{end}"), &files);
        assert_eq!(room.file("notes.txt"), Some(saved()));
        assert!(room.names(".script").is_empty());
    }
    let room = Room::new();
    let mut stage = Stage::new(room, &format!("{SAVES}nothing();"), &files);
    stage.begin(true);
    assert!(stage.ends().1.is_some());
    assert_eq!(room.file("notes.txt").as_deref(), Some("old"));
    assert!(room.names(".script").is_empty());

    // Wherever the person pauses it, it goes on from there, and the file before is there until then.
    for steps in (1..400).step_by(37) {
        let room = Room::new();
        let mut stage = Stage::new(room, &format!("{SAVES}delay(1000); file.close();"), &files);
        stage.begin(true);
        (0..steps).for_each(|_| _ = stage.tasks.step());
        stage.pause();
        assert_eq!(room.file("notes.txt").as_deref(), Some("old"));
        stage.begin(false);
        assert_eq!(stage.ends().1, None);
        assert_eq!(room.file("notes.txt"), Some(saved()), "paused after {steps}");
    }
}

#[test]
fn a_card_that_was_out_while_the_script_was_paused_changes_nothing() {
    let source = "let file = require('storage').openFile('/ext/a.txt', 'r', 'open_existing');
print(file.read('ascii', 3)); delay(1000); print(file.read('ascii', 3), file.eof());";
    let room = Room::new();
    let mut stage = Stage::new(room, source, &[("a.txt", b"abcdef")]);
    stage.begin(true);
    stage.wait(100);
    stage.pause();
    room.device.card.pull_out();
    stage.tasks.settle();
    room.device.card.put_in();
    stage.mount();
    stage.begin(false);
    assert_eq!(stage.ends(), ("abc\ndef true".into(), None));
}

#[test]
fn a_script_deletes_only_what_it_made_and_reaches_no_secrets() {
    let source = "
let storage = require('storage');
function says(value) { print(value, storage.lastError); }
storage.makeDirectory('/ext/mine'); storage.copy('/ext/nfc/a.nfc', '/ext/mine/b.nfc');
print(storage.remove('/ext/nfc/a.nfc'), storage.rmrf('/ext/mine'), storage.lastError);
says(storage.openFile('/ext/u2f/key.u2f', 'r', 'open_existing'));
says(storage.rename('/ext/u2f', '/ext/u')); says(storage.copy('/ext', '/ext/all'));
says(storage.stat('/int/.bt.keys')); says(storage.remove('/ext/nfc')); says(storage.copy('/ext/a', '/ext/b'));
says(storage.openFile('/ext/none', 'r', 'open_existing')); says(storage.remove('/ext/none'));
";
    let room = Room::new();
    let files: [(&str, &[u8]); 6] = [
        ("nfc/a.nfc", b"card"),
        ("nfc/b.nfc", b"card"),
        ("u2f/key.u2f", b"key"),
        (".int/.bt.keys", b"key"),
        ("a", b"one"),
        ("b", b"other"),
    ];
    let secret = "Keys of the person are in here, so scripts stay out. Use another place";
    let wanted = [
        "true true undefined".into(),
        format!("undefined {secret}"),
        format!("false {secret}"),
        format!("false {secret}"),
        format!("undefined {secret}"),
        "false Something is in this folder. Use rmrf".into(),
        "false Something has this name already. Use another one".into(),
        "undefined There is nothing with this name".into(),
        // It is not there, which is what was wanted. Momentum says so too.
        "true There is nothing with this name".into(),
    ];
    assert_eq!(prints(room, source, &files).lines().collect::<Vec<_>>(), wanted);
    assert_eq!((room.names("nfc"), room.names("mine")), (vec!["b.nfc".to_owned()], vec![]));
    let kept = room.names(".trash");
    assert!(!kept.is_empty(), "the card of the person is gone");
    assert_eq!(room.file("b").as_deref(), Some("other"));
}

#[test]
fn a_file_is_read_and_written_in_every_way() {
    let source = "
let storage = require('storage');
let file = storage.openFile('/ext/new', 'rw', 'create_new');
print(file.write(new Uint8Array([1, 2, 255])), file.write('ab'), storage.openFile('/ext/new', 'w', 'create_new'));
file.seekAbsolute(4); print(file.seekRelative(-2), file.tell());
print(new Uint8Array(file.read('binary', 9))); file.close();
file = storage.openFile('/ext/new', 'rw', 'open_always'); print(file.size(), file.tell()); file.close();
let one = storage.readDirectory('/ext/logs')[0]; let same = storage.stat('/ext/logs/a.txt');
print(one.path, one.fullPath, same.path, one.isDirectory);
print(one.accessTime === one.timestamp, one.accessTime === same.accessTime);
print(storage.nextAvailableFilename('/ext/logs', 'a', '.txt', 20));
print(storage.nextAvailableFilename('/ext/logs', 'long', '.txt', 4));
function fails(run) { try { run(); print('fine'); } catch (error) { print(error.message); } }
fails(() => storage.virtualInit('/ext/none.img')); fails(() => storage.virtualQuit());
fails(() => { storage.virtualInit('/ext/new'); storage.virtualMount(); });
";
    let printed = prints(Room::new(), source, &[("logs/a.txt", b"1"), ("logs/long.txt", b"1")]);
    let wanted = [
        "3 2 undefined",
        "true 2",
        "255,97,98",
        "5 0",
        "a.txt /ext/logs/a.txt /ext/logs/a.txt false",
        "true true",
        "a1",
        "lon1",
        "Open file failed",
        "Virtual quit failed",
        "Virtual init failed",
    ];
    assert_eq!(printed.lines().collect::<Vec<_>>(), wanted);
}

#[test]
fn the_files_of_a_disk_image_are_under_mnt() {
    let source = "
let storage = require('storage');
try { storage.virtualMount(); } catch (error) { print(error.message); }
storage.virtualInit('/ext/disk.img'); storage.virtualMount();
print(storage.readDirectory('/mnt').map((one) => one.path + ' ' + one.fullPath));
let file = storage.openFile('/mnt/READ.TXT', 'rw', 'open_append');
file.write(' and new');
delay(1000);
file.seekAbsolute(0); print(file.read('ascii', 100)); file.close();
print(storage.copy('/ext/pack', '/mnt/pack'), storage.rename('/mnt/READ.TXT', '/ext/x'), storage.lastError);
storage.virtualQuit();
print(storage.fileExists('/mnt/READ.TXT'), storage.lastError);
";
    let image = Disk::image_with("READ.TXT", b"old");
    let files: [(&str, &[u8]); 3] = [("disk.img", &image), ("pack/a", b"1"), ("pack/in/b", b"2")];
    let room = Room::new();
    let mut stage = Stage::new(room, source, &files);
    stage.begin(true);
    stage.wait(500);
    stage.pause();
    stage.begin(false);
    let (printed, wrong) = stage.ends();
    assert_eq!(wrong, None);
    let wanted = [
        "Virtual mount failed",
        "READ.TXT /mnt/READ.TXT",
        "old and new",
        "true false This is on another disk. Use copy, and then remove",
        "false No disk image is there. Call virtualInit and virtualMount first",
    ];
    assert_eq!(printed.lines().collect::<Vec<_>>(), wanted);
    let image = room.device.card.file("disk.img").expect("the image");
    let file = |path| Disk::file_in(&image, path).map(|bytes| String::from_utf8(bytes).expect("a text"));
    assert_eq!(file("READ.TXT").as_deref(), Some("old and new"));
    assert_eq!((file("pack/a").as_deref(), file("pack/in/b").as_deref()), (Some("1"), Some("2")));
}

/// The blocks of a disk image.
#[derive(Clone)]
struct Disk(Rc<RefCell<Vec<Block>>>);

impl Disk {
    /// One of 1 MB with this file in it.
    fn image_with(path: &str, bytes: &[u8]) -> Vec<u8> {
        let disk = Self(Rc::new(RefCell::new(vec![[0; BLOCK]; 2048])));
        let mut computer = Storage::new(disk.clone());
        run(async {
            computer.format("DISK", 1, &mut |_| {}).await?;
            let mut save = computer.save(path).await?;
            save.write(bytes).await?;
            save.finish().await?;
            computer.unmount().await
        })
        .expect("room for it");
        disk.0.borrow().concat()
    }

    fn file_in(image: &[u8], path: &str) -> Option<Vec<u8>> {
        let disk = Self(Rc::new(RefCell::new(image.as_chunks().0.to_vec())));
        let mut computer = Storage::new(disk);
        run(async {
            computer.mount().await.expect("a disk");
            let mut file = computer.open(path).await.ok()?;
            let mut bytes = vec![0; file.size() as usize];
            computer.read(&mut file, 0, &mut bytes).await.expect("the whole file");
            Some(bytes)
        })
    }
}

impl Blocks for Disk {
    async fn start(&mut self) -> Result<(), Fault> {
        Ok(())
    }

    fn count(&self) -> u32 {
        self.0.borrow().len() as u32
    }

    async fn read(&mut self, first: u32, into: &mut [Block]) -> Result<(), Fault> {
        into.copy_from_slice(&self.0.borrow()[first as usize..][..into.len()]);
        Ok(())
    }

    async fn write(&mut self, first: u32, from: &[Block]) -> Result<(), Fault> {
        self.0.borrow_mut()[first as usize..][..from.len()].copy_from_slice(from);
        Ok(())
    }

    async fn zero(&mut self, first: u32, count: u32) -> Result<(), Fault> {
        self.0.borrow_mut()[first as usize..][..count as usize].fill([0; BLOCK]);
        Ok(())
    }
}
