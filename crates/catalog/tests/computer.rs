// SPDX-License-Identifier: GPL-3.0-only

//! The remotes of a computer from the first key to the reports that leave, with keys and with a program. The computer is
//! a pretend one, and all else is what runs on the device.

use std::cell::RefCell;
use std::collections::{BTreeSet, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_area_computer::{self as computer, Program, Tools};
use oxiflipper_area_connection::{Answer, Link, Pairing};
use oxiflipper_badusb::Layout;
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Fit, Frame, HOLD, Key, Text, Turn};
use oxiflipper_hid::{Buttons, Key as Usage, Lamps, Media, Modifiers, Mouse, Report};
use oxiflipper_ports::{
    Desk, Slot, Stop,
    computer::{Down, Way},
    serve,
};
use oxiflipper_pretend as pretend;
use oxiflipper_protocol::oxi::{
    ComputerClick, ComputerConnect, ComputerConnectResult, ComputerConnectWay, ComputerKeepAwake, ComputerPoint,
    ComputerPointButton, ComputerPointThen, ComputerPress, ComputerReadResult, ComputerReadResultState, ComputerType,
    JobFound, MeetingPress, MeetingPressSystem, MeetingPressWhat, ProblemCode, Request, ScreenContent,
};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Arrow, By, Choice as _, Ending, Groups as _, Language, Order, Target, Ticket, Told};

use crate::device;

use device::{Device, System};

/// Whoever runs the work: it asks after every key and every tick, and has one work at a time.
struct Port {
    device: Device,
    world: World,
}

/// All that is not the screens.
struct World {
    parts: pretend::Device,
    layout: Rc<Layout>,
    desk: Rc<Desk>,
    /// Who has the card.
    storage: Vec<Pin<Box<dyn Future<Output = ()>>>>,
    going: Option<Going>,
    jobs: u32,
    /// How the last work ended.
    ended: Option<(u32, Ending)>,
}

struct Going {
    number: u32,
    stop: Rc<Stop>,
    told: Rc<RefCell<VecDeque<Told<computer::Found>>>>,
    future: Pin<Box<dyn Future<Output = Ending>>>,
}

impl World {
    fn begin(&self, Order { number, work, by, permit, .. }: Order<Work>) -> Going {
        let Work::Computer(work) = work else { panic!("nothing else has any work") };
        let (stop, told) = (Rc::new(Stop::new()), Rc::new(RefCell::new(VecDeque::new())));
        let (parts, layout, desk) = (self.parts.clone(), self.layout.clone(), self.desk.clone());
        let (stops, tells) = (stop.clone(), told.clone());
        let future = Box::pin(async move {
            let tools = Tools {
                computer: &parts.computer,
                clock: &parts.clock,
                random: &parts.random,
                layout: &layout,
                card: &*desk,
                by,
                stop: &stops,
            };
            computer::work(&work, permit.as_ref(), tools, &|told| tells.borrow_mut().push_back(told)).await
        });
        Going { number, stop, told, future }
    }

    /// Does all that there is to do now.
    fn run(&mut self, device: &mut Device) {
        self.parts.clock.set_time(device.now.into());
        loop {
            for task in &mut self.storage {
                _ = task.as_mut().poll(&mut Context::from_waker(Waker::noop()));
            }
            let Some(going) = &mut self.going else {
                let begin = |_: &Ticket| {
                    self.jobs += 1;
                    Some(self.jobs)
                };
                let Some(order) = device.order(begin) else { return };
                self.going = Some(self.begin(order));
                continue;
            };
            if !device.shell.wants(going.number) {
                going.stop.let_go();
            }
            // Everybody is asked at every tick, so nobody has to be woken.
            let ended = going.future.as_mut().poll(&mut Context::from_waker(Waker::noop()));
            let told: Vec<_> = going.told.borrow_mut().drain(..).collect();
            let has_told = !told.is_empty();
            for told in told {
                told.of(|found| Some(Found::Computer(found))).map(|told| device.shell.tell(going.number, told));
            }
            match ended {
                Poll::Ready(ending) => {
                    device.shell.tell(going.number, Told::Over(ending));
                    self.ended = Some((going.number, ending));
                    self.going = None;
                }
                Poll::Pending if has_told => {}
                Poll::Pending => return,
            }
        }
    }
}

impl Port {
    /// With a computer on the cable, and nothing on the screen yet.
    fn new() -> Self {
        Self::with(System::default(), Turn::Landscape, Language::English)
    }

    fn with(system: System, turn: Turn, language: Language) -> Self {
        let parts = pretend::Device::new();
        parts.computer.set_there(Some(Way::Cable));
        let (layout, desk) = (Rc::new(Layout::US), Rc::new(Desk::new()));
        let world = World { parts, layout, desk, storage: Vec::new(), going: None, jobs: 0, ended: None };
        Self { device: Device::new(system, turn, language), world }
    }

