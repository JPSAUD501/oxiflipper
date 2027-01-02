// SPDX-License-Identifier: GPL-3.0-only

//! What the dolphin can do, as an animator would write it down: for each part of it, where it is at a few moments. What is
//! between them comes from a curve that starts and ends softly. All of it is on top of how it floats anyway.

use oxiflipper_design::{Key, dolphin::Dolphin};

/// What of the dolphin a [`Point`] is about.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    /// In dots, to the right.
    Ahead,
    /// In dots, out of the water.
    Up,
    /// In degrees, as the parts of [`Dolphin`] that have these names.
    Heading,
    Bend,
    Tail,
    Nod,
    Fin,
    /// How much it beats with its tail, in degrees.
    Beat,
    /// How much it waves its fin, in degrees.
    Wave,
    /// How high it hops where it is, in dots.
    Hop,
    /// How wide it is seen while it turns around, in percent, and how much of its eye the lid covers.
    Width,
    Lid,
    /// Where it looks, in tenths of a dot of the pupil.
    LooksAhead,
    LooksUp,
    /// It smiles when this is 1.
    Glad,
}

/// Where a part is at one moment.
#[derive(Clone, Copy)]
struct Point {
    part: Part,
    /// In steps of [`STEP`].
    at: u8,
    much: i8,
}

/// So many milliseconds are one step.
const STEP: u16 = 40;

const fn steps(milliseconds: u16) -> u8 {
    assert!(milliseconds.is_multiple_of(STEP) && milliseconds / STEP <= 255);
    (milliseconds / STEP) as u8
}

/// For each part: when, and how much.
macro_rules! lines {
    ($($part:ident: $($at:literal => $much:literal),+;)+) => {
        &[$($(Point { part: Part::$part, at: steps($at), much: $much }),+),+]
    };
}

/// Something of it hits the water, or blows water out.
#[derive(Clone, Copy)]
pub struct Hit {
    at: u8,
    /// In dots from the middle of its body, and over the water.
    pub ahead: i8,
    pub over: u8,
    /// From 1 to 3.
    pub strength: u8,
}

const fn hit(at: u16, ahead: i8, strength: u8) -> Hit {
    Hit { at: steps(at), ahead, over: 0, strength }
}

pub struct Move {
    /// All the points of one part, one after the other, and then those of the next.
    lines: &'static [Point],
    pub hits: &'static [Hit],
    /// In milliseconds. After that all of it is as before.
    pub long: u32,
}

impl Hit {
    /// In milliseconds from the start of its move.
    pub fn at(&self) -> u32 {
        u32::from(self.at) * u32::from(STEP)
    }
}

/// How the dolphin is, with what no single picture of it has.
pub struct Pose {
    /// Its place is how far ahead and how far up it is from where it floats.
    pub dolphin: Dolphin,
    pub beat: f32,
    pub wave: f32,
    pub hop: f32,
    /// How glad it is, from 0 to 1.
    pub glad: f32,
}

impl Move {
    /// Adds how it is after this time.
    pub fn add(&self, pose: &mut Pose, time: u32) {
        for line in self.lines.chunk_by(|one, next| one.part == next.part) {
            let much = between(line, time);
            let dolphin = &mut pose.dolphin;
            let place = match line[0].part {
                Part::Ahead => &mut dolphin.at.0,
                Part::Up => &mut dolphin.at.1,
                Part::Heading => &mut dolphin.heading,
                Part::Bend => &mut dolphin.bend,
                Part::Tail => &mut dolphin.tail,
                Part::Nod => &mut dolphin.nod,
                Part::Fin => &mut dolphin.fin,
                Part::Beat => &mut pose.beat,
                Part::Wave => &mut pose.wave,
                Part::Hop => &mut pose.hop,
                Part::Glad => &mut pose.glad,
                Part::Width => {
                    dolphin.width *= much / 100.0;
                    continue;
                }
                // A lid that is down already stays there.
                Part::Lid => {
                    dolphin.eye.lid = dolphin.eye.lid.max(much / 100.0);
                    continue;
                }
                Part::LooksAhead => {
                    dolphin.eye.ahead += much / 10.0;
                    continue;
                }
                Part::LooksUp => {
                    dolphin.eye.up += much / 10.0;
                    continue;
                }
            };
            *place += much;
        }
    }
}

