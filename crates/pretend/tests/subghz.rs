// SPDX-License-Identifier: GPL-3.0-only

//! The radio under 1 GHz without its screens: the work of its area, over a pretend device.

use std::cell::{Cell, RefCell};
use std::task::{Context, Poll, Waker};

use oxiflipper_app::{Job, Needs, News, Runner, Why};
use oxiflipper_area_subghz::{
    Found, Hearing, Held, How, Kind, Listening, Modulation, Opened, Recording, Repeats, Sending, Setting, Tools, What,
    WhenFull, Which, Work, work,
};
use oxiflipper_design::Line;
use oxiflipper_ports::{self as ports, Antenna, Barred, Desk, Files, Limits, Slot, serve};
use oxiflipper_pretend::{Device, Tasks};
use oxiflipper_protocol::oxi::{Effect, ProblemCode};
use oxiflipper_signal::Pulse;
use oxiflipper_storage::{Fault, Storage};
use oxiflipper_subghz::{
    BinRaw, Cipher, Code, Extra, Key, New, Pace, Protocol, Remote, Secret, Selection, Sender, Signal, Step, SubReader,
};
use oxiflipper_ui::Language;

const SETTING: Setting =
    Setting { frequency: 433_420_000, modulation: Modulation::Am650, antenna: Antenna::Inside, has_sound: false };
const LISTENING: Listening = Listening {
    setting: SETTING,
    hop: None,
    selection: Selection::ALL,
    finds_unknown: false,
    repeats: Repeats::OneRow,
    when_full: WhenFull::Stop,
    saves_all: false,
    ends_with_first: false,
};
const LISTEN: Work = Work::Listen(LISTENING);
const RECORDING: Recording = Recording { setting: SETTING, above: None };
const RECORD: Work = Work::Record(RECORDING);

struct Permit;
impl ports::Permit for Permit {}

/// The cards here have no keys of makers.
struct NoKeys;
impl Cipher for NoKeys {
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4] {
        block
    }
}

struct Room {
    device: Device,
    jobs: Runner<Work, Found, 4>,
    desks: [Desk; 2],
    result: Cell<Option<Result<(), ProblemCode>>>,
}

struct Stage<'r> {
    room: &'r Room,
    tasks: Tasks<'r>,
    found: RefCell<Vec<Found>>,
}

impl Room {
    fn new() -> Self {
        Self { device: Device::new(), jobs: Runner::new(), desks: [Desk::new(), Desk::new()], result: Cell::new(None) }
    }

    async fn work(&self) {
        let mut held = Held::default();
        loop {
            let (running, asked) = self.jobs.next().await;
            let mut radio = self.device.radio.clone();
            let tools = Tools {
                files: Files::new(&self.desks[0]),
                clock: &self.device.clock,
                radio: &mut radio,
                cipher: &mut NoKeys,
                permit: matches!(asked, Work::Send(_)).then_some(&Permit),
                language: Language::English,
            };
            let (stop, tell) = (running.stop(), running.tell::<Found>());
            self.result.set(running.run(&self.device.clock, || work(&asked, tools, &mut held, stop, &tell)).await);
        }
    }
}

impl<'r> Stage<'r> {
    fn new(room: &'r Room) -> Self {
        let mut tasks = Tasks::new();
        tasks.add(async {
            let storage = RefCell::new(Storage::new(room.device.card.clone()));
            serve(async || storage.borrow_mut(), &[&room.desks[0], &room.desks[1]], &room.device.clock).await
        });
        tasks.add(async { Slot::new(&room.desks[1]).mount().await.expect("a card") });
        tasks.settle();
        tasks.add(room.work());
        Self { room, tasks, found: RefCell::default() }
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
    New { protocol: Protocol::CameAtomo, bits: 62, remote, seed: None }.code(&Secret::None).expect("it needs no key")
}

/// As a person who holds the key for a moment.
fn pressed(code: &Code) -> Vec<Pulse> {
    let once = || Sender::new(code, &Secret::None).expect("it can be sent");
    once().chain(once()).chain(once()).chain([Pulse::low(200_000)]).collect()
}

fn counter_of(code: &Code) -> Option<u32> {
    code.remote(&Secret::None)?.counter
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
        moves: Step::By(1),
        limits: Limits::Region,
        antenna: Antenna::Inside,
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
    assert_eq!((heard.protocol, heard.is_again), (Some(Protocol::CameAtomo), false));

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
    let mut hearing = Hearing::new(Selection::ALL);
    let sent = play.pulses.iter().find_map(|pulse| hearing.hear(*pulse, 0)).or_else(|| hearing.silence(0));
    assert_eq!(sent.as_ref().and_then(counter_of), Some(8));

    // A counter that cannot be written is not sent, or the receiver would be ahead of the file.
    room.device.card.fail_after(0, Fault::Damaged);
    assert_eq!(stage.does(send("/ext/subghz/Gate.sub", How::Times(1))), (Err(ProblemCode::CardUnreadable), vec![]));
    room.device.card.heal();
    room.device.radio.bar(Some(Barred::Region));
    let barred = vec![Found::Barred(Barred::Region)];
    assert_eq!(stage.does(send("/ext/subghz/Gate.sub", How::Times(1))), (Err(ProblemCode::Region), barred));
    assert_eq!(room.device.radio.emitter.plays().len(), 1);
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
    assert!(matches!(found.last(), Some(Found::Louder { tenths: 1.., .. })));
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
    stage.give(&pressed(&other.code(&Secret::None).expect("it needs no key")));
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
}