    /// With this file on its card.
    fn with_file(path: &str, bytes: &[u8]) -> Self {
        let mut port = Self::new();
        let pretend::Device { card, clock, .. } = port.world.parts.clone();
        card.put(path, bytes);
        let (desk, mounts) = (port.world.desk.clone(), Rc::new(Desk::new()));
        let slot = mounts.clone();
        port.world.storage.push(Box::pin(async move {
            let storage = RefCell::new(Storage::new(card));
            serve(async || storage.borrow_mut(), &[&desk, &mounts], Box::leak(Box::default()), &clock).await;
        }));
        port.wait(10);
        let mut mount = Box::pin(async move { Slot::new(&*slot).mount().await.map(drop) });
        while mount.as_mut().poll(&mut Context::from_waker(Waker::noop())).is_pending() {
            port.run();
        }
        port
    }

    /// On this remote, as after a while.
    fn on(remote: &str) -> Self {
        let mut port = Self::new();
        port.open(remote);
        port
    }

    fn open(&mut self, remote: &str) {
        assert_eq!(self.device.shell.open(&format!("computer.{remote}"), None), Ok(()));
        self.run();
        self.wait(3000);
    }

    /// The person goes there with an arrow of the dolphin, so it is theirs and not of a program.
    fn of_person(remote: &str) -> Self {
        let mut port = Self::new();
        let place = Target::Place(Text::from_format(format_args!("computer.{remote}")));
        port.device.shell.settings.home.knows_arrows = true;
        port.device.shell.home.arrows.set(Arrow { key: Key::Left, is_held: false }, Some(place));
        assert_eq!(port.device.shell.open("home.dolphin", None), Ok(()));
        // A key that comes with the picture was not meant for it.
        port.wait(1000);
        port.press(&[Key::Left]);
        port.wait(3000);
        assert_eq!(port.device.screen(), format!("computer.{remote}"));
        port
    }

    fn run(&mut self) {
        self.world.run(&mut self.device);
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press_for(&mut self, key: Key, milliseconds: u32) {
        self.device.press_for(key, milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        keys.iter().for_each(|key| self.press_for(*key, 50));
    }

    /// Puts the finger on a key, or takes it away.
    fn finger(&mut self, key: Key, is_down: bool) {
        match is_down {
            true => self.device.shell.down(key, self.device.now),
            false => self.device.shell.up(key, self.device.now),
        }
        self.run();
    }

    /// The link takes what a program asks for, once the work before is over.
    fn ask(&mut self, request: &Request<'_>) -> Result<u32, ProblemCode> {
        let number = self.world.jobs + 1;
        let order = self.device.ask(number, request, None)?;
        self.world.jobs = number;
        assert!(order.beside.is_none(), "it has a screen");
        if let Some(before) = &mut self.world.going {
            before.stop.let_go();
            let ended = before.future.as_mut().poll(&mut Context::from_waker(Waker::noop()));
            assert!(ended.is_ready(), "it only listened");
        }
        self.world.going = Some(self.world.begin(order));
        self.run();
        Ok(number)
    }

    /// What a program finds without a screen, while whatever goes on goes on.
    fn read(&mut self) -> (ComputerReadResultState, ComputerConnectWay, bool, String) {
        self.world.jobs += 1;
        let number = self.world.jobs;
        let order = self.device.ask(number, &Request::ComputerRead, None).expect("it only looks");
        assert!(order.beside.is_some());
        let mut going = self.world.begin(order);
        let Poll::Ready(ending) = going.future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
            panic!("it waits for nothing")
        };
        for told in going.told.borrow_mut().drain(..).chain([Told::Over(ending)]) {
            told.of(|found| Some(Found::Computer(found))).map(|told| self.device.shell.tell(number, told));
        }
        match self.device.shell.found_by(number).message {
            JobFound::ComputerRead(ComputerReadResult { state, way, num_lock, program, .. }) => {
                (state, way, num_lock, program.to_owned())
            }
            found => panic!("{found:?}"),
        }
    }

    /// The same until it is over.
    fn done(&mut self, request: &Request<'_>) -> Ending {
        let number = self.ask(request).expect("nothing goes on");
        for _ in 0..1000 {
            match self.world.ended {
                Some((ended, ending)) if ended == number => return ending,
                _ => self.wait(10),
            }
        }
        panic!("it does not end")
    }

    fn sent(&self) -> Vec<Report> {
        self.world.parts.computer.take().into_iter().map(|told| told.report).collect()
    }

    fn down(&self) -> Down {
        self.world.parts.computer.down()
    }

    fn there(&mut self, way: Option<Way>) {
        self.world.parts.computer.set_there(way);
        self.run();
    }

    /// What OK does, in the words of the screen.
    fn ok(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| {
            let of_rows = match screen.content {
                ScreenContent::Rows(rows) => {
                    rows.rows.iter().find(|row| row.is_selected || row.value == "OK").and_then(|row| row.ok)
                }
                _ => None,
            };
            of_rows.or(screen.ok).map(|ok| ok.label.to_owned()).unwrap_or_default()
        })
    }
}

const NONE: Modifiers = Modifiers::NONE;

fn keyboard(modifiers: Modifiers, key: Option<Usage>) -> Report {
    Report::Keyboard(Down::keys(modifiers, key).keyboard)
}