/// Before the first moment and after the last one it stays as it is there.
fn between(line: &[Point], time: u32) -> f32 {
    let now = time as f32 / f32::from(STEP);
    let mut before = None;
    for point in line {
        let (at, much) = (f32::from(point.at), f32::from(point.much));
        if at > now {
            return before.map_or(much, |(from, low)| low + (much - low) * soft((now - from) / (at - from)));
        }
        before = Some((at, much));
    }
    before.map_or(0.0, |(_, much)| much)
}

/// From 0 to 1, starting and ending softly.
pub fn soft(part: f32) -> f32 {
    let part = part.clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// The same, at its fastest from the start.
pub fn quick(part: f32) -> f32 {
    let left = 1.0 - part.clamp(0.0, 1.0);
    1.0 - left * left * left
}

/// It comes up from below, a little too far, and settles.
pub const COMES_UP: Move = Move {
    lines: lines![
        Up: 0 => -21, 360 => 5, 680 => -2, 1000 => 1, 1320 => 0;
        Heading: 0 => 30, 360 => 14, 680 => -5, 1000 => 1, 1320 => 0;
        Tail: 0 => -10, 360 => 14, 680 => -8, 1040 => 0;
        Fin: 0 => -20, 360 => 35, 720 => 0;
        Glad: 600 => 0, 640 => 1, 1640 => 1, 1680 => 0;
        Wave: 640 => 0, 840 => 18, 1400 => 18, 1680 => 0;
    ],
    hits: &[hit(80, 6, 2)],
    long: 1_720,
};

/// The first look after a sleep: it blinks, stretches up, and shakes the water off.
pub const WAKES: Move = Move {
    lines: lines![
        Lid: 0 => 100, 240 => 50, 440 => 90, 640 => 0;
        Up: 0 => -1, 400 => 5, 720 => -2, 1000 => 0;
        Nod: 0 => -4, 400 => 14, 640 => 10, 760 => -8, 880 => 9, 1000 => -7, 1120 => 5, 1280 => 0;
        Tail: 0 => 0, 400 => 16, 720 => -8, 1000 => 0;
        Glad: 1240 => 0, 1280 => 1, 2080 => 1, 2120 => 0;
        Wave: 1240 => 0, 1440 => 18, 1800 => 18, 2120 => 0;
    ],
    hits: &[hit(720, 0, 1)],
    long: 2_120,
};

/// It looks where the arrow was pressed, with all of its body, and is glad that somebody is there.
pub const fn looks(key: Key) -> &'static Move {
    match key {
        Key::Up => {
            &const {
                Move {
                    lines: lines![
                        LooksUp: 0 => 10, 880 => 10, 1040 => 0;
                        Nod: 0 => 0, 200 => 16, 800 => 14, 1120 => 0;
                        Up: 0 => 0, 240 => 4, 800 => 3, 1160 => -1, 1440 => 0;
                        Glad: 1080 => 0, 1120 => 1, 1920 => 1, 1960 => 0;
                        Wave: 1040 => 0, 1240 => 18, 1640 => 18, 1960 => 0;
                    ],
                    hits: &[],
                    long: 1_960,
                }
            }
        }
        Key::Down => {
            &const {
                Move {
                    lines: lines![
                        LooksUp: 0 => -20, 880 => -20, 1040 => 0;
                        Nod: 0 => 0, 200 => -16, 800 => -14, 1120 => 0;
                        Up: 0 => 0, 240 => -4, 800 => -3, 1160 => 1, 1440 => 0;
                        Tail: 0 => 0, 280 => 14, 800 => 10, 1120 => 0;
                        Glad: 1080 => 0, 1120 => 1, 1920 => 1, 1960 => 0;
                        Wave: 1040 => 0, 1240 => 18, 1640 => 18, 1960 => 0;
                    ],
                    hits: &[hit(160, 16, 1)],
                    long: 1_960,
                }
            }
        }
        Key::Left => {
            &const {
                Move {
                    lines: lines![
                        LooksAhead: 0 => -20, 880 => -20, 1040 => 0;
                        Nod: 0 => 0, 240 => 10, 800 => 9, 1120 => 0;
                        Bend: 0 => 0, 240 => -22, 800 => -20, 1120 => 0;
                        Ahead: 0 => 0, 320 => -7, 880 => -6, 1440 => 0;
                        Glad: 1080 => 0, 1120 => 1, 1920 => 1, 1960 => 0;
                        Wave: 1040 => 0, 1240 => 18, 1640 => 18, 1960 => 0;
                    ],
                    hits: &[],
                    long: 1_960,
                }
            }
        }
        Key::Right | Key::Ok | Key::Back => {
            &const {
                Move {
                    lines: lines![
                        LooksAhead: 0 => 10, 880 => 10, 1040 => 0;
                        Ahead: 0 => 0, 280 => 8, 880 => 7, 1440 => 0;
                        Heading: 0 => 0, 200 => -5, 560 => 2, 880 => 0;
                        Beat: 0 => 0, 120 => 16, 480 => 10, 880 => 0;
                        Glad: 1080 => 0, 1120 => 1, 1920 => 1, 1960 => 0;
                        Wave: 1040 => 0, 1240 => 18, 1640 => 18, 1960 => 0;
                    ],
                    hits: &[hit(200, 22, 1)],
                    long: 1_960,
                }
            }
        }
    }
}

