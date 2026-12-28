// SPDX-License-Identifier: GPL-3.0-only

//! The text of a film: one thing on each line, in the order in which it happens. `films/README.md` says what there is.

use std::{
    iter,
    str::{FromStr, SplitWhitespace},
};

use oxiflipper_design::{Key, Turn};
use oxiflipper_ibutton::Rom;
use oxiflipper_infrared::{Message, Protocol};
use oxiflipper_rfid::Card;
use oxiflipper_ui::BadCard;

/// How long a finger is on a key for a press, and how long it is off after that. In milliseconds. Assumed: a person who
/// knows the way presses about five times in a second.
const TAP: u32 = 80;
const APART: u32 = 120;

pub struct Script {
    pub lines: Vec<Line>,
}

pub struct Line {
    pub number: usize,
    /// It is only for who holds the device like this.
    only: Option<Turn>,
    pub act: Act,
}

impl Line {
    pub fn is_for(&self, turn: Turn) -> bool {
        // Who holds it in the left hand sees the same as in landscape.
        self.only.is_none_or(|only| (only == Turn::Portrait) == (turn == Turn::Portrait))
    }
}

pub enum Act {
    /// A setting by its whole name, as the file of the settings has it.
    Set(String, String),
    /// A screen by its name, or a file by its path.
    Open(String),
    /// The device was off, and somebody turned it on.
    Start,
    /// The first time that it is on.
    Welcome,
    Down(Key),
    Up(Key),
    Wait(u32),
    /// This screen has to be on by now, or the film is about something else than its script says.
    Screen(String),
    /// The film begins here. What came before was the way to it.
    Film,
    /// All of it is about this app of the store, and not about the device.
    App(String),
    Event(Event),
}

/// Something that comes from outside.
pub enum Event {
    /// A remote sends this to the device.
    Remote(Message),
    /// The remote of a gate does, with this in 24 bits.
    Gate(u64),
    /// What is on the back of the device, where it reads badges of 125 kHz.
    Badge(Badge),
    /// A contact key is held to the pins, or taken away.
    ContactKey(Option<Rom>),
    /// The device is held to a reader while it is a contact key.
    ContactReader,
    Cable(bool),
    /// In percent.
    Battery(u8),
    /// None when nobody ever set the clock.
    Time(Option<(u8, u8)>),
    Card(Slot),
    /// A package with this name is in the folder for updates.
    Package(String),
    /// Something that the device says by itself: `alarm`, or what is wrong with the battery.
    Comes(String),
    /// The dolphin has this level, and is this angry.
    Dolphin(u8, u8),
}

pub enum Badge {
    Card(Card),
    /// One that has nothing on it yet.
    Blank,
    Away,
}

pub enum Slot {
    In,
    Out,
    Bad(BadCard),
}

impl Script {
    /// The error says the line.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut lines = Vec::new();
        for (number, line) in (1..).zip(text.lines()) {
            let line = line.split_once('#').map_or(line, |(line, _)| line).trim();
            if line.is_empty() {
                continue;
            }
            let (only, rest) = match line.split_once(": ") {
                Some((held, rest)) => (Some(turn(held).ok_or_else(|| format!("line {number}: {held}?"))?), rest),
                None => (None, line),
            };
            let acts = acts(rest).map_err(|problem| format!("line {number}: {problem}"))?;
            lines.extend(acts.into_iter().map(|act| Line { number, only, act }));
        }
        Ok(Self { lines })
    }

    /// The app of the store that it is about, if it is about one.
    pub fn app(&self) -> Option<&str> {
        self.lines.iter().find_map(|line| if let Act::App(id) = &line.act { Some(id.as_str()) } else { None })
    }
}

/// A way to hold the device, by the name that it has in the files.
pub fn turn(name: &str) -> Option<Turn> {
    Some(match name {
        "landscape" => Turn::Landscape,
        "portrait" => Turn::Portrait,
        "left" => Turn::LeftHanded,
        _ => return None,
    })
}

