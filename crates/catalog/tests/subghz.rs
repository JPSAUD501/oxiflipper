// SPDX-License-Identifier: GPL-3.0-only

//! The signals under 1 GHz with keys and with a program. What a work finds is said by the test, and what does the work
//! has its own in `crates/pretend`.

use std::num::NonZeroU32;

use oxiflipper_area_subghz::{
    Found, Gist, Heard, How, Kind, Meaning, Model, Modulation, Numbers, Opened, Origin, Report, Sending, Strongest,
    What, Work,
};
use oxiflipper_catalog as catalog;
use oxiflipper_design::{Color, Key, Line, Turn};
use oxiflipper_ports::{Band, Barred, Region};
use oxiflipper_pretend::Small;
use oxiflipper_protocol::oxi::{
    JobFound, ProblemCode, Request, ScreenContent, SignalSend, SubghzCreate, SubghzEdit, SubghzFacts, SubghzKeep,
    SubghzKinds, SubghzKindsResult, SubghzListen, SubghzRecord, SubghzReport, SubghzSave, SubghzSend, SubghzStepDoes,
    SubghzSteps,
};
use oxiflipper_storage::Stamp;
use oxiflipper_subghz::{
    Code, Codes, Engine, Extra, Learning, MakerKey, Name, New, Owner, Pace, Preset, Protocol, Radio, Remote, Secret,
    Strength,
};
use oxiflipper_ui::{By, Ending, Language, Order, Ticket, Told, Work as _, settings::LockAfter};
use oxiflipper_weather::{Reading, Sensor};

use crate::device;

use device::{Device, System};

const GATE: &str = "/ext/subghz/Gate.sub";
const TAPE: &str = "/ext/subghz/Bell.sub";
const SENSOR: &str = "/ext/subghz/Garden.sub";

struct Port {
    memory: Small,
    device: Device,
    air: Air,
}

#[derive(Default)]
struct Air {
    going: Option<Order<catalog::Work>>,
    jobs: u32,
    /// How each sending was asked for, and by whom.
    sent: Vec<(How, By)>,
    /// Who let the repeater begin.
    repeats: Vec<By>,
    /// The numbers of the next new remote. Without them the card does not have what its maker needs.
    dice: Option<Numbers>,
    /// What got a name.
    made: Vec<(Model, Numbers, String)>,
    /// The modulations of the person.
    own: Vec<&'static str>,
    /// So many signals are left from the last time.
    on_card: u8,
    /// What the next sending says before it fails.
    barred: Option<Barred>,
    /// What every file says, when it is not the one of [`opened`].
    code: Option<(Code, Meaning)>,
    /// How often the card was brought to what was heard.
    settled: u32,
    /// How often the person began another list.
    begun: u32,
    /// How many of the list were taken off the card.
    removed: u32,
    /// How what goes on goes on, whenever the screen makes another one of it.
    changed: Vec<How>,
}

impl Air {
    /// Does what is over at once. To listen, to record and to send while a key is down go on.
    fn run(&mut self, device: &mut Device) {
        loop {
            let order = self.going.as_ref().and_then(|order| device.shell.change(order.number));
            let order = order.and_then(|order| device.shell.whole(order).ok());
            if let Some(Order { work: catalog::Work::Subghz(Work::Send(Sending { how, .. })), .. }) = order {
                self.changed.push(how);
            }
            if let Some(order) = self.going.take_if(|order| !device.shell.wants(order.number)) {
                device.shell.tell(order.number, Told::Over(Ending::Stopped));
            }
            if self.going.is_some() {
                return;
            }
            let begin = |_: &Ticket| {
                self.jobs += 1;
                Some(self.jobs)
            };
            let Some(order) = device.order(begin) else { return };
            self.begin(order, device);
        }
    }

