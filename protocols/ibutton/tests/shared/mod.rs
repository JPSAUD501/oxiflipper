// SPDX-License-Identifier: GPL-3.0-only

//! What our tests and the live comparison with Momentum both need.

use oxiflipper_edges::Key as Contact;
use oxiflipper_files::{Error, Header, Writer, parts};
use oxiflipper_ibutton::{Dallas, Decoder, Encoder, Hold, Image, KINDS, Key, KeyReader, Memory, Slave};
use oxiflipper_signal::{Decoder as _, Encoder as _, Level, Pulse};

pub fn read(text: &str, memory: &mut Memory) -> Result<Key, Error> {
    let mut header = Header::new(KINDS);
    let (mut memory, mut reader, mut key) = (Some(memory), None, None);
    parts(text.as_bytes(), |part| {
        match &mut reader {
            None => {
                let version = header.read(&part)?.map(|(_, version)| version);
                reader = version.and_then(|version| Some(KeyReader::new(version, memory.take()?)));
            }
            Some(reader) => key = key.or(reader.read(&part)?),
        }
        Ok::<(), Error>(())
    })?;
    let missing = || match &reader {
        None => Error { line: 0, fault: header.missing().expect("it did not end") },
        Some(reader) => reader.finish().expect("a file without a key has something wrong"),
    };
    key.ok_or_else(missing)
}

pub fn save(key: Key, memory: &[u8]) -> String {
    let image = Image::new(key, memory).expect("the memory is large enough");
    let mut writer = Writer::new(image.lines());
    let mut text = String::new();
    let mut piece = [0; 100];
    loop {
        match writer.fill(&mut piece) {
            0 => return text,
            length => text.push_str(str::from_utf8(&piece[..length]).expect("it is ASCII")),
        }
    }
}

/// Several rounds, as the wire has them.
pub fn play(mut encoder: Encoder, rounds: usize) -> Vec<Pulse> {
    let mut pulses: Vec<Pulse> = Vec::new();
    for _ in 0..rounds {
        for pulse in encoder.by_ref() {
            match pulses.last_mut() {
                Some(last) if last.level() == pulse.level() => {
                    *last = Pulse::new(last.level(), last.length() + pulse.length());
                }
                _ => pulses.push(pulse),
            }
        }
        encoder.again();
    }
    pulses
}

pub fn hear(pulses: impl IntoIterator<Item = Pulse>) -> Vec<Key> {
    let mut decoder = Decoder::new();
    pulses.into_iter().filter_map(|pulse| decoder.feed(pulse)).collect()
}

pub fn signed(pulse: Pulse) -> i32 {
    let length = pulse.length() as i32;
    if pulse.level() == Level::High { length } else { -length }
}

pub fn unsigned(length: i32) -> Pulse {
    Pulse::new(if length > 0 { Level::High } else { Level::Low }, length.unsigned_abs())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

pub fn unhex(digits: &str) -> Vec<u8> {
    (0..digits.len()).step_by(2).map(|at| u8::from_str_radix(&digits[at..at + 2], 16).expect("it is hex")).collect()
}

/// A reader at our emulated key, that pulls the wire for these times.
pub struct Reader<K> {
    pub key: K,
    pub one: u32,
    pub zero: u32,
    pub reset: u32,
}

impl<'a> Reader<Slave<'a>> {
    pub fn new(key: Dallas, memory: &'a mut [u8]) -> Self {
        Self::at(Slave::new(key, memory).expect("it has all of its memory"))
    }
}

impl<K: Contact> Reader<K> {
    pub fn at(key: K) -> Self {
        Self { key, one: 1, zero: 60, reset: 480 }
    }

    pub fn reset(&mut self) -> Option<Hold> {
        let hold = self.key.rose(self.reset);
        if let Some(hold) = hold {
            assert_eq!(self.key.rose(hold.low), None);
        }
        hold
    }

    pub fn write_bit(&mut self, bit: bool) {
        let low = if bit { self.one } else { self.zero };
        self.key.rose(self.key.answer().unwrap_or(0).max(low));
    }

    pub fn read_bit(&mut self) -> bool {
        let hold = self.key.answer();
        self.key.rose(hold.unwrap_or(0).max(self.one));
        hold.is_none()
    }

    pub fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            (0..8).for_each(|bit| self.write_bit(byte >> bit & 1 == 1));
        }
    }

    pub fn read(&mut self, count: usize) -> Vec<u8> {
        (0..count).map(|_| (0..8).fold(0, |byte, bit| byte | u8::from(self.read_bit()) << bit)).collect()
    }

    /// Does the steps of `ibutton emulate`, which the README of the oracle has, and says what it hears.
    pub fn talk(&mut self, steps: &str) -> Vec<String> {
        const REGULAR: [u32; 3] = [6, 60, 480];
        const OVERDRIVE: [u32; 3] = [1, 8, 70];

        [self.one, self.zero, self.reset] = REGULAR;
        let mut heard = Vec::new();
        let mut words = steps.split_whitespace();
        while let Some(step) = words.next() {
            let mut word = || words.next().expect("the step says what");
            match step {
                "reset" => heard.push(if self.reset().is_some() { "somebody" } else { "nobody" }.to_owned()),
                "write" => self.write(&unhex(word())),
                "read" => heard.push(hex(&self.read(word().parse().expect("it is a number")))),
                "search" => {
                    self.write(&[0xF0]);
                    let (mut rom, mut opposite) = ([0; 8], [0; 8]);
                    for (place, wanted) in unhex(word()).into_iter().enumerate() {
                        for bit in 0..8 {
                            rom[place] |= u8::from(self.read_bit()) << bit;
                            opposite[place] |= u8::from(self.read_bit()) << bit;
                            self.write_bit(wanted >> bit & 1 == 1);
                        }
                    }
                    heard.push(format!("{} {}", hex(&rom), hex(&opposite)));
                }
                "fast" => [self.one, self.zero, self.reset] = OVERDRIVE,
                "slow" => [self.one, self.zero, self.reset] = REGULAR,
                _ => panic!("a reader does not know {step}"),
            }
        }
        heard
    }
}
