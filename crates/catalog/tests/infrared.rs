// SPDX-License-Identifier: GPL-3.0-only

//! An area from the first key to the pulses that leave, with keys and with a program. The files, the ears and the light
//! are pretend ones, and all else is what runs on the device.

use oxiflipper_area_infrared::{self as infrared, How, Opening, What};
use oxiflipper_catalog::{Found, System, Work};
use oxiflipper_design::{HOLD, Key, Turn};
use oxiflipper_files::{Place, parts};
use oxiflipper_infrared::{Decoder, Message, Protocol, SILENCE, Signal, SignalReader, name};
use oxiflipper_protocol::oxi::{JobFound, ProblemCode, Request, ScreenContent, SignalSend, SignalSendResult};
use oxiflipper_signal::{Decoder as _, Level, Pulse, Repeat};
use oxiflipper_ui::{By, Ending, Language, Order, Permit, Told};

mod device;

use device::Device;

const TV: &str = "/ext/infrared/TV.ir";
/// Written as Momentum does it: a pad has a place for the first five of its keys.
const FILE: &str = "Filetype: IR signals file
Version: 1
#
name: Power
type: parsed
protocol: NEC
address: 04 00 00 00
command: 08 00 00 00
#
name: Vol_up
type: parsed
protocol: NEC
address: 04 00 00 00
command: 02 00 00 00
#
name: Vol_dn
type: parsed
protocol: NEC
address: 04 00 00 00
command: 03 00 00 00
#
name: Mute
type: parsed
protocol: NEC
address: 04 00 00 00
command: 09 00 00 00
#
name: Ok
type: parsed
protocol: SIRC
address: 01 00 00 00
command: 65 00 00 00
#
name: Netflix
type: raw
frequency: 38000
duty_cycle: 0.330000
data: 500 600 500 700 500
";

/// What went out, and who let it.
#[derive(PartialEq, Eq, Debug)]
struct Sent {
    pulses: Vec<Pulse>,
    by: By,
}

/// Whoever runs the work: it asks after every key and every tick, and has one work at a time.
struct Port {
    device: Device,
    world: World,
}

/// All that is not the device: the card, the air, and the work that goes on.
#[derive(Default)]
struct World {
    going: Option<Order<Work>>,
    /// What the ears are about to hear.
    air: Vec<Pulse>,
    sent: Vec<Sent>,
}

/// To send takes the permit, so that nothing does it without one.
fn play(signal: &Signal<'_>, is_wanted: impl FnMut() -> bool, least: u32, permit: &Permit) -> Sent {
    let least = least.max(signal.least_sends());
    Sent { pulses: Repeat::new(signal.play(false), least, is_wanted).collect(), by: permit.by() }
}

