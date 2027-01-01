// SPDX-License-Identifier: GPL-3.0-only

//! A script from the first key to the letters on the computer. The card, the computer and the clock are pretend ones, and
//! all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_badusb::{self as badusb, Options, Ports};
use oxiflipper_area_connection::{Answer, Link, Pairing};
use oxiflipper_badusb::{Layout, Settings as InFile};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Turn};
use oxiflipper_hid::{Key as Pressed, Modifiers, Report};
use oxiflipper_ports::{Desk, Files, Me, Slot, serve};
use oxiflipper_pretend::{self as pretend, Small, Tasks};
use oxiflipper_protocol::oxi::{
    BadusbAssign, BadusbCheck, BadusbShuffleResult, BadusbType, BadusbTypeBy, BadusbTypeResult, JobFound, ProblemCode,
    Request,
};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Order, Place, SdCard, Ticket, Told, Work as _};

use crate::device;

use device::{Device, Held, System};

const DEMO: &str = "/ext/badusb/demo.txt";

/// All of it is another way than it comes.
const SETTINGS: &[u8] = b"Filetype: Flipper BadUSB Settings File
Version: 1
layout: /ext/badusb/assets/layouts/pt-BR.kl
interface: 1
ble_bonding: false
ble_pairing: 1
ble_name: Teclado
ble_mac: 11 22 33 44 55 C6
usb_manuf: Acme
usb_product: Board
usb_vid: 12 34
usb_pid: 56 78
";

/// What lives in a `static` of the firmware.
struct Room {
    device: pretend::Device,
    jobs: Runner<Order<Work>, badusb::Found, 2>,
    desks: [Desk; 2],
    /// What the job has of its area, on the way there and on the way back.
    lent: Cell<Option<Held>>,
    /// Whose code does it.
    part: Cell<u8>,
    held: Cell<Option<(Place, Held)>>,
    /// Of the last job that came to its end.
    result: Cell<Option<Result<(), ProblemCode>>>,
}

impl Room {
    fn with(files: &[(&str, &[u8])]) -> Self {
        let device = pretend::Device::new();
        files.iter().for_each(|(path, bytes)| device.card.put(path, bytes));
        let desks = [Desk::new(), Desk::new()];
        Self {
            device,
            jobs: Runner::new(),
            desks,
            lent: Cell::new(None),
            part: Cell::new(0),
            held: Cell::new(None),
            result: Cell::new(None),
        }
    }
}

/// The task that has the drivers.
async fn works(room: &Room) {
    loop {
        let (running, Order { work, permit, place, .. }) = room.jobs.next().await;
        let (Work::Badusb(work), Some(Held::Badusb(mut held))) = (work, room.lent.take()) else {
            panic!("nothing else has any work")
        };
        let (stop, tell, permit) = (running.stop(), running.tell(), permit);
        let pretend::Device { clock, random, keyboard, .. } = &room.device;
        let mut keyboard = keyboard.clone();
        let files = Files::new(&room.desks[0]);

        let changes = running.changes();
        let mut changes = || match changes.take()?.work {
            Work::Badusb(work) => Some(work),
            _ => None,
        };
        let ended = if room.part.get() == 1 {
            let ports = Ports { files, keyboard: &mut keyboard, clock };
            let script = badusb::work_script(&work, permit.as_ref(), ports, &mut held, stop, &mut changes, &tell);
            running.run(clock, || script).await
        } else {
            running.run(clock, || badusb::work(&work, files, random, stop, &tell)).await
        };
        room.result.set(ended);
        room.held.set(Some((place, Held::Badusb(held))));
    }
}

struct Stage<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    device: Device,
    jobs: u32,
}

impl<'r> Stage<'r> {
    fn new(room: &'r Room) -> Self {
        Self::with(room, Small::default())
    }