/// A key goes down and comes up.
fn tap(modifiers: Modifiers, key: Usage) -> Vec<Report> {
    vec![keyboard(modifiers, Some(key)), keyboard(NONE, None)]
}

fn letter(letter: char) -> Usage {
    Layout::US.stroke(letter).expect("it has all of them").1
}

fn media(media: Media) -> Vec<Report> {
    vec![Report::Media(Down::media(media).media), Report::Media(Down::default().media)]
}

fn mouse(buttons: Buttons) -> Report {
    Report::Mouse(Mouse { buttons, ..Mouse::default() })
}

fn click(buttons: Buttons) -> Vec<Report> {
    vec![mouse(buttons), mouse(Buttons::NONE)]
}

/// How far the pointer went, to the right and down.
fn way(reports: &[Report]) -> (i32, i32) {
    reports.iter().fold((0, 0), |(x, y), report| match report {
        Report::Mouse(mouse) => (x + i32::from(mouse.x), y + i32::from(mouse.y)),
        _ => (x, y),
    })
}

#[test]
fn a_remote_sends_what_its_key_says_and_nothing_by_being_there() {
    type Case = (&'static str, Key, u32, Vec<Report>);
    let key = |key| tap(NONE, key);
    let cases: Vec<Case> = vec![
        ("slides", Key::Right, 50, key(Usage::RIGHT)),
        ("slides", Key::Left, 50, key(Usage::LEFT)),
        ("slides", Key::Up, 50, key(Usage::UP)),
        ("slides", Key::Ok, 50, key(Usage::SPACE)),
        ("slides", Key::Ok, HOLD, media(Media::BACK)),
        ("music", Key::Up, 50, media(Media::VOLUME_UP)),
        ("music", Key::Down, 50, media(Media::VOLUME_DOWN)),
        ("music", Key::Left, 50, media(Media::PREVIOUS_TRACK)),
        ("music", Key::Right, 50, media(Media::NEXT_TRACK)),
        ("music", Key::Ok, 50, media(Media::PLAY_PAUSE)),
        ("apple_music", Key::Up, 50, tap(Modifiers::LEFT_GUI, Usage::UP)),
        ("movie", Key::Left, 50, key(Usage::LEFT)),
        ("numbers", Key::Ok, 50, key(Usage::keypad(5).expect("it is a digit"))),
        ("mouse", Key::Ok, 50, click(Buttons::LEFT)),
    ];
    for (remote, key, length, expected) in cases {
        let mut port = Port::on(remote);
        assert_eq!(port.device.screen(), format!("computer.{remote}"));
        assert_eq!(port.sent(), [], "{remote}, on arrival");
        port.press_for(key, length);
        assert_eq!(port.sent(), expected, "{remote}, {key:?} for {length}");
        port.press(&[Key::Back]);
        assert_eq!((port.device.screen().as_str(), port.sent()), ("home.read", vec![]), "{remote}");
        // The computer has its own keyboard back.
        port.wait(6000);
        assert_eq!(port.world.parts.computer.role(), None, "{remote}");
    }
}

#[test]
fn a_key_of_the_keyboard_is_down_as_long_as_ok_and_has_what_is_held_with_it() {
    let (a, shift) = (letter('a'), Modifiers::LEFT_SHIFT);
    let mut port = Port::on("keyboard");
    port.press_for(Key::Ok, 700);
    let told = port.world.parts.computer.take();
    assert_eq!(told.iter().map(|told| told.report).collect::<Vec<_>>(), tap(NONE, a));
    assert!((690..=720).contains(&(told[1].at - told[0].at)), "{told:?}");

    // Shift is the last of the first row. It is for one key.
    port.press(&[Key::Left]);
    assert_eq!(port.ok(), "Shift");
    port.press(&[Key::Ok, Key::Right]);
    assert_eq!(port.sent(), []);
    port.press(&[Key::Ok, Key::Ok]);
    assert_eq!(port.sent(), [tap(shift, a), tap(NONE, a)].concat());

    // Twice is for all of them, and it is down on the computer in between.
    port.press(&[Key::Left, Key::Ok, Key::Ok]);
    assert_eq!(port.sent(), [keyboard(shift, None)]);
    port.press(&[Key::Right, Key::Ok, Key::Ok]);
    let once = [keyboard(shift, Some(a)), keyboard(shift, None)];
    assert_eq!(port.sent(), [once, once].concat());
    port.press(&[Key::Left, Key::Ok]);
    assert_eq!(port.sent(), [keyboard(NONE, None)]);

    // Whatever is held does not stay behind.
    port.press(&[Key::Ok, Key::Ok, Key::Back]);
    port.wait(100);
    assert_eq!((port.sent(), port.down()), (vec![keyboard(shift, None), keyboard(NONE, None)], Down::default()));
}

/// The picture never says that a key is held when it came up.
#[test]
fn what_is_held_comes_up_behind_another_screen_and_stays_up() {
    let mut port = Port::of_person("keyboard");
    port.press(&[Key::Left, Key::Ok, Key::Ok]);
    assert_eq!(port.down(), Down::keys(Modifiers::LEFT_SHIFT, None));
    port.press_for(Key::Back, HOLD);
    assert_eq!(port.device.screen(), "quick");
    port.wait(100);
    assert_eq!(port.down(), Down::default());
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "computer.keyboard");
    port.sent();
    port.press(&[Key::Ok]);
    assert_eq!(port.sent(), tap(NONE, letter('a')), "it begins again, with nothing held");
}

