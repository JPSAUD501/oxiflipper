// SPDX-License-Identifier: GPL-3.0-only

//! The tests of the device from the first key to the part that is tested, with keys and with a program. The parts are
//! pretend ones that note what was done with them, and all else is what runs on the device.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fmt;
use std::rc::Rc;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_diagnostics::{self as diagnostics, Held, Melody, What, card, job};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{Key, Line, Text, Turn};
use oxiflipper_infrared::{Encoder, Message, Protocol};
use oxiflipper_ports::{
    self as ports, Desk, Slot,
    bench::{
        self, Bluetooth, Charging, Field, Look, Panel, Path, Pattern, Plug, Refused, Rgb, Role, Sample, Says, Subghz,
        Wave, Wrong,
    },
    serve,
};
use oxiflipper_pretend::Tasks;
use oxiflipper_protocol::oxi::{
    CardFollow, DisplayTest, DisplayTestBias, FieldSet, FieldSetResult, InfraredTestResult, JobFound, KeysFollow,
    LightSet, ProblemCode, RadioListen, RadioListenResult, RadioSend, RadioSendResult, RadioSendSays, RadioUsed,
    Request, ScreenContent, SoundPlay, SoundPlayResult, UsbRole, UsbSet, UsbSetResult,
};
use oxiflipper_signal::{Level, Pulse};
use oxiflipper_storage::Storage;
use oxiflipper_ui::{Ending, Language, Permit, Told, Work as _};

use crate::device;

use device::{Device, System};

/// What was done with a part.
#[derive(Clone, PartialEq, Debug)]
enum Did {
    Light(Rgb),
    Motor(bool),
    Tone(Option<(u16, u8)>),
    Panel(Panel),
    Listen(Wave),
    Send(Wave),
    Field(Field),
    Plug(Plug),
    Insert,
    Answer(Vec<u8>),
    /// It is as it was before.
    Rest,
}

/// Every part of the bench at once, and its clones are the same ones.
#[derive(Clone)]
struct Bench(Rc<Parts>);

struct Parts {
    device: oxiflipper_pretend::Device,
    desks: [Desk; 2],
    did: RefCell<Vec<Did>>,
    refuses: RefCell<Option<Refused>>,
    /// What goes wrong while a test is on.
    breaks: RefCell<Option<Refused>>,
    /// What the computer is about to ask of the smart card.
    commands: RefCell<VecDeque<Vec<u8>>>,
    asked: ports::WakerSlot,
    plug: Cell<Option<Plug>>,
    /// The program that is on the cable.
    user: RefCell<Option<bench::Holder>>,
    /// What was written to the log.
    log: RefCell<Vec<String>>,
}

impl Bench {
    fn new() -> Self {
        Self(Rc::new(Parts {
            device: oxiflipper_pretend::Device::new(),
            desks: [Desk::new(), Desk::new()],
            did: RefCell::default(),
            refuses: RefCell::default(),
            breaks: RefCell::default(),
            commands: RefCell::default(),
            asked: ports::WakerSlot::new(),
            plug: Cell::new(None),
            user: RefCell::default(),
            log: RefCell::default(),
        }))
    }

    fn note(&self, did: Did) {
        self.0.did.borrow_mut().push(did);
    }

    /// What was done since the last time that somebody asked.
    fn did(&self) -> Vec<Did> {
        self.0.did.take()
    }

    fn command(&self, command: &[u8]) {
        self.0.commands.borrow_mut().push_back(command.to_vec());
        self.0.asked.wake();
    }

    fn may(&self, did: Did) -> Result<(), Refused> {
        self.0.refuses.borrow().clone().map_or(Ok(()), Err)?;
        self.note(did);
        Ok(())
    }

    fn tuned(&self, wave: &Wave, did: Did) -> Result<u32, Refused> {
        self.may(did)?;
        // The radio has steps, and none of them is just there.
        Ok(match wave {
            Wave::Subghz { kilohertz, .. } => kilohertz - 1,
            Wave::Bluetooth { channel, .. } => 2_402_000 + 2000 * u32::from(*channel),
        })
    }
}

impl bench::Inside for Bench {
    fn memory(&self) -> bench::Memory {
        bench::Memory::default()
    }

    fn piece(&self, _: usize) -> Option<bench::Piece> {
        None
    }

    fn task(&self, _: usize) -> Option<bench::Task> {
        None
    }

    fn crystal_runs(&self) -> bool {
        true
    }

    fn idle(&self) -> u16 {
        1000
    }

    fn log(&self, _: u32) -> Option<bench::LogLine> {
        None
    }

    fn note(&self, line: fmt::Arguments<'_>) {
        self.0.log.borrow_mut().push(line.to_string());
    }

    fn microseconds(&self) -> u32 {
        self.0.device.clock.time() as u32 * 1000
    }

    fn log_pins_user(&self) -> Option<bench::Holder> {
        None
    }