    fn begin(&mut self, order: Order<catalog::Work>, device: &mut Device) {
        let catalog::Work::Subghz(work) = &order.work else { panic!("nothing else has any work") };
        let mut tell = |told| _ = device.shell.tell(order.number, told);
        match work {
            Work::Open { .. } | Work::Change { .. } => {
                let mut opened = opened();
                if let Some((code, means)) = self.code {
                    opened.kind = Kind::Code { code, means, mode: 0 };
                }
                if let Work::Open { what: What::File(path) } = work
                    && path.as_str() == TAPE
                {
                    opened.kind = Kind::Recording { milliseconds: 3_200, pulses: 1_284 };
                }
                if let Work::Open { what: What::File(path) } = work
                    && path.as_str() == SENSOR
                {
                    // The last digit of its sum is another one.
                    let reading = Reading::again(Sensor::Oregon2, 32, 0x1D20_4850, 24 << 56 | 0x4400_5245);
                    opened.kind = Kind::Report(Report::Weather(reading));
                }
                tell(Told::Found(catalog::Found::Subghz(Found::Opened(opened))));
            }
            Work::Send(Sending { how, .. }) => {
                if let Some(barred) = self.barred.take() {
                    tell(Told::Found(catalog::Found::Subghz(Found::Barred(barred))));
                    return tell(Told::Over(Ending::Failed(ProblemCode::Region)));
                }
                assert!(order.permit.is_some(), "nothing is sent without it");
                self.sent.push((*how, order.by));
                if *how == How::Held {
                    return self.going = Some(order);
                }
            }
            Work::Repeat(_) => {
                let permit = order.permit.as_ref().expect("nothing is sent without it");
                self.repeats.push(permit.by());
                return self.going = Some(order);
            }
            Work::Listen(_)
            | Work::Learn(_)
            | Work::RecordTo { .. }
            | Work::Find(_)
            | Work::Keep { .. }
            | Work::Create { .. }
            | Work::LookForKeys(_)
            | Work::ReadRegion => {
                return self.going = Some(order);
            }
            Work::Roll { typed, .. } => match typed.or(self.dice) {
                Some(numbers) => tell(Told::Found(catalog::Found::Subghz(Found::Rolled(numbers)))),
                None => return tell(Told::Over(Ending::Failed(ProblemCode::Unsupported))),
            },
            Work::Save { what: What::New { model, numbers }, name } => {
                self.made.push((*model, *numbers, name.as_str().to_owned()));
            }
            Work::Settle { .. } => self.settled += 1,
            Work::StartOver => (self.begun, self.on_card) = (self.begun + 1, 0),
            Work::Remove(_) => self.removed += 1,
            Work::ReadOwn => {
                for name in &self.own {
                    let name = Name::new(name).expect("it is short");
                    tell(Told::Found(catalog::Found::Subghz(Found::Own(name))));
                }
            }
            Work::LookBack => {
                let waiting = Found::Waiting { heard: self.on_card, has_recording: false };
                tell(Told::Found(catalog::Found::Subghz(waiting)));
            }
            Work::Recall => {
                for at in 0..self.on_card {
                    tell(Told::Found(catalog::Found::Subghz(heard(at, 0x3F01 + u16::from(at)))));
                }
            }
            _ => {}
        }
        tell(Told::Over(Ending::Done));
    }
}

impl Port {
    fn new() -> Self {
        let memory = Small::default();
        let device = Device::new(System::new(memory.clone()), Turn::Landscape, Language::English);
        Self { memory, device, air: Air::default() }
    }

    fn open(name: &str, file: Option<&str>) -> Self {
        Self::open_with(0, name, file)
    }

    /// With so many signals of a time before.
    fn open_with(on_card: u8, name: &str, file: Option<&str>) -> Self {
        let mut port = Self::new();
        port.air.on_card = on_card;
        port.device.shell.open(name, file).expect("it opens");
        port.air.run(&mut port.device);
        port.wait(3_000);
        // The person takes over, or the first Back would only stop the program that opened it.
        port.press_for(Key::Up, 50);
        port
    }

    fn listens(&self) -> bool {
        let work = self.air.going.as_ref().map(|order| &order.work);
        matches!(work, Some(catalog::Work::Subghz(Work::Listen(_))))
    }

    fn wait(&mut self, milliseconds: u32) {
        self.device.wait_and(milliseconds, &mut |device| {
            if let Some(how) = self.memory.news(device.now) {
                device.shell.arrived(how);
            }
            self.air.run(device);
        });
    }

    fn press_for(&mut self, key: Key, milliseconds: u32) {
        self.device.press_for(key, milliseconds, &mut |device| self.air.run(device));
    }

    fn ask(&mut self, request: &Request<'_>) -> Result<(), ProblemCode> {
        let number = self.air.jobs + 1;
        let order = self.device.ask(number, request, None)?;
        self.air.jobs = number;
        assert!(order.work.effect() <= request.operation().expect("it has a name").effect());
        self.air.begin(order, &mut self.device);
        Ok(())
    }

    /// What the work that goes on finds.
    fn find(&mut self, found: Found) {
        let number = self.air.going.as_ref().expect("something goes on").number;
        self.device.shell.tell(number, Told::Found(catalog::Found::Subghz(found)));
        self.air.run(&mut self.device);
    }

    fn end(&mut self, ending: Ending) {
        let order = self.air.going.take().expect("something goes on");
        self.device.shell.tell(order.number, Told::Over(ending));
        self.air.run(&mut self.device);
    }

    fn rows(&mut self) -> u32 {
        self.device.shell.look(0).lend(|screen| match screen.content {
            ScreenContent::Rows(rows) => rows.count,
            _ => 0,
        })
    }
}

fn code() -> Code {
    let pace = Extra::Pace(Pace { pulse: 400, guard: None });
    Code::new(Protocol::Princeton, 24, 0x5C_3F01).expect("it fits").with(pace)
}

/// One of a FAAC, which has two ways to be taught.
fn rolling() -> (Code, Meaning) {
    let name = Name::new("FAAC_SLH").expect("it is short");
    let owner = Owner::of(&MakerKey { name, learning: Learning::Faac, key: 0x0102_0304_0506_0708 });
    let secret = Secret::Maker(owner.expect("it is known how it is used"));
    let remote = Remote { serial: 0xA5_3F01, button: 6, counter: Some(2) };
    let (codes, new) = (Engine::default(), New { protocol: Protocol::FaacSlh, bits: 64, remote, seed: Some(7) });
    let code = codes.create(&new, &secret).expect("it can be made");
    (code, Meaning::read(&codes, &code, &secret))
}

