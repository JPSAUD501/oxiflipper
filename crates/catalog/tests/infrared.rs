// SPDX-License-Identifier: GPL-3.0-only

//! An area from the first key to the pulses that leave, with keys and with a program. The files, the ears and the light
//! are pretend ones, and all else is what runs on the device.

use oxiflipper_area_files as files;
use oxiflipper_area_home as home;
use oxiflipper_area_infrared::{self as infrared, How, Opening, What};
use oxiflipper_catalog::{Found, Work};
use oxiflipper_design::{HOLD, Key, Line, Text, Turn};
use oxiflipper_files::{Place, parts};
use oxiflipper_infrared::{Decoder, Message, Protocol, Raw, SILENCE, Signal, SignalReader, name};
use oxiflipper_protocol::oxi::{
    JobFound, ProblemCode, Request, ScreenContent, ScreenSays, SignalSend, SignalSendResult,
};
use oxiflipper_signal::{Decoder as _, Level, Pulse, Repeat};
use oxiflipper_ui::{App as _, By, Ending, Language, OPEN, Order, Permit, SdCard, Target, Ticket, Told, Work as _};

mod device;

use device::{Device, Held, System};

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
struct World {
    going: Option<Going>,
    /// How many there were.
    jobs: u32,
    has_card: bool,
    /// What the next work ends with, before it does anything.
    ends_with: Option<Ending>,
    /// The card gives this many things to the next work, and then it goes on with no end.
    hangs_after: Option<usize>,
    /// What is sent has no end.
    is_slow: bool,
    /// What the ears are about to hear.
    air: Vec<Pulse>,
    /// The silence after that did not come yet.
    is_cut: bool,
    sent: Vec<Sent>,
}

/// A work, and what it has for itself.
struct Going {
    order: Order<Work>,
    hearing: infrared::Hearing,
}

impl Going {
    fn new(order: Order<Work>) -> Self {
        Self { order, hearing: infrared::Hearing::default() }
    }
}

/// To send takes the permit, so that nothing does it without one.
fn play(signal: &Signal<'_>, is_wanted: impl FnMut() -> bool, least: u32, permit: &Permit) -> Sent {
    let least = least.max(signal.least_sends());
    Sent { pulses: Repeat::new(signal.play(false), least, is_wanted).collect(), by: permit.by() }
}