    fn power(&self) -> Result<bench::Power, Refused> {
        let (battery_millivolts, input_millivolts, limit_millivolts) = (3900, 0, 4208);
        let (percent, state, milliamps, is_limited) = (80, Charging::Drains, 60, false);
        Ok(bench::Power {
            percent,
            state,
            milliamps,
            battery_millivolts,
            input_millivolts,
            limit_millivolts,
            is_limited,
        })
    }

    fn register(&self, _: usize) -> Option<bench::Register> {
        None
    }

    fn pictures(&self) -> u32 {
        32
    }

    fn stack(&self) -> bench::Stack {
        bench::Stack { is_full: true, version: [1, 20, 0] }
    }

    fn connected(&self) -> Option<bench::Holder> {
        None
    }
}

impl bench::Body for Bench {
    fn light(&mut self, light: Rgb) {
        self.note(Did::Light(light));
    }

    fn blink(&mut self, light: Rgb) {
        self.note(Did::Light(light));
    }

    fn display(&mut self, _: u8) {}

    fn motor(&mut self, is_on: bool) {
        self.note(Did::Motor(is_on));
    }

    fn tone(&mut self, tone: Option<(u16, u8)>) {
        self.note(Did::Tone(tone));
    }

    fn panel(&mut self, panel: Panel) {
        self.note(Did::Panel(panel));
    }

    fn check(&mut self) -> Result<(), Refused> {
        self.0.breaks.borrow().clone().map_or(Ok(()), Err)
    }

    fn rest(&mut self) {
        self.note(Did::Rest);
    }
}

impl bench::Air for Bench {
    fn listen(&mut self, wave: &Wave) -> Result<u32, Refused> {
        self.tuned(wave, Did::Listen(*wave))
    }

    fn send(&mut self, wave: &Wave, _: &dyn ports::Permit) -> Result<u32, Refused> {
        self.tuned(wave, Did::Send(*wave))
    }

    fn poll_end(&mut self, _: &mut Context<'_>) -> Poll<Result<(), Refused>> {
        self.0.breaks.borrow().clone().map_or(Poll::Pending, |why| Poll::Ready(Err(why)))
    }

    fn sample(&mut self) -> Sample {
        Sample { dbm: -70, packets: None }
    }

    fn poll_count(&mut self, _: &mut Context<'_>) -> Poll<u32> {
        Poll::Ready(12)
    }

    fn rest(&mut self) {
        self.note(Did::Rest);
    }
}

impl bench::Coil for Bench {
    fn field(&mut self, field: Field, _: &dyn ports::Permit) -> Result<(), Refused> {
        self.may(Did::Field(field))
    }

    fn poll_lost(&mut self, _: &mut Context<'_>) -> Poll<Refused> {
        self.0.breaks.borrow().clone().map_or(Poll::Pending, Poll::Ready)
    }

    fn rest(&mut self) {
        self.note(Did::Rest);
    }
}

impl bench::Cable for Bench {
    fn look(&self) -> Look {
        let plug = self.0.plug.get();
        let (role, is_connected) = plug.map_or((Role::OnePort, true), |plug| (plug.role, plug.is_connected));
        Look {
            role: Some(role),
            has_cable: true,
            is_connected,
            is_seen: is_connected,
            user: self.0.user.borrow().clone(),
        }
    }

    fn set(&mut self, plug: Plug) -> Result<(), Refused> {
        self.0.plug.set(Some(plug));
        self.may(Did::Plug(plug))
    }

    fn check(&self) -> Result<(), Refused> {
        self.0.breaks.borrow().clone().map_or(Ok(()), Err)
    }

    fn rest(&mut self) {
        self.0.plug.set(None);
        self.note(Did::Rest);
    }
}

impl bench::Reader for Bench {
    fn insert(&mut self, _: &'static [u8], _: &dyn ports::Permit) -> Result<(), Refused> {
        self.may(Did::Insert)
    }

    fn poll_command(&mut self, cx: &mut Context<'_>, into: &mut [u8]) -> Poll<usize> {
        let Some(command) = self.0.commands.borrow_mut().pop_front() else {
            self.0.asked.register(cx.waker());
            return Poll::Pending;
        };
        into.iter_mut().zip(&command).for_each(|(byte, asked)| *byte = *asked);
        Poll::Ready(command.len())
    }

    fn answer(&mut self, answer: &[u8]) {
        self.note(Did::Answer(answer.to_vec()));
    }

    fn rest(&mut self) {
        self.note(Did::Rest);
    }
}

/// A work comes with its permit and with the part whose code does it.
type Jobs = Runner<(diagnostics::Work, Option<Permit>, u8), diagnostics::Found, 4>;

