// SPDX-License-Identifier: GPL-3.0-only

//! Touch keys against Momentum's own code, on inputs that nobody chose. `cargo oracle ibutton`.
//!
//! Our reader and Momentum's get the same key to read and to write: the model that the oracle has of one.

mod shared;

use std::cell::RefCell;
use std::process::ExitCode;

use oxiflipper_golden::quote;
use oxiflipper_ibutton::{
    Blank, Copied, Copying, Cyfral, Dallas, Found, Host, Image, Job, Key, LARGEST, Metakom, Model, Protocol, Reading,
    Rom, Slave, Slot, Writing, Written,
};
use oxiflipper_oracle::{Difference, Oracle, Subject, Trouble, run, without_a_piece};
use oxiflipper_signal::Level;
use proptest::prelude::*;
use proptest::sample::{Index, select};
use serde::Deserialize;

use shared::{Reader, hear, hex, play, read, save, signed, unhex, unsigned};

fn main() -> ExitCode {
    run("ibutton", |run| {
        run.compare::<Files>();
        run.compare::<Sent>();
        run.compare::<Heard>();
        run.compare::<Talks>();
        run.compare::<Reads>();
        run.compare::<Writes>();
        run.compare::<Copies>();
    })
}

fn size(protocol: Protocol) -> usize {
    protocol.memory().map_or(0, |(_, size)| size)
}

fn file(key: Key, memory: &[u8]) -> String {
    quote(save(key, memory).as_bytes())
}

/// What `ibutton file` and `ibutton read` say.
#[derive(Deserialize)]
struct Opened {
    protocol: Option<String>,
    #[serde(default)]
    valid: bool,
    saved: Option<String>,
}

const ANY_IS_VALID: &str =
    "Momentum calls every Metakom and every non-specific key valid, and we say when its check is wrong";

/// Whether something else is where a space should be, after the name or between two bytes.
fn is_odd(line: &str) -> bool {
    let Some((name, value)) = line.split_once(':') else { return false };
    let Some(value) = value.strip_prefix(' ') else { return true };
    name.ends_with("Data") && value.trim_end().split(' ').any(|byte| byte.len() != 2)
}

/// A file, good or damaged: whether its key is right, and the file that saves it again.
struct Files;

