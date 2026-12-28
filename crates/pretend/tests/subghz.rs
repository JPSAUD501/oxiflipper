// SPDX-License-Identifier: GPL-3.0-only

//! The radio under 1 GHz without its screens: the work of its area, over a pretend device.

use std::cell::{Cell, RefCell};
use std::num::NonZeroU32;
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_subghz::{
    Celsius, Changes, Chosen, Counter, Course, Finding, Found, Gist, Given, Hearing, Held, How, Kind,
    Learning as Lesson, ListEdit, Listening, Model, Modulation, Numbers, Opened, Origin, Recording, Repeating, Repeats,
    Report, Reports, Sending, Serial, Setting, Subghz, Tables, Tools, Wants, Watching, What, WhenFull, Where, Which,
    Work, does, work,
};
use oxiflipper_cc1101::{Band, Region};
use oxiflipper_design::{Line, Text};
use oxiflipper_ears::Listener;
use oxiflipper_ports::{
    self as ports, Antenna, Barred, Copies, Desk, Files, Limits, Radio as _, SerialPins, Slot, serve,
};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_protocol::oxi::{Effect, Operation, ProblemCode};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::{Fault, Storage};
use oxiflipper_subghz::{
    BinRaw, Cipher, Code, Codes, Engine, Extra, Key, Learning, Maker, MakerKey, Name, New, Owner, Pace, Protocol,
    Remote, Saying, Secret, Selection, Signal, Step, Strength, SubReader,
};
use oxiflipper_ui::{Area as _, Lead, NewNames};
use oxiflipper_weather::Sensor;

const SETTING: Setting = Setting {
    frequency: 433_420_000,
    modulation: Chosen::Ours(Modulation::Am650),
    antenna: Antenna::Inside,
    copies: NO_COPIES,
};
const NO_COPIES: Copies = Copies { on_speaker: false, on_pin: false };
const LISTENING: Listening = Listening {
    setting: SETTING,
    hop: None,
    selection: Selection::ALL,
    reports: Reports::ALL,
    finds_unknown: false,
    repeats: Repeats::OneRow,
    when_full: WhenFull::Stop,
    saves_all: false,
    gps: None,
    ends_with_first: false,
};
const LISTEN: Work = Work::Listen(LISTENING);
const RECORDING: Recording = Recording { setting: SETTING, above: None, after: None };
const RECORD: Work = Work::Record(RECORDING);

struct Permit;
impl ports::Permit for Permit {}

/// Leaves each block as it is, because the key of the chip is only in the chip.
struct NoKeys;
impl Cipher for NoKeys {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }

    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }
}

struct Room {
    device: Device,
    jobs: Runner<Work, Found, 4>,
    desks: [Desk; 2],
    result: Cell<Option<Result<(), ProblemCode>>>,
    /// The part whose code does the next work, when that is not the one of [`part_of`].
    part: Cell<Option<u8>>,
}

struct Stage<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    found: RefCell<Vec<Found>>,
}

impl Room {
    fn new() -> Self {
        Self {
            device: Device::new(),
            jobs: Runner::new(),
            desks: [Desk::new(), Desk::new()],
            result: Cell::new(None),
            part: Cell::new(None),
        }
    }

    async fn work(&self) {
        let (mut held, mut codes, mut ears) = (Held::default(), Engine::default(), Listener::default());
        loop {
            let (running, asked) = self.jobs.next().await;
            let mut radio = self.device.radio.clone();
            let changes = running.changes();
            let tools = Tools {
                files: Files::new(&self.desks[0]),
                clock: &self.device.clock,
                radio: &mut radio,
                gps: &mut self.device.gps.clone(),
                cipher: &mut NoKeys,
                codes: &mut codes,
                ears: &mut ears,
                random: &self.device.random,
                permit: matches!(asked, Work::Send(_) | Work::Repeat(_)).then_some(&Permit),
                names: NewNames::START,
                change: &|| changes.take(),
            };
            let part = self.part.take().unwrap_or_else(|| part_of(&asked));
            let (stop, tell) = (running.stop(), running.tell::<Found>());
            self.result
                .set(running.run(&self.device.clock, || work(part, &asked, tools, &mut held, stop, &tell)).await);
        }
    }
}

/// One whose screens open over the list, and that listens meanwhile.
fn part_over_the_list() -> u8 {
    let open = Work::Open { what: What::Heard(0) };
    (0..Subghz::PARTS).find(|part| does(*part, &LISTEN) && does(*part, &open)).expect("there is one")
}

/// The part of the area that does it. A program has parts of its own, with more to say, and a file is opened by the one
/// that lists them.
fn part_of(work: &Work) -> u8 {
    let asked = match work {
        Work::Open { what: What::File(_) } => return part_of(&Work::List { folder: Text::default() }),
        Work::Listen(Listening { ends_with_first: true, .. }) => Operation::SubghzListen,
        Work::Decode { opens: Some(_), .. } => Operation::SubghzDecode,
        Work::Watch(Watching { seconds: Some(_), .. }) => Operation::SubghzStatus,
        _ => return (0..Subghz::PARTS).find(|part| does(*part, work)).expect("one of them does it"),
    };
    let lead = Subghz::LEADS.iter().find(|(lead, _)| matches!(lead, Lead::Operation(operation) if *operation == asked));
    lead.expect("a program can ask for it").1
}

impl<'r> Stage<'r> {
    fn new(room: &'r Room) -> Self {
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
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("a card") });
        tasks.settle();
        tasks.add(room.work());
        Self { room, tasks, found: RefCell::default() }
    }

    /// One that read the list of what was heard, as the area does before it listens.
    fn with_list(room: &'r Room) -> Self {
        let mut stage = Self::new(room);
        assert_eq!(stage.does(Work::Recall).0, Ok(()));
        stage
    }

    fn start(&mut self, work: Work) {
        self.found.borrow_mut().clear();
        self.room.result.set(None);
        let job = Job { number: 1, effect: Effect::Sends, needs: Needs::SUBGHZ, work };
        self.room.jobs.start(job).expect("nothing else runs");
        self.run_for(0);
    }

    fn run_for(&mut self, milliseconds: u64) {
        let clock = &self.room.device.clock;
        let end = clock.time() + milliseconds;
        loop {
            while self.tasks.step() {
                self.look();
            }
            let Some(next) = clock.next().filter(|next| *next <= end) else { break };
            clock.set_time(next);
        }
        clock.set_time(end);
    }

    fn look(&self) {
        while let Poll::Ready((_, news)) = self.room.jobs.poll_news(&mut Context::from_waker(Waker::noop())) {
            if let News::Fact(found) = news {
                self.found.borrow_mut().push(found);
            }
        }
    }

    /// Ends it as Back does, or as a key that is let go.
    fn stop(&mut self, why: Why) -> Vec<Found> {
        self.room.jobs.stop(1, why);
        self.end().1
    }

    /// Ends a listening, and then what the area does by itself: the card gets what it does not have yet.
    fn stop_listening(&mut self) -> Vec<Found> {
        let mut found = self.stop(Why::Person);
        if found.contains(&Found::IsDue(true)) {
            found.append(&mut self.does(Work::Settle { saves_all: false }).1);
        }
        found.retain(|found| !matches!(found, Found::IsDue(_)));
        found
    }

    fn does(&mut self, work: Work) -> (Result<(), ProblemCode>, Vec<Found>) {
        self.start(work);
        self.end()
    }

    #[track_caller]
    fn end(&mut self) -> (Result<(), ProblemCode>, Vec<Found>) {
        self.run_for(60_000);
        let radio = &self.room.device.radio;
        assert!(!radio.ear.is_listening() && !radio.emitter.is_sending(), "it goes on");
        (self.room.result.get().expect("it ended"), self.found.take())
    }

    fn give(&mut self, pulses: &[Pulse]) {
        for pulse in pulses {
            self.room.device.radio.ear.give([*pulse]);
            self.run_for(u64::from(pulse.length()) / 1_000);
        }
    }

    fn file(&self, path: &str) -> Vec<u8> {
        self.room.device.card.file(path).expect("it is there")
    }
}

fn remote(counter: u32) -> Code {
    let remote = Remote { serial: 0x12_3456, button: 2, counter: Some(counter) };
    made(New { protocol: Protocol::CameAtomo, bits: 62, remote, seed: None }, &Secret::None)
}

fn made(new: New, secret: &Secret) -> Code {
    Engine::default().create(&new, secret).expect("it can be made")
}

fn parts_of(code: &Code, secret: &Secret) -> Option<Remote> {
    Engine::default().remote(code, secret)
}