/// The signal that is held, or that a file has at this place or under this name.
fn find(
    what: &What,
    held: &infrared::Held,
    has_card: bool,
    with: &mut dyn FnMut(&Signal<'_>),
) -> Result<(), ProblemCode> {
    let path = match what {
        What::Learned(heard) => return held.signal(*heard).map(|signal| with(&signal)).ok_or(ProblemCode::NotFound),
        What::Saved { path, .. } | What::Named { path, .. } => path,
    };
    let is_it = |other: &str, at: Place| match what {
        What::Saved { place, .. } => at == *place,
        What::Named { name, .. } => other == name.as_str(),
        What::Learned(_) => false,
    };
    has_card.then_some(()).ok_or(ProblemCode::NoCard)?;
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
    fn new() -> Self {
        Self {
            going: None,
            jobs: 0,
            has_card: true,
            ends_with: None,
            hangs_after: None,
            is_slow: false,
            air: Vec::new(),
            is_cut: false,
            sent: Vec::new(),
        }
    }

    /// Does all that there is to do now.
    fn run(&mut self, device: &mut Device) {
        loop {
            if let Some(going) = self.going.take_if(|going| !device.shell.wants(going.order.number)) {
                device.shell.tell(going.order.number, Told::Over(Ending::Stopped));
            }
            let (mut going, is_new) = match self.going.take() {
                Some(going) => (going, false),
                None => {
                    let begin = |_: &Ticket| {
                        self.jobs += 1;
                        Some(self.jobs)
                    };
                    let Some(order) = device.next(begin) else { return };
                    (Going::new(order), true)
                }
            };
            let ending = match self.ends_with.take() {
                Some(ending) => Some(ending),
                None => self.work(&mut going, is_new, device),
            };
            match ending {
                Some(ending) => _ = device.shell.tell(going.order.number, Told::Over(ending)),
                None => return self.going = Some(going),
            }
        }
    }

    /// Goes on with it, and says how it ended if it did.
    fn work(&mut self, going: &mut Going, is_new: bool, device: &mut Device) -> Option<Ending> {
        let Going { order, hearing } = going;
        // How much of what is on the card comes, and whether it comes to its end.
        let hangs_after = if is_new { self.hangs_after.take() } else { Some(0) };
        let (most, is_whole) = (hangs_after.unwrap_or(usize::MAX), hangs_after.is_none());
        let ended = |result: Result<(), ProblemCode>| Some(result.map_or_else(Ending::Failed, |()| Ending::Done));
        let shell = &mut device.shell;
        let work = match &order.work {
            Work::Infrared(work) => work,
            // Where a person who uses remotes begins.
            Work::Home(_) => {
                let target = Target::Place(Text::of("infrared"));
                for found in [home::Found::Row { index: 0, target, is_there: true }, home::Found::Count(1)] {
                    shell.tell(order.number, Told::Found(Found::Home(found)));
                }
                return ended(Ok(()));
            }
            Work::Files(files::Work::List { folder, show, .. }) => {
                let there: &[_] = match folder.as_str() {
                    _ if !self.has_card => return ended(Err(ProblemCode::NoCard)),
                    "/ext/infrared" => &[("TV.ir", false), ("notes.txt", false), ("attic", true), (".draft.ir", false)],
                    "/ext/infrared/attic" => &[],
                    _ => return ended(Err(ProblemCode::NotFound)),
                };
                let is_shown =
                    |(name, is_folder): &&(&str, bool)| *is_folder || (show.files.have(name) && !name.starts_with('.'));
                let mut rows: Vec<_> = there.iter().filter(is_shown).collect();
                rows.sort_by_key(|(_, is_folder)| !is_folder);
                let window = files::Found::Window { first: 0, total: rows.len(), at: 0 };
                shell.tell(order.number, Told::Found(Found::Files(window)));
                for (name, is_folder) in rows.into_iter().take(most) {
                    let found = files::Found::Row { name: Line::of(name), is_folder: *is_folder, id: 0 };
                    shell.tell(order.number, Told::Found(Found::Files(found)));
                }
                return is_whole.then_some(Ending::Done);
            }
            _ => panic!("nothing else has any work"),
        };
        let mut lent = shell.lend(order.place).expect("nobody else has it");
        let Held::Infrared(held) = &mut lent else { panic!("it is of another area") };
        let mut tell = |found| shell.tell(order.number, Told::Found(Found::Infrared(found)));
        let ending = match work {
            infrared::Work::Open { .. } if !self.has_card => ended(Err(ProblemCode::NoCard)),
            infrared::Work::Open { path } if path.as_str() == TV => {
                let (mut opening, mut keys) = (Opening::default(), Vec::new());
                for mut piece in FILE.as_bytes().chunks(50) {
                    while let Some(found) = opening.read(&mut piece).expect("it is a remote") {
                        keys.push(found);
                    }
                }
                opening.finish().expect("it says what it is");
                keys.into_iter().take(most).for_each(|found| _ = tell(found));
                is_whole.then_some(Ending::Done)
            }
            infrared::Work::Open { .. } => ended(Err(ProblemCode::NotFound)),
            infrared::Work::Learn => {
                if !self.air.is_empty() {
                    let heard: Vec<_> = self.air.drain(..).filter_map(|pulse| hearing.hear(pulse, held)).collect();
                    let last = if self.is_cut { None } else { hearing.silence(held) };
                    heard.into_iter().chain(last).for_each(|found| _ = tell(found));
                }
                None
            }
            infrared::Work::Send { .. } if self.is_slow => None,
            // While the key is down it goes on, and one code is enough here.
            infrared::Work::Send { how: How::Held, .. } if !is_new => None,
            infrared::Work::Send { what, how } => {
                let permit = order.permit.as_ref().expect("nothing is sent without it");
                let least = if let How::Times(times) = how { *times } else { 1 };
                let mut sent = None;
                let found = find(what, held, self.has_card, &mut |signal| {
                    sent = Some(play(signal, || false, least, permit));
                });
                self.sent.extend(sent);
                match (found, how) {
                    (Ok(()), How::Held) => None,
                    (Ok(()), How::Times(_)) => {
                        shell.tell(order.number, Told::Progress { done: least, total: least });
                        ended(Ok(()))
                    }
                    (Err(code), _) => ended(Err(code)),
                }
            }
        };
        shell.give_back(order.place, lent);
        ending
    }
}

impl Port {
    fn new() -> Self {
        let device = Device::new(System::default(), Turn::Landscape, Language::English);
        let mut port = Self { device, world: World::new() };
        port.wait(500);
        port
    }

    /// Where a person has learned two keys of a TV, and still listens.
    fn learning() -> Self {
        let mut port = Self::new();
        // The favorite, and a TV.
        port.press(&[Key::Ok, Key::Ok]);
        port.hear("test_kaseikyo decoder_input1");
        port.hear("test_kaseikyo decoder_input2");
        assert_eq!((port.device.screen().as_str(), port.rows_chosen()), ("infrared.learn", 2));
        port
    }

    /// How many rows of the screen say that they are done.
    fn rows_chosen(&mut self) -> usize {
        self.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows.iter().filter(|row| row.value == "chosen").count(),
            _ => 0,
        })
    }

    /// All that a program reads there.
    fn read(&mut self) -> String {
        self.device.shell.look(0).lend(|screen| format!("{} {:?} {:?}", screen.name, screen.title, screen.content))
    }

    /// The link takes what a program asks for.
    fn ask(&mut self, path: &str, button: &str) -> Result<u32, ProblemCode> {
        let number = self.world.jobs + 1;
        let order = self.device.ask(number, &Request::SignalSend(SignalSend { path, button, times: 2 }), None)?;
        assert_eq!(order.number, number);
        (self.world.jobs, self.world.going) = (number, Some(Going::new(order)));
        Ok(number)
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
        self.hear_pulses(
            case.pulses("pulses")
                .into_iter()
                .map(|signed| Pulse::new(if signed > 0 { Level::High } else { Level::Low }, signed.unsigned_abs())),
        );
    }

    /// Of a remote that no protocol knows.
    fn hear_lengths(&mut self, lengths: &[u32]) {
        let levels = [Level::High, Level::Low].into_iter().cycle();
        self.hear_pulses(lengths.iter().zip(levels).map(|(length, level)| Pulse::new(level, *length)));
    }

    fn hear_pulses(&mut self, pulses: impl Iterator<Item = Pulse>) {
        self.world.air.extend(pulses);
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
    assert_eq!(port.device.screen(), "home.favorites");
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
    port.wait(500);
    assert!(port.ask(TV, "Vol_up").is_ok());
    assert_eq!(port.device.screen(), "infrared.sending");
    port.run();
    assert_eq!(port.device.shell.found(), JobFound::SignalSend(SignalSendResult { sent: 2 }));
    assert_eq!(
        (port.world.sent.len(), port.world.sent[0].by, port.device.screen().as_str()),
        (1, By::Agent, "infrared.sent")
    );
    port.wait(2000);
    assert_eq!(port.device.screen(), "infrared.remote", "it is where the person was");

    assert!(port.ask(TV, "Nobody").is_ok());
    port.run();
    assert_eq!(port.device.screen(), "infrared.problem");
    assert_eq!(port.ask("/ext/nfc/Card.nfc", ""), Err(ProblemCode::Invalid));
}

