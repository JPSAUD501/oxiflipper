// SPDX-License-Identifier: GPL-3.0-only

//! The codes against Momentum's own, on messages and on damaged signals that nobody chose. `cargo oracle infrared`.

use std::process::ExitCode;

use oxiflipper_infrared::{Decoder, Encoder, Found, Message, Protocol, SILENCE};
use oxiflipper_oracle::{Difference, Oracle, Subject, Trouble, run, without_a_piece};
use oxiflipper_signal::{Decoder as _, Encoder as _, Level, Pulse};
use proptest::prelude::*;
use serde::Deserialize;

fn main() -> ExitCode {
    run("infrared", |run| {
        run.compare::<Sent>();
        run.compare::<Heard>();
    })
}

#[derive(Deserialize)]
struct Frames {
    frames: Vec<Vec<i32>>,
}

#[derive(Deserialize)]
struct Messages {
    messages: Vec<Said>,
}

#[derive(Deserialize)]
struct Said {
    protocol: String,
    address: u32,
    command: u32,
    repeat: bool,
}

fn any_message() -> impl Strategy<Value = Message> {
    (prop::sample::select(Protocol::ALL.as_slice()), any::<u32>(), any::<u32>()).prop_map(
        |(protocol, address, command)| {
            let mask = |bits: u32| u32::MAX >> (32 - bits);
            let message = Message::new(
                protocol,
                address & mask(protocol.address_bits()),
                command & mask(protocol.command_bits()),
            );
            message.expect("the numbers fit")
        },
    )
}

fn signed(pulse: Pulse) -> i32 {
    let length = pulse.length() as i32;
    if pulse.level() == Level::High { length } else { -length }
}

/// The code, and what goes out while the key is held, or when it is pressed again.
struct Sent;

/// How many times the key is held on.
const HELD: usize = 3;

impl Subject for Sent {
    type Input = (Message, bool);
    type Answer = Vec<Vec<i32>>;
    const NAME: &'static str = "what is sent";
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[];

    fn inputs() -> BoxedStrategy<Self::Input> {
        (any_message(), any::<bool>()).boxed()
    }

    fn ours((message, is_next_press): &Self::Input) -> Self::Answer {
        let mut encoder = Encoder::new(message, *is_next_press);
        let mut codes = vec![encoder.by_ref().map(signed).collect()];
        for _ in 0..HELD {
            encoder.again();
            codes.push(encoder.by_ref().map(signed).collect());
        }
        codes
    }

    fn theirs(oracle: &mut Oracle, (message, is_next_press): &Self::Input) -> Result<Self::Answer, Trouble> {
        let (name, address, command) = (message.protocol().name(), message.address(), message.command());
        let presses = 1 + u32::from(*is_next_press);
        let question = format!("infrared encode {name} {address} {command} {} {presses}", 1 + HELD);
        let Frames { mut frames } = oracle.ask(&question)?;
        // Momentum ends some codes with a space. We send it as a part of the silence before the next one.
        let mut space = 0;
        for frame in &mut frames {
            frame[0] += space;
            space = frame.pop_if(|last| *last < 0).unwrap_or(0);
        }
        Ok(frames)
    }
}

/// The messages in a signal, which is good or was damaged on its way.
struct Heard;

#[derive(Clone, Debug)]
enum Damage {
    /// The clock of the remote, in percent.
    Clock(i32),
    /// A receiver makes the marks longer and the spaces shorter, or the reverse.
    Marks(i32),
    Lose(prop::sample::Index),
    Add(prop::sample::Index, i32),
    Change(prop::sample::Index, i32),
}

impl Damage {
    fn any() -> impl Strategy<Value = Self> {
        let length = || {
            prop_oneof![
                1..20_000,
                prop::sample::select(&[444, 560, 600, 888, 1200, 1690, 2400, 4500, 9000, 26_001][..])
            ]
        };
        prop_oneof![
            (60..=140).prop_map(Self::Clock),
            (-400..=400).prop_map(Self::Marks),
            any::<prop::sample::Index>().prop_map(Self::Lose),
            (any::<prop::sample::Index>(), length()).prop_map(|(at, length)| Self::Add(at, length)),
            (any::<prop::sample::Index>(), length()).prop_map(|(at, length)| Self::Change(at, length)),
        ]
    }

    fn apply(&self, pulses: &mut Vec<i32>) {
        match self {
            Self::Clock(percent) => pulses.iter_mut().for_each(|pulse| *pulse = *pulse * percent / 100),
            // Both levels move the same way, because a space is negative.
            Self::Marks(longer) => {
                pulses.iter_mut().for_each(|pulse| {
                    let moved = *pulse + longer;
                    *pulse = if moved.signum() == pulse.signum() { moved } else { pulse.signum() };
                });
            }
            Self::Lose(at) if !pulses.is_empty() => {
                pulses.remove(at.index(pulses.len()));
            }
            Self::Lose(_) => {}
            Self::Add(at, length) => {
                let at = at.index(pulses.len() + 1);
                let sign = if at.is_multiple_of(2) { -1 } else { 1 };
                pulses.insert(at, sign * length);
            }
            Self::Change(at, length) => {
                if !pulses.is_empty() {
                    let at = at.index(pulses.len());
                    pulses[at] = pulses[at].signum() * length;
                }
            }
        }
    }
}

