// SPDX-License-Identifier: GPL-3.0-only

//! The three small engines of the LP5562. Each runs a program of 16 commands that moves one color, by the clock of the
//! part, so a light breathes and fades while the processor sleeps. All of it is read in its data sheet, SNVS820B.

use oxiflipper_design::{Light, Stroke};

use crate::light::{MAP, Write};

/// How many commands an engine has room for.
const SLOTS: usize = 16;
/// How many ticks of its clock there are in a second. A command that only writes something takes one.
const TICKS: u32 = 2048;
/// How many of them the slower clock of a ramp or a wait has in a step.
const SLOW: u32 = 32;
/// The most steps in one command, and the most ticks for each of them.
const MOST_STEPS: u32 = 128;
const MOST_TICKS: u32 = 63;

const TO_START: u16 = 0;
const END: u16 = 0xc000;

/// How long the part takes to hear of another state of its engines, in milliseconds. It asks for 488 µs.
pub const SETTLES: u64 = 1;
/// Every engine stands still where it is, and then has nothing to do. Only after both can it get another program.
pub const HOLD: Write = [0x00, 0b1100_0000];
pub const IDLE: Write = [0x01, 0];
pub const LOAD: Write = [0x01, 0b01_01_01];
pub const READY: Write = [0x01, 0b10_10_10];
/// All of them begin at once.
pub const RUN: Write = [0x00, 0b1110_1010];
/// Red, green and blue go by the first, the second and the third, or by their registers.
pub const BY_ENGINE: Write = [MAP, 0b00_01_10_11];
pub const BY_REGISTER: Write = [MAP, 0];

/// What one engine does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Program {
    commands: [u16; SLOTS],
    count: usize,
}

impl Program {
    pub const DARK: Self = Self::of_two(set(0), END);

    const fn of_two(first: u16, second: u16) -> Self {
        let mut commands = [0; SLOTS];
        (commands[0], commands[1]) = (first, second);
        Self { commands, count: 2 }
    }

    /// Follows this light, where `peak` is how much of this color there is when it is full. There is none when it has
    /// more parts than the engine has room for.
    pub fn of(light: Light, peak: u8) -> Option<Self> {
        if peak == 0 {
            return Some(Self::DARK);
        }
        let comes_again = light.lasts() && light != Light::Steady;
        // The way back to the start takes a tick as well, and every engine has to come around at the same time.
        let mut writer = Writer { spent: u32::from(comes_again), ..Writer::from(0) };
        let mut milliseconds = 0;
        for Stroke { to, time } in light.strokes() {
            milliseconds += u32::from(time);
            writer.due = milliseconds * TICKS / 1000;
            writer.go((u16::from(to) * u16::from(peak) / u16::from(u8::MAX)) as u8);
            writer.wait();
        }
        if comes_again {
            writer.wait_exactly();
            writer.write(TO_START, 0);
        } else {
            writer.write(END, 1);
        }
        writer.end()
    }

    /// Goes out softly from here.
    pub fn fade(from: u8, milliseconds: u32) -> Self {
        let mut writer = Writer::from(from);
        writer.write(set(from), 1);
        writer.due = milliseconds * TICKS / 1000;
        writer.go(0);
        writer.write(END, 1);
        writer.end().unwrap_or(Self::DARK)
    }

    /// On for 10 ms and off for 78, again and again, as upstream does it in `lp5562_execute_blink`.
    pub fn blink(peak: u8) -> Self {
        let mut writer = Writer::from(0);
        for command in [set(peak), pause(false, 20), set(0), pause(true, 5), TO_START] {
            writer.write(command, 0);
        }
        writer.end().unwrap_or(Self::DARK)
    }

    /// What to write so that this engine has it, counted from 0: the register, and the commands that follow each other
    /// from there. It is the first so many of the bytes.
    pub fn bytes(&self, engine: u8) -> ([u8; 1 + 2 * SLOTS], usize) {
        let mut bytes = [0; _];
        bytes[0] = 0x10 + 0x20 * engine;
        for (place, command) in bytes[1..].as_chunks_mut::<2>().0.iter_mut().zip(self.commands) {
            place.copy_from_slice(&command.to_be_bytes());
        }
        (bytes, 1 + 2 * self.count)
    }
}

/// Sets how bright it is.
const fn set(level: u8) -> u16 {
    0x4000 | level as u16
}

struct Writer {
    commands: [u16; SLOTS],
    /// More than [`SLOTS`] when it does not fit.
    count: usize,
    level: u8,
    /// How many ticks have gone by after the last command, and how many should have. What a ramp or a slow wait cannot
    /// say exactly goes over to the next.
    spent: u32,
    due: u32,
}

impl Writer {
    const fn from(level: u8) -> Self {
        Self { commands: [0; SLOTS], count: 0, level, spent: 0, due: 0 }
    }

    fn end(self) -> Option<Program> {
        (self.count <= SLOTS).then_some(Program { commands: self.commands, count: self.count })
    }

    fn write(&mut self, command: u16, ticks: u32) {
        if let Some(place) = self.commands.get_mut(self.count) {
            *place = command;
        }
        self.count += 1;
        self.spent += ticks;
    }

    const fn left(&self) -> u32 {
        self.due.saturating_sub(self.spent)
    }

    /// To another level, in the time that is left. It is a jump when that is too short for a tick in each step.
    fn go(&mut self, to: u8) {
        let steps = u32::from(to.abs_diff(self.level));
        let is_down = to < self.level;
        self.level = to;
        if steps == 0 {
            return;
        }
        if steps == 1 || self.left() < steps {
            return self.write(set(to), 1);
        }
        let is_slow = self.left() / steps > MOST_TICKS;
        let unit = if is_slow { SLOW } else { 1 };
        let units = self.left() / unit;
        let each = (units / steps).min(MOST_TICKS - 1);
        // So many of them take one more, which is how it ends when it should.
        let longer = split(steps, (units - each * steps).min(steps));
        for (steps, each) in [(longer, each + 1), (steps - longer, each)] {
            let mut steps = steps;
            while steps != 0 {
                let part = steps.min(MOST_STEPS);
                self.write(ramp(is_slow, each, is_down, part), part * each * unit);
                steps -= part;
            }
        }
    }