/// All that is heard in these, as an area hears it.
fn heard_in(pulses: &[Pulse]) -> Vec<Code> {
    let mut codes = Engine::default();
    let mut hearing = Hearing::new(&mut codes, Selection::ALL);
    let mut heard: Vec<_> = pulses.iter().filter_map(|pulse| hearing.hear(&mut codes, *pulse, 0)).collect();
    heard.extend(hearing.silence(&mut codes, 0));
    heard
}

/// The code as it is, one time.
fn once(code: &Code, secret: &Secret) -> Vec<Pulse> {
    let mut codes = Engine::default();
    codes.say(code, secret).expect("it can be sent");
    Saying(&mut codes).collect()
}

/// As a person who holds the key for a moment.
fn pressed(code: &Code) -> Vec<Pulse> {
    pressed_with(code, &Secret::None)
}

fn pressed_with(code: &Code, secret: &Secret) -> Vec<Pulse> {
    let mut pulses = once(code, secret).repeat(3);
    pulses.push(Pulse::low(200_000));
    pulses
}

fn counter_of(code: &Code) -> Option<u32> {
    parts_of(code, &Secret::None)?.counter
}

fn saved(file: &[u8]) -> Code {
    let mut bits = BinRaw::EMPTY;
    let mut reader = SubReader::new(&mut bits);
    oxiflipper_files::parts(file, |part| reader.read(&part).map(drop)).expect("it is whole");
    match reader.finish().expect("it is a remote").signal {
        Signal::Code(code) => code,
        other => panic!("{other:?}"),
    }
}

fn send(path: &str, how: How) -> Work {
    Work::Send(Sending {
        what: What::File(Line::of(path)),
        which: Which::Key(Key::Ok),
        how,
        seed: None,
        moves: Step::By(1),
        limits: Limits::Region,
        antenna: Antenna::Inside,
        copies: NO_COPIES,
    })
}

fn save(what: What, name: &str) -> Work {
    Work::Save { what, name: Line::of(name) }
}

#[test]
fn a_remote_is_heard_saved_and_sent_one_count_further() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    stage.start(LISTEN);
    stage.give(&pressed(&remote(7)));
    let found = stage.stop(Why::Person);
    let [Found::Heard(heard)] = &found[..] else { panic!("{found:?}") };
    let is_it = matches!(heard.gist, Gist::Remote { protocol: Protocol::CameAtomo, .. });
    assert!(is_it && !heard.is_again, "{heard:?}");

    let heard = What::Heard(heard.at);
    assert_eq!(stage.does(save(heard.clone(), "Gate")), (Ok(()), vec![]));
    assert_eq!(counter_of(&saved(&stage.file("subghz/Gate.sub"))), Some(7));
    let taken = vec![Found::NameTaken(Line::of("Gate 2"))];
    assert_eq!(stage.does(save(heard, "Gate")), (Err(ProblemCode::Exists), taken));

    // The key is let go in the middle of the first one, which still goes out whole.
    stage.start(send("/ext/subghz/Gate.sub", How::Held));
    stage.run_for(20);
    assert_eq!(stage.stop(Why::LetGo), [Found::Sent(1)]);
    assert_eq!(counter_of(&saved(&stage.file("subghz/Gate.sub"))), Some(8));
    let [play] = &room.device.radio.emitter.plays()[..] else { panic!("it sent once") };
    assert_eq!(play.carrier.frequency, SETTING.frequency);
    assert_eq!(heard_in(&play.pulses).first().and_then(counter_of), Some(8));

    // A receiver that needs more of them gets as many as its file says, however short the press is.
    let again = [&stage.file("subghz/Gate.sub")[..], b"Repeat: 5\n"].concat();
    drop(stage);
    room.device.card.put("subghz/Slow.sub", &again);
    let mut stage = Stage::new(&room);
    stage.start(send("/ext/subghz/Slow.sub", How::Held));
    stage.run_for(20);
    assert_eq!(stage.stop(Why::LetGo), [Found::Sent(5)]);
    let plays = room.device.radio.emitter.plays();
    let [_, slow] = &plays[..] else { panic!("it sent once more") };
    assert!(slow.pulses.len() > 4 * plays[0].pulses.len(), "{}", slow.pulses.len());

    // A counter that cannot be written is not sent, or the receiver would be ahead of the file.
    room.device.card.fail_after(0, Fault::Damaged);
    assert_eq!(stage.does(send("/ext/subghz/Gate.sub", How::Times(1))), (Err(ProblemCode::CardUnreadable), vec![]));
    room.device.card.heal();
    room.device.radio.set_region(Some(Region::JAPAN));
    let barred = vec![Found::Barred(Barred::Region)];
    assert_eq!(stage.does(send("/ext/subghz/Gate.sub", How::Times(1))), (Err(ProblemCode::Region), barred));
    assert_eq!(room.device.radio.emitter.plays().len(), 2);
}

#[test]
fn a_recording_is_whole_when_it_is_stopped_and_none_is_lost_to_the_next() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let fixed = |key| {
        let pace = Extra::Pace(Pace { pulse: 350, guard: Some(30) });
        Code::new(Protocol::Princeton, 24, key).expect("it fits").with(pace)
    };
    let pulses = pressed(&fixed(0x12_3456));
    stage.start(RECORD);
    stage.give(&pulses);
    let found = stage.stop(Why::Person);
    assert!(found.iter().any(|found| matches!(found, Found::Heard(_))), "it was recognized meanwhile");
    assert!(matches!(found.last(), Some(Found::Louder { tenths: 1.., .. })), "{found:?}");
    let first = stage.file("subghz/.draft.sub");

    stage.start(RECORD);
    stage.give(&pressed(&fixed(0x65_4321)));
    stage.stop(Why::Person);
    let [kept] = &room.device.card.names("subghz/Autosave")[..] else { panic!("the first has no name") };
    assert_eq!(stage.file(&format!("subghz/Autosave/{kept}")), first);

    let kept = format!("/ext/subghz/Autosave/{kept}");
    assert_eq!(stage.does(send(&kept, How::Times(1))), (Ok(()), vec![Found::Sent(1)]));
    let plays = room.device.radio.emitter.plays();
    // The last two are both silence, and are one now.
    let (sent, last) = (&plays[0].pulses, pulses.len() - 2);
    assert_eq!((sent.len(), &sent[..last]), (last + 1, &pulses[..last]));

    // With the sound and the pin on, it goes to both.
    let copies = Copies { on_speaker: true, on_pin: true };
    let Work::Send(sending) = send(&kept, How::Times(1)) else { unreachable!() };
    assert_eq!(room.device.radio.copies(), NO_COPIES);
    assert_eq!(stage.does(Work::Send(Sending { copies, ..sending })), (Ok(()), vec![Found::Sent(1)]));
    assert_eq!(room.device.radio.copies(), copies);
    assert_eq!(room.device.radio.emitter.plays().last().map(|play| &play.pulses), Some(sent));

    // Back stops it wherever it is.
    stage.start(send(&kept, How::Times(1)));
    stage.run_for(50);
    assert_eq!(stage.stop(Why::Person), [Found::Sent(0)]);
    // It has no end of a code to wait for, so a program that lets go of its button ends it, too.
    stage.start(send(&kept, How::Held));
    stage.run_for(1);
    stage.stop(Why::LetGo);
    let plays = room.device.radio.emitter.plays();
    let cut = &plays.last().expect("it began").pulses;
    assert!(!cut.is_empty() && cut.len() < sent.len(), "{} of {}", cut.len(), sent.len());

    // It begins again while the key is down, and the last one goes to its end.
    let length = sent.iter().map(|pulse| u64::from(pulse.length())).sum::<u64>() / 1_000;
    stage.start(send(&kept, How::Held));
    stage.run_for(length * 5 / 2);
    assert!(room.jobs.change(1, send(&kept, How::Times(1))));
    assert_eq!(stage.end(), (Ok(()), vec![Found::Sent(3)]));
    // No receiver hears a seam between them.
    let plays = room.device.radio.emitter.plays();
    assert_eq!(plays.last().map(|play| play.pulses.len()), Some(3 * sent.len()));
    // Where no screen shows how it goes on, it ends with the key.
    stage.start(send(&kept, How::Held));
    stage.run_for(50);
    let before = room.device.clock.time();
    stage.room.jobs.stop(1, Why::LetGo);
    while room.device.radio.emitter.is_sending() {
        stage.run_for(10);
    }
    assert!(room.device.clock.time() - before < length / 2);
    assert_eq!(stage.end().0, Ok(()));

    // What it takes changed, and the one that is there goes on.
    let half = stage.file("subghz/.draft.sub");
    room.device.radio.set_strength(-500);
    stage.start(Work::Record(Recording { above: Some(Strength(-700)), after: Some(1), ..RECORDING }));
    stage.run_for(200);
    stage.give(&pressed(&remote(9)));
    stage.stop(Why::Person);
    assert!(stage.file("subghz/.draft.sub").starts_with(&half));
    let (_, found) = stage.does(Work::Decode { what: What::Draft, opens: Some(1) });
    assert_eq!(counter_of(opened(&found)), Some(9));

    assert_eq!(stage.does(save(What::Draft, "Bell")), (Ok(()), vec![]));
    assert_eq!(room.device.card.file("subghz/.draft.sub"), None);
    assert!(room.device.card.file("subghz/Bell.sub").is_some());
}