/// The task that has the parts, as the firmware has one.
async fn work(jobs: Rc<Jobs>, bench: Bench, result: Rc<Cell<Option<Result<(), ProblemCode>>>>) {
    let mut held = Held::default();
    loop {
        let (running, (work, permit, part)) = jobs.next().await;
        let device = &bench.0.device;
        let [mut body, mut air, mut coil, mut cable, mut reader] = [(); 5].map(|()| bench.clone());
        let (mut ear, mut pin) = (device.ear.clone(), device.emitter.clone());
        let tell = running.tell();
        let (clock, card, stop) = (&device.clock, &bench.0.desks[0], running.stop());
        let done = if part == 0 {
            let ports = job::Ports { clock, inside: &bench, body: &mut body, card };
            let later = || running.changes().take().map(|(work, ..)| work);
            running.run(clock, || job::run(&work, &later, permit.as_ref(), ports, stop, &tell)).await
        } else {
            let ports = job::ReachPorts {
                clock,
                inside: &bench,
                air: &mut air,
                coil: &mut coil,
                cable: &mut cable,
                reader: &mut reader,
                ear: &mut ear,
                pin: &mut pin,
            };
            running.run(clock, || job::run_reach(&work, permit.as_ref(), ports, &mut held, stop, &tell)).await
        };
        result.set(done);
    }
}

/// The device, and whoever runs what it wants.
struct Desktop {
    device: Device,
    world: World,
}

struct World {
    bench: Bench,
    jobs: Rc<Jobs>,
    tasks: Tasks<'static>,
    result: Rc<Cell<Option<Result<(), ProblemCode>>>>,
    going: Option<u32>,
    count: u32,
    /// What each work gave a program that asked for it, as it is right at its end.
    gave: Vec<String>,
    /// How each of them ended.
    ended: Vec<Ending>,
}

impl World {
    fn new() -> Self {
        Self::with(&[])
    }

    fn with(files: &[(&str, &str)]) -> Self {
        let (bench, jobs, result) = (Bench::new(), Rc::new(Jobs::new()), Rc::new(Cell::new(None)));
        files.iter().for_each(|(path, text)| bench.0.device.card.put(path, text.as_bytes()));
        let mut tasks = Tasks::new();
        let parts = bench.0.clone();
        tasks.add(async move {
            let storage = RefCell::new(Storage::new(parts.device.card.clone()));
            serve(
                async || storage.borrow_mut(),
                &[&parts.desks[0], &parts.desks[1]],
                Box::leak(Box::default()),
                &parts.device.clock,
            )
            .await
        });
        let parts = bench.0.clone();
        tasks.add(async move { Slot::new(&parts.desks[1]).mount().await.expect("a card") });
        tasks.add(work(jobs.clone(), bench.clone(), result.clone()));
        tasks.settle();
        Self { bench, jobs, tasks, result, going: None, count: 0, gave: Vec::new(), ended: Vec::new() }
    }

    fn start(&mut self, number: u32, work: diagnostics::Work, permit: Option<Permit>, part: u8) {
        let effect = work.effect();
        let job = Job { number, effect, needs: Needs::NOTHING, work: (work, permit, part) };
        self.jobs.start(job).expect("nothing goes on");
        (self.going, self.count) = (Some(number), number);
    }

    /// The next thing that the work said.
    fn news(&mut self) -> Option<Told<diagnostics::Found>> {
        self.tasks.settle();
        let Poll::Ready((_, news)) = self.jobs.poll_news(&mut Context::from_waker(Waker::noop())) else {
            return None;
        };
        Some(match news {
            News::Fact(found) => Told::Found(found),
            News::Progress(progress) => Told::Progress { done: progress.done, total: progress.total },
            News::Ended(end) => {
                self.going = None;
                Told::Over(match self.result.take() {
                    _ if end.why.is_some() => Ending::Stopped,
                    Some(Err(code)) => Ending::Failed(code),
                    _ => Ending::Done,
                })
            }
        })
    }

    /// Does all that there is to do in the next hundredth of a second.
    fn run(&mut self, device: &mut Device) {
        self.tasks.run_for(&self.bench.0.device.clock, 10);
        loop {
            if let Some(number) = self.going {
                if let Some(order) = device.change(number) {
                    let Work::Diagnostics(work) = order.work else { panic!("it is the same work") };
                    self.jobs.change(number, (work, order.permit, device.part));
                }
                if !device.shell.wants(number) {
                    self.jobs.stop(number, Why::Person);
                }
                let Some(told) = self.news() else { return };
                if let Some(told) = told.of(|found| Some(Found::Diagnostics(found))) {
                    let is_over = matches!(told, Told::Over(_));
                    if let Told::Over(ending) = told {
                        self.ended.push(ending);
                    }
                    device.shell.tell(number, told);
                    if is_over {
                        self.gave.push(format!("{:?}", device.shell.found()));
                    }
                }
                continue;
            }
            let number = self.count + 1;
            let Some(order) = device.order(|_| Some(number)) else { return };
            let Work::Diagnostics(work) = order.work else { panic!("nothing else has any work") };
            self.start(number, work, order.permit, device.part);
        }
    }
}

