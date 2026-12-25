// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_signal::{Carrier, Level, Pulse};

/// What a remote sends for one press.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Code {
    shape: &'static Shape,
    bytes: [u8; Self::MOST],
    count: usize,
}

/// How a maker sends bytes: a lead, a mark and a space for each bit, the lowest of a byte first, and a mark that ends it.
/// All lengths are in microseconds.
#[derive(PartialEq, Eq, Debug)]
pub(crate) struct Shape {
    pub lead: [u32; 2],
    pub mark: u32,
    pub zero: u32,
    pub one: u32,
    pub end: u32,
    /// How often the same goes out for one press, and the silence between two of them.
    pub times: usize,
    pub gap: u32,
}

/// The pulses of a code, with the silence that has to come before them.
#[derive(Clone, Debug)]
pub struct Playback {
    code: Code,
    /// Which comes next: the silence, and then each length.
    step: usize,
}

impl Code {
    pub const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };

    /// The longest is Hitachi's, with a timer.
    const MOST: usize = 27;

    /// How many lengths a code has at most: Mitsubishi's, which goes out twice.
    pub const LENGTHS: usize = 583;

    /// The silence before it, as before a recording in an `.ir` file.
    const SILENCE: u32 = 180_000;

    pub(crate) fn new(shape: &'static Shape, from: impl IntoIterator<Item = u8>) -> Self {
        let mut bytes = [0; Self::MOST];
        let count = bytes.iter_mut().zip(from).map(|(place, byte)| *place = byte).count();
        Self { shape, bytes, count }
    }

    /// What it says. In the air, the lowest bit of each byte is the first.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..self.count]
    }

    pub const fn play(&self) -> Playback {
        Playback { code: *self, step: 0 }
    }

    /// The same as a recording has it: how long each mark and each space is, in microseconds, from the first mark to the
    /// last. With [`CARRIER`](Self::CARRIER) that is what an infrared `Raw` is made of, to send it or to save it.
    pub fn lengths<'a>(&self, room: &'a mut [u32; Self::LENGTHS]) -> &'a [u32] {
        let lengths = (0..).map_while(|at| self.length(at));
        let count = room.iter_mut().zip(lengths).map(|(place, length)| *place = length).count();
        &room[..count]
    }

    fn length(&self, at: usize) -> Option<u32> {
        let Shape { lead, mark, zero, one, end, times, gap } = self.shape;
        let bits = 8 * self.count;
        let size = lead.len() + 2 * bits + 2;
        if at + 1 >= size * times {
            return None;
        }
        let at = at % size;
        if let Some(length) = lead.get(at) {
            return Some(*length);
        }
        let (bit, is_mark) = ((at - lead.len()) / 2, at.is_multiple_of(2));
        Some(match (bit < bits, is_mark) {
            (true, true) => *mark,
            (true, false) if self.bytes[bit / 8] >> (bit % 8) & 1 == 1 => *one,
            (true, false) => *zero,
            (false, true) => *end,
            (false, false) => *gap,
        })
    }
}

impl Iterator for Playback {
    type Item = Pulse;

    fn next(&mut self) -> Option<Pulse> {
        let pulse = match self.step.checked_sub(1) {
            None => Pulse::low(Code::SILENCE),
            Some(at) => {
                let level = if at.is_multiple_of(2) { Level::High } else { Level::Low };
                Pulse::new(level, self.code.length(at)?)
            }
        };
        self.step += 1;
        Some(pulse)
    }
}