/// The code of what was opened, which is the last thing that a work says.
#[track_caller]
fn opened(found: &[Found]) -> &Code {
    match found.last() {
        Some(Found::Opened(Opened { kind: Kind::Code { code, .. }, .. })) => code,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_program_gets_the_whole_of_what_it_asked_for_and_never_writes_over_a_file() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    stage.start(Work::Listen(Listening { ends_with_first: true, ..LISTENING }));
    stage.give(&pressed(&remote(7)));
    let (result, found) = stage.end();
    assert_eq!((result, counter_of(opened(&found))), (Ok(()), Some(7)));

    let path = Line::of("/ext/subghz/Two.sub");
    let record = Work::RecordTo { how: RECORDING, path: path.clone(), seconds: 3 };
    stage.start(record.clone());
    stage.give(&pressed(&remote(1)));
    let other = Remote { serial: 0x65_4321, button: 1, counter: Some(9) };
    let other = New { protocol: Protocol::CameAtomo, bits: 62, remote: other, seed: None };
    stage.give(&pressed(&made(other, &Secret::None)));
    let (result, _) = stage.end();
    assert_eq!(result, Ok(()), "it is over by itself");
    let first = stage.file("subghz/Two.sub");
    assert_eq!(stage.does(record).0, Err(ProblemCode::Exists));
    assert_eq!(stage.file("subghz/Two.sub"), first);

    let decode = |which| Work::Decode { what: What::File(path.clone()), opens: Some(which) };
    let (_, found) = stage.does(decode(1));
    assert_eq!(counter_of(opened(&found)), Some(9));
    let (result, found) = stage.does(decode(2));
    assert!(result.is_ok() && !found.iter().any(|found| matches!(found, Found::Opened(_))), "there are only two");

    // What is kept is what came, and only when there is something and its name is free.
    let keep = |name: &str, which| Work::Keep {
        path: Line::of(&format!("/ext/subghz/{name}.sub")),
        from: Origin::Recording { path: path.clone(), which },
    };
    assert_eq!(stage.does(keep("Other", 2)).0, Err(ProblemCode::NotFound));
    assert_eq!(stage.does(keep("Two", 1)).0, Err(ProblemCode::Exists));
    assert_eq!(stage.does(keep("Other", 1)).0, Ok(()));
    assert_eq!(counter_of(&saved(&stage.file("subghz/Other.sub"))), Some(9));
    let from = Origin::Air(Listening { ends_with_first: true, finds_unknown: true, ..LISTENING });
    stage.start(Work::Keep { path: Line::of("/ext/subghz/Bits.sub"), from });
    let bit = |is_one| if is_one { [Pulse::high(900), Pulse::low(300)] } else { [Pulse::high(300), Pulse::low(900)] };
    let row = || (0..36).flat_map(|at| bit(at % 3 == 0)).chain([Pulse::high(300), Pulse::low(12_000)]);
    room.device.radio.set_strength(-1_000);
    stage.run_for(300);
    room.device.radio.set_strength(-500);
    stage.run_for(200);
    stage.give(&(0..6).flat_map(|_| row()).collect::<Vec<_>>());
    room.device.radio.set_strength(-1_000);
    assert_eq!(stage.end().0, Ok(()));
    let file = String::from_utf8(stage.file("subghz/Bits.sub")).expect("it is text");
    assert!(file.contains("Protocol: BinRAW"), "{file}");

    // A code that no file has goes out as it was told, and leaves nothing.
    let told = What::Told { frequency: 433_920_000, modulation: Modulation::Am650, code: remote(7) };
    let Work::Send(sending) = send("/ext/subghz/Other.sub", How::Times(2)) else { unreachable!() };
    let (result, found) = stage.does(Work::Send(Sending { what: told, moves: Step::By(0), ..sending }));
    assert_eq!((result, found.last()), (Ok(()), Some(&Found::Sent(2))));
    let plays = room.device.radio.emitter.plays();
    assert_eq!(heard_in(&plays[0].pulses).first().and_then(counter_of), Some(7));
}

#[test]
fn a_modulation_of_the_person_goes_with_what_is_heard_with_it() {
    const HEAD: &str = "Filetype: Flipper SubGhz Setting File\nVersion: 1\n";
    const LONG: &str = "02 0D 03 07 08 32 0B 06 14 00 13 00 12 30 11 32 10 17 18 18 19 18 1D 91 1C 00 1B 07 20 FB 22 11 \
                        21 B6 00 00 00 C0 00 00 00 00 00 00";
    let wide = LONG.replace("10 17", "10 07");
    let own = |name: &str, data: &str| {
        format!("Custom_preset_name: {name}\nCustom_preset_module: CC1101\nCustom_preset_data: {data}\n")
    };
    let packets = LONG.replace("08 32", "08 05");
    let text = [("AM650", &wide[..]), ("Torn", "02 0D 03"), ("Wide", &wide), ("Slow", LONG), ("Packets", &packets)]
        .into_iter()
        .fold(HEAD.to_string(), |text, (name, data)| text + &own(name, data));
    let room = Room::new();
    room.device.card.put("subghz/assets/setting_user", text.as_bytes());
    let mut stage = Stage::with_list(&room);
    let named = |name| Name::new(name).expect("it is short");
    let own = ["Wide", "Slow", "Packets"].map(|name| Found::Own(named(name))).to_vec();
    assert_eq!(stage.does(Work::ReadOwn), (Ok(()), own));

    let set = |name| Setting { modulation: Chosen::Own(named(name)), ..SETTING };
    let listen = |name| Work::Listen(Listening { setting: set(name), ..LISTENING });
    let (result, found) = stage.does(listen("Gone"));
    assert_eq!((result, &found[..]), (Err(ProblemCode::NotFound), &[Found::NoModulation][..]));
    let (result, found) = stage.does(listen("Packets"));
    assert_eq!((result, &found[..]), (Err(ProblemCode::Damaged), &[Found::BadModulation][..]));
    let has_it =
        |file: Vec<u8>| String::from_utf8(file).expect("it is text").contains(&format!("Custom_preset_data: {wide}\n"));
    stage.start(listen("Wide"));
    stage.give(&pressed(&remote(7)));
    stage.run_for(1_000);
    stage.give(&nexus(0x781B_1F39));
    let found = stage.stop_listening();
    let [Found::Heard(gate), Found::Heard(sensor)] = &found[..] else { panic!("{found:?}") };
    assert_eq!(stage.does(save(What::Heard(gate.at), "Gate")).0, Ok(()));
    let long_name = "A thermometer with a long name";
    assert_eq!(stage.does(save(What::Heard(sensor.at), long_name)).0, Ok(()));
    assert!(has_it(stage.file(&format!("subghz/{long_name}.sub"))));
    assert!(has_it(stage.file("subghz/Gate.sub")));

    // Also after the device was off, and out of a recording.
    drop(stage);
    let mut stage = Stage::new(&room);
    assert_eq!(stage.does(Work::Recall).1.len(), 2);
    assert_eq!(stage.does(save(What::Heard(gate.at), "Again")).0, Ok(()));
    assert!(has_it(stage.file("subghz/Again.sub")));
    let path = Line::of("/ext/subghz/Tape.sub");
    let how = Recording { setting: set("Wide"), ..RECORDING };
    stage.start(Work::RecordTo { how, path: path.clone(), seconds: 3 });
    stage.give(&pressed(&remote(8)));
    assert_eq!(stage.end().0, Ok(()));
    let from = Origin::Recording { path, which: 0 };
    assert_eq!(stage.does(Work::Keep { path: Line::of("/ext/subghz/Out.sub"), from }).0, Ok(()));
    assert!(has_it(stage.file("subghz/Out.sub")));

    // Two of them stay beside each other in the list, also after the device was off.
    stage.start(listen("Slow"));
    stage.give(&pressed(&princeton(0x12_3456)));
    let found = stage.stop(Why::Person);
    let [Found::Heard(slow)] = &found[..] else { panic!("nothing makes room for it: {found:?}") };
    drop(stage);
    let mut stage = Stage::new(&room);
    assert_eq!(stage.does(Work::Recall).1.len(), 3);
    for (at, name, is_wide) in [(gate.at, "Wide one", true), (slow.at, "Slow one", false)] {
        assert_eq!(stage.does(save(What::Heard(at), name)).0, Ok(()));
        assert_eq!(has_it(stage.file(&format!("subghz/{name}.sub"))), is_wide);
    }

    // A new remote whose file has registers of its own hears the old one with those.
    let like_file = Some(Line::of("/ext/subghz/Gate.sub"));
    let wants = Wants::Seed(Protocol::FaacSlh);
    stage.start(Work::Learn(Lesson { setting: set("Gone"), like_file, wants }));
    assert!(room.device.radio.ear.is_listening());
    stage.stop(Why::Person);

    // Where listening begins changes nothing else.
    assert_eq!(stage.does(Work::ChangeLists(ListEdit::First(868_350_000))).0, Ok(()));
    let file = String::from_utf8(stage.file("subghz/assets/setting_user")).expect("it is text");
    assert_eq!(file, format!("{text}Default_frequency: 868350000\n"));
    // It is read, whoever wrote it.
    assert!(stage.does(Work::Recall).1.contains(&Found::First(868_350_000)));
    assert!(stage.does(Work::ReadLists).1.contains(&Found::First(868_350_000)));
}

/// With its checksum, as a module says it.
fn sentence(text: &str) -> String {
    format!("${text}*{:02X}\r\n", text.bytes().fold(0, |sum, byte| sum ^ byte))
}

#[test]
fn what_was_heard_is_still_there_for_the_next_time_with_its_place_and_its_name() {
    let room = Room::new();
    let mut stage = Stage::with_list(&room);
    // It is the third of the speeds that are tried.
    room.device.gps.set_speed(19_200);
    let gps = Some(Serial { pins: SerialPins::Pins15And16, speed: None });
    stage.start(Work::Listen(Listening { gps, finds_unknown: true, ..LISTENING }));
    for _ in 0..8 {
        room.device.gps.say(&sentence("GPGGA,173004,2333.0312,S,04637.9986,W,1,09,1.0,760.0,M,0.0,M,,"));
        stage.run_for(500);
    }
    stage.give(&pressed(&remote(7)));
    stage.run_for(1_000);
    let pace = Extra::Pace(Pace { pulse: 350, guard: Some(30) });
    stage.give(&pressed(&Code::new(Protocol::Princeton, 24, 0x12_3456).expect("it fits").with(pace)));
    let found = stage.stop(Why::Person);
    assert!(!room.device.gps.is_heard(), "it gives the pins back");
    let places = found.iter().filter_map(|found| if let Found::Heard(it) = found { Some(it.at) } else { None });
    let [gate, bell] = places.collect::<Vec<_>>()[..] else { panic!("{found:?}") };
    assert_eq!(stage.does(save(What::Heard(gate), "Gate")).0, Ok(()));

    // The device was off.
    drop(stage);
    let mut stage = Stage::new(&room);
    assert_eq!(stage.does(Work::LookBack).1, [Found::Waiting { heard: 1, has_recording: false }]);
    let (_, found) = stage.does(Work::Recall);
    let [Found::Heard(first), Found::Heard(second)] = &found[..] else { panic!("{found:?}") };
    let name = first.maker.as_ref().map(|name| name.as_str());
    assert_eq!((first.at, name, first.is_saved), (gate, Some("Gate"), true));
    assert_eq!((second.at, second.is_saved), (bell, false));
    assert!(matches!(second.gist, Gist::Remote { protocol: Protocol::Princeton, .. }), "{second:?}");
    let (_, found) = stage.does(Work::Open { what: What::Heard(gate) });
    assert_eq!(counter_of(opened(&found)), Some(7));
    let Some(Found::Opened(Opened { place, .. })) = found.last() else { panic!("{found:?}") };
    assert_eq!(*place, Some(Where { latitude: -23_550_520, longitude: -46_633_310 }));

    // The next listening goes on with this list, and one that hears nothing leaves it alone.
    stage.start(LISTEN);
    stage.stop(Why::Person);
    drop(stage);
    assert_eq!(Stage::new(&room).does(Work::Recall).1.len(), 2);
}

fn princeton(key: u64) -> Code {
    let pace = Extra::Pace(Pace { pulse: 350, guard: Some(30) });
    Code::new(Protocol::Princeton, 24, key).expect("it fits").with(pace)
}

#[test]
fn a_listening_adds_to_the_list_until_the_person_begins_another_one() {
    let room = Room::new();
    let hears = |stage: &mut Stage<'_>, code: Code| {
        stage.start(LISTEN);
        stage.give(&pressed(&code));
        assert!(matches!(stage.stop(Why::Person)[..], [Found::Heard(_)]));
    };
    for (count, key) in [(1, 0x12_3456), (2, 0x65_4321)] {
        // The device was off each time.
        hears(&mut Stage::with_list(&room), princeton(key));
        assert_eq!(Stage::new(&room).does(Work::Recall).1.len(), count);
    }

    let mut stage = Stage::new(&room);
    let (_, found) = stage.does(Work::Recall);
    let [Found::Heard(first), Found::Heard(_)] = &found[..] else { panic!("{found:?}") };
    assert_eq!(stage.does(Work::Remove(first.at)), (Ok(()), vec![]));
    hears(&mut stage, remote(7));
    drop(stage);
    assert_eq!(Stage::new(&room).does(Work::Recall).1.len(), 2);

    let mut stage = Stage::with_list(&room);
    assert_eq!(stage.does(Work::StartOver), (Ok(()), vec![]));
    hears(&mut stage, remote(8));
    drop(stage);
    assert_eq!(Stage::new(&room).does(Work::Recall).1.len(), 1);
}