fn opened() -> Opened {
    let code = code();
    let kind = Kind::Code { code, means: Meaning::read(&Engine::default(), &code, &Secret::None), mode: 0 };
    let modulation = Some(Modulation::Am650);
    Opened { frequency: 433_920_000, modulation, place: None, kind, when: Stamp::EARLIEST }
}

fn heard(at: u8, tail: u16) -> Found {
    let (gist, strength) = (Gist::Remote { protocol: Protocol::Princeton, tail }, Strength(-500));
    Found::Heard(Heard { at, gist, maker: None, strength, times: 1, is_saved: false, is_again: false })
}

#[test]
fn a_gate_opens_with_one_key_that_is_held() {
    let mut port = Port::open("", Some(GATE));
    assert_eq!((port.device.screen().as_str(), port.air.sent.len()), ("subghz.gate", 0), "to open it sends nothing");
    port.press_for(Key::Ok, 1_500);
    assert_eq!(port.air.sent, [(How::Held, By::Person)]);
    assert!(port.air.going.is_none(), "it ends with the key");

    port.air.barred = Some(Barred::Region);
    port.press_for(Key::Ok, 500);
    assert_eq!(port.device.screen(), "subghz.refused");
    port.press_for(Key::Back, 50);
    assert_eq!((port.device.screen().as_str(), port.air.sent.len()), ("subghz.gate", 1));
}

#[test]
fn a_recording_goes_to_its_end_after_the_key_and_again_while_it_is_down() {
    let mut port = Port::open("", Some(TAPE));
    port.press_for(Key::Ok, 100);
    port.wait(2_000);
    assert_eq!(port.air.changed, [How::Times(1)]);
    assert!(port.air.going.is_some(), "it goes on without the key");
    port.press_for(Key::Down, 50);
    assert_eq!(port.device.screen(), "subghz.recording", "only Back ends it");
    port.press_for(Key::Ok, 1_000);
    assert_eq!(port.air.changed, [How::Times(1), How::Held, How::Times(1)]);
    port.end(Ending::Done);
    assert_eq!((port.air.sent.len(), port.air.going.is_none()), (1, true));

    port.wait(2_000);
    port.press_for(Key::Ok, 100);
    assert!(port.air.going.is_some());
    port.press_for(Key::Back, 50);
    assert_eq!((port.device.screen().as_str(), port.air.going.is_none()), ("subghz.recording", true));
}

#[test]
fn a_file_of_a_sensor_shows_what_it_says_and_a_wrong_sum_is_told() {
    let mut port = Port::open("", Some(SENSOR));
    assert_eq!(port.device.screen().as_str(), "subghz.details");
    port.press_for(Key::Ok, 2_000);
    assert!(port.air.sent.is_empty(), "nobody can send it");

    port.ask(&Request::SubghzFacts(SubghzFacts { path: SENSOR })).expect("it opens");
    let JobFound::SubghzFacts(result) = port.device.shell.found().message else { panic!("it has no answer") };
    let SubghzReport::Weather(weather) = result.report else { panic!("{result:?}") };
    assert_eq!((weather.temperature.map(|it| it.celsius), weather.humidity), (Some(440), Some(25)));
    assert!(weather.is_wrong);
}

#[test]
fn what_was_heard_stays_until_the_person_leaves() {
    let mut port = Port::open("subghz.listen", None);
    port.find(heard(0, 0x3F01));
    port.find(heard(1, 0x0B52));
    assert_eq!(port.rows(), 3, "both, and the lock");
    // The radio stops by itself.
    port.find(Found::NoRadio);
    port.end(Ending::Failed(ProblemCode::Failed));
    assert_eq!(port.device.screen(), "subghz.problem");
    // A key that was on its way to the screen before does nothing to this one.
    port.wait(1_000);
    port.press_for(Key::Back, 50);
    assert!(port.rows() > 2, "both are there, and what to do next");
    assert!(port.air.going.is_none(), "it does not listen again by itself");

    // Back stops, and then leaves.
    let mut port = Port::open("subghz.listen", None);
    port.find(heard(0, 0x3F01));
    port.press_for(Key::Back, 50);
    assert!(port.air.going.is_none() && port.rows() > 1);
    port.press_for(Key::Back, 50);
    assert_eq!(port.device.screen(), "home.read");

    // The first screen offers what the last time left.
    let mut port = Port::new();
    let without = {
        port.device.shell.open("subghz", None).expect("it opens");
        port.air.run(&mut port.device);
        port.rows()
    };
    let mut port = Port::new();
    port.air.on_card = 2;
    port.device.shell.open("subghz", None).expect("it opens");
    port.wait(3_000);
    assert_eq!(port.rows(), without + 1);
    // It is the last one, just over the first.
    port.press_for(Key::Up, 50);
    port.press_for(Key::Ok, 50);
    assert_eq!(port.device.screen(), "subghz.listen");
    assert!(port.rows() > 2 && port.air.going.is_none(), "both are there, and nothing listens");
}