#[test]
fn a_remote_is_learned_key_by_key() {
    let mut port = Port::new();
    // The favorite, and a TV.
    port.press(&[Key::Ok, Key::Ok]);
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
    port.press(&[Key::Ok, Key::Ok]);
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

/// Whatever a program does, the person finds what they had where they left it.
#[test]
fn what_a_program_asks_for_comes_over_the_screen_of_the_person_and_goes() {
    for (is_deep, path, asks) in [false, true]
        .into_iter()
        .flat_map(|deep| [(deep, TV, 1), (deep, TV, 2), (deep, TV, 3), (deep, "/ext/No.ir", 10)])
    {
        let mut port = Port::learning();
        port.press(&[Key::Back]);
        if is_deep {
            // Two areas, one over the other: the person is about to pick a file.
            port.press(&[Key::Back, Key::Ok, Key::Up, Key::Ok]);
        }
        port.wait(1000);
        let before = port.read();
        assert!(before.starts_with(if is_deep { "files.pick" } else { "infrared.learned" }), "{before}");
        for _ in 0..asks {
            assert!(port.ask(path, "Power").is_ok());
            port.run();
            port.wait(200);
        }
        port.wait(5000);
        if path != TV {
            // How the last one ended is there until somebody saw it, and nothing of the others.
            assert_eq!(port.device.screen(), "infrared.problem");
            port.press(&[Key::Back]);
        }
        assert_eq!(port.read(), before, "{asks}");
    }
}

/// A program opened the screen, but what was heard there does not come again.
#[test]
fn what_was_learned_for_a_program_stays_when_it_does_the_next_thing() {
    let failure = Some(Ending::Failed(ProblemCode::Busy));
    // The program ends the listening, or the person does, or it fails.
    for (is_person, ends_with) in [(false, None), (true, None), (false, failure)] {
        let mut port = Port::new();
        assert_eq!(port.device.shell.open("infrared.learn", None), Ok(()));
        port.run();
        port.hear("test_kaseikyo decoder_input1");
        port.hear("test_kaseikyo decoder_input2");
        port.wait(3000);
        if is_person {
            port.press(&[Key::Back]);
        } else if ends_with.is_some() {
            port.world.ends_with = ends_with;
        } else {
            assert!(port.device.shell.stop(port.world.jobs));
        }
        port.wait(11_000);
        let before = port.read();
        for _ in 0..10 {
            assert!(port.ask(TV, "Power").is_ok(), "{before}");
            port.run();
            port.wait(200);
        }
        port.wait(5000);
        assert_eq!(port.read(), before);
        if ends_with.is_some() {
            assert_eq!(port.device.screen(), "infrared.problem");
            port.press(&[Key::Back]);
        }
        assert!(port.device.screen() == "infrared.learned" && port.read().contains("2 keys"), "{}", port.read());
        port.press(&[Key::Back]);
        assert_eq!(port.device.screen(), "home.favorites");
    }
}

/// Also long after the program did something, and with a Back that opens the panel.
#[test]
fn back_stops_a_program_however_long_its_work_goes_on() {
    #[derive(Clone, Copy, Debug)]
    enum Work {
        Sends,
        Listens,
        /// Its screen does not say that it is at work.
        Reads,
    }
    let stopped = Err(ProblemCode::StoppedByPerson);
    let ways = [Work::Sends, Work::Listens, Work::Reads].map(|work| [(work, 50), (work, HOLD)]);
    for (after, (work, length)) in
        [500, 2500, 20_000].into_iter().flat_map(|after| ways.into_iter().flatten().map(move |way| (after, way)))
    {
        let name = format!("after {after}, {work:?}, Back for {length}");
        let mut port = Port::new();
        match work {
            Work::Sends => {
                port.world.is_slow = true;
                port.ask(TV, "Power").map(|_| ())
            }
            Work::Listens => port.device.shell.open("infrared.learn", None),
            Work::Reads => {
                port.world.hangs_after = Some(2);
                port.device.shell.open("", Some(TV))
            }
        }
        .expect("nothing goes on");
        port.wait(after);
        assert!(port.device.shell.wants(port.world.jobs), "{name}");
        port.press_for(Key::Back, length);
        assert!(port.world.going.is_none(), "{name}");
        assert_eq!(port.device.shell.open("infrared.learn", None), stopped, "{name}");
        assert_eq!(port.device.shell.choose(0, 1), stopped, "{name}");
        assert_eq!(port.device.shell.press_key(0, Key::Down, false), stopped, "{name}");
        assert_eq!(port.ask(TV, "Power").map(|_| ()), stopped, "{name}");
        if length == HOLD {
            assert_eq!(port.device.screen(), "quick", "{name}");
            port.press(&[Key::Back]);
        }
        // What sent says how often it did, for a while. That goes away behind the panel.
        let says_so = matches!(work, Work::Sends) && length != HOLD;
        let left = if says_so { "infrared.sent" } else { "home.favorites" };
        assert_eq!(port.device.screen(), left, "{name}");
        port.wait(10_000);
        assert_eq!(port.device.screen(), "home.favorites", "{name}");
        assert!(port.ask(TV, "Power").is_ok(), "{name}");
    }
}

#[test]
fn back_says_how_often_it_was_sent() {
    let mut port = Port::new();
    port.world.is_slow = true;
    let number = port.ask(TV, "Power").expect("nothing goes on");
    port.device.shell.tell(number, Told::Progress { done: 1, total: 2 });
    port.press(&[Key::Back]);
    assert!(port.read().contains("Sent once"), "{}", port.read());
    let sent = JobFound::SignalSend(SignalSendResult { sent: 1 });
    assert_eq!(port.device.shell.found(), sent);
}

/// A program was over it, and the work of the person began again since. It is still theirs, so Back leaves at once.
#[test]
fn what_the_person_began_stays_theirs() {
    let mut port = Port::new();
    port.press(&[Key::Ok, Key::Up]);
    port.world.hangs_after = Some(0);
    port.press(&[Key::Ok]);
    port.ask(TV, "Power").expect("nothing goes on");
    port.world.hangs_after = None;
    port.run();
    port.world.hangs_after = Some(0);
    port.wait(5000);
    let Going { order, .. } = port.world.going.as_ref().expect("it reads again");
    assert_eq!((order.work.name(), order.by, port.device.screen().as_str()), ("files.list", By::Person, "files.pick"));
    port.press(&[Key::Back]);
    assert_eq!((port.device.screen().as_str(), port.device.shell.open("settings", None)), ("infrared", Ok(())));

    // The program goes back to where they listen.
    let mut port = Port::learning();
    port.press(&[Key::Up]);
    port.world.ends_with = Some(Ending::Failed(ProblemCode::Busy));
    port.press_for(Key::Ok, HOLD);
    assert_eq!(port.device.shell.press_key(0, Key::Back, false), Ok(()));
    port.wait(5000);
    let Going { order, .. } = port.world.going.as_ref().expect("it listens again");
    assert_eq!((order.work.name(), order.by), ("infrared.learn", By::Person));
}

/// The job before still ends, at every moment around the Back that stops the program.
#[test]
fn no_command_of_a_program_begins_after_back_went_down() {
    for length in [50, HOLD + 100] {
        for ends_after in (0..1_000).step_by(20) {
            let mut port = Port::new();
            open(&mut port);
            let order = |port: &mut Port, number| port.device.next(|_| number);
            // The key of the pad that is louder: one command each time.
            assert_eq!(port.device.shell.press_key(0, Key::Up, false), Ok(()));
            let first = order(&mut port, Some(100)).expect("it is a command");
            port.device.wait_and(100, &mut |device| assert!(device.next(|_| None).is_none()));
            assert_eq!(port.device.shell.press_key(0, Key::Up, false), Ok(()));
            assert!(order(&mut port, None).is_none());
            let mut time = 0;
            port.device.press_for(Key::Back, length, &mut |device| {
                time += 10;
                if time >= ends_after {
                    device.shell.tell(first.number, Told::Over(Ending::Done));
                }
                let next = device.next(|_| (time >= ends_after).then_some(101));
                assert!(next.is_none(), "Back for {length}, and it ends after {ends_after}");
            });
        }
    }
}

/// When something comes over a screen its work is over, and begins from its start again afterwards.
#[test]
fn a_work_that_begins_again_brings_nothing_twice() {
    fn panel(port: &mut Port) {
        port.press_for(Key::Back, HOLD);
        port.press(&[Key::Back]);
    }
    fn program(port: &mut Port) {
        port.ask("/ext/No.ir", "").expect("nothing goes on");
        port.wait(3000);
        port.press(&[Key::Back]);
    }
    // The last row of the remotes opens the folder, and its second one the remote.
    let ways: [(&str, &[Key]); 2] =
        [("files.pick", &[Key::Ok, Key::Up]), ("infrared.remote", &[Key::Ok, Key::Up, Key::Ok, Key::Down])];
    for (screen, way) in ways {
        for (interrupt, by) in [(panel as fn(&mut Port), "the panel"), (program, "a program")] {
            let read = |hangs_after| {
                let mut port = Port::new();
                port.press(way);
                port.world.hangs_after = hangs_after;
                port.press(&[Key::Ok]);
                if hangs_after.is_some() {
                    assert!(port.read().contains("Opening"), "{}", port.read());
                    interrupt(&mut port);
                }
                port.wait(1000);
                assert_eq!(port.device.screen(), screen);
                if screen == "infrared.remote" {
                    // All of its keys.
                    port.press(&[Key::Ok, Key::Ok]);
                }
                port.read()
            };
            for count in 0..4 {
                assert_eq!(read(Some(count)), read(None), "{by} came after {count}");
            }
        }
    }
}

#[test]
fn half_of_a_signal_is_no_part_of_the_next_one() {
    let mut port = Port::new();
    port.press(&[Key::Ok, Key::Down, Key::Down, Key::Down, Key::Ok]);
    port.world.is_cut = true;
    port.hear_lengths(&[700; 3]);
    port.press(&[Key::Back]);
    port.world.is_cut = false;
    // The same area, with what it holds.
    port.press(&[Key::Ok]);
    port.hear_lengths(&[900; 9]);
    assert!(port.read().contains("RAW 9"), "{}", port.read());
}

/// Three keys at once, and OK is up again before what it did had its turn.
#[test]
fn a_tap_of_ok_after_two_other_keys_does_not_go_on() {
    let mut port = Port::new();
    open(&mut port);
    port.press(&[Key::Ok, Key::Ok]);
    assert_eq!(port.device.screen(), "infrared.remote.keys");
    port.press_for(Key::Back, HOLD);
    assert_eq!(port.device.screen(), "quick");
    port.wait(1000);
    let now = 20_000;
    [Key::Back, Key::Left, Key::Ok].into_iter().for_each(|key| port.device.shell.down(key, now));
    port.device.shell.up(Key::Ok, now);
    // Whoever does the work asks for it after every key.
    port.run();
    port.device.shell.tick(now + 10);
    port.run();
    assert_eq!(port.device.screen(), "infrared.remote.keys");
    assert_eq!(port.device.shell.look(0).lend(|screen| screen.says), ScreenSays::Nothing);
    // One whole code went out all the same.
    assert_eq!(port.messages(), [nec(8)]);
}

/// Nothing of what is open is thrown away to make room for what a program wants.
#[test]
fn what_does_not_fit_does_not_open() {
    // Two more than there is room for: of those only the row is kept.
    const DEEP: usize = OPEN + 2;
    let mut port = Port::new();
    for _ in 0..DEEP {
        assert_eq!(port.device.shell.open("settings", None), Ok(()));
        port.wait(3000);
        // From here on it is in use, and nothing takes its place.
        port.press(&[Key::Down]);
    }
    let before = port.read();
    assert_eq!(port.ask(TV, "Power"), Err(ProblemCode::TooManyOpen));
    assert_eq!(port.device.shell.open("settings.about", None), Err(ProblemCode::TooManyOpen));
    assert_eq!(port.read(), before);
    for _ in 0..DEEP {
        let row = port.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.rows.iter().position(|row| row.is_selected),
            _ => None,
        });
        assert_eq!((port.device.screen().as_str(), row), ("settings", Some(1)));
        port.press(&[Key::Back]);
    }
    assert_eq!(port.device.screen(), "home.favorites");
}