#[test]
fn what_no_card_takes_is_told_once_and_takes_the_place_of_nothing() {
    let room = Room::new();
    let mut stage = Stage::with_list(&room);
    stage.start(LISTEN);
    stage.give(&pressed(&princeton(0x12_3456)));
    stage.run_for(1_000);
    room.device.card.pull_out();
    for key in [0x65_4321, 0x77_AA01] {
        stage.give(&pressed(&princeton(key)));
        stage.run_for(1_000);
    }
    let found = stage.stop(Why::Person);
    let [Found::Heard(_), Found::Heard(_), Found::NotKept, Found::Heard(_)] = &found[..] else { panic!("{found:?}") };
    room.device.card.put_in();
    drop(stage);
    assert_eq!(Stage::new(&room).does(Work::Recall).1.len(), 1);
}

#[test]
fn a_full_list_says_that_the_oldest_goes_before_it_does() {
    let room = Room::new();
    let mut stage = Stage::with_list(&room);
    stage.start(Work::Listen(Listening { when_full: WhenFull::RemoveOld, ..LISTENING }));
    let (mut count, mut found) = (0, Vec::new());
    while !found.iter().any(|found| matches!(found, Found::GoesNext(_))) {
        stage.give(&pressed(&princeton(0x10_0000 + 0x101 * count)));
        found.append(&mut stage.found.borrow_mut());
        count += 1;
    }
    let heard = found.iter().filter(|found| matches!(found, Found::Heard(_))).count() as u64;
    assert_eq!((heard, found.len() as u64), (count, count + 1), "nothing is gone yet");
    let Some(Found::Heard(first)) = found.first() else { panic!("{found:?}") };
    stage.give(&pressed(&remote(7)));
    let found = stage.stop(Why::Person);
    let [Found::Forgotten(gone), Found::Heard(new)] = &found[..] else { panic!("{found:?}") };
    assert_eq!((*gone, new.at), (first.at, first.at));
}

/// As a thermometer that says its message three times.
fn nexus(message: u64) -> Vec<Pulse> {
    let bit = |at: u32| [Pulse::high(500), Pulse::low(if message >> at & 1 == 1 { 2_000 } else { 1_000 })];
    let once = || (0..36).rev().flat_map(bit).chain([Pulse::high(500), Pulse::low(4_000)]);
    [Pulse::low(4_000)].into_iter().chain((0..3).flat_map(|_| once())).chain([Pulse::low(200_000)]).collect()
}