#[test]
fn a_new_listening_goes_on_with_the_list_and_only_the_person_begins_another_one() {
    let mut port = Port::open_with(2, "subghz.listen", None);
    assert_eq!((port.rows(), port.listens()), (3, true));
    port.press_for(Key::Down, 50);
    port.find(heard(2, 0x77AA));
    assert_eq!(port.rows(), 4);
    port.press_for(Key::Back, 50);
    let with_choices = port.rows();
    let new_list = |port: &mut Port| {
        // It is the last one.
        port.press_for(Key::Down, 5_000);
        port.press_for(Key::Ok, 50);
    };
    new_list(&mut port);
    assert_eq!(port.device.screen(), "subghz.new-list", "nobody saved them");
    port.wait(1_000);
    port.press_for(Key::Back, 50);
    assert_eq!((port.rows(), port.air.begun), (with_choices, 0));
    new_list(&mut port);
    port.wait(1_000);
    port.press_for(Key::Down, 50);
    port.press_for(Key::Ok, 50);
    port.wait(3_000);
    assert_eq!((port.rows(), port.air.begun, port.listens()), (0, 1, true));
}

/// It stays in its place for as long as the person can take that back, and no key asks for it any more when it goes.
#[test]
fn one_that_the_person_removed_goes_later_and_then_it_listens_again() {
    let mut port = Port::open("subghz.listen", None);
    port.find(heard(0, 0x3F01));
    port.find(heard(1, 0x0B52));
    for screen in ["subghz.listen", "subghz.found", "subghz.details"] {
        port.wait(1_000);
        assert_eq!(port.device.screen(), screen);
        if screen == "subghz.found" {
            port.press_for(Key::Up, 50);
        }
        port.press_for(Key::Ok, 50);
    }
    assert_eq!((port.device.screen().as_str(), port.air.removed), ("subghz.removed", 0));
    port.wait(5_000);
    assert_eq!((port.rows(), port.air.removed, port.listens()), (2, 1, true));
}

/// There is room for the code of one part, and the list, one of its rows and its name are in three. While the next one is
/// on its way nobody listens, and what was heard before is in none of them.
#[test]
fn what_was_heard_waits_for_code_that_comes_late_or_not_at_all() {
    let mut port = Port::open("subghz.listen", None);
    let listens = |port: &Port| {
        let work = port.air.going.as_ref().map(|order| &order.work);
        matches!(work, Some(catalog::Work::Subghz(Work::Listen(_))))
    };
    port.memory.most_codes(1);
    port.memory.takes(1_000);
    port.find(heard(0, 0x3F01));
    port.find(heard(1, 0x0B52));
    port.wait(1_000);
    port.press_for(Key::Ok, 50);
    assert_eq!((port.device.screen().as_str(), listens(&port)), ("opening", false));
    // This one is in no hurry to be pressed: it is for a screen that is not there yet.
    port.press_for(Key::Ok, 50);
    port.wait(1_000);
    assert_eq!((port.device.screen().as_str(), listens(&port)), ("subghz.found", true));
    port.find(Found::Opened(opened()));
    port.find(heard(2, 0x77AA));

    // The card is pulled out on the way back. Back is not stuck there, and OK tries again.
    port.memory.has_card(false);
    port.press_for(Key::Back, 50);
    port.wait(1_500);
    assert_eq!((port.device.screen().as_str(), listens(&port)), ("opening.no-card", false));
    port.press_for(Key::Ok, 50);
    assert_eq!(port.device.screen(), "opening.no-card");
    port.memory.has_card(true);
    port.press_for(Key::Ok, 50);
    port.wait(1_500);
    assert_eq!((port.device.screen().as_str(), port.rows(), listens(&port)), ("subghz.listen", 4, true));
    assert_eq!(port.air.settled, 0, "to listen does that too");

    // When the listening under it ended, the list still brings the card to what came meanwhile.
    port.wait(1_000);
    port.press_for(Key::Ok, 50);
    port.wait(1_500);
    port.find(heard(3, 0x0D0D));
    port.find(Found::Full);
    assert!(!listens(&port));
    port.press_for(Key::Back, 50);
    port.wait(1_500);
    assert_eq!((port.device.screen().as_str(), port.air.settled, listens(&port)), ("subghz.listen", 1, false));
    assert!(port.rows() > 4 && port.air.sent.is_empty());
}

#[test]
fn the_light_says_that_it_listens_under_what_was_opened_from_there() {
    let mut port = Port::open("subghz.listen", None);
    port.device.shell.settings.lock.after = LockAfter::Seconds10;
    port.find(heard(0, 0x3F01));
    port.wait(1_000);
    port.press_for(Key::Ok, 50);
    assert_eq!((port.device.screen().as_str(), port.device.shell.light()), ("subghz.found", Some(Color::Green)));
    let has_light = |port: &mut Port| {
        (0..150).any(|_| {
            port.wait(10);
            port.device.shell.light() == Some(Color::Blue)
        })
    };
    port.wait(1_000);
    assert!(has_light(&mut port), "that it was found is said once");
    port.wait(20_000);
    assert!(has_light(&mut port) && !port.device.shell.is_locked() && port.air.going.is_some());
    port.press_for(Key::Back, 50);
    assert_eq!(port.device.screen(), "subghz.listen");
    assert!(port.air.going.is_some(), "Back is the way back, and does not end it");
}