impl Desktop {
    fn new() -> Self {
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        Self { device, world: World::new() }
    }

    /// Where a screen was opened by its name, and nothing was done there yet.
    fn at(name: &str) -> Self {
        let mut desktop = Self::new();
        assert_eq!(desktop.device.shell.open(name, None), Ok(()));
        // A program opened it, and until this is over Back is for that.
        desktop.wait(3000);
        desktop
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| self.world.run(device));
    }

    fn press(&mut self, keys: &[Key]) {
        for key in keys {
            self.device.press_for(*key, 50, &mut |device| self.world.run(device));
        }
    }

    fn did(&self) -> Vec<Did> {
        self.world.bench.did()
    }

    fn ask(&mut self, request: &Request<'_>) -> Result<(), ProblemCode> {
        let number = self.world.count + 1;
        let order = self.device.ask(number, request, None)?;
        let Work::Diagnostics(work) = order.work else { panic!("it is of this area") };
        self.world.start(number, work, order.permit, self.device.part);
        self.world.run(&mut self.device);
        Ok(())
    }

    /// The names of the rows that are there now.
    fn rows(&mut self) -> Vec<String> {
        self.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => {
                rows.rows.iter().filter_map(|row| row.text).map(|text| text.text.to_owned()).collect()
            }
            _ => Vec::new(),
        })
    }
}

const CARRIER: Wave = Wave::Subghz { kilohertz: 433_920, radio: Subghz::Inside(Path::Mhz433), says: Says::Carrier };

const fn channel(channel: u8) -> Wave {
    Wave::Bluetooth { channel, says: Bluetooth::Carrier { power: 0 } }
}

const fn packets(channel: u8) -> Wave {
    Wave::Bluetooth { channel, says: Bluetooth::Packets { power: 0, is_fast: false, pattern: Pattern::Prbs9 } }
}

/// What sends: where it is, the keys that begin it, what that does, and after how many seconds it ends.
fn senders() -> [(&'static str, &'static [Key], Did, u32); 5] {
    use Key::{Down, Ok};
    [
        ("diagnostics.nfc", &[Ok], Did::Field(Field::Nfc), 300),
        ("diagnostics.rfid", &[Ok], Did::Field(Field::Rfid { period: 511, pulse: 255 }), 300),
        ("diagnostics.subghz", &[Down, Ok], Did::Send(CARRIER), 60),
        ("diagnostics.bluetooth", &[Down, Ok], Did::Send(channel(19)), 60),
        ("diagnostics.usb.card", &[Ok], Did::Insert, 600),
    ]
}

#[test]
fn every_key_of_the_test_is_a_line_in_the_log() {
    let mut desktop = Desktop::at("diagnostics.keys");
    let written = |desktop: &Desktop| desktop.world.bench.0.log.take();
    desktop.press(&[Key::Up, Key::Ok]);
    assert_eq!(written(&desktop), ["keys: Up pressed", "keys: Ok down", "keys: Ok up"]);
    // The first Back is for the program that opened it, and the next one is a key as any other.
    desktop.press(&[Key::Back, Key::Left, Key::Back]);
    assert_eq!(written(&desktop), ["keys: Left pressed", "keys: Back pressed"]);
    // A program that follows them leaves the screen to the person at the end.
    let mut desktop = Desktop::new();
    assert_eq!(desktop.ask(&Request::KeysFollow(KeysFollow { longest_ms: 1000 })), Ok(()));
    desktop.wait(1500);
    assert!(desktop.world.gave.len() == 1);
    desktop.press(&[Key::Left]);
    desktop.wait(5000);
    assert_eq!((desktop.world.gave.len(), written(&desktop).len()), (1, 1));
}

#[test]
fn what_sends_waits_for_its_key_and_ends_by_itself() {
    for (name, keys, does, seconds) in senders() {
        let mut desktop = Desktop::at(name);
        desktop.wait(5000);
        assert_eq!(desktop.did(), [], "{name} does nothing on arrival");
        desktop.press(keys);
        assert_eq!(desktop.did(), [does], "{name}");
        // Locking it would end it as well, and so would a program.
        desktop.device.shell.settings.lock.after = oxiflipper_ui::settings::LockAfter::Never;
        desktop.wait((seconds - 2) * 1000);
        assert_eq!(desktop.did(), [], "{name} goes on");
        desktop.wait(3000);
        assert_eq!(desktop.did(), [Did::Rest], "{name} ends");
        desktop.wait(10_000);
        assert_eq!((desktop.did(), desktop.device.screen().as_str()), (vec![], name), "{name} stays that way");
    }
}