#[derive(Clone, Debug)]
enum Damage {
    /// One line is there again after another one.
    Copy(Index, Index),
    Lose(Index),
    /// A character of a line is another one.
    Change(Index, Index, char),
    CutShort(Index),
    /// More at the end of a line.
    Append(Index, &'static str),
    /// Each line ends the way it does there.
    Windows,
    Insert(Index, &'static str),
}

impl Damage {
    fn any() -> impl Strategy<Value = Self> {
        let index = any::<Index>;
        prop_oneof![
            (index(), index()).prop_map(|(from, to)| Self::Copy(from, to)),
            index().prop_map(Self::Lose),
            Just(Self::Windows),
            (index(), index(), select(&['0', 'A', 'f', 'g', ' ', ':', '#'][..]))
                .prop_map(|(line, at, letter)| Self::Change(line, at, letter)),
            index().prop_map(Self::CutShort),
            (index(), select(&[" 00", " "][..])).prop_map(|(line, more)| Self::Append(line, more)),
            (index(), select(&["", "# Data: 01", "Data: 01 02 03 04 05 06 07 08", "Nothing: 1"][..]))
                .prop_map(|(line, more)| Self::Insert(line, more)),
        ]
    }

    fn apply(&self, lines: &mut Vec<String>) {
        if lines.is_empty() {
            return;
        }
        match self {
            Self::Copy(from, to) => {
                let line = from.get(lines).clone();
                lines.insert(to.index(lines.len()), line);
            }
            Self::Lose(line) => drop(lines.remove(line.index(lines.len()))),
            Self::Change(line, at, letter) => {
                let line = line.get_mut(lines);
                let mut letters: Vec<char> = line.chars().collect();
                if !letters.is_empty() {
                    *at.get_mut(&mut letters) = *letter;
                }
                *line = letters.into_iter().collect();
            }
            Self::CutShort(at) => {
                let line = lines.last_mut().expect("there is one");
                line.truncate(at.index(line.len() + 1));
            }
            Self::Append(line, more) => line.get_mut(lines).push_str(more),
            Self::Windows => {
                for line in lines.iter_mut().filter(|line| !line.ends_with('\r')) {
                    line.push('\r');
                }
            }
            Self::Insert(line, more) => lines.insert(line.index(lines.len()), (*more).to_owned()),
        }
    }
}

fn has_a_known_name(text: &str) -> bool {
    let is_known = |name: &str| {
        ["Dallas", "DSGeneric"].contains(&name) || Protocol::ALL.iter().any(|protocol| protocol.name() == name)
    };
    let names = |line: &str| line.starts_with("Protocol:") || line.starts_with("Key type:");
    text.lines()
        .filter(|line| names(line))
        .all(|line| line.split_once(": ").is_some_and(|(_, name)| is_known(name.trim_end_matches('\r'))))
}

impl Subject for Files {
    type Input = String;
    type Answer = Option<(String, bool, String)>;
    const NAME: &'static str = "files";
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[
        Difference {
            why: ANY_IS_VALID,
            is: |_, ours, theirs| match (ours, theirs) {
                (Some((name, false, ours)), Some((_, true, theirs))) => {
                    (name == "Metakom" || name == "(non-specific)") && ours == theirs
                }
                _ => false,
            },
        },
        Difference {
            why: "a line that no firmware writes is refused, where Momentum skips whatever is in the place of a space",
            is: |text, ours, _| ours.is_none() && text.lines().any(is_odd),
        },
        Difference {
            why: "a version is one number, and Momentum does not look at what is behind it",
            is: |text, ours, _| {
                let mut versions = text.lines().filter_map(|line| line.strip_prefix("Version: "));
                ours.is_none() && versions.any(|version| version.parse::<u32>().is_err())
            },
        },
    ];

    fn inputs() -> BoxedStrategy<Self::Input> {
        let key = (select(&Protocol::ALL[..]), any::<[u8; 8]>(), any::<u8>(), any::<bool>());
        (key, prop::collection::vec(Damage::any(), 0..3))
            .prop_map(|((protocol, number, fill, is_old), damages)| {
                let key = Key::by_hand(protocol, &number[..protocol.size()]).expect("it is as long as it has to be");
                // The large memory has nothing that the small ones do not have, and takes long.
                let memory: Vec<u8> = (0..LARGEST).map(|at| (at as u8).wrapping_mul(fill)).collect();
                let text = if is_old && protocol == Protocol::Dallas(Model::Generic) {
                    save(key, &[]).replace(protocol.name(), "DSGeneric")
                } else if is_old && size(protocol) == 0 {
                    let name = if matches!(protocol, Protocol::Dallas(_)) { "Dallas" } else { protocol.name() };
                    let digits: Vec<String> = number.iter().map(|byte| format!("{byte:02X}")).collect();
                    let digits = digits.join(" ");
                    format!("Filetype: Flipper iButton key\nVersion: 1\nKey type: {name}\nData: {digits}\n")
                } else {
                    save(key, &memory)
                };
                let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
                damages.iter().for_each(|damage| damage.apply(&mut lines));
                lines.iter().map(|line| format!("{line}\n")).collect::<String>()
            })
            .prop_filter("Momentum crashes, which says nothing and takes long", |text| has_a_known_name(text))
            .boxed()
    }

    fn ours(text: &Self::Input) -> Self::Answer {
        let mut memory = [0; LARGEST];
        let key = read(text, &mut memory).ok()?;
        Some((key.protocol().name().to_owned(), key.is_right(), save(key, &memory)))
    }

    fn theirs(oracle: &mut Oracle, text: &Self::Input) -> Result<Self::Answer, Trouble> {
        let opened: Opened = oracle.ask(&format!("ibutton file {}", quote(text.as_bytes())))?;
        Ok(opened.protocol.zip(opened.saved).map(|(protocol, saved)| (protocol, opened.valid, saved)))
    }

    fn shorter(text: &Self::Input) -> Vec<Self::Input> {
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        without_a_piece(&lines).into_iter().map(|lines| lines.concat()).collect()
    }
}

const CYCLES: i32 = 64;

fn sender() -> impl Strategy<Value = Key> {
    prop_oneof![
        any::<[u8; 2]>().prop_map(|number| Key::Cyfral(Cyfral(number))),
        any::<[u8; 4]>().prop_map(|number| Key::Metakom(Metakom(number))),
        any::<[u8; 4]>().prop_map(|number| {
            Key::Metakom(Metakom(number.map(|byte| byte ^ u8::from(byte.count_ones() % 2 == 1))))
        }),
    ]
}

fn sent(key: Key, rounds: usize) -> Vec<i32> {
    let encoder = match key {
        Key::Cyfral(key) => key.encoder(),
        Key::Metakom(key) => key.encoder(),
        Key::Dallas(_) => return Vec::new(),
    };
    play(encoder, rounds).into_iter().map(signed).collect()
}

/// The pulses of a key that sends by itself, to the nearest microsecond.
struct Sent;

impl Subject for Sent {
    type Input = Key;
    type Answer = Vec<i32>;
    const NAME: &'static str = "what is sent";
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[];

    fn inputs() -> BoxedStrategy<Self::Input> {
        sender().boxed()
    }

    fn ours(key: &Self::Input) -> Self::Answer {
        let mut sent = sent(*key, 3);
        // The last one goes on into the next round.
        sent.pop();
        sent
    }

    fn theirs(oracle: &mut Oracle, key: &Self::Input) -> Result<Self::Answer, Trouble> {
        #[derive(Deserialize)]
        struct Encoded {
            cycles: Vec<i32>,
        }
        let wanted = Self::ours(key).len();
        let steps = wanted + 10;
        let encoded: Encoded = oracle.ask(&format!("ibutton encode {} {steps}", file(*key, &[])))?;
        let rounded = |cycles: &i32| (cycles + cycles.signum() * CYCLES / 2) / CYCLES;
        Ok(encoded.cycles.iter().take(wanted).map(rounded).collect())
    }
}

/// The first key in a signal, which is good or was damaged on its way.
struct Heard;

#[derive(Clone, Debug)]
struct Signal {
    key: Key,
    pulses: Vec<i32>,
}

impl Subject for Heard {
    type Input = Signal;
    type Answer = Option<(String, String)>;
    const NAME: &'static str = "what is heard";
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[Difference {
        why: "a key is heard where Momentum hears nothing, and it is the one that was sent",
        is: |signal, ours, theirs| {
            theirs.is_none() && ours.as_ref().is_some_and(|(_, number)| *number == hex(signal.key.bytes()))
        },
    }];

    fn inputs() -> BoxedStrategy<Self::Input> {
        let damage = prop_oneof![
            2 => Just(None),
            1 => (any::<Index>(), select(&[-90, -50, -25, 25, 50, 100, 1000][..])).prop_map(Some),
        ];
        (sender(), 60..160i32, prop::collection::vec(-4..4i32, 400), 0..150usize, damage)
            .prop_map(|(key, percent, noise, skip, damage)| {
                let mut pulses: Vec<i32> = sent(key, 9)
                    .into_iter()
                    .zip(noise.into_iter().cycle())
                    .map(|(pulse, noise)| pulse * percent / 100 + noise)
                    .skip(skip)
                    .collect();
                // One more wrong bit can make a wrong check right, and then no answer is the right one.
                if let Some((at, by)) = damage.filter(|_| key.is_right()) {
                    let pulse = at.get_mut(&mut pulses);
                    *pulse += *pulse * by / 100;
                }
                Signal { key, pulses }
            })
            .boxed()
    }

    fn ours(signal: &Self::Input) -> Self::Answer {
        let heard = hear(signal.pulses.iter().copied().map(unsigned));
        heard.first().map(|key| (key.protocol().name().to_owned(), hex(key.bytes())))
    }

    fn theirs(oracle: &mut Oracle, signal: &Self::Input) -> Result<Self::Answer, Trouble> {
        #[derive(Deserialize)]
        struct Said {
            protocol: String,
            data: String,
        }
        #[derive(Deserialize)]
        struct Keys {
            keys: Vec<Said>,
        }
        let cycles: Vec<String> = signal.pulses.iter().map(|pulse| (pulse * CYCLES).to_string()).collect();
        let Keys { keys } = oracle.ask(&format!("ibutton decode {}", cycles.join(" ")))?;
        Ok(keys.into_iter().next().map(|key| (key.protocol, key.data)))
    }
}

/// What a reader hears from an emulated key.
struct Talks;

#[derive(Clone, Debug)]
struct Talk {
    key: Dallas,
    memory: Vec<u8>,
    /// Each one starts with a reset.
    sessions: Vec<String>,
}

impl Talk {
    fn sessions(key: Dallas) -> impl Strategy<Value = Vec<String>> {
        let number = hex(&key.rom.0);
        let after_the_number =
            |command: String| talk_to_the_memory(key.model).prop_map(move |talk| vec![command.clone(), talk]);
        let session = prop_oneof![
            1 => Just(vec!["write 33 read 8".to_owned()]),
            1 => (1..8usize).prop_map(|count| vec![format!("write 33 read {count}")]),
            1 => Just(vec![format!("search {number}")]),
            1 => any::<[u8; 8]>().prop_map(|other| vec![format!("search {}", hex(&other))]),
            1 => after_the_number("write 33 read 8".to_owned()),
            1 => after_the_number(format!("search {number}")),
            1 => after_the_number(format!("write 55{number}")),
            3 => after_the_number("write CC".to_owned()),
            1 => overdrive(key.model),
            // One that no key knows.
            1 => select(&["00", "69", "A5", "BB", "FF"][..])
                .prop_map(|command| vec![format!("write {command} read 1")]),
        ];
        prop::collection::vec(session.prop_map(|steps| format!("reset {}", steps.join(" "))), 1..5)
    }
}

/// What a reader can want of a key that listens to it.
fn talk_to_the_memory(model: Model) -> BoxedStrategy<String> {
    let last = size(Protocol::Dallas(model)) as u16;
    if last == 0 {
        return Just("read 2".to_owned()).boxed();
    }
    // Nobody asked for what a DS1971 says after its end: it goes round, and Momentum's does not.
    let is_eeprom = model == Model::Ds1971;
    let (length, places) = if is_eeprom { (1, 0..last) } else { (2, 0..last + 40) };
    let place = move |at: u16| hex(&at.to_le_bytes()[..length]);
    prop_oneof![
        4 => (places, 1..70u16).prop_map(move |(at, count)| {
            format!("write F0{} read {}", place(at), if is_eeprom { count.min(last - at) } else { count })
        }),
        1 => Just("read 3".to_owned()),
        1 => (0..last, any::<[u8; 3]>()).prop_map(move |(at, data)| format!("write 0F{}{}", place(at), hex(&data))),
    ]
    .boxed()
}

fn overdrive(model: Model) -> BoxedStrategy<Vec<String>> {
    if model != Model::Ds1996 {
        return Just(vec!["write 3C read 1".to_owned()]).boxed();
    }
    talk_to_the_memory(model).prop_map(|talk| vec![format!("write 3C fast {talk} slow")]).boxed()
}

/// How many answers a reader gets in these sessions.
fn answers(sessions: &[String]) -> usize {
    let is_heard = |word: &&str| ["reset", "read", "search"].contains(word);
    sessions.iter().flat_map(|session| session.split(' ')).filter(is_heard).count()
}

/// Whether the first session that differs is one of these.
fn differs_first(talk: &Talk, ours: &[String], theirs: &[String], is_one: impl Fn(&str) -> bool) -> bool {
    let Some(at) = ours.iter().zip(theirs).position(|(ours, theirs)| ours != theirs) else { return false };
    let ended = (0..talk.sessions.len()).find(|count| answers(&talk.sessions[..=*count]) > at);
    ended.is_some_and(|session| is_one(&talk.sessions[session]))
}

impl Subject for Talks {
    type Input = Talk;
    type Answer = Vec<String>;
    const NAME: &'static str = "what a reader hears from an emulated key";
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[
        Difference {
            why: "a key with a memory answers when it is called by its number, and Momentum's does not",
            is: |talk, ours, theirs| differs_first(talk, ours, theirs, |session| session.contains("write 55")),
        },
        Difference {
            why: "a key takes what a reader writes, and Momentum's hears the zeros in it as resets",
            is: |talk, ours, theirs| {
                let writes = talk.sessions.iter().position(|session| session.contains("write 0F"));
                let differs = ours.iter().zip(theirs).position(|(ours, theirs)| ours != theirs);
                writes.zip(differs).is_some_and(|(writes, differs)| differs >= answers(&talk.sessions[..writes]))
            },
        },
        Difference {
            why: "a key is quiet once a search went on with another one, and Momentum's goes on",
            is: |talk, ours, theirs| {
                let number = hex(&talk.key.rom.0);
                differs_first(talk, ours, theirs, |session| session.contains("search") && !session.contains(&number))
            },
        },
    ];

    fn inputs() -> BoxedStrategy<Self::Input> {
        const MODELS: &[Model] = &[Model::Ds1990, Model::Ds1420, Model::Ds1992, Model::Ds1996, Model::Ds1971];
        (select(MODELS), any::<[u8; 8]>(), any::<u8>())
            .prop_flat_map(|(model, number, fill)| {
                let key = Dallas::by_hand(model, number);
                let memory: Vec<u8> = (0..size(Protocol::Dallas(model)))
                    .map(|at| (at as u8).wrapping_mul(7).wrapping_add((at / 32) as u8) ^ fill)
                    .collect();
                Talk::sessions(key).prop_map(move |sessions| Talk { key, memory: memory.clone(), sessions })
            })
            .boxed()
    }

    fn ours(talk: &Self::Input) -> Self::Answer {
        let mut memory = talk.memory.clone();
        Reader::new(talk.key, &mut memory).talk(&talk.sessions.join(" "))
    }

    fn theirs(oracle: &mut Oracle, talk: &Self::Input) -> Result<Self::Answer, Trouble> {
        #[derive(Deserialize)]
        struct Said {
            reader: Vec<String>,
        }
        let file = file(Key::Dallas(talk.key), &talk.memory);
        let said: Said = oracle.ask(&format!("ibutton emulate {file} {}", talk.sessions.join(" ")))?;
        Ok(said.reader)
    }

    fn shorter(talk: &Self::Input) -> Vec<Self::Input> {
        let shorter = without_a_piece(&talk.sessions).into_iter();
        shorter.map(|sessions| Talk { sessions, ..talk.clone() }).collect()
    }
}

/// The key that the oracle has.
#[derive(Clone, Debug)]
struct Fob {
    kind: &'static str,
    rom: Rom,
    memory: Vec<u8>,
}

#[derive(Deserialize)]
struct After {
    rom: String,
    #[serde(default)]
    memory: String,
}

impl Fob {
    fn words(&self) -> String {
        format!("{} {} {}", self.kind, hex(&self.rom.0), hex(&self.memory)).trim_end().to_owned()
    }
}

impl After {
    /// With the zeros that the oracle leaves out at the end.
    fn memory(&self, size: usize) -> Vec<u8> {
        let mut memory = unhex(&self.memory);
        memory.resize(size, 0);
        memory
    }
}

/// Momentum takes its time at a key, and each of its microseconds is gone through here.
const SHARE: u32 = 20;

/// Carries out a slot, and says what is on the wire.
type Wire<'a> = &'a mut dyn FnMut(Slot) -> Level;

fn finish<J: Job<Outcome: Copy>>(host: &mut Host<J>, wire: Wire<'_>) -> J::Outcome {
    while let Some(slot) = host.slot() {
        host.saw(wire(slot));
    }
    *host.outcome().expect("there is no slot left")
}

thread_local! {
    /// The key that our reader talks to is in there, and [`Subject::ours`] gets no oracle.
    static KEY: RefCell<Oracle> = RefCell::new(Oracle::start());
}

/// Lets a reader of ours do something at that key. Gives what came out, and the key after it.
///
/// The oracle knows nothing between two questions, so it gets all the slots at once, and those depend on what is seen in
/// them. So they are worked out for a guess of that, and once more for what was really seen, until both are the same.
fn at_the_key<T>(fob: &Fob, mut guess: Vec<Level>, mut read: impl FnMut(Wire<'_>) -> T) -> (T, After) {
    #[derive(Deserialize)]
    struct Said {
        saw: String,
        key: After,
    }

    loop {
        let (mut slots, mut supposed) = (String::new(), Vec::new());
        let outcome = read(&mut |Slot { low, look, rest }| {
            let level = guess.get(supposed.len()).copied().filter(|_| look.is_some()).unwrap_or(Level::High);
            let look = look.map_or("-".to_owned(), |look| look.to_string());
            slots.push_str(&format!("{low}/{look}/{rest} "));
            supposed.push(level);
            level
        });
        let question = format!("ibutton slots {slots}key {}", fob.words());
        let said: Said = KEY.with_borrow_mut(|oracle| oracle.ask(&question)).expect("nothing of Momentum is in there");
        guess = said.saw.chars().map(|seen| if seen == '1' { Level::High } else { Level::Low }).collect();
        if guess == supposed {
            return (outcome, said.key);
        }
    }
}

/// What a reader of ours sees at our own key, as a first guess of what it sees at the one of the oracle.
fn at_our_key<T>(fob: &Fob, mut read: impl FnMut(Wire<'_>) -> T) -> Vec<Level> {
    let key = Dallas::of(fob.rom);
    let mut memory = fob.memory.clone();
    // A number can be the one of a key with a memory on a key that has none. Ones are what nobody says.
    memory.resize(size(Protocol::Dallas(key.model)), 0xFF);
    let mut key = Slave::new(key, &mut memory).expect("it has all of its memory");
    let mut seen = Vec::new();
    read(&mut |Slot { low, look, .. }| {
        let mut is_low = false;
        if low > 0 {
            let pulled = key.answer().map_or(low, |answer| answer.max(low));
            let presence = key.rose(pulled);
            presence.map(|presence| key.rose(presence.low));
            is_low = look.is_some() && (pulled > low || presence.is_some());
        }
        let level = if is_low { Level::Low } else { Level::High };
        seen.push(level);
        level
    });
    seen
}

/// Different in every part of it, and most of the time in two memories.
fn memory(model: Model, fill: u8) -> Vec<u8> {
    let size = size(Protocol::Dallas(model));
    (0..size).map(|at| (at as u8).wrapping_mul(fill) ^ (at / 32) as u8).collect()
}

/// The largest one takes long, so it is rare.
fn with_memory() -> impl Strategy<Value = (&'static str, Model)> {
    prop_oneof![
        20 => Just(("ds1992", Model::Ds1992)),
        20 => Just(("ds1971", Model::Ds1971)),
        1 => Just(("ds1996", Model::Ds1996)),
    ]
}

/// As a file has it.
fn spaced(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" ")
}

/// The same key, read by us and by Momentum: whether its number is right, and the file that saves it.
struct Reads;

impl Subject for Reads {
    type Input = Fob;
    type Answer = Option<(bool, String)>;
    const NAME: &'static str = "what is read from a key";
    const SHARE: u32 = SHARE;
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[
        Difference {
            why: ANY_IS_VALID,
            is: |_, ours, theirs| match (ours, theirs) {
                (Some((false, ours)), Some((true, theirs))) => ours == theirs && ours.contains("(non-specific)"),
                _ => false,
            },
        },
        Difference {
            why: "a key whose number starts with a zero is one too, and Momentum takes it for nothing",
            is: |fob, ours, theirs| {
                let is_it = |saved: &str| saved.contains(&format!("Rom Data: {}\n", spaced(&fob.rom.0)));
                fob.rom.family() == 0 && theirs.is_none() && ours.as_ref().is_some_and(|(_, saved)| is_it(saved))
            },
        },
    ];

    fn inputs() -> BoxedStrategy<Self::Input> {
        let kinds = prop_oneof![
            select(&[Model::Ds1990, Model::Ds1420, Model::Generic][..]).prop_map(|model| ("ds1990", model)),
            with_memory(),
        ];
        (kinds, any::<[u8; 8]>(), prop::bool::weighted(0.1), any::<u8>())
            .prop_map(|((kind, model), number, is_wrong, fill)| {
                let mut rom = Dallas::by_hand(model, number).rom.corrected();
                rom.0[7] ^= u8::from(is_wrong);
                Fob { kind, rom, memory: memory(model, fill) }
            })
            .boxed()
    }

    fn ours(fob: &Self::Input) -> Self::Answer {
        let read = |wire: Wire<'_>| {
            let mut memory = [0; LARGEST];
            let found = finish(&mut Host::new(Reading::new(&mut memory)), wire);
            (found, memory)
        };
        let ((found, memory), _) = at_the_key(fob, at_our_key(fob, read), read);
        match found {
            Found::Nothing => None,
            Found::Wrong(rom) => Some((false, save(Key::Dallas(Dallas::of(rom)), &memory))),
            Found::Whole(key) => Some((true, save(Key::Dallas(key), &memory))),
            Found::Part(key) => panic!("nobody took {key:?} away"),
        }
    }

    fn theirs(oracle: &mut Oracle, fob: &Self::Input) -> Result<Self::Answer, Trouble> {
        let opened: Opened = oracle.ask(&format!("ibutton read {}", fob.words()))?;
        Ok(opened.saved.map(|saved| (opened.valid, saved)))
    }
}

/// What `ibutton write` says.
#[derive(Deserialize)]
struct Wrote {
    written: bool,
    blank: After,
}

/// Whether a blank took a number, and the number that it has then.
struct Writes;

impl Subject for Writes {
    type Input = (Dallas, Fob);
    type Answer = (bool, String);
    const NAME: &'static str = "a number that is written to a blank";
    const SHARE: u32 = SHARE;
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[Difference {
        why: "a DS1420 also goes to a TM01x, which Momentum does not try",
        is: |(key, fob), ours, theirs| key.model == Model::Ds1420 && fob.kind == "tm01" && ours.0 && !theirs.0,
    }];

    fn inputs() -> BoxedStrategy<Self::Input> {
        const MODELS: &[Model] =
            &[Model::Ds1990, Model::Ds1420, Model::Ds1992, Model::Ds1996, Model::Ds1971, Model::Generic];
        const KINDS: &[&str] = &["rw1990.1", "rw1990.2", "tm01", "tm2004", "ds1990"];
        (select(MODELS), select(KINDS), any::<[u8; 8]>(), any::<[u8; 8]>())
            .prop_map(|(model, kind, number, before)| {
                (Dallas::by_hand(model, number), Fob { kind, rom: Rom(before).corrected(), memory: Vec::new() })
            })
            .boxed()
    }

    fn ours((key, fob): &Self::Input) -> Self::Answer {
        let (written, after) =
            at_the_key(fob, Vec::new(), |wire| finish(&mut Host::new(Writing::new(key.rom, key.model.blanks())), wire));
        match written {
            Written::As(blank) => assert_eq!(name(blank), fob.kind),
            Written::Refused(rom) => assert_eq!(hex(&rom.0), after.rom),
            Written::Gone => panic!("nobody took it away"),
        }
        (matches!(written, Written::As(_)), after.rom)
    }

    fn theirs(oracle: &mut Oracle, (key, fob): &Self::Input) -> Result<Self::Answer, Trouble> {
        let file = file(Key::Dallas(*key), &[0; LARGEST]);
        let wrote: Wrote = oracle.ask(&format!("ibutton write id {file} {}", fob.words()))?;
        Ok((wrote.written, wrote.blank.rom))
    }
}

const fn name(blank: Blank) -> &'static str {
    match blank {
        Blank::Rw1990_1 => "rw1990.1",
        Blank::Rw1990_2 => "rw1990.2",
        Blank::Tm2004 => "tm2004",
        Blank::Tm01x => "tm01",
    }
}

/// Whether a key took the memory of another one, and what it has then.
struct Copies;

impl Subject for Copies {
    /// The key that is copied, and the one that it goes to. That may be the wrong one.
    type Input = (Dallas, Vec<u8>, Fob);
    type Answer = (bool, String, Vec<u8>);
    const NAME: &'static str = "a memory that is copied to another key";
    const SHARE: u32 = SHARE;
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[Difference {
        why: "a key of another model keeps its memory, and Momentum writes over what is there",
        is: |(key, _, fob), ours, _| {
            let model = Model::of_family(fob.rom.family());
            model != key.model && *ours == (false, hex(&fob.rom.0), fob.memory.clone())
        },
    }];