#[track_caller]
fn report(found: &[Found]) -> &Report {
    match found.last() {
        Some(Found::Opened(Opened { kind: Kind::Report(report), .. })) => report,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_sensor_has_one_row_with_what_it_says_now_and_its_file_opens() {
    let room = Room::new();
    let mut stage = Stage::with_list(&room);
    stage.start(LISTEN);
    stage.give(&nexus(0x781B_1F39));
    stage.run_for(40_000);
    stage.give(&nexus(0x780C_DF2D));
    let found = stage.stop_listening();
    let [Found::Heard(first), Found::Heard(now)] = &found[..] else { panic!("{found:?}") };
    let gist = |hundredths, percent| Gist::Weather {
        sensor: Sensor::NexusTh,
        celsius: Some(Celsius::new(hundredths)),
        humidity: Some(percent),
    };
    assert_eq!(first.gist, gist(4_330, 57));
    assert_eq!((now.at, now.gist, now.is_again), (first.at, gist(2_050, 45), true));

    assert_eq!(stage.does(save(What::Heard(now.at), "Room")), (Ok(()), vec![]));
    let (_, heard) = stage.does(Work::Open { what: What::Heard(now.at) });
    let (_, opened) = stage.does(Work::Open { what: What::File(Line::of("/ext/subghz/Room.sub")) });
    assert_eq!(report(&opened), report(&heard));
    assert!(stage.does(send("/ext/subghz/Room.sub", How::Times(1))).0.is_err());
    let Work::Send(sending) = send("", How::Times(1)) else { unreachable!() };
    assert!(stage.does(Work::Send(Sending { what: What::Heard(now.at), ..sending })).0.is_err());
    assert!(room.device.radio.emitter.plays().is_empty());

    // The device was off.
    drop(stage);
    let (_, found) = Stage::new(&room).does(Work::Recall);
    let [Found::Heard(back)] = &found[..] else { panic!("{found:?}") };
    assert_eq!((back.gist, back.times, back.is_saved), (now.gist, 2, true));
}

#[test]
fn the_text_of_a_page_is_there_in_the_list_in_its_file_and_the_next_time() {
    let room = Room::new();
    let pages = oxiflipper_golden::open("apps/pocsag");
    let mut stage = Stage::with_list(&room);
    stage.start(Work::Listen(Listening {
        setting: Setting { modulation: Chosen::Ours(Modulation::Fm95), ..SETTING },
        ..LISTENING
    }));
    for name in ["all letters", "1200 text", "1200 text"] {
        let case = pages.cases().iter().find(|case| case.name() == name).expect("it was recorded");
        let pulse = |length: i32| {
            if length > 0 { Pulse::high(length.unsigned_abs()) } else { Pulse::low(length.unsigned_abs()) }
        };
        stage.give(&case.pulses("pulses").into_iter().map(pulse).collect::<Vec<_>>());
        stage.run_for(2_000);
    }
    let found = stage.stop_listening();
    let [Found::Heard(letters), Found::Heard(text), Found::Heard(again)] = &found[..] else { panic!("{found:?}") };
    assert_eq!((again.at, again.times), (text.at, 2), "the network says it twice");

    let ats = [letters.at, text.at];
    let heard = ats.map(|at| stage.does(Work::Open { what: What::Heard(at) }).1);
    drop(stage);
    let mut stage = Stage::new(&room);
    assert_eq!(stage.does(Work::Recall).1.len(), 2);
    for (at, before) in ats.into_iter().zip(&heard) {
        let Report::Page(page) = report(before) else { panic!("{before:?}") };
        assert!(!page.text.as_str().is_empty());
        assert_eq!(report(&stage.does(Work::Open { what: What::Heard(at) }).1), report(before));
        let name = format!("Page {at}");
        assert_eq!(stage.does(save(What::Heard(at), &name)).0, Ok(()));
        let path = Line::of(&format!("/ext/subghz/{name}.sub"));
        assert_eq!(report(&stage.does(Work::Open { what: What::File(path) }).1), report(before));
    }
}

#[test]
fn what_is_heard_over_the_list_comes_to_the_card_when_the_list_is_back() {
    let room = Room::new();
    let mut stage = Stage::with_list(&room);
    stage.start(LISTEN);
    stage.give(&pressed(&remote(7)));
    let found = stage.stop(Why::Person);
    let [Found::Heard(heard)] = &found[..] else { panic!("{found:?}") };
    assert_eq!(stage.does(save(What::Heard(heard.at), "Gate")).0, Ok(()));

    // Another list, in which nobody knows its name yet.
    drop(stage);
    let mut stage = Stage::new(&room);
    assert_eq!(stage.does(Work::StartOver), (Ok(()), vec![]));
    room.part.set(Some(part_over_the_list()));
    stage.start(LISTEN);
    stage.give(&pressed(&remote(8)));
    let found = stage.stop(Why::Person);
    let [Found::Heard(heard)] = &found[..] else { panic!("{found:?}") };
    let named = Found::Named { at: heard.at, name: Line::of("Gate") };
    assert_eq!(stage.does(Work::Settle { saves_all: false }), (Ok(()), vec![named]));

    room.part.set(Some(part_over_the_list()));
    stage.start(LISTEN);
    let pace = Extra::Pace(Pace { pulse: 350, guard: Some(30) });
    stage.give(&pressed(&Code::new(Protocol::Princeton, 24, 0x12_3456).expect("it fits").with(pace)));
    stage.stop(Why::Person);
    // To listen again does the same.
    stage.start(LISTEN);
    stage.stop(Why::Person);
    drop(stage);
    let (_, found) = Stage::new(&room).does(Work::Recall);
    let [Found::Heard(gate), Found::Heard(bell)] = &found[..] else { panic!("{found:?}") };
    assert_eq!((gate.is_saved, bell.is_saved), (true, false));
    assert!(matches!(bell.gist, Gist::Remote { protocol: Protocol::Princeton, .. }), "{bell:?}");
}

#[test]
fn a_remote_that_has_a_name_is_listed_with_it_and_once_when_the_person_wants_it_so() {
    let room = Room::new();
    let mut stage = Stage::with_list(&room);
    stage.start(LISTEN);
    stage.give(&pressed(&remote(7)));
    let found = stage.stop(Why::Person);
    let [Found::Heard(heard)] = &found[..] else { panic!("{found:?}") };
    assert_eq!(stage.does(save(What::Heard(heard.at), "Gate")).0, Ok(()));

    // In another list, it is another code of the same remote.
    drop(stage);
    let mut stage = Stage::new(&room);
    assert_eq!(stage.does(Work::StartOver).0, Ok(()));
    stage.start(Work::Listen(Listening { repeats: Repeats::EachOne, ..LISTENING }));
    for counter in [8, 9] {
        stage.give(&pressed(&remote(counter)));
        stage.run_for(1_000);
    }
    let found = stage.stop(Why::Person);
    let name = |at| Found::Named { at, name: Line::of("Gate") };
    let [Found::Heard(one), first, Found::Heard(other), second] = &found[..] else { panic!("{found:?}") };
    assert_eq!((first, second), (&name(one.at), &name(other.at)));

    stage.start(LISTEN);
    let found = stage.stop(Why::Person);
    assert_eq!(found, [Found::Joined { into: one.at, gone: other.at, times: 2 }]);
    let (_, found) = stage.does(Work::Recall);
    let [Found::Heard(only)] = &found[..] else { panic!("{found:?}") };
    assert_eq!((only.times, only.is_saved), (2, true));
    let (_, found) = stage.does(Work::Open { what: What::Heard(only.at) });
    assert_eq!(counter_of(opened(&found)), Some(9), "the last one is what the receiver knows");

    // It is found by its name in whichever folder, and not where nobody gave it one.
    let of_beach = |counter| {
        let remote = Remote { serial: 0x65_4321, button: 2, counter: Some(counter) };
        made(New { protocol: Protocol::CameAtomo, bits: 62, remote, seed: None }, &Secret::None)
    };
    let house = Room::new();
    let mut there = Stage::new(&house);
    there.start(LISTEN);
    there.give(&pressed(&of_beach(11)));
    let found = there.stop(Why::Person);
    let [Found::Heard(heard)] = &found[..] else { panic!("{found:?}") };
    assert_eq!(there.does(save(What::Heard(heard.at), "Front")).0, Ok(()));
    drop(stage);
    for path in ["subghz/Autosave/2026-12-25.sub", "subghz/Beach/House/Front.sub"] {
        room.device.card.put(path, &there.file("subghz/Front.sub"));
    }
    let mut stage = Stage::new(&room);
    assert_eq!(stage.does(Work::StartOver).0, Ok(()));
    stage.start(LISTEN);
    stage.give(&pressed(&of_beach(12)));
    let found = stage.stop(Why::Person);
    let [Found::Heard(heard), Found::Named { at, name }] = &found[..] else { panic!("{found:?}") };
    assert_eq!((heard.at, name.as_str()), (*at, "Front"));
}

#[test]
fn the_frequency_of_a_remote_is_found_where_it_is_and_not_where_it_is_known() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let is_at = 433_657_000_u32;
    // Each kHz beside it takes a fifth of a dBm away.
    room.device.radio.hold(Some(Box::new(move |hertz| -400 - (hertz.abs_diff(is_at) / 500).min(600) as i16)));
    let finding = Finding { above: Strength(-930), antenna: Antenna::Inside, seconds: None, presses: 1 };
    let (result, found) = stage.does(Work::Find(finding));
    let Some(Found::Frequency(found)) = found.last() else { panic!("{found:?}") };
    assert_eq!((result, found.hertz % 1_000), (Ok(()), 0));
    assert!(found.hertz.abs_diff(is_at) <= 10_000, "{}", found.hertz);
    assert!(room.device.radio.is_isolated(), "the remote of a neighbor is quiet");

    // More than one press is counted by letting go, and not by how long a key is down.
    stage.start(Work::Find(Finding { presses: 2, ..finding }));
    let press = |hertz: u32| {
        let tone: Box<dyn Fn(u32) -> i16> = Box::new(move |at| -400 - (at.abs_diff(hertz) / 500).min(600) as i16);
        room.device.radio.hold(Some(tone));
    };
    press(is_at);
    stage.run_for(6_000);
    room.device.radio.hold(None);
    stage.run_for(2_000);
    press(868_350_000);
    let (result, found) = stage.end();
    let finds = found.iter().filter_map(|found| if let Found::Frequency(it) = found { Some(it.hertz) } else { None });
    let finds = finds.map(|hertz| hertz / 1_000_000).collect::<Vec<_>>();
    assert_eq!((result, &finds[..]), (Ok(()), &[433, 868][..]));

    room.device.radio.hold(None);
    let (result, found) = stage.does(Work::Find(Finding { seconds: Some(3), ..finding }));
    let is_nothing = |found: &Found| matches!(found, Found::Near { now: None, .. });
    assert!(result.is_ok() && found.iter().all(is_nothing), "{found:?}");

    // Who does not look for it goes from one to the next, and rests where somebody is.
    stage.start(Work::Listen(Listening { hop: Some(Strength(-700)), ..LISTENING }));
    let mut were_at = std::collections::BTreeSet::new();
    for _ in 0..10 {
        stage.run_for(100);
        were_at.insert(room.device.radio.frequency());
    }
    room.device.radio.set_strength(-500);
    stage.run_for(200);
    let is_at = room.device.radio.frequency();
    stage.run_for(700);
    assert!(were_at.len() > 3 && room.device.radio.frequency() == is_at, "{were_at:?}");
    stage.stop(Why::Person);
}

#[test]
fn a_repeater_says_what_it_hears_and_never_what_it_said() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let radio = &room.device.radio;
    let repeating = Repeating { setting: SETTING, hop: None, each: 9, limits: Limits::Region, seconds: None };
    let pulses = |counter| {
        let mut pulses = once(&remote(counter), &Secret::None).repeat(2);
        pulses.push(Pulse::low(20_000));
        pulses
    };
    stage.start(Work::Repeat(repeating));
    stage.give(&pulses(7));
    assert_eq!(radio.emitter.plays().len(), 1);
    while radio.emitter.is_sending() {
        stage.run_for(1);
    }
    let echo = radio.emitter.plays()[0].pulses.clone();
    assert_eq!(heard_in(&echo).first().and_then(counter_of), Some(7), "its counter is the one of the remote");
    for pulse in &echo {
        radio.ear.give([*pulse]);
        stage.run_for(0);
    }
    assert_eq!(radio.emitter.plays().len(), 1, "it heard itself");
    stage.run_for(2_000);
    stage.give(&pulses(8));
    // Back ends it in the middle of a signal.
    let found = stage.stop(Why::Person);
    assert_eq!(radio.emitter.plays().len(), 2);
    assert!(found.contains(&Found::Sent(9)) && !found.contains(&Found::Sent(18)), "{found:?}");

    radio.set_region(Some(Region::JAPAN));
    let barred = vec![Found::Barred(Barred::Region)];
    assert_eq!(stage.does(Work::Repeat(repeating)), (Err(ProblemCode::Region), barred));
    assert_eq!(radio.emitter.plays().len(), 2);
}