#[test]
fn to_go_home_by_name_leaves_nothing_open_under_it() {
    for (name, screen) in [("home", "home.favorites"), ("home.more", "home.more")] {
        let mut port = Port::learning();
        port.press(&[Key::Back]);
        port.wait(1000);
        // Nobody saved what the person learned, also when something is over it.
        assert_eq!(port.device.shell.open(name, None), Err(ProblemCode::Busy));
        assert_eq!(port.device.screen(), "infrared.learned");
        open(&mut port);
        assert_eq!(port.device.shell.open(name, None), Err(ProblemCode::Busy));
        // The person leaves the remote, and then what they learned.
        port.press(&[Key::Back, Key::Back]);
        assert_eq!(port.device.screen(), "home.favorites");
        open(&mut port);
        assert_eq!(port.device.shell.open(name, None), Ok(()));
        assert_eq!((port.device.screen().as_str(), port.device.shell.app().place().opening), (screen, 0));
        port.wait(3000);
        port.press(&[Key::Back]);
        let below = if screen == "home.more" { "home.favorites" } else { "home.arrows" };
        assert_eq!(port.device.screen(), below);
    }
}

#[test]
fn what_was_learned_is_still_there_after_a_failure() {
    let failure = Some(Ending::Failed(ProblemCode::Busy));
    // A key that is tried does not go out.
    let mut port = Port::learning();
    port.press(&[Key::Up]);
    port.world.ends_with = failure;
    port.press_for(Key::Ok, HOLD);
    assert_eq!(port.device.screen(), "infrared.problem");
    port.press(&[Key::Back]);
    assert_eq!((port.device.screen().as_str(), port.rows_chosen()), ("infrared.learn", 2));

    // The ears stop working.
    let mut port = Port::learning();
    port.world.ends_with = failure;
    port.wait(1000);
    assert_eq!(port.device.screen(), "infrared.problem");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared.learned");
    port.press(&[Key::Ok]);
    assert!(port.read().contains("Power"), "{}", port.read());

    // The same with a remote that is saved.
    let mut port = Port::new();
    open(&mut port);
    port.world.ends_with = failure;
    port.press(&[Key::Up]);
    assert_eq!(port.device.screen(), "infrared.problem");
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared.remote");
}