    fn with(room: &'r Room, memory: Small) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&room.desks[0], &room.desks[1]],
                Box::leak(Box::default()),
                &room.device.clock,
            )
            .await
        });
        tasks.add(works(room));
        let device = Device::new(System::new(memory), Turn::Landscape, Language::English);
        let mut stage = Self { room, tasks, device, jobs: 0 };
        stage.mount();
        stage
    }

    fn mount(&mut self) {
        let room = self.room;
        self.tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("there is a card") });
        self.tasks.settle();
    }

    /// With this script on the screen, and with a computer.
    fn with_demo(room: &'r Room) -> Self {
        Self::with_demo_in(room, Small::default())
    }

    fn with_demo_in(room: &'r Room, memory: Small) -> Self {
        let mut stage = Self::with(room, memory);
        room.device.keyboard.connect();
        stage.device.shell.open("", Some(DEMO)).expect("this opens such files");
        stage.wait(500);
        assert!(room.device.keyboard.me().is_none(), "to open it types nothing");
        stage
    }

    /// The link takes what a program asks for.
    fn ask(&mut self, request: &Request<'_>) {
        self.jobs += 1;
        let order = self.device.ask(self.jobs, request, None).expect("it can be done");
        start(self.room, &mut self.device, order);
    }

    fn wait(&mut self, milliseconds: u32) {
        let Self { room, tasks, device, jobs } = self;
        device.wait_and(milliseconds, &mut |device| turn(room, tasks, device, jobs));
    }

    fn press(&mut self, key: Key) {
        let Self { room, tasks, device, jobs } = self;
        device.press_for(key, 50, &mut |device| turn(room, tasks, device, jobs));
    }

    fn screen(&mut self) -> String {
        self.device.screen()
    }

    /// What a program reads there.
    fn words(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| format!("{:?}", screen.content))
    }

    /// The letters that came to the computer since the last time, by the American layout.
    fn typed(&self) -> String {
        letters(&self.room.device.keyboard.take(), &Layout::US)
    }
}

fn start(room: &Room, device: &mut Device, order: Order<Work>) {
    let (number, effect) = (order.number, order.work.effect());
    // What opens no screen has an empty one of its own.
    let held = device.shell.lend(order.place).unwrap_or_else(|| Held::Badusb(Box::default()));
    room.lent.set(Some(held));
    room.part.set(device.part);

    let job = Job { number, effect, needs: Needs::NOTHING, work: order };

    room.jobs.start(job).expect("nothing else runs");
}

/// Ten milliseconds of the device: the shell says what it wants, and hears what came of it.
fn turn(room: &Room, tasks: &mut Tasks<'_>, device: &mut Device, jobs: &mut u32) {
    if let Some(number) = room.jobs.front()
        && let Some(order) = device.change(number)
    {
        room.jobs.change(number, order);
    }
    if let Some(number) = room.jobs.front().filter(|number| !device.shell.wants(*number)) {
        room.jobs.stop(number, Why::Person);
    }
    if room.jobs.front().is_none() {
        let begin = |_: &Ticket| {
            *jobs += 1;
            Some(*jobs)
        };
        if let Some(order) = device.next(begin) {
            start(room, device, order);
        }
    }
    for _ in 0..10 {
        tasks.run_for(&room.device.clock, 1);
        while let Poll::Ready((number, news)) = room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            let told = match news {
                News::Fact(found) => Told::Found(Found::Badusb(found)),
                News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
                News::Ended(end) => Told::Over(match (end.why, room.result.take()) {
                    (None, Some(Ok(()))) => Ending::Done,
                    (None, Some(Err(code))) => Ending::Failed(code),
                    (None, None) => panic!("it was dropped where it was"),
                    (Some(_), _) => Ending::Stopped,
                }),
            };
            if let Some((place, held)) = room.held.take() {
                device.shell.give_back(place, held);
            }
            device.shell.tell(number, told);
            tasks.settle();
        }
    }
}