#[test]
fn a_letter_is_the_key_that_the_computer_has_for_it() {
    // As on a French one, A is where the American one has Q.
    let mut file: Vec<u8> = (0..128u8)
        .flat_map(|sign| {
            let stroke = Layout::US.stroke(char::from(sign));
            stroke.map_or([0, 0], |(modifiers, key)| [key.usage(), modifiers.bits()])
        })
        .collect();
    file[2 * usize::from(b'a')] = letter('q').usage();
    let mut port = Port::new();
    port.world.layout = Rc::new(Layout::read(&file).expect("it is whole"));
    port.open("keyboard");
    port.press(&[Key::Ok]);
    assert_eq!(port.sent(), tap(NONE, letter('q')));
}

/// Somebody goes over all of it for long enough to press each key.
#[test]
fn every_key_of_a_keyboard_and_of_its_numbers_is_there() {
    // By page 7 of USB's HID Usage Tables. 0x32 is on no American keyboard, and nor is what is after F12.
    let all: Vec<u8> = (0x04..=0x31).chain(0x33..=0x38).chain(0x3A..=0x45).chain(0x4A..=0x52).collect();
    // The numbers have codes of their own, not those of the row over the letters.
    let numbers: Vec<u8> = [Usage::BACKSPACE.usage()].into_iter().chain(0x53..=0x63).collect();
    for (remote, expected, all_modifiers) in [("keyboard", all, 0x0F), ("numbers", numbers, 0)] {
        let mut port = Port::on(remote);
        let (mut keys, mut modifiers, mut random) = (BTreeSet::new(), 0, 1u32);
        for _ in 0..6000 {
            random = random.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            port.press(&[[Key::Ok, Key::Up, Key::Down, Key::Left, Key::Right][(random >> 16) as usize % 5]]);
            for report in port.sent() {
                let Report::Keyboard(keyboard) = report else { panic!("it is only a keyboard: {report:?}") };
                keys.extend((1..=0xFF).filter(|key| Usage::new(*key).is_some_and(|key| keyboard.keys.contains(key))));
                modifiers |= keyboard.modifiers.bits();
            }
        }
        assert_eq!((keys.into_iter().collect::<Vec<_>>(), modifiers), (expected, all_modifiers), "{remote}");
    }
}

#[test]
fn num_lock_is_as_the_computer_says() {
    let mut port = Port::on("numbers");
    let before = port.device.shell.draw();
    port.world.parts.computer.set_lamps(Lamps { num_lock: true, ..Lamps::default() });
    port.wait(500);
    assert!(port.device.shell.draw() != before);
}

#[test]
fn the_pointer_goes_a_small_step_or_far_and_two_arrows_go_across() {
    let mut port = Port::on("mouse");
    port.press(&[Key::Right]);
    assert_eq!(way(&port.sent()), (5, 0), "one tap");
    port.press_for(Key::Up, 1000);
    let (_, one) = way(&port.sent());
    port.press_for(Key::Up, 4000);
    let (_, four) = way(&port.sent());
    assert!(one < -100 && four < 8 * one, "it gets faster: {one}, {four}");

    // The second arrow goes on as fast as the first one was, and then it goes on alone.
    port.finger(Key::Right, true);
    port.wait(1000);
    port.sent();
    port.finger(Key::Down, true);
    port.wait(500);
    let (x, y) = way(&port.sent());
    assert!(x > 100 && (x - y).abs() < 20, "{x}, {y}");
    port.finger(Key::Right, false);
    port.sent();
    port.wait(500);
    let (x, y) = way(&port.sent());
    assert!(x == 0 && y > 100, "{x}, {y}");
    port.finger(Key::Down, false);
    port.sent();
    port.wait(500);
    assert_eq!(port.sent(), []);
}

#[test]
fn something_is_dragged_from_one_place_to_another() {
    let mut port = Port::on("mouse");
    port.press_for(Key::Ok, HOLD);
    port.press(&[Key::Ok]);
    assert_eq!(port.sent(), [mouse(Buttons::LEFT)]);
    port.press(&[Key::Right, Key::Down]);
    let sent = port.sent();
    assert_eq!(way(&sent), (5, 5));
    assert!(sent.iter().all(|report| matches!(report, Report::Mouse(mouse) if mouse.buttons == Buttons::LEFT)));
    port.press(&[Key::Ok]);
    assert_eq!(port.sent(), [mouse(Buttons::NONE)]);

    // Another button is there for one click.
    port.press_for(Key::Ok, HOLD);
    port.press(&[Key::Right, Key::Ok]);
    assert_eq!(port.sent(), [click(Buttons::RIGHT), click(Buttons::LEFT)].concat());
}