/// Two pulses of the same level in a row are one, as in the air.
fn merged(pulses: impl IntoIterator<Item = i32>) -> Vec<i32> {
    let mut merged: Vec<i32> = Vec::new();
    for pulse in pulses.into_iter().filter(|pulse| *pulse != 0) {
        match merged.last_mut() {
            Some(last) if last.signum() == pulse.signum() => *last += pulse,
            _ => merged.push(pulse),
        }
    }
    merged
}

fn found(protocol: Protocol, address: u32, command: u32, is_repeat: bool) -> Found {
    Found { message: Message::new(protocol, address, command).expect("the numbers fit"), is_repeat }
}

/// Momentum never says the highest bit of a command of RC5X.
fn with_highest_bit(found: &Found) -> Found {
    let message = &found.message;
    let command = message.command() | if message.protocol() == Protocol::Rc5X { 0x40 } else { 0 };
    self::found(message.protocol(), message.address(), command, found.is_repeat)
}

/// The longest space that does not end a code for Momentum, of the protocols where ours is shorter.
fn longest_space(protocol: Protocol) -> Option<i32> {
    match protocol {
        Protocol::Sirc | Protocol::Sirc15 | Protocol::Sirc20 => Some(9_000),
        Protocol::Pioneer => Some(26_000),
        _ => None,
    }
}

/// We hear a code of SIRC or Pioneer end at a space that is too short for Momentum. Everything else is the same, and
/// nothing that Momentum hears is missing.
fn only_more_held(pulses: &[i32], ours: &[Found], theirs: &[Found]) -> bool {
    let mut left = theirs.iter().map(with_highest_bit).peekable();
    let is_right = ours.iter().all(|found| {
        let is_too_short = |space: i32| pulses.iter().any(|pulse| (-space..=-5_001).contains(pulse));
        left.next_if_eq(found).is_some() || longest_space(found.message.protocol()).is_some_and(is_too_short)
    });
    is_right && left.next().is_none()
}

impl Subject for Heard {
    type Input = Vec<i32>;
    type Answer = Vec<Found>;
    const NAME: &'static str = "what is heard";
    const ON_PURPOSE: &'static [Difference<Self::Input, Self::Answer>] = &[
        Difference {
            why: "a command of RC5X has its highest bit, which Momentum loses",
            is: |_, ours, theirs| *ours == theirs.iter().map(with_highest_bit).collect::<Vec<_>>(),
        },
        Difference {
            why: "a held key of SIRC with many ones, or of Pioneer, is heard each time, and by Momentum only once",
            is: |pulses, ours, theirs| only_more_held(pulses, ours, theirs),
        },
    ];

    fn inputs() -> BoxedStrategy<Self::Input> {
        let sent = (any_message(), any::<bool>(), 1..4_usize).prop_map(|(message, is_next_press, times)| {
            let mut encoder = Encoder::new(&message, is_next_press);
            let mut pulses = Vec::new();
            for time in 0..times {
                if time > 0 {
                    encoder.again();
                }
                pulses.extend(encoder.by_ref().map(signed));
            }
            pulses
        });
        let damaged = (sent, prop::collection::vec(Damage::any(), 0..4)).prop_map(|(mut pulses, damages)| {
            damages.iter().for_each(|damage| damage.apply(&mut pulses));
            pulses
        });
        prop::collection::vec(damaged, 1..4).prop_map(|signals| merged(signals.concat())).boxed()
    }

    fn ours(pulses: &Self::Input) -> Self::Answer {
        let mut decoder = Decoder::default();
        let mut found = Vec::new();
        for pulse in pulses {
            let pulse = Pulse::new(if *pulse > 0 { Level::High } else { Level::Low }, pulse.unsigned_abs());
            if pulse.length() > SILENCE {
                found.extend(decoder.silence());
            }
            found.extend(decoder.feed(pulse));
        }
        found.extend(decoder.silence());
        found
    }

    fn theirs(oracle: &mut Oracle, pulses: &Self::Input) -> Result<Self::Answer, Trouble> {
        let words: Vec<String> = pulses.iter().map(i32::to_string).collect();
        let heard: Messages = oracle.ask(&format!("infrared decode {}", words.join(" ")))?;
        let found = heard.messages.into_iter().map(|Said { protocol, address, command, repeat }| {
            found(Protocol::named(&protocol).expect("we know it too"), address, command, repeat)
        });
        Ok(found.collect())
    }

    fn shorter(pulses: &Self::Input) -> Vec<Self::Input> {
        without_a_piece(pulses).into_iter().map(merged).filter(|shorter| shorter.len() < pulses.len()).collect()
    }
}