#[test]
fn it_listens_on_behind_the_lock_and_the_newest_is_there_after_it() {
    // What a program let begin ends with the lock, so the person begins it, from the second row of the first screen.
    let mut port = Port::open("subghz", None);
    port.press_for(Key::Down, 50);
    port.press_for(Key::Down, 50);
    port.press_for(Key::Ok, 50);
    assert_eq!((port.device.screen().as_str(), port.listens()), ("subghz.listen", true));
    // While nothing was heard the lock is in the options, which listen as well behind it.
    port.press_for(Key::Down, 50);
    assert_eq!(port.device.screen(), "subghz.options");
    port.wait(1_000);
    [0; 10].into_iter().for_each(|_| port.press_for(Key::Down, 50));
    port.press_for(Key::Ok, 50);
    assert_eq!((port.device.shell.is_locked(), port.listens()), (true, true));
    port.press_for(Key::Back, 5_000);
    port.press_for(Key::Back, 50);
    assert_eq!((port.device.screen().as_str(), port.listens()), ("subghz.listen", true));
    port.find(heard(0, 0x3F01));
    port.wait(1_000);
    // The lock is the one after the last.
    port.press_for(Key::Down, 50);
    port.press_for(Key::Ok, 50);
    assert_eq!((port.device.shell.is_locked(), port.listens()), (true, true));
    port.find(heard(1, 0x0B52));
    port.wait(60_000);
    assert_eq!((port.device.shell.is_locked(), port.listens()), (true, true));
    port.press_for(Key::Back, 5_000);
    assert_eq!((port.device.shell.is_locked(), port.listens()), (false, true));
    assert_eq!((port.device.screen().as_str(), port.rows()), ("subghz.listen", 3));
    // The selection is on one that was heard, and not on the lock again.
    port.press_for(Key::Ok, 50);
    assert_eq!(port.device.screen(), "subghz.found");
}

#[test]
fn a_modulation_of_the_person_comes_after_ours() {
    let mut port = Port::open("subghz.listen", None);
    port.air.own = vec!["Wide", "Slow"];
    port.press_for(Key::Down, 50);
    let set = |port: &Port| match port.air.going.as_ref().map(|order| &order.work) {
        Some(catalog::Work::Subghz(Work::Listen(how))) => how.setting.modulation.as_str().to_owned(),
        _ => panic!("it does not listen"),
    };
    port.press_for(Key::Down, 50);
    port.press_for(Key::Down, 50);
    for name in ["Slow", "Wide", "Pagers"] {
        port.press_for(Key::Left, 50);
        assert_eq!(set(&port), name);
    }
}

#[test]
fn a_frequency_that_is_found_is_the_one_to_listen_on() {
    let mut port = Port::open("subghz.analyzer", None);
    port.find(Found::Frequency(Strongest { hertz: 433_657_000, strength: Strength(-500) }));
    assert!(port.air.going.is_none(), "it stops at the first one");
    // A key that was on its way does not take a number that just came to rest.
    port.wait(1_000);
    port.press_for(Key::Ok, 50);
    let Some(Order { work: catalog::Work::Subghz(Work::Listen(how)), .. }) = &port.air.going else {
        panic!("it does not listen")
    };
    assert_eq!((how.setting.frequency, how.hop), (433_657_000, None));
}

#[test]
fn a_new_remote_has_the_numbers_that_the_person_sees_and_is_saved_with_its_name() {
    let mut port = Port::open("subghz.new.brand", None);
    let press = |port: &mut Port, keys: &[Key]| keys.iter().for_each(|key| port.press_for(*key, 50));
    // CAME is the eighth, and the hand took over with a key that went to the last one.
    press(&mut port, &[Key::Down; 8]);
    press(&mut port, &[Key::Ok]);
    assert_eq!((port.device.screen().as_str(), port.rows()), ("subghz.new.kind", 9));

    // The last row looks for the frequency of an old remote, and comes back to the kind that has it.
    press(&mut port, &[Key::Up, Key::Ok]);
    assert_eq!(port.device.screen(), "subghz.analyzer");
    port.find(Found::Frequency(Strongest { hertz: 868_340_000, strength: Strength(-500) }));
    port.wait(1_000);
    press(&mut port, &[Key::Ok]);
    assert_eq!(port.device.screen(), "subghz.new.kind");

    // The card does not have what this maker needs, which is known before anybody thinks of a name.
    press(&mut port, &[Key::Ok]);
    assert_eq!(port.device.screen(), "subghz.new.no-keys");
    port.wait(1_000);
    press(&mut port, &[Key::Back]);
    assert_eq!(port.device.screen(), "subghz.new.kind");

    let dice = Numbers { first: 0x120, ..Numbers::default() };
    port.air.dice = Some(dice);
    press(&mut port, &[Key::Ok]);
    assert_eq!(port.device.screen(), "subghz.name");
    press(&mut port, &[Key::Up, Key::Ok, Key::Ok]);
    assert_eq!(port.device.screen(), "subghz.new.number");
    // Another digit in the place of the last one.
    press(&mut port, &[Key::Left, Key::Ok, Key::Right, Key::Right, Key::Ok, Key::Left, Key::Left, Key::Down, Key::Ok]);
    assert_eq!(port.device.screen(), "subghz.new.numbers");
    press(&mut port, &[Key::Up, Key::Ok, Key::Down]);
    assert_eq!(port.device.screen(), "subghz.name");
    assert!(port.air.made.is_empty(), "nothing is on the card before it has a name");
    press(&mut port, &[Key::Ok]);
    let [(model, numbers, name)] = &port.air.made[..] else { panic!("{:?}", port.air.made) };
    assert_eq!((model.brand().name(), model.recipe().frequency), ("CAME", 868_350_000));
    assert_eq!((*numbers, name.as_str()), (Numbers { first: 0x121, ..dice }, "Garage"));
    assert_eq!((port.device.screen().as_str(), port.air.sent.len()), ("subghz.gate", 0), "to make it sends nothing");
}