/// What a computer with this layout makes of the reports. A key that is no letter is not in it, besides Enter.
fn letters(reports: &[Report], layout: &Layout) -> String {
    let mut text = String::new();
    let mut before = Vec::new();
    for report in reports {
        let Report::Keyboard(keyboard) = report else { continue };
        let is_down =
            |(modifiers, key): (Modifiers, Pressed)| keyboard.modifiers == modifiers && keyboard.keys.contains(key);
        let down: Vec<char> = (' '..='~')
            .filter(|letter| layout.stroke(*letter).is_some_and(is_down))
            .chain(keyboard.keys.contains(Pressed::ENTER).then_some('\n'))
            .collect();
        text.extend(down.iter().filter(|letter| !before.contains(*letter)));
        before = down;
    }
    text
}

#[test]
fn a_script_is_read_and_then_typed_with_one_key() {
    let room = Room::with(&[("badusb/demo.txt", b"REM Hello\r\nSTRINGLN Hello, World\r\nDELAY 100\r\nSTRING bye\r\n")]);
    let mut stage = Stage::with_demo(&room);
    assert_eq!(stage.screen(), "badusb.script");
    stage.press(Key::Ok);
    // The computer has to see the keyboard first.
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.waiting", ""));
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.done", "Hello, World\nbye"));
    assert!(!room.device.keyboard.is_typing());
    stage.press(Key::Ok);
    assert_eq!(stage.screen(), "badusb.script");
}

#[test]
fn a_pause_goes_on_from_the_same_letter() {
    let room = Room::with(&[("badusb/demo.txt", b"DEFAULT_STRING_DELAY 100\nSTRING abcdefghijklmnopqrstuvwxyz")]);
    let mut stage = Stage::with_demo(&room);
    stage.press(Key::Ok);
    stage.wait(2000);
    assert_eq!(stage.screen(), "badusb.running");
    stage.press(Key::Right);
    assert_eq!(stage.screen(), "badusb.paused");
    let first = stage.typed();
    assert!(!first.is_empty() && first.len() < 26, "{first}");
    assert!(!room.device.keyboard.is_typing());
    stage.wait(5000);
    assert_eq!(stage.typed(), "");
    stage.press(Key::Right);
    stage.wait(5000);
    assert_eq!((stage.screen(), first + &stage.typed()), ("badusb.done".to_owned(), ('a'..='z').collect()));
}

/// Where it stopped is only in the memory that the list and the script share.
#[test]
fn a_paused_script_is_still_there_when_its_code_comes_late() {
    let room = Room::with(&[("badusb/demo.txt", b"DEFAULT_STRING_DELAY 100\nSTRING abcdefghijklmnopqrstuvwxyz")]);
    let memory = Small::default();
    let mut stage = Stage::with_demo_in(&room, memory.clone());
    let comes = |stage: &mut Stage<'_>| {
        stage.device.shell.arrived(memory.ends());
        stage.wait(500);
        // Nobody keeps the code of what is not on.
        memory.forget();
    };
    stage.press(Key::Ok);
    stage.wait(2000);
    stage.press(Key::Right);
    let first = stage.typed();
    assert_eq!(stage.screen(), "badusb.paused");

    memory.waits();
    stage.press(Key::Back);
    comes(&mut stage);
    assert_eq!((stage.screen().as_str(), stage.device.selected().as_str()), ("badusb", "demo.txt"));

    stage.press(Key::Ok);
    // Right goes on with a script, but only for whoever sees that it is paused. And then the card is gone.
    stage.press(Key::Right);
    room.device.card.pull_out();
    memory.has_card(false);
    stage.device.shell.sd_card(SdCard::Missing);
    comes(&mut stage);
    assert_eq!(stage.screen(), "opening.no-card");
    room.device.card.put_in();
    memory.has_card(true);
    stage.mount();
    stage.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
    comes(&mut stage);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.paused", ""));

    stage.press(Key::Right);
    stage.wait(5000);
    assert_eq!((stage.screen(), first + &stage.typed()), ("badusb.done".to_owned(), ('a'..='z').collect()));
}