/// The link, the time or the hardware can end a work, and no key says so.
#[test]
fn no_screen_says_that_it_goes_on_when_nothing_does() {
    let says = |port: &mut Port| port.device.shell.look(0).lend(|screen| screen.says);
    let mut port = Port::learning();
    port.world.ends_with = Some(Ending::Stopped);
    port.run();
    assert_eq!((port.device.screen().as_str(), says(&mut port)), ("infrared.learned", ScreenSays::Nothing));
    assert!(port.ask(TV, "Power").is_ok());
    port.world.ends_with = Some(Ending::Stopped);
    port.run();
    assert_eq!((port.device.screen().as_str(), says(&mut port)), ("infrared.sent", ScreenSays::Nothing));

    // A program stops each job by its number, and only that one.
    for is_listening in [true, false] {
        let mut port = Port::learning();
        if !is_listening {
            port.press(&[Key::Back]);
            port.wait(1000);
            port.ask(TV, "Power").expect("nothing goes on");
        }
        let number = port.world.jobs;
        assert!(!port.device.shell.stop(number - 1) && !port.device.shell.stop(number + 1));
        assert!(port.device.shell.stop(number) && !port.device.shell.wants(number));
        let left = if is_listening { "infrared.learned" } else { "infrared.sent" };
        assert_eq!((port.device.screen().as_str(), says(&mut port)), (left, ScreenSays::Nothing));
        port.run();
        assert!(port.world.going.is_none() && !port.device.shell.stop(number));
    }
}