#[test]
fn a_radio_outside_that_is_pulled_out_leaves_the_one_inside_and_what_is_recorded() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let radio = &room.device.radio;
    radio.set_region(None);
    radio.set_module(true);
    let outside = |antenna| Setting { antenna, ..SETTING };
    let watching = Watching { gps: None, looks_outside: true, seconds: Some(2) };
    assert_eq!(
        stage.does(Work::Watch(watching)).1,
        [Found::Region(None), Found::Tables(Tables::default()), Found::HasModule(true)]
    );

    stage.start(Work::Listen(Listening { setting: outside(Antenna::Automatic), ..LISTENING }));
    stage.run_for(1_000);
    radio.set_module(false);
    stage.run_for(1_000);
    stage.give(&pressed(&remote(7)));
    let found = stage.stop(Why::Person);
    assert!(matches!(found[..], [Found::IsOutside, Found::IsInside, Found::Heard(_)]), "{found:?}");

    radio.set_module(true);
    stage.start(Work::Record(Recording { setting: outside(Antenna::Outside), ..RECORDING }));
    stage.give(&pressed(&remote(8)));
    radio.set_module(false);
    let (result, found) = stage.end();
    assert_eq!((result, found.last()), (Err(ProblemCode::Unsupported), Some(&Found::NoModule)));
    let what = What::Draft;
    let (_, found) = stage.does(Work::Decode { what, opens: Some(0) });
    assert_eq!(counter_of(opened(&found)), Some(8), "what came until then is whole");
}

/// Made up, as no key of a maker may be here.
const MAKER_KEY: u64 = 0x0102_0304_0506_0708;
const ALUTECH: [u8; 32] = [
    0x6A, 0xF3, 0x7B, 0xE0, 0x54, 0x76, 0x10, 0x32, 0xA1, 0xB2, 0xC3, 0xD4, 0xEC, 0xA8, 0x64, 0x21, 0x5E, 0x6F, 0x70,
    0x81, 0x92, 0xA3, 0xB4, 0xC5, 0x13, 0x57, 0x9B, 0xDF, 0, 0, 0, 0,
];

/// What the card would have for this kind.
fn secret_of(model: Model) -> Secret {
    let recipe = model.recipe();
    match (recipe.key, recipe.protocol) {
        (Some(name), _) => {
            let learning = match (recipe.protocol, name) {
                (Protocol::FaacSlh, _) => Learning::Faac,
                (_, "BFT") => Learning::Secure,
                _ => Learning::Normal,
            };
            let key = MakerKey { name: Name::new(name).expect("it is short"), learning, key: MAKER_KEY };
            Secret::Maker(recipe.open_owner().or_else(|| Owner::of(&key)).expect("it is known how it is used"))
        }
        (None, Protocol::AlutechAt4n) => Secret::Table(ALUTECH),
        (None, Protocol::NiceFlorS) => Secret::Table(core::array::from_fn(|at| (at * 37 + 11) as u8)),
        (None, _) => Secret::None,
    }
}

#[test]
fn every_kind_of_new_remote_is_heard_as_itself_with_the_numbers_it_was_given() {
    let (random, codes) = (Device::new().random, &Engine::default());
    for model in Model::all() {
        let (recipe, secret) = (model.recipe(), secret_of(model));
        let is_heard = |numbers: Numbers| {
            let what = format!("{} {recipe:?} {numbers:X?}", model.brand().name());
            let code = recipe.code(codes, &numbers, &secret).unwrap_or_else(|refused| panic!("{refused:?}: {what}"));
            let heard = heard_in(&pressed_with(&code, &secret));
            let same = heard.iter().find(|heard| (heard.protocol(), heard.bits()) == (recipe.protocol, recipe.bits));
            let same = same.unwrap_or_else(|| panic!("{heard:?} is not {code:?}: {what}"));
            // Nothing in the air says who made it, nor its seed.
            let same = match code.extra() {
                extra @ (Extra::Maker(_) | Extra::Seed(_)) => same.with(*extra),
                _ => *same,
            };
            let remote = if recipe.is_rolling() {
                Remote { serial: numbers.first, button: numbers.button, counter: Some(numbers.counter) }
            } else {
                assert_eq!(code.key(), numbers.first, "{what}");
                parts_of(&code, &secret).expect("it has parts")
            };
            assert_eq!(parts_of(&same, &secret), Some(remote), "{what}");
        };
        let numbers = recipe.roll(codes, &random).expect("there are numbers");
        is_heard(numbers);
        // The largest that can be typed for each is one that it can have, or the keyboard does not take it.
        for (part, digits) in recipe.parts() {
            let largest = u64::MAX >> (64 - 4 * digits);
            let typed = recipe.with(numbers, *part, largest);
            if let Some(typed) = typed.and_then(|typed| recipe.checked(codes, typed)) {
                is_heard(typed);
            }
        }
    }
}