#[test]
fn back_stops_it_and_then_leaves() {
    let changes = [
        ("diagnostics.usb", &[Key::Down, Key::Ok][..]),
        ("diagnostics.light", &[Key::Down, Key::Ok]),
        ("diagnostics.sound", &[Key::Ok]),
    ];
    let sends = senders().map(|(name, keys, ..)| (name, keys));
    for (name, keys) in sends.into_iter().chain(changes) {
        let mut desktop = Desktop::at(name);
        desktop.press(keys);
        assert!(!desktop.did().is_empty(), "{name}");
        desktop.press(&[Key::Back]);
        assert_eq!((desktop.did(), desktop.device.screen().as_str()), (vec![Did::Rest], name));
        desktop.press(&[Key::Back]);
        assert_eq!((desktop.did(), desktop.device.screen().as_str()), (vec![], "home.read"), "{name}");
    }
}

/// It hops by itself, and the person started all of that with one key.
#[test]
fn a_carrier_that_hops_goes_to_the_next_channel_every_two_seconds() {
    let mut desktop = Desktop::at("diagnostics.bluetooth");
    // The row of the test, the next one of them, and back to where it is sent.
    desktop.press(&[Key::Down, Key::Down, Key::Down, Key::Right, Key::Up, Key::Up, Key::Ok]);
    desktop.wait(6000);
    assert_eq!(desktop.did(), [19, 20, 21, 22].map(|at| Did::Send(channel(at))));
}

/// Bluetooth only says it once the test is over, and the person ended that.
#[test]
fn how_many_packets_there_were_is_there_after_the_test() {
    let mut desktop = Desktop::at("diagnostics.bluetooth");
    // The row of the test, the one of packets, and back to where it listens.
    desktop.press(&[Key::Down, Key::Down, Key::Down, Key::Right, Key::Right, Key::Up, Key::Up, Key::Up, Key::Ok]);
    desktop.wait(1000);
    let shows = |desktop: &mut Desktop| {
        desktop.device.shell.look(0).lend(|screen| format!("{:?}", screen.content)).contains("12")
    };
    assert_eq!((desktop.did(), shows(&mut desktop)), (vec![Did::Listen(packets(19))], false));
    desktop.press(&[Key::Back]);
    assert_eq!((desktop.did(), shows(&mut desktop)), (vec![Did::Rest], true));
}

#[test]
fn what_the_radio_may_not_send_says_why() {
    let outside = [Key::Up, Key::Right, Key::Down, Key::Down, Key::Ok];
    let ways: [(_, &[Key], _, _, _); 3] = [
        (Refused::Region, &[Key::Down, Key::Ok], "region", "Only listening here", ProblemCode::Region),
        (Refused::NoRegion, &[Key::Down, Key::Ok], "region", "Your region is not set", ProblemCode::Region),
        (Refused::Failed, &outside, "radio", "No radio on the pins", ProblemCode::NotFound),
    ];
    for (why, keys, screen, words, code) in ways {
        let mut desktop = Desktop::at("diagnostics.subghz");
        desktop.world.bench.0.refuses.replace(Some(why));
        desktop.press(keys);
        assert_eq!(desktop.device.screen(), format!("diagnostics.subghz.{screen}"));
        assert_eq!(desktop.world.ended, [Ending::Failed(code)]);
        let said = desktop.device.shell.look(0).lend(|screen| format!("{:?}", screen.content));
        assert!(said.contains(words), "{said}");
        desktop.press(&[Key::Ok]);
        assert_eq!(desktop.device.screen(), "diagnostics.subghz");
    }
}

/// Whether it does not begin, or ends in the middle.
#[test]
fn a_part_that_does_not_do_it_says_who_has_it_or_what_it_measured() {
    let wrong = Refused::Wrong(Wrong { what: Text::of("VERSION"), measured: 0, expected: 0x14 });
    let ways = [
        (Refused::Busy(bench::Holder::of("Infrared")), "Infrared is using it", ProblemCode::Busy),
        (wrong, "VERSION is 00, not 14", ProblemCode::Failed),
        (Refused::Failed, "It does not answer", ProblemCode::Failed),
    ];
    let senders = senders().map(|(name, keys, ..)| (name, keys, true));
    let light = ("diagnostics.light", &[Key::Down, Key::Ok][..], false);
    let usb = ("diagnostics.usb", &[Key::Down, Key::Ok][..], true);
    for (name, keys, can_refuse) in senders.into_iter().chain([light, usb]) {
        for ((why, words, code), is_at_once) in ways.iter().flat_map(|way| [(way, true), (way, false)]) {
            if is_at_once && !can_refuse || !is_at_once && name == "diagnostics.usb.card" {
                continue;
            }
            let mut desktop = Desktop::at(name);
            let parts = &desktop.world.bench.0;
            let how = if is_at_once { &parts.refuses } else { &parts.breaks };
            how.replace(Some(why.clone()));
            desktop.press(keys);
            desktop.wait(500);
            assert_eq!(desktop.world.ended.last(), Some(&Ending::Failed(*code)), "{name}");
            assert_eq!(
                (desktop.did().last(), desktop.device.screen().as_str()),
                (Some(&Did::Rest), "diagnostics.problem")
            );
            let said = desktop.device.shell.look(0).lend(|screen| format!("{:?}", screen.content));
            assert!(said.contains(words), "{name}: {said}");
            desktop.press(&[Key::Back]);
            desktop.wait(500);
            assert_eq!(desktop.device.screen(), name, "and it is not done again");
        }
    }
}