#[test]
fn the_same_work_twice_is_two_jobs() {
    let mut port = Port::learning();
    let first = port.world.jobs;
    port.press(&[Key::Back]);
    port.wait(1000);
    // Read more.
    port.press(&[Key::Down, Key::Ok]);
    let second = port.world.jobs;
    let Going { order, .. } = port.world.going.as_ref().expect("it listens again");
    assert_eq!((order.number, order.work.name()), (second, "infrared.learn"));
    assert!(second > first);
    // The end of the first is late, and is not that of the second.
    assert!(!port.device.shell.tell(first, Told::Over(Ending::Failed(ProblemCode::Failed))));
    assert_eq!((port.device.screen().as_str(), port.device.shell.wants(second)), ("infrared.learn", true));
}

/// The longest one that there may be, and there is no card for it.
#[test]
fn a_signal_that_no_protocol_knows_is_learned_whole_and_sent_again() {
    let mut port = Port::new();
    port.world.has_card = false;
    // The favorite, and any remote.
    port.press(&[Key::Ok, Key::Down, Key::Down, Key::Down, Key::Ok]);
    let lengths: Vec<u32> = (0..Raw::MOST as u32).map(|at| 300 + at * 7 % 900).collect();
    let title = |port: &mut Port| {
        let look = port.device.shell.look(0);
        look.lend(|screen| screen.title.map(|title| title.text.to_owned())).unwrap_or_default()
    };
    // Somebody holds the button.
    port.hear_lengths(&[&lengths[..], &[500]].concat());
    assert_eq!((title(&mut port).as_str(), port.rows_chosen()), ("Just a quick tap", 0));
    port.hear_lengths(&lengths);
    assert_eq!((title(&mut port).as_str(), port.rows_chosen()), ("Point and press", 1));
    assert!(port.read().contains("RAW 1024"));
    // The same button once more, as a receiver hears it, is not another one.
    port.hear_lengths(&lengths.iter().map(|length| length + length / 10).collect::<Vec<_>>());
    assert_eq!(port.rows_chosen(), 1);
    port.hear_lengths(&[900; 9]);
    assert_eq!((title(&mut port).as_str(), port.rows_chosen()), ("Not all fit", 1));

    port.press(&[Key::Up]);
    port.press_for(Key::Ok, HOLD);
    let sent: Vec<_> = port.world.sent[0].pulses.iter().map(|pulse| pulse.length()).collect();
    // A silence comes before it, and its last length is dark, so nobody sees it.
    assert!(sent[1..] == lengths[..Raw::MOST - 1], "{} went out", sent.len());

    // It is of this area only: the next one begins with nothing.
    port.press(&[Key::Back, Key::Back]);
    port.press(&[Key::Ok, Key::Ok]);
    port.hear_lengths(&[900; 9]);
    assert!(port.read().contains("RAW 9"), "{}", port.read());
}