#[test]
fn a_script_that_waits_for_the_person_goes_on_with_ok() {
    let room = Room::with(&[("badusb/demo.txt", b"STRING a\nWAIT_FOR_BUTTON_PRESS\nSTRING b\n")]);
    let mut stage = Stage::with_demo(&room);
    stage.press(Key::Ok);
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.running", "a"));
    assert!(stage.words().contains("Your turn"), "{}", stage.words());
    stage.press(Key::Ok);
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.done", "b"));
}

#[test]
fn a_computer_that_goes_away_ends_it_and_none_is_waited_for() {
    let room = Room::with(&[("badusb/demo.txt", b"STRING a\nDELAY 5000\nSTRING b\n")]);
    let mut stage = Stage::with_demo(&room);
    room.device.keyboard.take_away();
    stage.press(Key::Ok);
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.waiting", ""));
    room.device.keyboard.connect();
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.running", "a"));
    room.device.keyboard.take_away();
    stage.wait(100);
    assert_eq!(stage.screen(), "badusb.lost");
    // It may be another one that comes.
    room.device.keyboard.connect();
    stage.wait(8000);
    assert_eq!(stage.typed(), "");
    // Nobody comes for two minutes, and then nothing is typed on whatever comes later.
    room.device.keyboard.take_away();
    stage.press(Key::Ok);
    stage.press(Key::Ok);
    stage.wait(121_000);
    assert!(!room.device.keyboard.is_typing());
    room.device.keyboard.connect();
    stage.wait(5000);
    assert_eq!(stage.typed(), "");
}

#[test]
fn what_uses_the_cable_keeps_it_until_the_person_says_otherwise() {
    let room = Room::with(&[("badusb/demo.txt", b"STRING a\n")]);
    let mut stage = Stage::with_demo(&room);
    room.device.keyboard.set_in_use("oxi on desk");
    stage.press(Key::Ok);
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.taken", ""));
    stage.press(Key::Ok);
    assert!(room.device.keyboard.is_in_use());
    assert_eq!(stage.screen(), "badusb.script");
    // Neither a script that could run again nor a question that comes by itself takes a key at once.
    stage.wait(1000);
    stage.press(Key::Ok);
    stage.wait(1000);
    stage.press(Key::Down);
    stage.press(Key::Ok);
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.done", "a"));
}

#[test]
fn a_card_that_is_taken_out_is_not_a_script_that_ended() {
    let script = "STRING a\nDELAY 200\n".repeat(200);
    let room = Room::with(&[("badusb/demo.txt", script.as_bytes())]);
    let mut stage = Stage::with_demo(&room);
    stage.press(Key::Ok);
    stage.wait(3000);
    assert_eq!(stage.screen(), "badusb.running");
    room.device.card.pull_out();
    stage.wait(10_000);
    assert_eq!(stage.screen(), "badusb.lost");
    assert!(!room.device.keyboard.is_typing());
}

#[test]
fn the_keyboard_is_the_one_that_the_script_says() {
    // On this one the keys of A and B are changed.
    let mut keys = vec![0; Layout::FILE_SIZE];
    (keys[usize::from(b'a') * 2], keys[usize::from(b'b') * 2]) = (5, 4);
    let room =
        Room::with(&[("badusb/demo.txt", b"REM layout: mine\nSTRING ab\n"), ("badusb/assets/layouts/mine.kl", &keys)]);
    let mut stage = Stage::with_demo(&room);
    assert_eq!(stage.screen(), "badusb.script");
    stage.press(Key::Ok);
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.done", "ba"));
}

