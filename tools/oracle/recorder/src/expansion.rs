// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::{Case, quote};
use serde::Deserialize;
use serde_json::Value;

use crate::Book;
use crate::chance::{Chance, how_many};
use oxiflipper_oracle::Oracle;

const HEARTBEAT: u8 = 1;
const STATUS: u8 = 2;
const SPEED: u8 = 3;
const CONTROL: u8 = 4;
const DATA: u8 = 5;

const OPEN: u8 = 0;
const CLOSE: u8 = 1;
const POWER_ON: u8 = 2;
const POWER_OFF: u8 = 3;

#[derive(Deserialize)]
struct Settings {
    port: u8,
}

#[derive(Deserialize)]
struct Talked {
    /// The time, what happened, and a value.
    did: Vec<Vec<Value>>,
}

#[derive(Clone)]
enum Event {
    /// Bytes of the module.
    In(Vec<u8>),
    /// The port hears no byte.
    Noise,
    /// A message out of the session.
    Say(Vec<u8>),
}

/// What a module does, each at a time that is counted from the moment in which the port is open.
#[derive(Clone, Default)]
struct Talk {
    events: Vec<(u64, Event)>,
    now: u64,
    session: Option<Session>,
}

#[derive(Clone, Copy)]
enum Session {
    /// There is no place for one more.
    Refused,
    /// It takes this many bytes and no more.
    Takes(usize),
}

impl Talk {
    /// A module that is connected.
    fn connected() -> Self {
        Self::default().after(10).speed(230_400).after(26)
    }

    fn open() -> Self {
        Self::connected().control(OPEN).after(5)
    }

    fn after(mut self, milliseconds: u64) -> Self {
        self.now += milliseconds;
        self
    }

    fn does(mut self, event: Event) -> Self {
        self.events.push((self.now, event));
        self
    }

    fn bytes(self, bytes: &[u8]) -> Self {
        self.does(Event::In(bytes.to_vec()))
    }

    fn frame(self, kind: u8, content: &[u8]) -> Self {
        self.bytes(&frame(kind, content))
    }

    fn beat(self) -> Self {
        self.frame(HEARTBEAT, &[])
    }

    fn status(self, status: u8) -> Self {
        self.frame(STATUS, &[status])
    }

    fn speed(self, speed: u32) -> Self {
        self.frame(SPEED, &speed.to_le_bytes())
    }

    fn control(self, control: u8) -> Self {
        self.frame(CONTROL, &[control])
    }

    fn data(self, data: &[u8]) -> Self {
        self.frame(DATA, &[&[data.len() as u8], data].concat())
    }

    fn noise(self) -> Self {
        self.does(Event::Noise)
    }

    fn say(self, message: &[u8]) -> Self {
        self.does(Event::Say(message.to_vec()))
    }
}

pub fn record(oracle: &mut Oracle, book: &mut Book) {
    let cases = settings().map(|(name, file)| {
        let settings: Settings =
            oracle.ask(&format!("expansion settings {}", quote(&file))).expect("it has no troubles");
        let mut case = Case::new(name);
        case.add("file", quote(&file));
        case.add("port", settings.port);
        case
    });
    book.write("expansion/settings", cases.into());

    let named = named().into_iter().map(|(name, talk)| (name.to_owned(), talk));
    let made_up = (0..how_many(80)).map(|number| (format!("made-up {number}"), made_up(&mut Chance::new(number + 1))));
    let cases = named.chain(made_up).filter_map(|(name, talk)| play(oracle, name, &talk)).collect();
    book.write("expansion/talks", cases);
}