/// Down into the water, to leap out of it.
pub const DIVES: Move = Move {
    lines: lines![
        Ahead: 0 => 0, 400 => 12;
        Up: 0 => 0, 120 => 3, 400 => -34;
        Heading: 0 => 0, 120 => 6, 400 => -45;
        Tail: 0 => 0, 200 => 20, 400 => 10;
    ],
    hits: &[hit(200, 18, 1)],
    long: 400,
};

/// It breathes out through the top of its head, and sinks a little after that.
pub const BLOWS: Move = Move {
    lines: lines![
        Up: 0 => 0, 480 => 3, 760 => 3, 1240 => -2, 1880 => 0;
        Nod: 0 => 0, 480 => 9, 880 => 9, 1480 => 0;
        LooksUp: 280 => 0, 320 => 10, 1520 => 10, 1560 => 0;
        Lid: 1840 => 0, 1920 => 100, 2000 => 100, 2080 => 0;
    ],
    hits: &[Hit { at: steps(600), ahead: 5, over: 18, strength: 2 }],
    long: 2_120,
};

/// Behind it, ahead, and back at the person.
pub const LOOKS_AROUND: Move = Move {
    lines: lines![
        LooksAhead: 0 => 0, 40 => -20, 1360 => -20, 1400 => 10, 2680 => 10, 2720 => 0;
        LooksUp: 1360 => 0, 1400 => 10, 2680 => 10, 2720 => 0;
        Nod: 0 => 0, 280 => 7, 1240 => 6, 1640 => 3, 2600 => 4, 2960 => 0;
        Bend: 0 => 0, 320 => -14, 1240 => -12, 1640 => 0;
        Lid: 1280 => 0, 1360 => 90, 1440 => 0, 2640 => 0, 2720 => 90, 2800 => 0;
    ],
    hits: &[],
    long: 2_960,
};

/// A few beats ahead, and the water carries it back.
pub const SWIMS: Move = Move {
    lines: lines![
        Beat: 0 => 0, 360 => 18, 1560 => 18, 2200 => 0;
        Ahead: 0 => 0, 280 => -3, 1600 => 15, 2200 => 16, 4800 => 0;
        Heading: 0 => 0, 280 => 5, 800 => -4, 1600 => 1, 2200 => 0;
        LooksAhead: 0 => 0, 40 => 10, 1800 => 10, 1840 => 0;
    ],
    hits: &[hit(760, 20, 1), hit(1400, 20, 1)],
    long: 4_800,
};

/// Under the water, and up again a little further back.
pub const DIPS: Move = Move {
    lines: lines![
        Up: 0 => 0, 280 => 4, 880 => -32, 1440 => -30, 1880 => 5, 2200 => -2, 2520 => 1, 2840 => 0;
        Heading: 0 => 0, 280 => 10, 880 => -48, 1000 => -48, 1440 => 38, 1880 => 14, 2200 => -5, 2520 => 0;
        Ahead: 0 => 0, 280 => -2, 880 => 14, 1440 => -12, 1880 => -8, 3240 => 0;
        Tail: 0 => 0, 280 => -10, 600 => 24, 880 => 0, 1880 => 14, 2200 => -8, 2560 => 0;
        Glad: 2000 => 0, 2040 => 1, 2960 => 1, 3000 => 0;
    ],
    hits: &[hit(480, 20, 2), hit(1600, -4, 2)],
    long: 3_240,
};

/// Its tail goes up, waits, and comes down flat on the water.
pub const SLAPS: Move = Move {
    lines: lines![
        Tail: 0 => 0, 560 => 56, 1080 => 62, 1200 => -20, 1520 => 10, 1880 => 0;
        Heading: 0 => 0, 560 => -6, 1080 => -7, 1200 => 5, 1520 => -1, 1880 => 0;
        Up: 0 => 0, 560 => -4, 1080 => -4, 1240 => 3, 1600 => 0;
        LooksAhead: 200 => 0, 240 => -20, 1200 => -20, 1240 => 0;
        Glad: 1240 => 0, 1280 => 1, 2280 => 1, 2320 => 0;
    ],
    hits: &[hit(1200, -36, 3)],
    long: 2_320,
};