#[test]
fn the_microphone_is_open_only_while_ok_is_down() {
    let mut port = Port::on("meeting");
    assert_eq!(port.device.screen(), "computer.meeting.program", "the first time it asks which one");
    port.press(&[Key::Ok]);
    assert_eq!((port.device.screen().as_str(), port.sent()), ("computer.meeting", vec![]));
    port.finger(Key::Ok, true);
    port.wait(5000);
    assert_eq!(port.sent(), [keyboard(NONE, Some(Usage::SPACE))]);
    port.finger(Key::Ok, false);
    port.wait(500);
    assert_eq!(port.sent(), [keyboard(NONE, None)]);
    // Up turns it on and leaves it so, and then OK turns it off.
    let microphone = tap(Modifiers::LEFT_CTRL, letter('d'));
    let shines = |port: &mut Port| {
        port.wait(1000);
        (0..20).any(|_| {
            port.wait(100);
            port.device.shell.light().is_some()
        })
    };
    port.press(&[Key::Up]);
    assert_eq!((port.sent(), port.ok().as_str()), (microphone.clone(), "Mute"));
    assert!(shines(&mut port), "the light says that it is on");
    port.press(&[Key::Ok]);
    assert_eq!((port.sent(), port.ok().as_str()), (microphone, "Talk"));
    assert!(!shines(&mut port));
    // It is not as this device took it for.
    port.press(&[Key::Down, Key::Left]);
    assert_eq!((port.sent(), port.ok().as_str()), (vec![], "Mute"));

    // This one is only turned on and off. Back ends it too, while OK is still down.
    for ends_with in [Key::Ok, Key::Back] {
        let mut system = System::default();
        assert!(system.options.set("computer.program", Some("jamulus"), By::Person).is_ok());
        let mut port = Port::with(system, Turn::Landscape, Language::English);
        port.open("meeting");
        port.finger(Key::Ok, true);
        port.wait(2000);
        let once = tap(Modifiers::LEFT_ALT, letter('m'));
        assert_eq!(port.sent(), once);
        port.finger(ends_with, ends_with == Key::Back);
        port.wait(1000);
        assert_eq!((port.sent(), port.down()), (once, Down::default()), "{ends_with:?}");
    }
}

#[test]
fn the_picture_says_at_once_that_the_keys_are_for_another_program() {
    let mut port = Port::on("meeting");
    port.press(&[Key::Ok]);
    assert_eq!(port.device.shell.change_for_program("computer.program", Some("signal")).ok(), Some(()));
    port.device.shell.show_on(&mut Frame::new());
    // The remote hears of it with the next thing that its work says.
    port.world.parts.computer.set_lamps(Lamps { num_lock: true, ..Lamps::default() });
    port.run();
    assert!(port.device.shell.show_on(&mut Frame::new()));
}

#[test]
fn nothing_goes_on_by_itself_when_a_lost_computer_is_back() {
    let mut port = Port::on("clicker");
    port.press(&[Key::Up, Key::Ok]);
    port.sent();
    port.wait(5000);
    assert_eq!(port.sent().len(), 20, "two a second");
    // Faster, without a stop.
    port.press(&[Key::Up]);
    port.sent();
    port.wait(5000);
    assert_eq!(port.sent().len(), 30);
    port.there(None);
    port.wait(1000);
    assert_eq!(port.device.screen(), "computer.waiting");
    port.there(Some(Way::Bluetooth));
    port.sent();
    port.wait(5000);
    assert_eq!((port.device.screen().as_str(), port.sent()), ("computer.clicker", vec![]));

    // Back stops first, and leaves after that.
    port.press(&[Key::Ok]);
    port.wait(1000);
    port.press(&[Key::Back]);
    port.sent();
    port.wait(3000);
    assert_eq!((port.device.screen().as_str(), port.sent()), ("computer.clicker", vec![]));
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "home.read");
}

#[test]
fn a_computer_that_sleeps_wakes_when_the_person_or_a_program_asks() {
    let mut port = Port::on("clicker");
    port.world.parts.computer.sleep();
    port.wait(5000);
    assert_eq!(port.device.screen(), "computer.asleep", "by itself nothing wakes it");
    port.press(&[Key::Ok]);
    port.wait(1000);
    assert_eq!((port.device.screen().as_str(), port.sent()), ("computer.clicker", vec![]));

    port.world.parts.computer.sleep();
    let request = Request::ComputerConnect(ComputerConnect { way: ComputerConnectWay::Cable });
    assert_eq!(port.done(&request), Ending::Done);
}

#[test]
fn a_computer_stays_awake_and_its_pointer_where_it_was() {
    let mut port = Port::on("awake");
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "computer.awake.on");
    port.wait(19_000);
    let moves = port.sent();
    assert_eq!((moves.len(), way(&moves)), (4, (0, 0)), "every 5 seconds");
    port.press(&[Key::Back]);
    port.wait(20_000);
    assert_eq!((port.device.screen().as_str(), port.sent()), ("computer.awake", vec![]));

    let mut system = System::default();
    for (key, value) in [("awake", "random"), ("awake_least", "2"), ("awake_most", "3")] {
        assert!(system.options.set(&format!("computer.{key}"), Some(value), By::Person).is_ok());
    }
    let mut port = Port::with(system, Turn::Landscape, Language::English);
    port.open("awake");
    port.press(&[Key::Ok]);
    port.wait(3_600_000);
    let moves = port.world.parts.computer.take();
    let waits: BTreeSet<_> = moves.windows(2).map(|two| two[1].at - two[0].at).collect();
    assert!(waits.len() > 10 && waits.iter().all(|wait| (119_900..=180_100).contains(wait)), "{waits:?}");
}

