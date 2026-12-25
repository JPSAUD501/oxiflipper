// SPDX-License-Identifier: GPL-3.0-only

use super::{DEGREE, GRAVITY, Motion, Setup, Vector, numbers, scaled};
use crate::bus::whole;
use crate::{Chip, Failed, LONGEST_READ, Step};

/// The bit that says that a register is read.
const READ: u8 = 0x80;
const LOOK_AGAIN: u32 = 500_000;
/// It measures 1000 times a second, and keeps what was not read yet.
const REST: u32 = 5_000;
/// How many bytes one sample has in the queue.
const PACKET: usize = 16;
/// How many samples come at once at the most.
pub(super) const BURST: usize = LONGEST_READ / PACKET;
/// The queue has room for no more than this, so another number is not the sensor.
const ROOM: u16 = 2048 / PACKET as u16 + 1;
/// After this many looks with nothing new, it does not measure any more.
const MOST_EMPTY: u8 = 20;

/// How many readings make the offset of the rotation, and how long after each other.
const STILL_SAMPLES: u8 = 64;
const STILL_REST: u32 = 2_000;
/// How far apart they are at the most when nobody moves it: 5 degrees per second. **Assumed**.
const STILL_SPREAD: i32 = 82;

/// The sensor of the Video Game Module.
///
/// It has to be still when it starts, for a fifth of a second, as it learns then what it says when nothing turns.
pub struct Icm42688p {
    at: At,
    empty: u8,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum IcmFact {
    /// It was moved while it learned, and learns again.
    KeepStill,
    Samples(Samples),
    Missing,
}

/// A few samples, a millisecond apart.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Samples {
    samples: [Motion; BURST],
    count: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum At {
    /// The steps of [`START`], one after the other.
    Start(usize),
    Still(Still),
    StillRest(Still),
    /// The bank of the offsets, and then their five registers.
    Offset {
        which: u8,
        offset: [i16; 3],
    },
    /// The steps of [`QUEUE`], one after the other.
    Queue(usize),
    Rest,
    Count,
    Take(usize),
    Again,
}

/// The readings of the rotation while nothing should turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Still {
    count: u8,
    sum: [i32; 3],
    least: [i16; 3],
    most: [i16; 3],
}

const START: [Setup; 11] = [
    Setup::Write(0x76, 0),
    Setup::Write(0x11, 1),
    Setup::Wait(1_000),
    Setup::Expect { register: 0x75, bits: 0xFF, value: 0x47 },
    // No interrupt, as nobody waits for one: the queue is asked.
    Setup::Write(0x65, 0),
    // The lowest byte first.
    Setup::Write(0x4C, 0),
    // Both sensors, with little noise. The rotation needs 45 ms to start.
    Setup::Write(0x4E, 0x0F),
    Setup::Wait(45_000),
    // Up to 16 g and 2000 degrees per second, 1000 times a second.
    Setup::Write(0x50, 6),
    Setup::Write(0x4F, 6),
    Setup::Wait(10_000),
];

const QUEUE: [Setup; 6] = [
    Setup::Write(0x76, 0),
    // The queue drops the oldest when it is full, and counts in samples.
    Setup::Write(0x16, 0x40),
    Setup::Write(0x4C, 0xC0),
    // Both sensors go in it, with the temperature.
    Setup::Write(0x5F, 0x63),
    Setup::Write(0x60, 1),
    Setup::Write(0x61, 0),
];

impl Samples {
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &Motion> {
        self.samples[..self.count].iter()
    }

    fn read(bytes: &[u8]) -> Self {
        let nothing = Motion { acceleration: Vector::ZERO, rotation: Vector::ZERO };
        let mut samples = Self { samples: [nothing; BURST], count: 0 };
        let (packets, _) = bytes.as_chunks::<PACKET>();
        for [header, packet @ ..] in packets.iter().take(BURST) {
            let [ax, ax2, ay, ay2, az, az2, gx, gx2, gy, gy2, gz, gz2, ..] = *packet;
            let acceleration = numbers([ax, ax2, ay, ay2, az, az2]);
            // The highest bit of the header is an empty queue, and the lowest number is one that was not measured.
            if header & 0x80 != 0 || acceleration.contains(&i16::MIN) {
                continue;
            }
            samples.samples[samples.count] = Motion {
                acceleration: scaled(acceleration, 16.0 / 32768.0 * GRAVITY),
                rotation: scaled(numbers([gx, gx2, gy, gy2, gz, gz2]), 2000.0 / 32768.0 * DEGREE),
            };
            samples.count += 1;
        }
        samples
    }
}

impl Still {
    const NEW: Self = Self { count: 0, sum: [0; 3], least: [i16::MAX; 3], most: [i16::MIN; 3] };