/// The same parts do the same thing, it ends when it was asked to, and the answer is that of what was asked.
#[test]
fn a_program_does_what_the_keys_do() {
    let send = |radio, says| Request::RadioSend(RadioSend { radio, says, longest_ms: 1000, ..RadioSend::default() });
    let (radio, longest_ms) = (RadioUsed::Bluetooth, 1000);
    let listen = RadioListen { channel: 3, radio, longest_ms, counts_packets: true, ..RadioListen::default() };
    let sent = |kilohertz| JobFound::RadioSend(RadioSendResult { kilohertz, packets: 0 });
    let heard = RadioListenResult { kilohertz: 2_408_000, under_zero: 70, strongest_under_zero: 70, packets: 12 };
    let plug = Plug { role: Role::Keyboard, is_connected: true, starts: 0, takes_over: false };
    let usb = UsbSetResult { role: UsbRole::Keyboard, has_cable: true, is_connected: true, is_seen: true };
    let field = FieldSet { period: 127, longest_ms: 1000, ..FieldSet::default() };
    let ways = [
        (send(RadioUsed::Subghz, RadioSendSays::Carrier), Did::Send(CARRIER), sent(433_919)),
        (send(RadioUsed::Bluetooth, RadioSendSays::Carrier), Did::Send(channel(0)), sent(2_402_000)),
        (Request::RadioListen(listen), Did::Listen(packets(3)), JobFound::RadioListen(heard)),
        (
            Request::FieldSet(field),
            Did::Field(Field::Rfid { period: 127, pulse: 63 }),
            JobFound::FieldSet(FieldSetResult { hertz: 500_000, duty: 500 }),
        ),
        (
            Request::UsbSet(UsbSet { role: UsbRole::Keyboard, lasts_ms: 1000, ..UsbSet::default() }),
            Did::Plug(plug),
            JobFound::UsbSet(usb),
        ),
    ];
    for (request, does, found) in ways {
        let mut desktop = Desktop::new();
        assert_eq!(desktop.ask(&request), Ok(()));
        desktop.wait(500);
        assert_eq!(desktop.did(), [does], "{request:?}");
        while desktop.world.gave.is_empty() {
            desktop.wait(10);
        }
        assert_eq!(desktop.did(), [Did::Rest], "{request:?}");
        assert_eq!(desktop.world.gave, [format!("{found:?}")]);
    }
}

/// Also on the screens that say nothing with the light while a person uses them.
#[test]
fn one_back_stops_what_a_program_began() {
    let requests = [
        Request::LightSet(LightSet { red: 9, lasts_ms: 60_000, ..LightSet::default() }),
        Request::DisplayTest(DisplayTest { contrast: 20, lasts_ms: 60_000, ..DisplayTest::default() }),
        Request::SoundPlay(SoundPlay { hertz: 440, lasts_ms: 60_000, ..SoundPlay::default() }),
        Request::FieldSet(FieldSet::default()),
    ];
    for request in requests {
        let mut desktop = Desktop::new();
        assert_eq!(desktop.ask(&request), Ok(()));
        desktop.wait(3000);
        assert_eq!(desktop.did().len(), 1, "{request:?}");
        desktop.press(&[Key::Back]);
        assert_eq!((desktop.did(), desktop.world.going), (vec![Did::Rest], None), "{request:?}");
        assert_eq!(desktop.ask(&request), Err(ProblemCode::StoppedByPerson));
    }
}

#[test]
fn a_program_cannot_ask_for_more_than_there_is() {
    let refused = [
        Request::RadioSend(RadioSend { longest_ms: 60_001, ..RadioSend::default() }),
        // Between two of its bands.
        Request::RadioSend(RadioSend { kilohertz: 500_000, ..RadioSend::default() }),
        Request::FieldSet(FieldSet { period: 100, pulse: 101, ..FieldSet::default() }),
        Request::DisplayTest(DisplayTest { ratio: 42, ..DisplayTest::default() }),
    ];
    for request in refused {
        assert_eq!(Desktop::new().ask(&request), Err(ProblemCode::Invalid), "{request:?}");
    }
}

#[test]
fn a_program_learns_where_the_mistake_in_its_tune_is() {
    let mut desktop = Desktop::new();
    assert_eq!(desktop.ask(&Request::SoundPlay(SoundPlay { tune: "A:d=4:c,x", ..SoundPlay::default() })), Ok(()));
    desktop.wait(100);
    let found = JobFound::SoundPlay(SoundPlayResult { lasts_ms: 0, wrong_at: 9, wrong: "x" });
    assert_eq!((desktop.did(), &desktop.world.gave), (vec![Did::Rest], &vec![format!("{found:?}")]));
    assert_eq!(desktop.device.screen(), "diagnostics.sound.tune");
    assert_eq!(desktop.world.bench.0.log.take(), ["sound: a mistake at letter 9: x"]);
    // The next one is not kept from playing by it.
    assert_eq!(desktop.ask(&Request::SoundPlay(SoundPlay { hertz: 440, ..SoundPlay::default() })), Ok(()));
}