/// The signal that a file has at this place, or under this name.
fn find(what: &What, with: &mut dyn FnMut(&Signal<'_>)) -> Result<(), ProblemCode> {
    let path = match what {
        What::Learned(message) => {
            with(&Signal::Known(*message));
            return Ok(());
        }
        What::Saved { path, .. } | What::Named { path, .. } => path,
    };
    let is_it = |other: &str, at: Place| match what {
        What::Saved { place, .. } => at == *place,
        What::Named { name, .. } => other == name.as_str(),
        What::Learned(_) => false,
    };
    if path.as_str() != TV {
        return Err(ProblemCode::NotFound);
    }
    let mut lengths = [0; 1024];
    let mut reader = SignalReader::new(&mut lengths);
    let (mut is_here, mut is_found) = (false, false);
    parts(FILE.as_bytes(), |part| {
        if let Some(signal) = reader.read(&part)?
            && is_here
        {
            with(&signal);
            is_found = true;
        }
        if let Some(name) = name(&part) {
            is_here = is_it(name, part.place);
        }
        Ok::<_, oxiflipper_files::Error>(())
    })
    .map_err(|_| ProblemCode::Invalid)?;
    is_found.then_some(()).ok_or(ProblemCode::NotFound)
}

impl World {
    /// Does all that there is to do now.
    fn run(&mut self, device: &mut Device) {
        loop {
            if let Some(order) = device.shell.order() {
                self.going = Some(order);
            }
            let Some(order) = self.going.take() else { return };
            let Work::Infrared(work) = &order.work else { panic!("nothing else has any work") };
            let mut tell = |told: Told<infrared::Found>| {
                device.shell.tell(&order.work, told.of(|found| Some(Found::Infrared(found))).expect("it is one"))
            };
            match work {
                infrared::Work::Open { path } if path.as_str() == TV => {
                    let mut opening = Opening::default();
                    for mut piece in FILE.as_bytes().chunks(50) {
                        while let Some(found) = opening.read(&mut piece).expect("it is a remote") {
                            tell(Told::Found(found));
                        }
                    }
                    opening.finish().expect("it says what it is");
                    tell(Told::Over(Ending::Done));
                }
                infrared::Work::Open { .. } => {
                    tell(Told::Over(Ending::Failed(ProblemCode::NotFound)));
                }
                infrared::Work::Learn => {
                    let mut decoder = Decoder::default();
                    for pulse in self.air.drain(..) {
                        let ended = if pulse.length() > SILENCE { decoder.silence() } else { None };
                        for found in ended.into_iter().chain(decoder.feed(pulse)).filter(|found| !found.is_repeat) {
                            tell(Told::Found(infrared::Found::Heard(found.message)));
                        }
                    }
                    if let Some(found) = decoder.silence().filter(|found| !found.is_repeat) {
                        tell(Told::Found(infrared::Found::Heard(found.message)));
                    }
                    if device.shell.wants(&order.work) {
                        self.going = Some(order);
                    }
                    return;
                }
                infrared::Work::Send { what, how } => {
                    let permit = order.permit.as_ref().expect("nothing is sent without it");
                    let (least, mut more) = match how {
                        // A code takes about a tenth of a second.
                        How::Held => (1, true),
                        How::Times(times) => (*times, false),
                    };
                    let mut sent = None;
                    let shell = &device.shell;
                    let found = find(what, &mut |signal| {
                        // While the key is down it goes on, and here for one code more.
                        let is_wanted = || core::mem::take(&mut more) && shell.wants(&order.work);
                        sent = Some(play(signal, is_wanted, least, permit));
                    });
                    self.sent.extend(sent);
                    let mut tell = |told: Told<infrared::Found>| {
                        let told = told.of(|found| Some(Found::Infrared(found))).expect("it is one");
                        device.shell.tell(&order.work, told)
                    };
                    match found {
                        Ok(()) => {
                            tell(Told::Progress { done: least, total: least });
                            tell(Told::Over(Ending::Done));
                        }
                        Err(code) => {
                            tell(Told::Over(Ending::Failed(code)));
                        }
                    }
                }
            }
        }
    }
}

impl Port {
    fn new() -> Self {
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        Self { device, world: World::default() }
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

    fn hear(&mut self, case: &str) {
        let recorded = oxiflipper_golden::open("infrared/decode");
        let case = recorded.cases().iter().find(|other| other.name() == case).expect("it is recorded");
        self.world.air.extend(
            case.pulses("pulses")
                .into_iter()
                .map(|signed| Pulse::new(if signed > 0 { Level::High } else { Level::Low }, signed.unsigned_abs())),
        );
        self.wait(50);
    }

    fn messages(&self) -> Vec<Message> {
        let mut decoder = Decoder::default();
        let mut found = Vec::new();
        for pulse in self.world.sent.iter().flat_map(|sent| &sent.pulses) {
            if pulse.length() > SILENCE {
                found.extend(decoder.silence());
            }
            found.extend(decoder.feed(*pulse));
        }
        found.extend(decoder.silence());
        found.iter().filter(|found| !found.is_repeat).map(|found| found.message).collect()
    }
}

fn nec(command: u32) -> Message {
    Message::new(Protocol::Nec, 4, command).expect("it fits")
}

/// Panasonic, as Momentum's own test has it.
fn panasonic(command: u32) -> Message {
    Message::new(Protocol::Kaseikyo, 0x325441, command).expect("it fits")
}

/// The remote as the person finds it, a while after it opened.
fn open(port: &mut Port) {
    port.device.shell.open("", Some(TV)).expect("this opens such files");
    port.run();
    port.wait(3000);
    assert_eq!(port.device.screen(), "infrared.remote");
    assert!(port.world.sent.is_empty(), "to open it sends nothing");
}

#[test]
fn the_keys_of_the_device_are_those_of_a_saved_remote() {
    let mut port = Port::new();
    open(&mut port);
    // Volume, then the other layer with power and mute, then all of them.
    port.press(&[Key::Up, Key::Down, Key::Ok, Key::Up, Key::Left]);
    assert_eq!(port.messages(), [2, 3, 8, 9].map(nec));
    port.press(&[Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.remote.keys");
    port.world.sent.clear();
    // What no protocol knows goes out as it was recorded.
    port.press(&[Key::Up, Key::Ok]);
    let lengths: Vec<_> = port.world.sent[0].pulses.iter().map(|pulse| pulse.length()).collect();
    assert_eq!(lengths[1..6], [500, 600, 500, 700, 500]);
    assert!(port.world.sent.iter().all(|sent| sent.by == By::Person));
    port.press(&[Key::Back, Key::Back]);
    assert_eq!(port.device.screen(), "home.dolphin");
}

#[test]
fn a_program_uses_the_same_remote() {
    let mut port = Port::new();
    open(&mut port);
    let look = port.device.shell.look(0);
    let quieter = look.lend(|screen| {
        assert_eq!(screen.title.map(|title| (title.text, title.is_from_outside)), Some(("TV", true)));
        let ScreenContent::Rows(rows) = screen.content else { panic!("a pad has rows") };
        rows.rows.iter().find(|row| row.text.is_some_and(|text| text.text == "Volume −")).map(|row| row.node)
    });
    assert_eq!(port.device.shell.choose(look.revision(), quieter.expect("it is a key")), Ok(()));
    port.run();
    assert_eq!((port.messages(), port.world.sent[0].by), (vec![nec(3)], By::Agent));
    port.world.sent.clear();

    // The same without a screen in between, and the display says what goes on.
    let send = |path, button| Request::SignalSend(SignalSend { path, button, times: 2 });
    port.wait(500);
    assert_eq!(port.device.shell.ask(&send(TV, "Vol_up")), Ok(()));
    assert_eq!(port.device.screen(), "infrared.sending");
    port.run();
    assert_eq!(port.device.shell.found(), JobFound::SignalSend(SignalSendResult { sent: 2 }));
    assert_eq!(
        (port.world.sent.len(), port.world.sent[0].by, port.device.screen().as_str()),
        (1, By::Agent, "infrared.sent")
    );
    port.wait(2000);
    assert_eq!(port.device.screen(), "infrared.remote", "it is where the person was");

    assert_eq!(port.device.shell.ask(&send(TV, "Nobody")), Ok(()));
    port.run();
    assert_eq!(port.device.screen(), "infrared.problem");
    assert_eq!(port.device.shell.ask(&send("/ext/subghz/Gate.sub", "")), Err(ProblemCode::Invalid));
}

#[test]
fn a_remote_is_learned_key_by_key() {
    let mut port = Port::new();
    // The menu, the remotes, and a TV.
    port.press(&[Key::Ok, Key::Ok, Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.learn");
    for (at, case) in ["decoder_input1", "decoder_input2", "decoder_input3"].into_iter().enumerate() {
        port.hear(&format!("test_kaseikyo {case}"));
        // The next one that is missing waits, and nobody pressed anything.
        let selected = port.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows.iter().position(|row| row.is_selected),
            _ => None,
        });
        assert_eq!(selected, Some(at + 1));
    }
    // The button that is still down says nothing new.
    port.hear("test_kaseikyo decoder_input3");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared.learned");
    assert!(port.world.sent.is_empty(), "nothing goes out while it listens");
    // It is a remote already: power, and the volume.
    port.press(&[Key::Ok, Key::Up, Key::Down]);
    assert_eq!(port.device.screen(), "infrared.remote");
    assert_eq!(port.messages(), [0x1C, 0x170].map(panasonic));
}

#[test]
fn a_learned_key_is_tried_before_it_is_kept() {
    let mut port = Port::new();
    port.press(&[Key::Ok, Key::Ok, Key::Ok]);
    port.hear("test_kaseikyo decoder_input1");
    port.press(&[Key::Up]);
    port.press_for(Key::Ok, HOLD);
    let messages = port.messages();
    assert!(!messages.is_empty() && messages.iter().all(|message| *message == panasonic(0x1B)));
    // Then it listens again.
    port.press(&[Key::Down]);
    port.hear("test_kaseikyo decoder_input2");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared.learned");
}

#[test]
fn a_program_learns_too() {
    let mut port = Port::new();
    assert_eq!(port.device.shell.open("infrared.learn", None), Ok(()));
    port.run();
    port.hear("test_kaseikyo decoder_input1");
    port.device.shell.look(0).lend(|screen| {
        let ScreenContent::Rows(rows) = screen.content else { panic!("it is a list") };
        assert_eq!(rows.rows[0].value, "chosen");
        assert!(rows.rows[0].ok.is_some_and(|ok| ok.sends));
    });
    assert!(port.world.sent.is_empty());
}
