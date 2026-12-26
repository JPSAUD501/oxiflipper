// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ibutton::{Image, Key, LARGEST};
use oxiflipper_kit::PULSES;
use oxiflipper_signal::{Level, Pulse};

/// As much as the largest key has, which is also as much as the most pulses take that an app gives at once.
pub type Memory = [u8; LARGEST];

/// The memory that is for one thing at a time.
pub(crate) struct Place<'m> {
    memory: &'m mut Memory,
    /// The memory is what this key has.
    key: Option<Key>,
}

/// What a [`Pulse`] takes.
const SIZE: usize = 4;

const _: () = assert!(PULSES * SIZE <= LARGEST);

const HIGH: u32 = 1 << 31;

pub(crate) fn pack(pulse: Pulse) -> [u8; SIZE] {
    (pulse.length() | if pulse.level() == Level::High { HIGH } else { 0 }).to_le_bytes()
}

pub(crate) fn unpack(bytes: [u8; SIZE]) -> Pulse {
    let bits = u32::from_le_bytes(bytes);
    Pulse::new(if bits & HIGH == 0 { Level::Low } else { Level::High }, bits & !HIGH)
}

impl<'m> Place<'m> {
    pub const fn new(memory: &'m mut Memory) -> Self {
        Self { memory, key: None }
    }

    /// For something else. What it had is gone.
    pub const fn empty(&mut self) -> &mut Memory {
        self.key = None;
        self.memory
    }

    /// False when there is no room for them.
    pub fn put(&mut self, at: usize, pulses: &[Pulse]) -> bool {
        let places = self.empty().as_chunks_mut().0.get_mut(at..at + pulses.len());
        places.map(|places| places.iter_mut().zip(pulses).for_each(|(place, pulse)| *place = pack(*pulse))).is_some()
    }

    /// The first so many pulses that were [put](Self::put) here.
    pub fn pulses(&self, count: usize) -> impl Iterator<Item = Pulse> + Clone {
        self.memory.as_chunks().0.iter().take(count).map(|bytes| unpack(*bytes))
    }

    /// The memory is what this key has from now on.
    pub const fn keep(&mut self, key: Key) {
        self.key = Some(key);
    }

    pub const fn key(&self) -> Option<Key> {
        self.key
    }

    pub fn image(&self) -> Option<Image<'_>> {
        Image::new(self.key?, self.memory)
    }

    /// The memory of the key that is here, for whoever is that key.
    pub fn of_key(&mut self) -> &mut [u8] {
        let size = self.key.and_then(|key| key.protocol().memory()).map_or(0, |(_, size)| size);
        &mut self.memory[..size]
    }
}