/// The way back from a display that nobody can read is the same as with the keys.
#[test]
fn a_program_sets_the_voltages_of_the_display_for_the_time_of_the_test() {
    let mut desktop = Desktop::new();
    let asked =
        DisplayTest { contrast: 20, ratio: 40, bias: DisplayTestBias::Seventh, lasts_ms: 1000, ..Default::default() };
    assert_eq!(desktop.ask(&Request::DisplayTest(asked)), Ok(()));
    desktop.wait(500);
    let panel = Panel { contrast: 20, ratio: 2, is_bias_seventh: true };
    assert_eq!(desktop.did(), [Did::Panel(panel)]);
    desktop.wait(1000);
    assert_eq!(desktop.did(), [Did::Rest]);
}

/// Fifty of 600 us, and between them pauses as long as they are.
#[test]
fn the_bursts_on_the_pin_are_what_the_screen_says() {
    let mut desktop = Desktop::new();
    assert_eq!(desktop.ask(&Request::InfraredTest), Ok(()));
    desktop.wait(200);
    let plays = desktop.world.bench.0.device.emitter.plays();
    let [play] = &plays[..] else { panic!("it is sent once") };
    let expected: Vec<_> =
        (0..99).map(|at| Pulse::new(if at % 2 == 0 { Level::High } else { Level::Low }, 600)).collect();
    assert_eq!((play.carrier.frequency, &play.pulses), (38_000, &expected));
    // The clock of this test goes in milliseconds.
    let took = InfraredTestResult { expected_us: 59_400, measured_us: 60_000 };
    assert_eq!(desktop.device.shell.found(), JobFound::InfraredTest(took));
}

fn play(world: &mut World, path: &str) -> Vec<Told<diagnostics::Found>> {
    let tune = Melody::File(Line::of(path));
    world.start(world.count + 1, diagnostics::Work { what: What::Play { tune, volume: 50 }, longest: None }, None, 0);
    let mut told = Vec::new();
    while world.going.is_some() {
        match world.news() {
            Some(news) => told.push(news),
            None => world.tasks.run_for(&world.bench.0.device.clock, 10),
        }
    }
    told
}

#[test]
fn a_tune_is_played_whole_or_not_at_all() {
    let mut world = World::with(&[
        ("music/Right.rtttl", "Test:d=4,o=5,b=60:a,8p,a6.,\n16c#"),
        ("music/Wrong.rtttl", "Test:d=4,o=5,b=60:a,8x5,b"),
    ]);
    let clock = world.bench.0.device.clock.clone();
    let began = clock.time();
    play(&mut world, "/ext/music/Right.rtttl");
    // A quarter is a second at 60 beats a minute, and the A over the middle C, in the octave 4, is 440 Hz.
    assert_eq!(clock.time() - began, 1000 + 500 + 1500 + 250);
    let tones = [Some((880, 50)), None, Some((1760, 50)), Some((554, 50))];
    assert_eq!(world.bench.did(), tones.map(Did::Tone).into_iter().chain([Did::Rest]).collect::<Vec<_>>());

    let told = play(&mut world, "/ext/music/Wrong.rtttl");
    let mistake = told.iter().find_map(|told| match told {
        Told::Found(diagnostics::Found::Mistake(mistake)) => Some((mistake.at, mistake.letters.as_str())),
        _ => None,
    });
    assert_eq!((mistake, world.bench.did()), (Some((21, "8x5")), vec![Did::Rest]));
}

/// The commands of the test app of Momentum, with what it answers to each and to what is wrong in them.
#[test]
fn the_smart_card_answers_as_the_one_of_momentum() {
    let whole: Vec<u8> = [1, 4, 0, 0, 255].into_iter().chain(0..255).chain([0]).collect();
    let back: Vec<u8> = (0..255).chain([0x90, 0]).collect();
    let answers: [(&[u8], &[u8]); 15] = [
        // It only says that it went well.
        (&[1, 1, 0, 0], &[0x90, 0]),
        (&[1, 1, 0, 0, 1, 7], &[0x67, 0]),
        // It gives two bytes.
        (&[1, 2, 0, 0, 2], &[0x62, 0x63, 0x90, 0]),
        (&[1, 2, 0, 0, 0], &[0x62, 0x63, 0x90, 0]),
        (&[1, 2, 0, 0, 1], &[0x6C, 0]),
        (&[1, 2, 0, 1, 2], &[0x6A, 0]),
        // It takes two bytes.
        (&[1, 3, 0, 0, 2, 5, 6], &[0x90, 0]),
        (&[1, 3, 0, 0, 1, 5], &[0x67, 0]),
        // It gives back what it got.
        (&[1, 4, 0, 0, 3, 7, 8, 9, 3], &[7, 8, 9, 0x90, 0]),
        (&whole, &back),
        (&[1, 4, 0, 0, 3, 7, 8, 9, 2], &[0x6C, 0]),
        (&[1, 4, 0, 0, 3, 7, 8], &[0x67, 0]),
        (&[1, 7, 0, 0], &[0x6D, 0]),
        (&[0, 1, 0, 0], &[0x6E, 0]),
        (&[1, 1], &[0x67, 0]),
    ];
    for (command, expected) in answers {
        let mut answer = [0; card::ANSWER];
        let length = card::answer(command, command.len(), &mut answer);
        assert_eq!(&answer[..length], expected, "{command:02X?}");
    }
}