#[test]
fn the_pointer_is_on_the_video_before_the_first_swipe() {
    let mut port = Port::on("shorts");
    let wheel = |reports: &[Report]| -> i32 {
        reports.iter().map(|report| if let Report::Mouse(mouse) = report { mouse.wheel.into() } else { 0 }).sum()
    };
    port.press(&[Key::Down]);
    port.wait(500);
    let (first, back) = (port.sent(), (-127 * 8 + 10, -127 * 8 + 120));
    assert_eq!((way(&first), wheel(&first)), (back, -110), "to the corner, onto the video, and to the next one");
    port.press(&[Key::Up]);
    let second = port.sent();
    assert_eq!((way(&second), wheel(&second)), ((0, 0), 110));
    port.press_for(Key::Ok, HOLD);
    assert_eq!(port.sent(), [click(Buttons::LEFT), click(Buttons::LEFT)].concat());
}

/// They are no scenes, because nothing sends until somebody asked for it.
#[test]
fn what_we_say_while_it_sends_can_be_read() {
    let asks = [
        (
            Request::ComputerType(ComputerType { text: "Hello, how are you?", gap_ms: 1000, ..Default::default() }),
            "computer.acting",
        ),
        (Request::ComputerKeepAwake(ComputerKeepAwake::default()), "computer.acting"),
        (Request::ComputerConnect(ComputerConnect { way: ComputerConnectWay::Bluetooth }), "computer.connecting"),
    ];
    for (turn, language) in Turn::ALL.into_iter().flat_map(|turn| Language::ALL.map(|language| (turn, language))) {
        let check = |mut port: Port, name: &str| {
            port.wait(500);
            assert_eq!(port.device.screen(), name);
            assert!(port.device.shell.draw().fit() != Fit::Broken, "{name}, {turn:?}, {language:?}");
        };
        for (remote, name) in [("clicker", "computer.clicker"), ("awake", "computer.awake.on")] {
            let mut port = Port::with(System::default(), turn, language);
            port.open(remote);
            port.press(&[Key::Ok]);
            check(port, name);
        }
        for (request, name) in &asks {
            let mut port = Port::with(System::default(), turn, language);
            assert!(port.ask(request).is_ok());
            check(port, name);
        }
        let mut port = Port::with(System::default(), turn, language);
        assert_eq!(port.done(&Request::ComputerConnect(ComputerConnect::default())), Ending::Done);
        assert!(port.ask(&Request::ComputerLeave).is_ok());
        check(port, "computer.leaving");
    }
}

#[test]
fn a_program_connects_and_the_computer_stays_for_the_next_thing() {
    use ComputerConnectWay::{AsSet, Bluetooth};
    use ComputerReadResultState::{Connected, Nothing, Waits};
    let mut port = Port::new();
    port.there(None);
    let no_program = String::new;
    let copy = Request::ComputerPress(ComputerPress { keys: "CTRL c", hold_ms: 0, times: 2 });
    assert_eq!(port.done(&copy), Ending::Failed(ProblemCode::NotFound));
    port.wait(6000);
    assert_eq!(port.read(), (Nothing, AsSet, false, no_program()));
    let number = port.ask(&Request::ComputerConnect(ComputerConnect::default())).expect("nothing goes on");
    port.wait(5000);
    assert!(port.device.screen() == "computer.connecting" && port.device.shell.wants(number));
    assert_eq!(port.read(), (Waits, Bluetooth, false, no_program()), "and it goes on");
    port.world.parts.computer.set_lamps(Lamps { num_lock: true, ..Lamps::default() });
    port.there(Some(Way::Bluetooth));
    assert_eq!(port.world.ended, Some((number, Ending::Done)));
    let (way, name) = (ComputerConnectWay::Bluetooth, "Control Abcde");
    assert_eq!(port.device.shell.found().message, JobFound::ComputerConnect(ComputerConnectResult { way, name }));
    assert_eq!((port.device.screen().as_str(), port.sent()), ("computer.connected", vec![]));

    port.wait(30_000);
    let once = tap(Modifiers::LEFT_CTRL, letter('c'));
    assert_eq!((port.done(&copy), port.sent()), (Ending::Done, [once.clone(), once].concat()));
    assert_eq!(port.read(), (Connected, Bluetooth, true, no_program()));

    // It is over as soon as the program says so, or a minute after the last thing.
    assert_eq!(port.done(&Request::ComputerLeave), Ending::Done);
    assert_eq!((port.device.screen().as_str(), port.world.parts.computer.role()), ("home.read", None));
    assert_eq!(port.done(&Request::ComputerConnect(ComputerConnect::default())), Ending::Done);
    port.wait(59_000);
    assert_eq!(port.device.screen(), "computer.connected");
    port.wait(10_000);
    assert_eq!((port.device.screen() == "computer.connected", port.world.parts.computer.role()), (false, None));
}