#[test]
fn a_program_types_a_text_and_knows_what_would_stop_it() {
    let room = Room::with(&[]);
    let mut stage = Stage::new(&room);
    room.device.keyboard.connect();
    let text = "STRING a\nHELLO\n";
    stage.ask(&Request::BadusbCheck(BadusbCheck { path: "", text, layout: "" }));
    stage.wait(100);
    let JobFound::BadusbCheck(check) = stage.device.shell.found().message else { panic!("it was checked") };
    assert_eq!((check.lines, check.can_finish, check.count, check.troubles[0].line), (2, false, 1, 2));

    let order = |anyway| BadusbType { text, layout: "", by: BadusbTypeBy::Cable, anyway, path: "" };
    stage.ask(&Request::BadusbType(order(false)));
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.trouble", ""));
    stage.ask(&Request::BadusbType(order(true)));
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.trouble", "a"));
    let found = stage.device.shell.found().message;
    assert!(matches!(found, JobFound::BadusbType(BadusbTypeResult { line: 2, .. })), "{found:?}");
    assert!(matches!(room.device.keyboard.me(), Some(Me::Cable(_))));
}

#[test]
fn the_settings_of_momentum_come_back_as_they_were() {
    let settings = InFile::read(SETTINGS).expect("it is whole");
    assert_eq!(Options::of_settings(&settings).to_settings(), settings);
}

#[test]
fn the_options_of_one_way_to_connect_go_back_to_how_they_came() {
    let (changed, first) = (InFile::read(SETTINGS).expect("it is whole"), InFile::default());
    let InFile { remembers, pairing, name, address, maker, product, numbers, .. } = first;
    for (now, reset) in [
        (InFile { is_bluetooth: false, ..changed }, InFile { is_bluetooth: false, maker, product, numbers, ..changed }),
        (changed, InFile { remembers, pairing, name, address, ..changed }),
    ] {
        let room = Room::with(&[]);
        let mut system = System::default();
        system.options.badusb = Options::of_settings(&now);
        let mut stage = Stage::new(&room);
        stage.device = Device::new(system, Turn::Landscape, Language::English);
        stage.device.shell.open("badusb.options", None).expect("it is there");
        stage.wait(500);
        // It is the last row, and it asks. The first answer keeps them.
        stage.press(Key::Up);
        for (answer, after) in [(None, now), (Some(Key::Down), reset)] {
            stage.press(Key::Ok);
            assert_eq!(stage.screen(), "badusb.reset");
            stage.wait(1000);
            answer.into_iter().chain([Key::Ok]).for_each(|key| stage.press(key));
            stage.wait(500);
            assert_eq!(stage.screen(), "badusb.options");
            assert_eq!(stage.device.shell.app().options.badusb.to_settings(), after);
        }
    }
}

/// A script on the card, typed because a program asked for it.
fn of_file(path: &str) -> Request<'_> {
    Request::BadusbType(BadusbType { text: "", layout: "", by: BadusbTypeBy::Usual, anyway: false, path })
}

/// On this one the keys of A and B are changed.
fn changed_layout() -> Vec<u8> {
    let mut keys = vec![0; Layout::FILE_SIZE];
    (keys[usize::from(b'a') * 2], keys[usize::from(b'b') * 2]) = (5, 4);
    keys
}

#[test]
fn the_scripts_of_the_old_folder_move_when_the_person_says_so() {
    let layout = changed_layout();
    let room = Room::with(&[
        ("badkb/demo.txt", b"STRING old\n"),
        ("badkb/more/other.txt", b"STRING other\n"),
        ("badkb/assets/layouts/mine.kl", &layout),
        ("badusb/demo.txt", b"STRING new\n"),
        ("badusb/assets/layouts/mine.kl", &layout),
    ]);
    let mut stage = Stage::new(&room);
    stage.device.shell.open("badusb", None).expect("it is there");
    stage.wait(1000);
    assert_eq!(stage.screen(), "badusb.old");
    stage.press(Key::Down);
    stage.press(Key::Ok);
    stage.wait(500);
    assert_eq!(stage.screen(), "badusb.old.moved");
    assert!(!room.device.card.names("").contains(&"badkb".to_owned()));
    assert_eq!(room.device.card.file("badusb/demo.txt").as_deref(), Some(b"STRING new\n".as_slice()));
    assert_eq!(room.device.card.file("badusb/more/other.txt").as_deref(), Some(b"STRING other\n".as_slice()));
    // Only the script got a number. A layout that was in both is there once.
    assert_eq!(room.device.card.names("badusb/assets/layouts"), ["mine.kl"]);
    assert_eq!(room.device.card.names("badusb").len(), 4);
}