/// Also when it was opened by its name, such as from a favorite, and not from the screen that knows who is there.
#[test]
fn the_card_takes_the_cable_from_a_program_only_after_a_yes() {
    let mut desktop = Desktop::at("diagnostics.usb.card");
    desktop.world.bench.0.user.replace(Some(bench::Holder::of("Flipper Lab")));
    desktop.press(&[Key::Ok]);
    assert_eq!((desktop.did(), desktop.device.screen().as_str()), (vec![], "diagnostics.usb.card.taken"));
    // The program keeps it.
    desktop.press(&[Key::Ok]);
    assert_eq!((desktop.did(), desktop.device.screen().as_str()), (vec![], "diagnostics.usb.card"));
    desktop.press(&[Key::Ok, Key::Down, Key::Ok]);
    assert_eq!((desktop.did(), desktop.device.screen().as_str()), (vec![Did::Insert], "diagnostics.usb.card"));
}

#[test]
fn what_a_computer_asks_of_the_card_is_on_the_screen_and_for_a_program() {
    let mut desktop = Desktop::new();
    assert_eq!(desktop.ask(&Request::CardFollow(CardFollow::default())), Ok(()));
    desktop.wait(100);
    desktop.world.bench.command(&[1, 2, 0, 0, 2]);
    desktop.wait(100);
    // One that is longer than there is room for gets an answer too.
    desktop.world.bench.command(&[1; 300]);
    desktop.wait(100);
    assert_eq!(desktop.did(), [Did::Insert, Did::Answer(vec![0x62, 0x63, 0x90, 0]), Did::Answer(vec![0x6F, 0])]);
    assert_eq!(desktop.rows(), ["01 02", "01 01"]);
    let JobFound::CardFollow(found) = desktop.device.shell.found() else { panic!("it is what was asked for") };
    assert_eq!(found.count, 2);
    assert_eq!(found.exchanges, format!("0102000002 62639000\n{}.. 6F00\n", "01".repeat(24)));
}

/// The same button of a remote that no protocol knows gives the same name, and its timings are still there later.
#[test]
fn a_signal_of_no_known_remote_can_be_recognized() {
    let mut desktop = Desktop::at("diagnostics.infrared");
    let ear = desktop.world.bench.0.device.ear.clone();
    let give = |lengths: &[u32]| {
        let levels = [Level::High, Level::Low].into_iter().cycle();
        ear.give(lengths.iter().zip(levels).map(|(length, level)| Pulse::new(level, *length)));
        ear.give_silence();
    };
    for lengths in [[3000, 900, 480, 1520, 510, 490, 505], [3050, 880, 500, 1490, 490, 515, 480]] {
        give(&lengths);
        desktop.wait(100);
    }
    give(&[3000, 900, 480, 490, 510, 1500, 505]);
    desktop.wait(100);
    let rows = desktop.rows();
    assert_eq!((rows.len(), rows[0] == rows[1], rows[1] == rows[2]), (3, true, false), "{rows:?}");
    desktop.press(&[Key::Up, Key::Up, Key::Ok]);
    desktop.wait(100);
    let read = desktop.device.shell.look(0).lend(|screen| format!("{:?}", screen.content));
    assert!(read.contains("3000 900 480 1520 510 490 505"), "{read}");

    // All of it is in the log, whether it is known or not.
    let log = desktop.world.bench.0.log.take();
    let first = [log[0].starts_with("infrared: 7 timings "), log[1] == "3000 900 480 1520 510 490 505 "];
    assert_eq!((first, log.len()), ([true; 2], 6), "{log:?}");
    let mut desktop = Desktop::at("diagnostics.infrared");
    let message = Message::new(Protocol::Nec, 4, 8).expect("it fits");
    desktop.world.bench.0.device.ear.give(Encoder::new(&message, false).take(68));
    desktop.world.bench.0.device.ear.give_silence();
    desktop.wait(100);
    assert_eq!(desktop.world.bench.0.log.take(), ["infrared: NEC 04 08"]);
}