#[test]
fn a_new_remote_is_on_the_card_once_it_has_a_name_and_only_a_key_sends_it() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let model = |maker: &str, protocol| {
        let is_it = |model: &Model| model.brand().name() == maker && model.recipe().protocol == protocol;
        Model::all().find(is_it).expect("it can be made")
    };
    let roll = |stage: &mut Stage<'_>, model| {
        let (result, found) = stage.does(Work::Roll { model, typed: None });
        let [Found::Rolled(numbers)] = found[..] else { panic!("{result:?} {found:?}") };
        (What::New { model, numbers }, numbers)
    };
    let (atomo, numbers) = roll(&mut stage, model("CAME", Protocol::CameAtomo));
    assert_eq!(stage.does(save(atomo.clone(), "Gate")), (Ok(()), vec![]));
    let gate = saved(&stage.file("subghz/Gate.sub"));
    assert_eq!(parts_of(&gate, &Secret::None).map(|remote| remote.serial), Some(numbers.first));
    assert_eq!(stage.does(save(atomo, "Gate")).0, Err(ProblemCode::Exists));
    assert!(room.device.radio.emitter.plays().is_empty(), "nothing is sent by making it");
    assert_eq!(stage.does(send("/ext/subghz/Gate.sub", How::Times(1))), (Ok(()), vec![Found::Sent(1)]));
    assert_eq!(counter_of(&saved(&stage.file("subghz/Gate.sub"))), Some(numbers.counter + 1));

    // Without the keys of the makers there is nothing to give a name to.
    let beninca = model("Beninca", Protocol::KeeLoq);
    assert_eq!(stage.does(Work::Roll { model: beninca, typed: None }), (Err(ProblemCode::Unsupported), vec![]));
    let keys = "Filetype: Flipper SubGhz Keystore File\nVersion: 0\nEncryption: 0\n0102030405060708:2:Beninca\n";
    room.device.card.put("subghz/assets/keeloq_mfcodes_user", keys.as_bytes());
    // The card was in a computer meanwhile.
    drop(stage);
    let mut stage = Stage::new(&room);
    let (new, _) = roll(&mut stage, beninca);
    assert_eq!(stage.does(save(new, "Garage")), (Ok(()), vec![]));
    let (result, found) = stage.does(Work::Open { what: What::File(Line::of("/ext/subghz/Garage.sub")) });
    let Some(Found::Opened(Opened { kind: Kind::Code { means, .. }, .. })) = found.last() else { panic!("{found:?}") };
    let remote = means.remote.expect("its maker is known");
    assert_eq!((result, remote.button, remote.counter), (Ok(()), 1, Some(5)));
}

#[test]
fn a_new_remote_gets_what_only_the_old_one_of_its_gate_says() {
    const SEED: u32 = 0x0123_4567;
    let room = Room::new();
    room.device.card.put(
        "subghz/assets/keeloq_mfcodes_user",
        "Filetype: Flipper SubGhz Keystore File\nVersion: 0\nEncryption: 0\n\
         0102030405060708:5:FAAC_SLH\n0102030405060708:3:BFT\n0102030405060708:2:DoorHan\n"
            .as_bytes(),
    );
    let mut stage = Stage::new(&room);
    let secret = |name, learning| {
        let key = MakerKey { name: Name::new(name).expect("it is short"), learning, key: 0x0102_0304_0506_0708 };
        Secret::Maker(Owner::of(&key).expect("it is known how it is used"))
    };
    let old = |protocol, button, counter, secret: &Secret| {
        let remote = Remote { serial: 0x5_3F01, button, counter: Some(counter) };
        made(New { protocol, bits: 64, remote, seed: Some(SEED) }, secret)
    };
    let seed = NonZeroU32::new(SEED).expect("it is one");
    let learn = |wants| Work::Learn(Lesson { setting: SETTING, like_file: None, wants });
    let new = |stage: &mut Stage<'_>, maker: &str, protocol, name: &str| {
        let is_it = |model: &Model| model.brand().name() == maker && model.recipe().protocol == protocol;
        let model = Model::all().find(is_it).expect("it can be made");
        let numbers = model.recipe().roll(&Engine::default(), &room.device.random).expect("there are numbers");
        assert_eq!(stage.does(save(What::New { model, numbers }, name)), (Ok(()), vec![]));
        numbers
    };

    // The master remote of a FAAC says the seed, and no other button of it does.
    let faac = secret("FAAC_SLH", Learning::Faac);
    let numbers = new(&mut stage, "FAAC", Protocol::FaacSlh, "Gate");
    stage.start(learn(Wants::Seed(Protocol::FaacSlh)));
    stage.give(&pressed_with(&old(Protocol::FaacSlh, 6, 8, &faac), &faac));
    assert_eq!(room.result.get(), None);
    stage.give(&pressed_with(&old(Protocol::FaacSlh, 0x10, 9, &faac), &faac));
    assert_eq!(stage.end(), (Ok(()), vec![Found::Seed(seed)]));
    let Work::Send(sending) = send("/ext/subghz/Gate.sub", How::Times(1)) else { unreachable!() };
    assert_eq!(stage.does(Work::Send(Sending { seed: Some(seed), ..sending })), (Ok(()), vec![Found::Sent(1)]));
    let gate = saved(&stage.file("subghz/Gate.sub"));
    assert_eq!(*gate.extra(), Extra::Seed(Some(SEED)));
    let is = Remote { serial: numbers.first, button: numbers.button, counter: Some(numbers.counter + 1) };
    assert_eq!(parts_of(&gate, &faac), Some(is), "it counts on where it was, under the new seed");

    // A BFT says its seed with all buttons down, and then any button makes a whole copy of it.
    let bft = secret("BFT", Learning::Secure);
    stage.start(learn(Wants::Seed(Protocol::KeeLoq)));
    stage.give(&pressed_with(&old(Protocol::KeeLoq, 0xF, 8, &bft), &bft));
    assert_eq!(stage.end(), (Ok(()), vec![Found::Seed(seed)]));
    stage.start(learn(Wants::Remote { maker: Course::of(Protocol::KeeLoq, "BFT"), seed }));
    stage.give(&pressed_with(&old(Protocol::KeeLoq, 0xF, 8, &bft), &bft));
    assert_eq!(room.result.get(), None, "all buttons are still down");
    stage.give(&pressed_with(&old(Protocol::KeeLoq, 2, 9, &bft), &bft));
    let (result, found) = stage.end();
    let [Found::Heard(heard)] = &found[..] else { panic!("{result:?} {found:?}") };
    assert_eq!(stage.does(save(What::Heard(heard.at), "Copy")), (Ok(()), vec![]));
    let copy = saved(&stage.file("subghz/Copy.sub"));
    assert_eq!(copy.maker().seed, Some(SEED));
    assert_eq!(parts_of(&copy, &bft), Some(Remote { serial: 0x5_3F01, button: 2, counter: Some(9) }));

    // The old one of a DoorHan is one that is here, in whichever folder, and never the new one itself.
    new(&mut stage, "DoorHan", Protocol::KeeLoq, "New");
    for path in ["subghz/Old.sub", "subghz/Beach/Older.sub"] {
        room.device.card.put(path, &stage.file("subghz/New.sub"));
    }
    drop(stage);
    let mut stage = Stage::new(&room);
    let (result, found) = stage
        .does(Work::Others { maker: Course::of(Protocol::KeeLoq, "DoorHan"), path: Line::of("/ext/subghz/New.sub") });
    let file = |name: &str| Found::File { name: Line::of(name), is_folder: false };
    assert_eq!((result, found), (Ok(()), vec![file("Old.sub"), file("Beach/Older.sub")]));
}

const PLAIN_KEYS: &str = "Filetype: Flipper SubGhz Keystore File\nVersion: 0\nEncryption: 0\n\
                          0102030405060708:3:BFT\n0102030405060708:2:DoorHan\n";
const KEYS: &str = "subghz/assets/keeloq_mfcodes_user";

fn model_of(maker: &str, protocol: Protocol) -> Model {
    let is_it = |model: &Model| model.brand().name() == maker && model.recipe().protocol == protocol;
    Model::all().find(is_it).expect("it can be made")
}

fn create(name: &str, model: Model, given: Given, is_numbered: bool) -> Work {
    Work::Create { path: Line::of(name), model, given, is_numbered }
}