    fn inputs() -> BoxedStrategy<Self::Input> {
        let same = with_memory().prop_map(|to| (to.1, to));
        let other = (with_memory(), with_memory()).prop_map(|(from, to)| (from.1, to));
        (prop_oneof![9 => same, 1 => other], any::<[u8; 8]>(), any::<[u8; 8]>(), any::<(u8, u8)>())
            .prop_map(|((model, (kind, other)), number, target, (fill, before))| {
                let rom = Dallas::by_hand(other, target).rom;
                let fob = Fob { kind, rom, memory: memory(other, before) };
                (Dallas::by_hand(model, number), memory(model, fill), fob)
            })
            .boxed()
    }

    fn ours((key, memory, fob): &Self::Input) -> Self::Answer {
        let copy = |wire: Wire<'_>| {
            let image = Image::new(Key::Dallas(*key), memory).expect("it has all of its memory");
            finish(&mut Host::new(Copying::new(image).expect("it has a memory")), wire)
        };
        let (copied, after) = at_the_key(fob, at_our_key(fob, copy), copy);
        let is_whole = match copied {
            Copied::Whole(rom) | Copied::Refused(rom) => {
                assert_eq!(rom, fob.rom);
                matches!(copied, Copied::Whole(_))
            }
            Copied::Other(rom) => {
                assert_eq!(rom, fob.rom);
                false
            }
            Copied::Nothing | Copied::Part(_) => panic!("nobody took it away"),
        };
        (is_whole, after.rom.clone(), after.memory(fob.memory.len()))
    }

    fn theirs(oracle: &mut Oracle, (key, memory, fob): &Self::Input) -> Result<Self::Answer, Trouble> {
        let file = file(Key::Dallas(*key), memory);
        let wrote: Wrote = oracle.ask(&format!("ibutton write copy {file} {}", fob.words()))?;
        Ok((wrote.written, wrote.blank.rom.clone(), wrote.blank.memory(fob.memory.len())))
    }
}