#[test]
fn a_receiver_is_taught_one_step_after_the_other_and_only_a_key_sends_in_them() {
    let mut port = Port::new();
    port.air.code = Some(rolling());
    port.device.shell.open("", Some(GATE)).expect("it opens");
    port.air.run(&mut port.device);
    port.wait(3_000);
    let press = |port: &mut Port, keys: &[Key]| keys.iter().for_each(|key| port.press_for(*key, 50));
    let is_learning = |port: &Port| {
        let work = port.air.going.as_ref().map(|order| &order.work);
        matches!(work, Some(catalog::Work::Subghz(Work::Learn(_))))
    };

    // The person takes over with the first key.
    press(&mut port, &[Key::Up, Key::Down, Key::Ok, Key::Ok]);
    assert_eq!(port.device.screen(), "subghz.teach.how");
    press(&mut port, &[Key::Down, Key::Ok, Key::Ok]);
    assert!(is_learning(&port));
    // To stop it is to be a step before it, from which it is one key away.
    press(&mut port, &[Key::Back]);
    assert!(port.air.going.is_none() && port.device.screen() == "subghz.teach");
    press(&mut port, &[Key::Ok]);
    port.find(Found::Seed(NonZeroU32::MIN));
    port.wait(1_500);
    assert_eq!((port.air.going.is_none(), port.air.sent.len()), (true, 0), "to be at a step sends nothing");

    // Right only goes on from what was sent, and what was let go of too early does not count.
    press(&mut port, &[Key::Right, Key::Up]);
    for held in [1_000, 2_200, 2_200, 2_200] {
        port.press_for(Key::Ok, held);
        port.wait(500);
    }
    assert_eq!(port.air.sent, [(How::Held, By::Person); 4]);
    // After the last one it goes on by itself, to the seconds that the receiver needs. OK sends nothing in them.
    press(&mut port, &[Key::Right, Key::Ok]);
    assert_eq!((port.device.screen().as_str(), port.air.sent.len()), ("subghz.teach", 4));
    port.press_for(Key::Ok, 2_200);
    press(&mut port, &[Key::Right]);
    assert_eq!((port.device.screen().as_str(), port.air.sent.len()), ("subghz.teach.worked", 5));
    // Yes is over by itself.
    press(&mut port, &[Key::Ok]);
    port.wait(2_000);
    assert_eq!((port.device.screen().as_str(), port.air.sent.len()), ("subghz.gate", 5));
}

#[test]
fn a_lesson_counts_the_seconds_and_goes_on_when_they_are_over() {
    let mut port = Port::new();
    port.air.code = Some(rolling());
    port.device.shell.open("", Some(GATE)).expect("it opens");
    port.air.run(&mut port.device);
    port.wait(3_000);
    [Key::Up, Key::Down, Key::Ok, Key::Ok, Key::Down, Key::Ok, Key::Ok].iter().for_each(|key| port.press_for(*key, 50));
    port.find(Found::Seed(NonZeroU32::MIN));
    port.wait(1_500);
    for _ in 0..3 {
        port.press_for(Key::Ok, 2_200);
        port.wait(500);
    }
    // Before the five seconds are over there is nothing that sends.
    port.wait(3_000);
    assert_eq!(port.air.sent.len(), 3);
    port.wait(4_000);
    port.press_for(Key::Ok, 2_200);
    assert_eq!(port.air.sent.len(), 4);
}