#[test]
fn an_area_gets_the_file_that_the_person_picks_in_another_one() {
    let pick = |port: &mut Port| {
        // The favorite, and the last row.
        port.press(&[Key::Ok, Key::Up, Key::Ok]);
        port.wait(1000);
        port.device.screen()
    };
    let mut port = Port::new();
    assert_eq!(pick(&mut port), "files.pick");
    // Only what it is for, and the folders before.
    let read = port.read();
    assert!(
        read.contains("Which remote") && read.contains("TV.ir") && !read.contains("notes") && !read.contains("draft")
    );
    // A folder with nothing in it, back to the one before, and the file.
    port.press(&[Key::Ok]);
    port.wait(1000);
    assert!(port.read().contains("None here"), "{}", port.read());
    port.press(&[Key::Back, Key::Down, Key::Ok]);
    port.wait(1000);
    assert!(port.device.screen() == "infrared.remote" && port.read().contains("\"TV\""), "{}", port.read());
    port.press(&[Key::Up]);
    assert_eq!(port.messages(), [nec(2)]);
    // It goes back to where it was picked.
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared");

    // Nothing was picked.
    let mut port = Port::new();
    pick(&mut port);
    port.press(&[Key::Back]);
    assert_eq!(port.device.screen(), "infrared");

    // There is nothing to pick from, until a card comes.
    for is_put_in in [false, true] {
        let mut port = Port::new();
        port.world.has_card = false;
        assert_eq!(pick(&mut port), "sdcard.missing");
        if is_put_in {
            port.world.has_card = true;
            port.device.shell.sd_card(SdCard::Ready { serial: 1, has_trash: false });
            port.wait(1000);
            assert_eq!(port.device.screen(), "files.pick");
        }
        port.press(&[Key::Back]);
        assert_eq!(port.device.screen(), "infrared");
    }
}

#[test]
fn a_program_picks_too() {
    let mut port = Port::new();
    assert_eq!(port.device.shell.open("infrared", None), Ok(()));
    let choose = |port: &mut Port, words: &str| {
        let look = port.device.shell.look(0);
        let node = look.lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => {
                rows.rows.iter().find(|row| row.text.is_some_and(|text| text.text == words)).map(|row| row.node)
            }
            _ => None,
        });
        assert_eq!(port.device.shell.choose(look.revision(), node.expect(words)), Ok(()), "{words}");
        port.run();
    };
    choose(&mut port, "Saved ones");
    assert_eq!(port.device.screen(), "files.pick");
    choose(&mut port, "TV.ir");
    assert_eq!(port.device.screen(), "infrared.remote");
}