/// A line can be more than one thing, such as a key that goes down and up again.
fn acts(line: &str) -> Result<Vec<Act>, String> {
    let mut words = line.split_whitespace();
    let what = words.next().unwrap_or_default();
    let one = match what {
        "press" => {
            let mut keys: Vec<Key> = Vec::new();
            for word in words {
                // A number is for the key before it.
                match (word.strip_prefix('x').and_then(|times| times.parse::<usize>().ok()), keys.last().copied()) {
                    (Some(times), Some(last)) => keys.extend(iter::repeat_n(last, times.saturating_sub(1))),
                    _ => keys.push(key(word)?),
                }
            }
            let press = |key| [Act::Down(key), Act::Wait(TAP), Act::Up(key), Act::Wait(APART)];
            return if keys.is_empty() {
                Err("which key?".into())
            } else {
                Ok(keys.into_iter().flat_map(press).collect())
            };
        }
        "hold" => {
            let (key, time) = (key(next(&mut words)?)?, number(&mut words)?);
            over(words)?;
            return Ok(vec![Act::Down(key), Act::Wait(time), Act::Up(key), Act::Wait(APART)]);
        }
        "set" => {
            let name = next(&mut words)?.to_owned();
            return Ok(vec![Act::Set(name, words.collect::<Vec<_>>().join(" "))]);
        }
        // A path may have spaces.
        "open" => return Ok(vec![Act::Open(words.collect::<Vec<_>>().join(" "))]),
        "start" => Act::Start,
        "welcome" => Act::Welcome,
        "film" => Act::Film,
        "down" => Act::Down(key(next(&mut words)?)?),
        "up" => Act::Up(key(next(&mut words)?)?),
        "wait" => Act::Wait(number(&mut words)?),
        "screen" => Act::Screen(next(&mut words)?.to_owned()),
        "app" => Act::App(next(&mut words)?.to_owned()),
        _ => Act::Event(event(what, &mut words)?),
    };
    over(words)?;
    Ok(vec![one])
}

fn event(what: &str, words: &mut SplitWhitespace<'_>) -> Result<Event, String> {
    Ok(match what {
        "remote" => {
            let name = next(words)?;
            let protocol = Protocol::named(name).ok_or_else(|| format!("no remote has the protocol {name}"))?;
            let message = Message::new(protocol, number(words)?, number(words)?);
            Event::Remote(message.ok_or("the protocol has no room for that")?)
        }
        "gate" => {
            let key = next(words)?;
            Event::Gate(u64::from_str_radix(key, 16).map_err(|_| format!("{key} is no hexadecimal number"))?)
        }
        "badge" => Event::Badge(match next(words)? {
            "away" => Badge::Away,
            "blank" => Badge::Blank,
            name => {
                let protocol = oxiflipper_rfid::Protocol::named(name).ok_or_else(|| format!("no badge is a {name}"))?;
                let data = bytes(next(words)?).ok_or("the data of a badge has two digits for each byte")?;
                Badge::Card(Card::new(protocol, &data).ok_or("a badge of that kind has other data")?)
            }
        }),
        "key" => Event::ContactKey(match next(words)? {
            "away" => None,
            number => Some(rom(number).ok_or_else(|| format!("{number} is not the number of a key"))?),
        }),
        "reader" => Event::ContactReader,
        "cable" => Event::Cable(match next(words)? {
            "in" => true,
            "out" => false,
            other => return Err(format!("the cable goes in or out, and not {other}")),
        }),
        "battery" => Event::Battery(number(words)?),
        "time" => Event::Time(match next(words)? {
            "never" => None,
            time => {
                let parts = time.split_once(':').and_then(|(hour, minute)| {
                    Some((hour.parse().ok().filter(|hour| *hour < 24)?, minute.parse().ok().filter(|at| *at < 60)?))
                });
                Some(parts.ok_or_else(|| format!("{time} is no time"))?)
            }
        }),
        "card" => Event::Card(match next(words)? {
            "in" => Slot::In,
            "out" => Slot::Out,
            "bad" => Slot::Bad(BadCard::FileSystem),
            other => return Err(format!("a card is in, out or bad, and not {other}")),
        }),
        "package" => Event::Package(words.by_ref().collect::<Vec<_>>().join(" ")),
        "comes" => Event::Comes(next(words)?.to_owned()),
        "dolphin" => Event::Dolphin(number(words)?, number(words)?),
        _ => return Err(format!("nothing is called {what}")),
    })
}

fn next<'a>(words: &mut SplitWhitespace<'a>) -> Result<&'a str, String> {
    words.next().ok_or_else(|| "something is missing at the end".into())
}

fn number<T: FromStr>(words: &mut SplitWhitespace<'_>) -> Result<T, String> {
    let word = next(words)?;
    word.parse().map_err(|_| format!("{word} is not a number for this"))
}

fn over(mut words: SplitWhitespace<'_>) -> Result<(), String> {
    words.next().map_or(Ok(()), |word| Err(format!("{word} is too much")))
}

fn key(name: &str) -> Result<Key, String> {
    let key = Key::ALL.into_iter().find(|key| format!("{key:?}").eq_ignore_ascii_case(name));
    key.ok_or_else(|| format!("no key is called {name}"))
}

fn rom(number: &str) -> Option<Rom> {
    bytes(number)?.try_into().ok().map(Rom)
}

fn bytes(digits: &str) -> Option<Vec<u8>> {
    let pair = |at| digits.get(at..at + 2).and_then(|pair| u8::from_str_radix(pair, 16).ok());
    (0..digits.len()).step_by(2).map(pair).collect()
}