#[test]
fn a_program_makes_a_remote_with_its_numbers_and_never_in_the_place_of_another() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let atomo = model_of("CAME", Protocol::CameAtomo);
    let given = Given { serial: Some(0x1234_5678), counter: Some(0x20), ..Given::default() };
    let gate = "/ext/subghz/Gate.sub";
    let (result, found) = stage.does(create(gate, atomo, given, false));
    let remote = parts_of(opened(&found), &Secret::None).expect("it has parts");
    assert_eq!((result, remote.serial, remote.counter), (Ok(()), 0x1234_5678, Some(0x20)));
    let first = stage.file("subghz/Gate.sub");

    let free = Found::NameTaken(Line::of("/ext/subghz/Gate 2.sub"));
    assert_eq!(stage.does(create(gate, atomo, given, false)), (Err(ProblemCode::Exists), vec![free.clone()]));
    let (result, found) = stage.does(create(gate, atomo, Given::default(), true));
    assert_eq!((result, &found[0]), (Ok(()), &free));
    assert_ne!(stage.file("subghz/Gate 2.sub"), first);
    assert_eq!(stage.file("subghz/Gate.sub"), first);
    assert!(room.device.radio.emitter.plays().is_empty());

    // Which kinds need what the card does not have is known before somebody chooses one.
    let brand = |maker| Model::all().map(Model::brand).find(|brand| brand.name() == maker);
    assert_eq!(stage.does(Work::LookForKeys(brand("CAME"))).1, [Found::Known(0b0111_1111)]);
    let bft = model_of("BFT", Protocol::KeeLoq);
    let (result, found) = stage.does(create("/ext/subghz/Bft.sub", bft, Given::default(), false));
    assert_eq!((result, found), (Err(ProblemCode::Unsupported), vec![]));
}

#[test]
fn what_changes_in_a_saved_remote_is_what_was_asked_for_and_nothing_else() {
    let room = Room::new();
    room.device.card.put(KEYS, PLAIN_KEYS.as_bytes());
    let mut stage = Stage::new(&room);
    let change = |stage: &mut Stage<'_>, name: &str, to| {
        stage.does(Work::Change { path: Line::from_format(format_args!("/ext/subghz/{name}.sub")), to })
    };
    let nothing = Changes::default();
    let given = Given { serial: Some(0x1234_5678), counter: Some(0x20), ..Given::default() };
    let atomo = model_of("CAME", Protocol::CameAtomo);
    assert_eq!(stage.does(create("/ext/subghz/Gate.sub", atomo, given, false)).0, Ok(()));

    // How it moves is a field of its own, and the counter stays.
    let (result, found) = change(&mut stage, "Gate", Counter::Moves(2).into());
    let Some(Found::Opened(Opened { kind: Kind::Code { code, mode, .. }, .. })) = found.last() else {
        panic!("{result:?} {found:?}")
    };
    assert_eq!((*mode, counter_of(code)), (2, Some(0x20)));
    let (_, found) = change(&mut stage, "Gate", Changes { button: Some(3), frequency: Some(868_350_000), ..nothing });
    let Some(Found::Opened(gate)) = found.last() else { panic!("{found:?}") };
    let Kind::Code { code, mode, .. } = &gate.kind else { panic!("{gate:?}") };
    assert_eq!((gate.frequency, *mode), (868_350_000, 2));
    let remote = Remote { serial: 0x1234_5678, button: 3, counter: Some(0x20) };
    assert_eq!(parts_of(code, &Secret::None), Some(remote));

    // What such a remote cannot have leaves the file as it is.
    let before = stage.file("subghz/Gate.sub");
    for to in [
        Changes { mode: Some(4), ..nothing },
        Changes { counter: Some(0x1_0000), ..nothing },
        Changes { seed: Some(1), ..nothing },
        Changes { maker: Name::new("BFT"), ..nothing },
    ] {
        assert_eq!(change(&mut stage, "Gate", to), (Err(ProblemCode::Invalid), vec![]), "{to:?}");
    }
    assert_eq!(stage.file("subghz/Gate.sub"), before);

    // A way that nobody knows, which a file can have from elsewhere, is not taken for another one.
    let text = String::from_utf8(before).expect("it is text").replace("CounterMode: 2", "CounterMode: 7");
    assert_eq!(stage.does(create("/ext/subghz/Other.sub", atomo, given, false)).0, Ok(()));
    drop(stage);
    room.device.card.put("subghz/Other.sub", text.as_bytes());
    let mut stage = Stage::new(&room);
    let once = || send("/ext/subghz/Other.sub", How::Times(1));
    assert_eq!(stage.does(once()), (Err(ProblemCode::Invalid), vec![]));
    assert_eq!(room.device.radio.emitter.plays().len(), 0);
    let (result, _) = change(&mut stage, "Other", Counter::Moves(3).into());
    assert_eq!(result, Ok(()));
    assert_eq!(stage.does(once()), (Ok(()), vec![Found::Sent(1)]));

    // A BFT counts on under the seed of the old one, and a wrong maker is put right.
    let given = Given { counter: Some(0x30), ..Given::default() };
    let bft = model_of("BFT", Protocol::KeeLoq);
    assert_eq!(stage.does(create("/ext/subghz/Bft.sub", bft, given, false)).0, Ok(()));
    let (_, found) = change(&mut stage, "Bft", Changes { seed: Some(0x5_1234), ..nothing });
    let owned = |found: &[Found]| match found.last() {
        Some(Found::Opened(Opened { kind: Kind::Code { code, means, .. }, .. })) => {
            (code.maker(), means.remote.and_then(|remote| remote.counter))
        }
        other => panic!("{other:?}"),
    };
    let maker = |name| Maker { name: Name::new(name), seed: Some(0x5_1234) };
    assert_eq!(owned(&found), (maker("BFT"), Some(0x30)));
    let (_, found) = change(&mut stage, "Bft", Changes { maker: Name::new("DoorHan"), ..nothing });
    assert_eq!(owned(&found), (maker("DoorHan"), Some(0x30)));
    for to in [Changes { button: Some(0x1F), ..nothing }, Changes { serial: Some(0x1000_0000), ..nothing }] {
        assert_eq!(change(&mut stage, "Bft", to), (Err(ProblemCode::Invalid), vec![]), "{to:?}");
    }
    let unknown = Changes { maker: Name::new("Nobody"), ..nothing };
    assert_eq!(change(&mut stage, "Bft", unknown), (Err(ProblemCode::Unsupported), vec![]));
}

#[test]
fn keys_that_were_encrypted_here_are_read_like_the_plain_ones() {
    let room = Room::new();
    room.device.card.put("mine.txt", PLAIN_KEYS.as_bytes());
    let broken = format!("{PLAIN_KEYS}0102030405060708:99:Other\n");
    room.device.card.put("broken.txt", broken.as_bytes());
    let mut stage = Stage::new(&room);
    let start = Some([7; 16]);
    let encrypt = |from: &str, to: &str, start| Work::Encrypt {
        path: Line::from_format(format_args!("/ext/{to}")),
        from: Line::of(from),
        start,
        is_numbered: false,
    };
    assert_eq!(stage.does(encrypt("/ext/mine.txt", KEYS, start)), (Ok(()), vec![]));
    let file = String::from_utf8(stage.file(KEYS)).expect("it is text");
    assert!(file.contains("Encryption: 1") && !file.contains("BFT"), "{file}");
    let free = Found::NameTaken(Line::from_format(format_args!("/ext/{KEYS} 2")));
    assert_eq!(stage.does(encrypt("/ext/mine.txt", KEYS, None)), (Err(ProblemCode::Exists), vec![free]));
    let door = model_of("DoorHan", Protocol::KeeLoq);
    assert_eq!(stage.does(create("/ext/subghz/Door.sub", door, Given::default(), false)).0, Ok(()));

    // Half of a file would look like all of it.
    assert_eq!(stage.does(encrypt("/ext/broken.txt", "half", start)).0, Err(ProblemCode::Unsupported));
    assert_eq!(room.device.card.file("half"), None);
}

#[test]
fn a_program_reads_how_long_a_band_of_the_region_is_closed() {
    let room = Room::new();
    let mut stage = Stage::new(&room);
    let band = Band { from: 868_000_000, to: 868_600_000, power: 14, duty: 1 };
    room.device.radio.set_region(Some(Region::new(*b"PT", [band])));
    // One percent of an hour are 36 seconds, and this has more.
    let silence = "-1000000 ".repeat(45);
    let file = format!(
        "Filetype: Flipper SubGhz RAW File\nVersion: 1\nFrequency: 868350000\nPreset: FuriHalSubGhzPresetOok650Async\n\
         Protocol: RAW\nRAW_Data: 500 {silence}500 -500\n"
    );
    room.device.card.put("subghz/Long.sub", file.as_bytes());
    drop(stage);
    stage = Stage::new(&room);
    let (result, found) = stage.does(send("/ext/subghz/Long.sub", How::Times(1)));
    let up = Found::Barred(Barred::TimeUp { minutes: 65 });
    assert_eq!((result, found), (Err(ProblemCode::Region), vec![Found::Sent(0), up]), "it ends in the middle");
    room.device.clock.set_time(53 * 60_000);
    let region = room.device.radio.region();
    assert_eq!(stage.does(Work::ReadRegion).1, [Found::Region(region), Found::Waits([12, 0, 0, 0, 0, 0])]);
}