    /// Waits for what is left, but for less than a step of the slower clock.
    fn wait(&mut self) {
        while self.left() >= SLOW {
            let steps = (self.left() / SLOW).min(MOST_TICKS);
            self.write(pause(true, steps), steps * SLOW);
        }
    }

    fn wait_exactly(&mut self) {
        self.wait();
        if self.left() != 0 {
            self.write(pause(false, self.left()), self.left());
        }
    }
}

/// How many of these steps go in the first of two commands, close to what was `wanted`. Neither may have more than
/// [`MOST_STEPS`], and one with a single step would be a wait.
fn split(steps: u32, wanted: u32) -> u32 {
    let least = steps.saturating_sub(MOST_STEPS).max(2);
    let most = MOST_STEPS.min(steps.saturating_sub(2));
    let between = if least <= most { wanted.clamp(least, most) } else { 0 };
    [0, steps, between].into_iter().min_by_key(|one| one.abs_diff(wanted)).unwrap_or(0)
}

const fn ramp(is_slow: bool, ticks: u32, is_down: bool, steps: u32) -> u16 {
    (is_slow as u16) << 14 | (ticks as u16) << 8 | (is_down as u16) << 7 | (steps - 1) as u16
}

const fn pause(is_slow: bool, ticks: u32) -> u16 {
    ramp(is_slow, ticks, false, 1)
}

#[cfg(test)]
mod tests {
    extern crate std;

    use std::{vec, vec::Vec};

    use oxiflipper_design::{Color, Cue, Signal, system};

    use super::*;
    use crate::light::mix;

    /// Runs a program as the data sheet says, and gives how bright it is after each tick, for so many rounds.
    fn run(program: Program, rounds: usize) -> Vec<u8> {
        let (mut level, mut seen, mut left) = (0u8, vec![], rounds);
        let mut at = 0;
        while left != 0 {
            let command = program.commands[at % SLOTS];
            at += 1;
            let low = command as u8;
            match command {
                TO_START => {
                    (at, left) = (0, left - 1);
                    seen.push(level);
                }
                END => {
                    seen.push(level);
                    break;
                }
                _ if command >> 8 == 0x40 => {
                    level = low;
                    seen.push(level);
                }
                _ => {
                    assert_eq!(command >> 15, 0, "{command:04x}");
                    let unit = if command >> 14 == 1 { SLOW } else { 1 };
                    let (ticks, steps) = (u32::from(command >> 8 & 63) * unit, low & 127);
                    assert_ne!(ticks, 0, "{command:04x} is no ramp");
                    for _ in 0..=steps {
                        level = match (steps, low >> 7) {
                            (0, _) => level,
                            (_, 0) => level.saturating_add(1),
                            _ => level.saturating_sub(1),
                        };
                        seen.extend((0..ticks).map(|_| level));
                    }
                }
            }
        }
        seen
    }

    fn all() -> impl Iterator<Item = (Light, Color)> {
        let patterns = Signal::ALL.map(Signal::pattern).into_iter().chain(Cue::ALL.map(Cue::pattern));
        let patterns = patterns.chain([system::ASKING, system::COMMAND]);
        patterns.map(|pattern| (pattern.light, pattern.color)).chain([(Light::CHARGING, Color::Red)])
    }

    /// The shell and the pictures go by [`Light::level`], and the person sees what the part does.
    #[test]
    fn the_part_shows_what_the_light_says() {
        /// In ticks, which is 50 ms: what a ramp of two commands cannot say exactly.
        const LATE: usize = 102;
        for (light, color) in all() {
            for peak in mix(color).into_iter().flat_map(|part| [10, 45, 100].map(|percent| part as u32 * percent / 100))
            {
                let program = Program::of(light, peak as u8);
                let seen = run(program.unwrap_or_else(|| panic!("{light:?} is too long at {peak}")), 1);
                for (age, wanted) in (0..light.length()).map(|age| (age, u32::from(light.level(age)) * peak / 255)) {
                    let tick = (age * TICKS / 1000) as usize;
                    let last = seen.last().copied().unwrap_or(0);
                    let near =
                        (tick.saturating_sub(LATE)..=tick + LATE).map(|at| seen.get(at).copied().unwrap_or(last));
                    let is_near = near.clone().any(|level| u32::from(level).abs_diff(wanted) <= 3);
                    assert!(
                        is_near,
                        "{light:?} at {peak} after {age} ms: {wanted}, not {near:?}",
                        near = near.collect::<Vec<_>>()
                    );
                }
            }
        }
    }

    /// Engines that came around at other times would change the color, more with every round.
    #[test]
    fn every_color_comes_around_at_the_same_time() {
        for (light, _) in all().filter(|(light, _)| light.lasts() && *light != Light::Steady) {
            for peak in 1..=u8::MAX {
                let ticks = Program::of(light, peak).map(|program| run(program, 1).len());
                assert_eq!(ticks, Some((light.length() * TICKS / 1000) as usize), "{light:?} at {peak}");
            }
        }
    }

    #[test]
    fn it_goes_out_from_wherever_it_is() {
        for from in 0..=u8::MAX {
            let seen = run(Program::fade(from, 160), 1);
            assert!(seen.first() == Some(&from) && seen.last() == Some(&0) && seen.len() < 420, "{from}: {seen:?}");
        }
    }
}