#[test]
fn the_dolphin_likes_a_remote_once_and_not_each_time_that_the_link_is_back() {
    let points = |port: &Port| port.device.shell.home.dolphin.progress().map(|(points, _)| points);
    let before = points(&Port::new()).expect("it is not at its last level");
    let mut port = Port::of_person("slides");
    port.there(None);
    port.wait(1000);
    port.there(Some(Way::Cable));
    port.wait(1000);
    assert_eq!(points(&port), Some(before + 2));
}

/// Nobody is asked what to close.
#[test]
fn the_remote_of_a_person_gets_the_way_and_a_program_takes_it_from_nobody() {
    use pretend::Other::{GivesWay, Stays};
    let press = Request::ComputerPress(ComputerPress { keys: "a", hold_ms: 0, times: 1 });
    let mut port = Port::new();
    port.world.parts.computer.set_other(Some(GivesWay));
    assert_eq!(port.done(&press), Ending::Failed(ProblemCode::Busy));
    assert_eq!(port.read().0, ComputerReadResultState::InUse);

    let port_with = |other| {
        let mut port = Port::of_person("slides");
        port.press(&[Key::Back]);
        port.wait(6000);
        port.world.parts.computer.set_other(Some(other));
        port.press(&[Key::Left]);
        port.wait(1000);
        port
    };
    assert_eq!(port_with(GivesWay).device.screen(), "computer.slides");
    let mut port = port_with(Stays);
    assert_eq!(port.device.screen(), "computer.in-use");
    port.world.parts.computer.set_other(None);
    port.wait(100);
    assert_eq!((port.device.screen().as_str(), port.sent()), ("computer.slides", vec![]), "it went on by itself");
}

#[test]
fn a_program_types_all_of_a_text_or_nothing() {
    let mut port = Port::new();
    let mut types = |text| {
        let ending = port.done(&Request::ComputerType(ComputerType { text, ..Default::default() }));
        (ending, port.sent())
    };
    let shift = Modifiers::LEFT_SHIFT;
    let typed = [tap(shift, letter('H')), tap(NONE, letter('i')), tap(shift, letter('!'))].concat();
    assert_eq!(types("Hi!"), (Ending::Done, typed));
    assert_eq!(types("maçã"), (Ending::Failed(ProblemCode::Invalid), vec![]));
}

#[test]
fn a_program_types_a_text_of_any_length_from_a_file() {
    let types = |text: &[u8]| {
        let mut port = Port::with_file("/notes.txt", text);
        let asked = ComputerType { text_file: "/ext/notes.txt", ..Default::default() };
        let ending = port.done(&Request::ComputerType(asked));
        (ending, port.sent())
    };
    let whole: Vec<_> = b"abcdefg".repeat(40);
    let typed: Vec<_> = whole.iter().flat_map(|sign| tap(NONE, letter(char::from(*sign)))).collect();
    assert_eq!(types(&whole), (Ending::Done, typed));
    // A letter that the keyboard does not have, at the end, and then something that is no text.
    for (end, code) in [("ã".as_bytes(), ProblemCode::Invalid), (&[0xff], ProblemCode::Damaged)] {
        assert_eq!(types(&[&whole, end].concat()), (Ending::Failed(code), vec![]));
    }
}

#[test]
fn a_program_types_for_another_keyboard_than_the_one_in_the_settings() {
    // On the card, B is where the American one has A.
    let mut file = [0; 256];
    file[2 * usize::from(b'b')] = letter('a').usage();
    let mut port = Port::with_file("/badusb/assets/layouts/mine.kl", &file);
    let mut types = |text, layout| {
        let ending = port.done(&Request::ComputerType(ComputerType { text, layout, ..Default::default() }));
        (ending, port.sent())
    };
    assert_eq!(types("a", "fr-FR"), (Ending::Done, tap(NONE, letter('q'))));
    assert_eq!(types("b", "mine"), (Ending::Done, tap(NONE, letter('a'))));
    assert_eq!(types("b", ""), (Ending::Done, tap(NONE, letter('b'))));
    for layout in ["nobody", "../demo"] {
        assert_eq!(types("b", layout), (Ending::Failed(ProblemCode::Invalid), vec![]), "{layout}");
    }
}

#[test]
fn a_program_keeps_a_computer_awake_at_random() {
    let mut port = Port::new();
    let awake = ComputerKeepAwake { at_least_ms: 2000, at_most_ms: 4000, for_ms: 600_000, every_ms: 0 };
    assert!(port.ask(&Request::ComputerKeepAwake(awake)).is_ok());
    port.wait(610_000);
    let moves = port.world.parts.computer.take();
    let waits: BTreeSet<_> = moves.windows(2).map(|two| two[1].at - two[0].at).collect();
    assert!(waits.len() > 10 && waits.iter().all(|wait| (1990..=4010).contains(wait)), "{waits:?}");
    assert!(matches!(port.world.ended, Some((_, Ending::Done))));
}