fn settings() -> [(&'static str, Vec<u8>); 9] {
    let file = |mark, version, sum, port| vec![mark, version, sum, 0, 0, 0, 0, 0, port];
    [
        ("USART", file(0xEA, 0, 0, 0)),
        ("LPUART", file(0xEA, 0, 1, 1)),
        ("None", file(0xEA, 0, 2, 2)),
        ("a port that nobody knows", file(0xEA, 0, 9, 9)),
        ("no file", Vec::new()),
        ("half a file", file(0xEA, 0, 1, 1)[..8].to_vec()),
        ("another sum", file(0xEA, 0, 0, 1)),
        ("another mark", file(0xEB, 0, 1, 1)),
        ("another version", file(0xEA, 1, 1, 1)),
    ]
}

fn named() -> Vec<(&'static str, Talk)> {
    let long: Vec<u8> = (0..200).map(|number| number as u8).collect();
    let mut beats = Talk::connected();
    for _ in 0..5 {
        beats = beats.after(200).beat();
    }
    vec![
        ("nobody after the call", Talk::default()),
        ("a speed after 249 ms", Talk::default().after(249).speed(115_200)),
        ("a speed after 251 ms", Talk::default().after(251).speed(115_200)),
        ("a heartbeat before the speed", Talk::default().after(10).beat()),
        (
            "speeds that are too low and too high, and then one that is not",
            Talk::default()
                .after(10)
                .speed(9_599)
                .after(10)
                .speed(4_000_001)
                .after(10)
                .speed(0)
                .after(10)
                .speed(4_000_000),
        ),
        ("the lowest speed", Talk::default().after(10).speed(9_600).after(30).beat()),
        ("another speed later", Talk::connected().speed(115_200)),
        // What Momentum's own test of a module does, with other messages.
        (
            "the module that Momentum tests with",
            beats
                .after(10)
                .control(POWER_ON)
                .after(5)
                .control(OPEN)
                .after(5)
                .data(&message(&long[..9]))
                .after(3)
                .say(&message(&[8, 1]))
                .after(3)
                .status(0)
                .after(3)
                .data(&message(&long)[..64])
                .after(3)
                .data(&message(&long)[64..128])
                .after(3)
                .data(&message(&long)[128..192])
                .after(3)
                .data(&message(&long)[192..])
                .after(200)
                .beat()
                .after(5)
                .control(CLOSE)
                .after(5)
                .control(POWER_OFF),
        ),
        ("a long message out of the session", {
            let talk = Talk::open().say(&message(&long));
            (0..4).fold(talk, |talk, _| talk.after(2).status(0)).after(100).beat()
        }),
        ("two messages, and the module confirms late", {
            let talk = Talk::open().say(&message(&long[..5])).after(100).say(&message(&long[..90]));
            talk.after(100).status(0).after(240).status(0).after(240).status(0)
        }),
        ("two messages in the same moment", {
            let talk = Talk::open().say(&message(&long[..5])).say(&message(&long[..90]));
            (0..3).fold(talk, |talk, _| talk.after(2).status(0)).after(100).beat()
        }),
        ("the module says something while a long message goes out", {
            let talk = Talk::open().say(&message(&long)).data(&message(&long[..5]));
            let talk = talk.after(2).status(0).data(&message(&long[..70])[..64]).after(2);
            (0..3).fold(talk.data(&message(&long[..70])[64..]), |talk, _| talk.after(2).status(0)).after(100).beat()
        }),
        ("a message that is not confirmed, and nothing more to say", {
            let talk = Talk::open().say(&message(&long[..5]));
            (0..4).fold(talk, |talk, _| talk.after(200).beat())
        }),
        ("a message that is not confirmed, and more to say", {
            let talk = Talk::open().say(&message(&long[..5])).after(100).say(&message(&long[..5]));
            (0..4).fold(talk, |talk, _| talk.after(200).beat())
        }),
        ("the module confirms what nobody said", Talk::open().status(0).after(10).beat()),
        ("the module did not like it", Talk::open().say(&message(&long[..5])).after(10).status(1)),
        ("data with nothing in it", Talk::open().data(&[]).after(10).beat()),
        ("data without a session", Talk::connected().data(&[1, 2, 3])),
        ("a status without a session", Talk::connected().status(0)),
        ("a session is closed that was not open", Talk::connected().control(CLOSE)),
        ("a second session", Talk::open().control(OPEN)),
        ("5 V while a session is open", Talk::open().control(POWER_ON)),
        ("5 V are on when the module goes", Talk::connected().control(POWER_ON).after(100).beat()),
        ("a control that nobody knows", Talk::connected().control(4)),
        ("a status that nobody knows", Talk::open().status(3)),
        ("a status comes when its session is closed", {
            Talk::open().say(&message(&long[..5])).control(CLOSE).after(1).status(0).after(10).beat()
        }),
        ("a kind that nobody knows", Talk::connected().bytes(&[6])),
        ("zeros", Talk::connected().bytes(&[0, 0, 0])),
        ("data that is too long", Talk::open().bytes(&[DATA, 65])),
        ("a wrong checksum", Talk::connected().bytes(&[HEARTBEAT, 0])),
        ("noise between two frames", Talk::connected().beat().after(10).noise()),
        ("noise after the kind of a frame", Talk::connected().bytes(&[CONTROL]).after(1).noise()),
        ("noise in the middle of data", Talk::open().bytes(&frame(DATA, &[4, 1, 2, 3, 4])[..4]).after(1).noise()),
        ("a frame that stops after its kind", Talk::connected().bytes(&[CONTROL])),
        ("a frame that stops in the middle of its data", Talk::open().bytes(&frame(DATA, &[4, 1, 2, 3, 4])[..4])),
        ("a session that is refused", Talk { session: Some(Session::Refused), ..Talk::open().after(100).beat() }),
        (
            "a session that takes no more",
            Talk {
                session: Some(Session::Takes(40)),
                ..Talk::open().data(&long[..30]).after(5).data(&long[..30]).after(200).beat()
            },
        ),
    ]
}

/// A module that does what it may, and most of the time something goes wrong on the way.
fn made_up(chance: &mut Chance) -> Talk {
    let mut talk = Talk::default().after(1 + chance.below(200) as u64);
    while chance.is_one_in(5) {
        talk = talk.speed(chance.one_of(&[0, 1_200, 9_599, 4_000_001, u32::MAX])).after(1 + chance.below(200) as u64);
    }
    talk = talk.speed(chance.one_of(&[9_600, 115_200, 230_400, 921_600, 4_000_000])).after(25);
    let mut is_open = false;
    for _ in 0..chance.below(12) {
        talk = talk.after(1 + chance.below(220) as u64);
        talk = match (is_open, chance.below(8)) {
            (false, 0) => talk.control(POWER_ON),
            (false, 1) => talk.control(POWER_OFF),
            (true, 0) => {
                is_open = false;
                talk.control(CLOSE)
            }
            (false, 2..=5) => {
                is_open = true;
                talk.control(OPEN)
            }
            (true, 1..=3) => {
                let length = chance.one_of(&[0, 1, 5, 20, 63, 64]);
                talk.data(&chance.bytes(length))
            }
            (true, 4..=6) => {
                let length = chance.one_of(&[1, 3, 62, 63, 64, 130]);
                let message = message(&chance.bytes(length));
                let mut parts = message.len().div_ceil(64);
                let mut talk = talk.say(&message);
                if chance.is_one_in(4) {
                    talk = talk.say(&message);
                    parts *= 2;
                }
                // The last one can go without an answer, as long as nothing more is said.
                for _ in 0..parts - usize::from(chance.is_one_in(6)) {
                    talk = talk.after(1 + chance.below(40) as u64);
                    if chance.is_one_in(4) {
                        talk = talk.data(&message[..message.len().min(64)]).after(chance.below(2) as u64);
                    }
                    talk = talk.status(0);
                }
                talk
            }
            _ => talk.beat(),
        };
    }
    for _ in 0..chance.below(3) {
        damage(&mut talk, chance);
    }
    talk
}

fn damage(talk: &mut Talk, chance: &mut Chance) {
    let place = chance.below(talk.events.len());
    let pause = chance.one_of(&[30, 249, 250, 251, 400, 600]);
    let garbage_length = 1 + chance.below(8);
    match (chance.below(9), &mut talk.events[place]) {
        // All of it was lost already.
        (_, (_, Event::In(bytes))) if bytes.is_empty() => {}
        // A bit is wrong, or a byte is lost or comes twice.
        (0 | 1, (_, Event::In(bytes))) => {
            let byte = chance.below(bytes.len());
            bytes[byte] ^= 1 << chance.below(8);
        }
        (2, (_, Event::In(bytes))) => {
            bytes.remove(chance.below(bytes.len()));
        }
        (3, (_, Event::In(bytes))) => {
            let byte = chance.below(bytes.len());
            bytes.insert(byte, bytes[byte]);
        }
        (4, (at, _)) => {
            let at = *at;
            talk.events.insert(place, (at, Event::Noise));
        }
        // Someone pulls it out.
        (5, (_, Event::In(bytes))) => {
            bytes.truncate(chance.below(bytes.len()));
            talk.events.truncate(place + 1);
        }
        // It is slow, between two frames or in the middle of one.
        (6, _) => talk.events[place..].iter_mut().for_each(|(at, _)| *at += pause),
        (7, (at, Event::In(bytes))) => {
            let rest = bytes.split_off(chance.below(bytes.len()));
            let at = *at + pause;
            talk.events[place + 1..].iter_mut().for_each(|(at, _)| *at += pause);
            talk.events.insert(place + 1, (at, Event::In(rest)));
        }
        (_, (at, _)) => {
            let at = *at;
            talk.events.insert(place, (at, Event::In(chance.bytes(garbage_length))));
        }
    }
}

fn frame(kind: u8, content: &[u8]) -> Vec<u8> {
    let mut frame = [&[kind], content].concat();
    frame.push(frame.iter().fold(0, |sum, byte| sum ^ byte));
    frame
}

/// Messages start with their length, as protobuf writes it.
fn message(bytes: &[u8]) -> Vec<u8> {
    let length = bytes.len();
    let head = if length < 0x80 { vec![length as u8] } else { vec![length as u8 | 0x80, (length >> 7) as u8] };
    [&head, bytes].concat()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn play(oracle: &mut Oracle, name: String, talk: &Talk) -> Option<Case> {
    let mut case = Case::new(name);
    let (manners, takes) = match talk.session {
        None => ("opens", -1),
        Some(Session::Refused) => {
            case.add("session", "refused");
            ("refuses", -1)
        }
        Some(Session::Takes(bytes)) => {
            case.add("session", bytes);
            ("opens", bytes as i64)
        }
    };
    let mut question = format!("expansion talk {manners} {takes}");
    for (at, event) in &talk.events {
        let (key, value) = match event {
            Event::In(bytes) if bytes.is_empty() => continue,
            Event::In(bytes) => ("in", hex(bytes)),
            Event::Say(message) => ("say", hex(message)),
            Event::Noise => {
                question += &format!(" {at}:noise");
                case.add("noise", at);
                continue;
            }
        };
        question += &format!(" {at}:{key}:{value}");
        case.add(key, format!("{at} {value}"));
    }
    let talked: Talked = oracle.ask(&question).ok()?;
    let mut half: Option<String> = None;
    for did in &talked.did {
        let [at, Value::String(what), rest @ ..] = &did[..] else { panic!("{did:?} is not what happened") };
        let value = rest.first().map(|value| value.as_str().map_or_else(|| value.to_string(), str::to_owned));
        let mut value = value.unwrap_or_default();
        // A frame leaves in two parts, and the second one is the checksum.
        if what == "out" {
            match half.take() {
                Some(first) => value.insert_str(0, &first),
                None => {
                    half = Some(value);
                    continue;
                }
            }
        }
        case.add(what, format!("{at} {value}").trim_end());
    }
    Some(case)
}