#[test]
fn a_repeater_is_on_from_one_key_to_the_next() {
    let mut port = Port::open("subghz.repeater", None);
    port.wait(1_000);
    assert_eq!((port.device.screen().as_str(), port.air.repeats.len()), ("subghz.repeater", 0), "to open it does not");
    port.press_for(Key::Ok, 50);
    assert_eq!(port.air.repeats, [By::Person]);
    // What comes and goes meanwhile takes nobody's leave away.
    port.find(heard(0, 0x3F01));
    port.find(Found::Repeats(true));
    port.find(Found::Sent(9));
    port.find(Found::Repeats(false));
    port.wait(600_000);
    assert!(port.air.going.is_some() && port.air.repeats.len() == 1, "it has no end of its own");
    port.press_for(Key::Back, 50);
    assert!(port.air.going.is_none());
    assert_eq!((port.device.screen().as_str(), port.rows()), ("subghz.repeated", 1));
}

#[test]
fn a_program_hears_a_remote_saves_it_and_sends_it() {
    let mut port = Port::new();
    let listen = SubghzListen { frequency: 868_350_000, modulation: "FM476", takes_sensors: false };
    port.ask(&Request::SubghzListen(listen)).expect("it listens");
    let Some(Order { work: catalog::Work::Subghz(Work::Listen(how)), .. }) = &port.air.going else {
        panic!("it does not listen")
    };
    assert_eq!((how.setting.frequency, how.ends_with_first), (868_350_000, true));
    port.find(heard(0, 0x3F01));
    port.find(Found::Opened(opened()));
    port.end(Ending::Done);
    let JobFound::SubghzListen(result) = port.device.shell.found().message else { panic!("it has no answer") };
    let signal = result.signal.expect("it heard one");
    let (key, bits, pulse) = (signal.key.to_vec(), signal.bits, signal.pulse);
    assert_eq!((signal.protocol, &key[..]), ("Princeton", &[0, 0, 0, 0, 0, 0x5C, 0x3F, 0x01][..]));

    // What it was given is enough to make the same again.
    port.wait(3_000);
    let save = SubghzSave {
        path: GATE,
        protocol: "Princeton",
        bits,
        key: &key,
        frequency: 433_920_000,
        modulation: "AM650",
        pulse,
    };
    let number = port.air.jobs + 1;
    let order = port.device.ask(number, &Request::SubghzSave(save), None).expect("it saves");
    let catalog::Work::Subghz(Work::Make { path, radio, code: made }) = &order.work else { panic!("it does not save") };
    let described = Radio { frequency: 433_920_000, preset: Preset::Am650, position: None };
    assert_eq!((path.as_str(), *radio, *made), (GATE, described, code()));
    port.air.jobs = number;
    port.device.shell.tell(number, Told::Over(Ending::Done));
    let unknown = SubghzSave { protocol: "Security+ 2.0", bits: 62, ..save };
    port.wait(3_000);
    assert_eq!(port.ask(&Request::SubghzSave(unknown)), Err(ProblemCode::Unsupported), "its file says more");

    // It can also have what was heard as it is, and send a code that has no file.
    let keep = SubghzKeep { path: GATE, takes_unknown: true, ..SubghzKeep::default() };
    let tape = SubghzKeep { from: TAPE, which: 1, takes_unknown: false, ..keep };
    let both = SubghzKeep { frequency: 433_920_000, ..tape };
    assert_eq!(port.ask(&Request::SubghzKeep(both)), Err(ProblemCode::Invalid), "a recording has its frequency");
    port.ask(&Request::SubghzKeep(tape)).expect("it keeps one");
    let from = Origin::Recording { path: Line::of(TAPE), which: 1 };
    let Some(Order { work: catalog::Work::Subghz(work), .. }) = &port.air.going else { panic!("it does nothing") };
    assert_eq!(*work, Work::Keep { path: Line::of(GATE), from });
    port.end(Ending::Failed(ProblemCode::NotFound));
    port.wait(3_000);
    let send =
        SubghzSend { protocol: "Princeton", bits, key: &key, frequency: 433_920_000, modulation: "", pulse, times: 3 };
    port.ask(&Request::SubghzSend(send)).expect("it sends");
    assert_eq!(port.air.sent, [(How::Times(3), By::Agent)]);
    port.air.sent.clear();
    port.wait(3_000);
    let endless = SubghzSend { times: 201, ..send };
    assert_eq!(port.ask(&Request::SubghzSend(endless)), Err(ProblemCode::Invalid));

    port.ask(&Request::SignalSend(SignalSend { path: GATE, times: 2, ..SignalSend::default() })).expect("it sends");
    assert_eq!(port.air.sent, [(How::Times(2), By::Agent)]);
    port.wait(3_000);

    // The person has the last word.
    let record = SubghzRecord { path: "/ext/subghz/New.sub", seconds: 60, frequency: 0, modulation: "" };
    port.ask(&Request::SubghzRecord(record)).expect("it records");
    port.press_for(Key::Back, 50);
    assert!(port.air.going.is_none());
    assert_eq!(port.ask(&Request::SubghzRecord(record)), Err(ProblemCode::StoppedByPerson));
}