#[test]
fn a_program_drags_and_back_stops_it() {
    let mut port = Port::new();
    let button = ComputerPointButton::Left;
    let point = |x, then| Request::ComputerPoint(ComputerPoint { x, y: 0, wheel: 0, button, then });
    let held = Down::buttons(Buttons::LEFT);
    assert_eq!(port.done(&point(300, ComputerPointThen::Down)), Ending::Done);
    assert_eq!((way(&port.sent()), port.down()), ((300, 0), held));
    port.wait(5000);
    assert_eq!(port.done(&point(-300, ComputerPointThen::Nothing)), Ending::Done);
    assert_eq!((way(&port.sent()), port.down()), ((-300, 0), held));
    assert_eq!(port.done(&point(0, ComputerPointThen::Up)), Ending::Done);
    assert_eq!(port.down(), Down::default());

    let clicks = ComputerClick { button, rate: 10, times: 0, for_ms: 60_000 };
    let number = port.ask(&Request::ComputerClick(clicks)).expect("nothing goes on");
    port.wait(2000);
    assert!(port.sent().len() >= 38);
    port.finger(Key::Back, true);
    port.wait(50);
    assert_eq!((port.world.ended, port.down()), (Some((number, Ending::Stopped)), Down::default()));
    port.finger(Key::Back, false);
    port.sent();
    port.wait(3000);
    assert_eq!(port.sent(), []);
}

#[test]
fn a_program_is_refused_what_is_too_much_or_makes_no_sense() {
    let mut port = Port::new();
    let press = |keys| Request::ComputerPress(ComputerPress { keys, hold_ms: 0, times: 0 });
    let click = |rate, times, for_ms| {
        Request::ComputerClick(ComputerClick { button: ComputerPointButton::Left, rate, times, for_ms })
    };
    for request in [
        press("CTRL NOBODY"),
        press("a b c d e f g"),
        click(101, 1, 0),
        click(1, 0, 0),
        click(1, 1, 1),
        Request::ComputerPoint(ComputerPoint { x: 10_001, ..ComputerPoint::default() }),
        Request::ComputerKeepAwake(ComputerKeepAwake { every_ms: 99, ..ComputerKeepAwake::default() }),
        Request::ComputerKeepAwake(ComputerKeepAwake { at_least_ms: 5000, ..ComputerKeepAwake::default() }),
        // The person did not say yet which program it is.
        Request::MeetingPress(MeetingPress::default()),
    ] {
        assert_eq!(port.ask(&request), Err(ProblemCode::Invalid), "{request:?}");
    }
    assert_eq!(port.sent(), []);
}

/// For every program for meetings, on every system.
#[test]
fn what_goes_down_for_a_meeting_comes_up_again() {
    let whats =
        [MeetingPressWhat::Microphone, MeetingPressWhat::Camera, MeetingPressWhat::Hand, MeetingPressWhat::Talk];
    let mut port = Port::new();
    for program in Program::ALL.iter().map(|program| program.key()) {
        for system in [MeetingPressSystem::WindowsOrLinux, MeetingPressSystem::Macos] {
            for what in whats {
                let hold_ms = if what == MeetingPressWhat::Talk { 1000 } else { 0 };
                let request = Request::MeetingPress(MeetingPress { program, system, what, hold_ms });
                let name = format!("{program}, {system:?}, {what:?}");
                match port.ask(&request) {
                    Err(code) => assert_eq!(code, ProblemCode::Invalid, "{name}"),
                    Ok(number) => {
                        port.wait(1500);
                        assert_eq!(port.world.ended, Some((number, Ending::Done)), "{name}");
                        assert!(!port.sent().is_empty() && port.down() == Down::default(), "{name}");
                    }
                }
            }
        }
    }
}

/// Whoever opened the remote, the code of a new computer comes over it, and the remote goes on once that is in.
#[test]
fn the_code_of_a_new_computer_comes_over_what_waits_for_it() {
    let connect = Request::ComputerConnect(ComputerConnect { way: ComputerConnectWay::Bluetooth });
    for (is_program, there) in [(false, "computer.keyboard"), (true, "computer.connected")] {
        let mut port = Port::new();
        port.there(None);
        match is_program {
            true => _ = port.ask(&connect).expect("nothing goes on"),
            false => port.open("keyboard"),
        }
        port.wait(500);
        let mut pairing = Pairing::default();
        let link = Link::ComparesCodes { name: "Laptop", code: 48_213 };
        assert_eq!(pairing.follow(&mut port.device.shell, link), None);
        port.wait(1000);
        assert_eq!(port.device.screen(), "connection.compare", "{is_program}");
        port.press(&[Key::Ok]);
        assert_eq!(pairing.follow(&mut port.device.shell, link), Some(Answer::IsTheSame(true)));
        assert!(port.device.screen().starts_with("computer."), "{}", port.device.screen());
        port.there(Some(Way::Bluetooth));
        pairing.follow(&mut port.device.shell, Link::Paired { name: "Laptop" });
        port.wait(1000);
        assert_eq!(port.device.screen(), there);
    }
}