    fn add(&mut self, reading: [i16; 3]) {
        for (axis, value) in reading.into_iter().enumerate() {
            self.sum[axis] += i32::from(value);
            self.least[axis] = self.least[axis].min(value);
            self.most[axis] = self.most[axis].max(value);
        }
        self.count += 1;
    }

    /// What has to be added to each axis, in 32nds of a degree per second. None when it was moved.
    fn offset(&self) -> Option<[i16; 3]> {
        let is_still =
            self.least.iter().zip(&self.most).all(|(least, most)| i32::from(*most) - i32::from(*least) <= STILL_SPREAD);
        // One step of a reading is 125/2048 of a degree. The register has room for 64 degrees.
        let offset = self.sum.map(|sum| -(sum / i32::from(STILL_SAMPLES) * 125 / 64));
        (is_still && offset.iter().all(|offset| (-2048..2048).contains(offset)))
            .then(|| offset.map(|offset| offset as i16))
    }
}

impl Icm42688p {
    pub const fn new() -> Self {
        Self { at: At::Start(0), empty: 0 }
    }

    fn lose(&mut self) -> Option<IcmFact> {
        self.at = At::Again;
        Some(IcmFact::Missing)
    }
}

impl Default for Icm42688p {
    fn default() -> Self {
        Self::new()
    }
}

/// Three numbers of 12 bits in five bytes. What is left of the last one belongs to an offset of the acceleration, which
/// is zero.
fn packed([x, y, z]: [i16; 3]) -> [u8; 5] {
    let ([x_high, x], [y_high, y], [z_high, z]) = (x.to_be_bytes(), y.to_be_bytes(), z.to_be_bytes());
    [x, y_high << 4 | x_high & 0x0F, y, z, z_high & 0x0F]
}

impl Chip for Icm42688p {
    type Fact = IcmFact;

    fn address(&self) -> Option<u8> {
        None
    }

    fn step(&self) -> Step {
        match self.at {
            At::Start(which) => START[which].step(READ),
            At::Still(_) => Step::ask(0x25 | READ, 6),
            At::StillRest(_) => Step::Wait(STILL_REST),
            At::Offset { which: 0, .. } => Step::write([0x76, 4]),
            At::Offset { which, offset } => Step::write([0x76 + which, packed(offset)[usize::from(which) - 1]]),
            At::Queue(which) => QUEUE[which].step(READ),
            At::Rest => Step::Wait(REST),
            At::Count => Step::ask(0x2E | READ, 2),
            At::Take(count) => Step::ask(0x30 | READ, count * PACKET),
            At::Again => Step::Wait(LOOK_AGAIN),
        }
    }

    fn answer(&mut self, answer: Result<&[u8], Failed>) -> Option<IcmFact> {
        let Ok(bytes) = answer else { return self.lose() };
        self.at = match self.at {
            At::Start(which) if !START[which].accepts(bytes) => return self.lose(),
            At::Start(which) if which + 1 < START.len() => At::Start(which + 1),
            At::Start(_) => At::Still(Still::NEW),
            At::Still(mut still) => {
                let Some(reading) = whole(answer) else { return self.lose() };
                still.add(numbers(reading));
                At::StillRest(still)
            }
            At::StillRest(still) if still.count < STILL_SAMPLES => At::Still(still),
            At::StillRest(still) => match still.offset() {
                Some(offset) => At::Offset { which: 0, offset },
                None => {
                    self.at = At::Still(Still::NEW);
                    return Some(IcmFact::KeepStill);
                }
            },
            At::Offset { which, offset } if which < 5 => At::Offset { which: which + 1, offset },
            At::Offset { .. } => At::Queue(0),
            At::Queue(which) if which + 1 < QUEUE.len() => At::Queue(which + 1),
            At::Queue(_) => At::Rest,
            At::Rest => At::Count,
            At::Again => At::Start(0),
            At::Count => match whole(answer).map(u16::from_le_bytes) {
                Some(0) if self.empty < MOST_EMPTY => {
                    self.empty += 1;
                    At::Rest
                }
                Some(count @ 1..=ROOM) => {
                    self.empty = 0;
                    At::Take(usize::from(count).min(BURST))
                }
                _ => {
                    self.empty = 0;
                    return self.lose();
                }
            },
            At::Take(count) => {
                // What is left is taken at once, so that the queue does not grow.
                self.at = if count == BURST { At::Count } else { At::Rest };
                return Some(IcmFact::Samples(Samples::read(bytes)));
            }
        };
        None
    }

    fn off(&self) -> Option<Step> {
        // After a reset it sleeps.
        Some(Step::write([0x11, 1]))
    }
}