#[test]
fn an_old_folder_that_stays_is_a_row_of_its_own_and_no_question_again() {
    let room = Room::with(&[("badkb/demo.txt", b"STRING a\n")]);
    let mut stage = Stage::new(&room);
    for screen in ["badusb.old", "badusb"] {
        stage.device.shell.open("badusb", None).expect("it is there");
        stage.wait(1000);
        assert_eq!(stage.screen(), screen);
        if screen == "badusb.old" {
            stage.press(Key::Ok);
            stage.wait(500);
        }
        assert!(stage.words().contains("badkb"), "{}", stage.words());
    }
    stage.device.shell.open("", Some("/ext/badkb/demo.txt")).expect("this opens such files");
    stage.wait(500);
    assert_eq!(stage.screen(), "badusb.script");
}

#[test]
fn a_script_keeps_a_keyboard_of_its_own() {
    let layout = changed_layout();
    let room = Room::with(&[
        ("badusb/demo.txt", b"REM layout: de-DE\nSTRING ab\n"),
        ("badusb/other.txt", b"STRING ab\n"),
        ("badusb/assets/layouts/mine.kl", &layout),
    ]);
    let mut stage = Stage::new(&room);
    room.device.keyboard.connect();
    stage.device.shell.open("badusb", None).expect("it is there");
    stage.wait(500);
    let assign = |path, layout| Request::BadusbAssign(BadusbAssign { path, layout });
    stage.ask(&assign(DEMO, "mine"));
    stage.wait(100);
    let typed = |stage: &mut Stage<'_>, path| {
        stage.device.shell.open("", Some(path)).expect("this opens such files");
        stage.wait(1000);
        stage.press(Key::Ok);
        stage.wait(3000);
        stage.typed()
    };
    assert_eq!(typed(&mut stage, DEMO), "ba");
    assert_eq!(typed(&mut stage, "/ext/badusb/other.txt"), "ab");
    stage.ask(&assign(DEMO, ""));
    stage.wait(100);
    assert_eq!(typed(&mut stage, DEMO), "ab");
}

#[test]
fn letters_that_came_out_wrong_lead_to_another_keyboard_for_that_script() {
    let layout = changed_layout();
    let room = Room::with(&[("badusb/demo.txt", b"STRING ab\n"), ("badusb/assets/layouts/mine.kl", &layout)]);
    let mut stage = Stage::with_demo(&room);
    stage.press(Key::Ok);
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.done", "ab"));
    stage.press(Key::Right);
    stage.wait(1000);
    assert_eq!(stage.screen(), "badusb.layout");
    // The last one is that of the card.
    stage.press(Key::Up);
    stage.press(Key::Ok);
    stage.wait(1000);
    assert_eq!(stage.screen(), "badusb.script");
    stage.press(Key::Ok);
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.done", "ba"));
}

#[test]
fn the_key_that_a_script_of_a_program_waits_for_lets_that_same_job_go_on() {
    let room = Room::with(&[("badusb/demo.txt", b"STRING a\nWAIT_FOR_BUTTON_PRESS\nDELAY 500\nSTRING b\n")]);
    let mut stage = Stage::new(&room);
    room.device.keyboard.connect();
    stage.ask(&of_file(DEMO));
    let job = room.jobs.front();
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.running", "a"));
    stage.press(Key::Ok);
    assert!(job.is_some() && room.jobs.front() == job, "it is the same one");
    stage.wait(700);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.done", "b"));
}