/// Around, to see what is on the other side, and back.
pub const TURNS: Move = Move {
    lines: lines![
        Width: 0 => 100, 640 => -100, 3400 => -100, 4040 => 100;
        Up: 0 => 0, 320 => -3, 640 => 1, 960 => 0, 3400 => 0, 3720 => -3, 4040 => 1, 4360 => 0;
        Nod: 960 => 0, 1240 => 8, 2200 => 8, 2560 => 0;
        LooksUp: 1160 => 0, 1200 => 10, 2320 => 10, 2360 => 0;
        Beat: 0 => 0, 320 => 12, 960 => 0, 3400 => 0, 3720 => 12, 4360 => 0;
    ],
    hits: &[hit(320, 0, 1), hit(3720, 0, 1)],
    long: 4_360,
};

/// The first thing in the morning.
pub const STRETCHES: Move = Move {
    lines: lines![
        Lid: 0 => 40, 480 => 100, 1880 => 100, 2080 => 0, 2320 => 90, 2480 => 0;
        Bend: 0 => 0, 880 => -44, 1640 => -48, 2160 => 0;
        Nod: 0 => 0, 880 => 14, 1640 => 16, 2160 => -4, 2520 => 0;
        Up: 0 => 0, 880 => -4, 1640 => -4, 2160 => -2, 2520 => 0;
        Fin: 0 => 0, 880 => 45, 1640 => 45, 2160 => 0;
        Glad: 2560 => 0, 2600 => 1, 3600 => 1, 3640 => 0;
    ],
    hits: &[hit(2040, 4, 1)],
    long: 3_640,
};

/// It sees something fly over it, from behind, and likes it.
pub const FOLLOWS: Move = Move {
    lines: lines![
        LooksAhead: 280 => 0, 320 => -20, 1000 => -20, 1040 => 0, 1360 => 0, 1400 => 10, 2120 => 10, 2160 => 0;
        LooksUp: 280 => 0, 320 => 10, 1640 => 10, 1680 => -10, 2120 => -10, 2160 => 0;
        Nod: 320 => 0, 800 => 14, 1200 => 18, 1800 => -4, 2320 => 0;
        Glad: 2160 => 0, 2200 => 1, 3800 => 1, 3840 => 0;
        Wave: 2160 => 0, 2360 => 18, 3400 => 18, 3800 => 0;
        Hop: 2160 => 0, 2400 => 3, 3200 => 3, 3800 => 0;
    ],
    hits: &[],
    long: 3_840,
};

/// It falls asleep, not at the first try. Then it stays like this.
pub const DOZES: Move = Move {
    lines: lines![
        Lid: 0 => 0, 1000 => 50, 1400 => 20, 2600 => 70, 2880 => 40, 4000 => 100;
        Nod: 0 => 0, 1000 => -5, 1400 => -1, 2600 => -8, 2880 => -2, 4000 => -7;
        Up: 1400 => 0, 4000 => -2;
        Tail: 1400 => 0, 4000 => -6;
    ],
    hits: &[],
    long: 4_000,
};

/// Again and again, for as long as something is wrong: it looks at the thing, and at the person, and gives it a push.
pub const WORRIES: Move = Move {
    lines: lines![
        LooksAhead: 0 => 10, 2000 => 10, 2040 => 0, 3560 => 0, 3600 => 10, 5000 => 10;
        LooksUp: 0 => -10, 2000 => -10, 2040 => 0, 3560 => 0, 3600 => -10, 5000 => -10;
        Nod: 0 => -6, 1920 => -6, 2320 => 4, 3400 => 4, 3800 => -6, 5000 => -6;
        Ahead: 0 => 0, 3800 => 0, 4080 => -3, 4320 => 5, 4600 => 2, 5000 => 0;
        Beat: 3800 => 0, 4120 => 14, 4600 => 0;
    ],
    hits: &[hit(4320, 22, 1)],
    long: 5_000,
};
/// When it pushes, and how long the thing takes to come back.
pub const PUSHES: (u32, u32) = (4_280, 700);

/// Something good is said, for as long as it is.
pub const REJOICES: Move = Move {
    lines: lines![
        Glad: 0 => 1;
        Beat: 0 => 10;
        Wave: 0 => 18;
        Hop: 0 => 3;
    ],
    hits: &[],
    long: u32::MAX,
};