#[test]
fn a_program_chooses_a_new_remote_from_what_can_be_made() {
    let mut port = Port::new();
    port.ask(&Request::SubghzKinds(SubghzKinds { maker: "" })).expect("it reads");
    port.end(Ending::Done);
    let JobFound::SubghzKinds(SubghzKindsResult::Makers(makers)) = port.device.shell.found().message else {
        panic!("it has no answer")
    };
    assert!(makers.makers.iter().any(|maker| maker.name == "CAME"));

    port.wait(3_000);
    port.ask(&Request::SubghzKinds(SubghzKinds { maker: "CAME" })).expect("it reads");
    port.find(Found::Known(0b0111_1111));
    port.end(Ending::Done);
    let JobFound::SubghzKinds(SubghzKindsResult::OfMaker(of)) = port.device.shell.found().message else {
        panic!("it has no answer")
    };
    let missing: Vec<_> = of.missing.iter().map(|missing| of.kinds[missing.row as usize].kind).collect();
    assert_eq!((of.kinds.len(), &missing[..]), (8, &["Space"][..]));
    let atomo = of.kinds.iter().find(|kind| kind.kind == "Atomo").expect("it is there");
    assert_eq!((atomo.frequency, atomo.is_rolling, atomo.serial_digits, atomo.code_digits), (433_920_000, true, 8, 0));

    port.wait(3_000);
    let gate = SubghzCreate { path: GATE, maker: "CAME", kind: "Atomo", ..SubghzCreate::default() };
    for (wrong, code) in [
        (SubghzCreate { maker: "Nobody", ..gate }, ProblemCode::NotFound),
        (SubghzCreate { frequency: 315_000_000, ..gate }, ProblemCode::NotFound),
        (SubghzCreate { kind: "", ..gate }, ProblemCode::Invalid),
        (SubghzCreate { counter: Some(0x1_0000), ..gate }, ProblemCode::Invalid),
        (SubghzCreate { code: &[1], ..gate }, ProblemCode::Invalid),
        (SubghzCreate { path: "/ext/subghz/Gate.txt", ..gate }, ProblemCode::Invalid),
    ] {
        assert_eq!(port.ask(&Request::SubghzCreate(wrong)), Err(code), "{wrong:?}");
    }
    let free = "/ext/subghz/Gate 2.sub";
    let is_taken = Found::NameTaken(Line::of(free));
    port.ask(&Request::SubghzCreate(gate)).expect("it makes one");
    port.find(is_taken.clone());
    port.end(Ending::Failed(ProblemCode::Exists));
    let JobFound::SubghzCreate(result) = port.device.shell.found().message else {
        panic!("it does not say what is free")
    };
    assert_eq!((result.path, result.signal), (free, None));

    let mut port = Port::new();
    port.ask(&Request::SubghzCreate(SubghzCreate { is_numbered: true, ..gate })).expect("it makes one");
    port.find(is_taken);
    let (code, means) = rolling();
    let kind = Kind::Code { code, means, mode: 0 };
    port.find(Found::Opened(Opened { kind, ..opened() }));
    port.end(Ending::Done);
    let JobFound::SubghzCreate(result) = port.device.shell.found().message else { panic!("it has no answer") };
    let signal = result.signal.expect("it is there");
    assert_eq!((result.path, signal.counter, signal.seed), (free, 2, Some(7)));
    assert_eq!(result.lesson.expect("a receiver learns it").ways.len(), 2);
}

#[test]
fn a_program_gets_the_steps_as_data_and_the_limits_only_to_read() {
    let mut port = Port::new();
    port.air.code = Some(rolling());
    let steps = |way| Request::SubghzSteps(SubghzSteps { path: GATE, way });
    port.ask(&steps("remote")).expect("it reads");
    let JobFound::SubghzSteps(result) = port.device.shell.found().message else { panic!("it has no answer") };
    let lesson = result.lesson.expect("it is taught");
    let does: Vec<_> = lesson.steps.iter().map(|step| (step.name, step.does)).collect();
    assert_eq!(lesson.ways.iter().map(|way| way.name).collect::<Vec<_>>(), ["box", "remote"]);
    assert_eq!(does[1..3], [("master-hear", SubghzStepDoes::Hears), ("send-some", SubghzStepDoes::Sends)]);
    assert!(port.air.sent.is_empty());

    port.wait(3_000);
    assert_eq!(port.ask(&steps("by-magic")), Err(ProblemCode::Invalid));
    let edit = SubghzEdit { path: GATE, ..SubghzEdit::default() };
    assert_eq!(port.ask(&Request::SubghzEdit(edit)), Err(ProblemCode::Invalid), "nothing is to change");
    port.ask(&Request::SubghzRegion).expect("it reads");
    let mut bands = [None; Region::BANDS];
    bands[0] = Some(Band { from: 868_000_000, to: 868_600_000, power: 14, duty: 1 });
    port.find(Found::Region(Some(Region { country: *b"PT", bands })));
    port.find(Found::Waits([12, 0, 0, 0, 0, 0]));
    port.end(Ending::Done);
    let JobFound::SubghzRegion(result) = port.device.shell.found().message else { panic!("it has no answer") };
    let [band] = result.bands else { panic!("{result:?}") };
    assert_eq!((result.country, result.limits, band.duty, band.minutes), ("PT", "region", 1, 12));
}