#[test]
fn the_line_that_stops_a_long_script_is_among_its_troubles() {
    let mut script = "ENTER \nSTRING a  \n".repeat(60);
    script.push_str("HELLO\n");
    let room = Room::with(&[("badusb/demo.txt", script.as_bytes())]);
    let mut stage = Stage::with_demo(&room);
    assert_eq!(stage.screen(), "badusb.trouble");
    assert!(stage.words().contains("121"), "{}", stage.words());
    stage.press(Key::Down);
    // The rest is counted under it, and is no row to go to.
    stage.press(Key::Up);
    stage.press(Key::Ok);
    stage.wait(500);
    assert_eq!(stage.screen(), "badusb.trouble.line");
    assert!(stage.words().contains("HELLO"), "{}", stage.words());
}

#[test]
fn the_script_that_ran_last_is_one_key_away() {
    let room = Room::with(&[("badusb/demo.txt", b"STRING a\n")]);
    let mut stage = Stage::with_demo(&room);
    stage.press(Key::Ok);
    stage.wait(3000);
    stage.device.shell.open("badusb", None).expect("it is there");
    stage.wait(1000);
    stage.press(Key::Ok);
    stage.wait(1000);
    assert_eq!(stage.screen(), "badusb.script");
}

#[test]
fn a_program_gives_the_keyboard_numbers_that_nobody_can_guess() {
    let room = Room::with(&[]);
    let mut stage = Stage::new(&room);
    stage.ask(&Request::BadusbShuffle);
    stage.wait(100);
    let JobFound::BadusbShuffle(BadusbShuffleResult { now }) = stage.device.shell.found().message else {
        panic!("it was done")
    };
    let now = now.to_owned();
    assert!(now.len() == 8 && stage.words().contains(&format!("{}:{}", &now[..4], &now[4..])), "{now}");
}

/// The computer is a new one, and the code that it asks for is on the display that says that the script waits.
#[test]
fn the_code_of_a_new_computer_comes_over_the_script_that_waits_for_it() {
    let room = Room::with(&[("badusb/demo.txt", b"STRING a\n")]);
    let mut stage = Stage::with_demo(&room);
    room.device.keyboard.take_away();
    stage.press(Key::Ok);
    stage.wait(3000);
    let mut pairing = Pairing::default();
    let mut follow = |stage: &mut Stage<'_>, link| {
        let answer = pairing.follow(&mut stage.device.shell, link);
        stage.wait(1000);
        (answer, stage.screen())
    };
    let first = Link::ShowsCode { name: "Laptop", code: 48_213 };
    let is = |screen: &str| (None, screen.to_owned());
    assert_eq!(follow(&mut stage, first), is("connection.code"));
    // A no is for that computer, and the script waits for another.
    stage.press(Key::Back);
    assert_eq!(follow(&mut stage, first), (Some(Answer::Ends), "badusb.waiting".to_owned()));
    assert_eq!(follow(&mut stage, Link::NotPaired), is("badusb.waiting"));
    assert_eq!(follow(&mut stage, Link::ShowsCode { name: "", code: 7 }), is("connection.code"));
    assert_eq!(follow(&mut stage, Link::NotPaired), is("connection.failed"));
    assert_eq!(follow(&mut stage, Link::ShowsCode { name: "", code: 8 }), is("connection.code"));
    // The script may hear of its computer before the radio says that it is in.
    room.device.keyboard.connect();
    stage.wait(3000);
    assert_eq!((stage.screen().as_str(), stage.typed().as_str()), ("badusb.done", "a"));
    assert_eq!(follow(&mut stage, Link::Paired { name: "" }), is("badusb.done"));
}
