// SPDX-License-Identifier: GPL-3.0-only

//! What the person saw, with the time of each picture, and what can be said about it without looking.

use std::fmt;

use oxiflipper_design::{Color, Frame, Key, Turn};
use oxiflipper_parts::keys::Closed;

/// Pictures that are no further apart than this belong to one motion, in milliseconds.
const ONE_MOTION: u32 = 200;
/// So many of a kind are named, and the others only counted.
const NAMED: usize = 6;

/// How the device looked from one moment on.
#[derive(Clone)]
pub struct Shot {
    /// In milliseconds since the film began.
    pub at: u32,
    pub frame: Frame,
    pub turn: Turn,
    /// The light beside the display.
    pub lamp: Option<Color>,
    /// The light of the display itself.
    pub is_lit: bool,
    /// The keys that a finger is on, by where they are on the device.
    pub keys: Closed,
    /// The display was given this picture, also when it is the same as before.
    pub is_drawn: bool,
}

impl Shot {
    /// A frame knows more than its dots.
    fn has_the_dots_of(&self, other: &Self) -> bool {
        self.frame.strips().eq(other.frame.strips())
    }

    pub fn shows_the_same(&self, other: &Self) -> bool {
        self.has_the_dots_of(other) && self.is_lit == other.is_lit && self.turn == other.turn
    }
}

/// How the device looks now.
pub struct Look {
    /// What the display was given just now. Without anything new it keeps what it has.
    pub picture: Option<Frame>,
    pub turn: Turn,
    pub lamp: Option<Color>,
    pub is_lit: bool,
    pub keys: Closed,
}

/// A key that went down.
pub struct Press {
    pub key: Key,
    pub down: u32,
    pub up: Option<u32>,
    /// The screen that was on.
    pub screen: String,
}

#[derive(Default)]
pub struct Reel {
    shots: Vec<Shot>,
    presses: Vec<Press>,
    /// When something vibrated or played.
    felt: Vec<u32>,
    end: u32,
}

impl Reel {
    pub fn shots(&self) -> &[Shot] {
        &self.shots
    }

    pub const fn end(&self) -> u32 {
        self.end
    }

    /// Notes how the device looks, when that is something else than before or was drawn again. Before the first picture
    /// there is nothing to see.
    pub fn see(&mut self, at: u32, look: Look) {
        self.end = self.end.max(at);
        let Look { picture, turn, lamp, is_lit, keys } = look;
        let is_drawn = picture.is_some();
        let last = self.shots.last();
        // A picture turns with the device, and what the display still has does not.
        let Some((frame, turn)) =
            picture.map(|frame| (frame, turn)).or(last.map(|last| (last.frame.clone(), last.turn)))
        else {
            return;
        };
        let is_news = |last: &Shot| is_drawn || last.is_lit != is_lit || last.lamp != lamp || last.keys != keys;
        if last.is_none_or(is_news) {
            self.shots.push(Shot { at, frame, turn, lamp, is_lit, keys, is_drawn });
        }
    }

    pub fn goes_on_until(&mut self, now: u32) {
        self.end = self.end.max(now);
    }

    pub fn feels(&mut self, at: u32) {
        self.felt.push(at);
    }

    pub fn down(&mut self, key: Key, at: u32, screen: String) {
        self.presses.push(Press { key, down: at, up: None, screen });
    }

    pub fn up(&mut self, key: Key, at: u32) {
        if let Some(press) = self.presses.iter_mut().rev().find(|press| press.key == key && press.up.is_none()) {
            press.up = Some(at);
        }
    }

    /// Only what is between these two moments, which then begins at 0.
    pub fn cut(mut self, from: u32, to: u32) -> Self {
        let first = self.shots.iter().rposition(|shot| shot.at <= from).unwrap_or(0);
        self.shots.drain(..first);
        self.shots.retain(|shot| shot.at < to);
        self.shots.iter_mut().for_each(|shot| shot.at = shot.at.saturating_sub(from));
        self.presses.retain(|press| (from..to).contains(&press.down));
        for press in &mut self.presses {
            press.down -= from;
            press.up = press.up.map(|up| up - from);
        }
        self.felt.retain(|at| (from..to).contains(at));
        self.felt.iter_mut().for_each(|at| *at -= from);
        self.end = self.end.min(to).saturating_sub(from);
        self
    }

    pub fn facts(&self) -> Facts {
        let mut facts = Facts { end: self.end, ..Facts::default() };
        // When something that a person sees or feels changed.
        let mut answers = self.felt.clone();
        let mut last_change = None;
        for pair in self.shots.windows(2) {
            let [before, now] = pair else { continue };
            let is_another = !before.shows_the_same(now);
            if is_another {
                answers.push(now.at);
            }
            if before.has_the_dots_of(now) {
                if now.is_drawn {
                    facts.same.push(now.at);
                }
            } else {
                facts.pictures += 1;
                // Between two steps of one motion, each picture that is the same is a step where nothing moved.
                if let Some(last) = last_change
                    && now.at - last <= ONE_MOTION
                {
                    let still = facts.same.iter().filter(|at| (last..now.at).contains(at));
                    facts.still.extend(still.copied().collect::<Vec<_>>());
                }
                last_change = Some(now.at);
            }
        }
        answers.sort_unstable();
        for (at, press) in self.presses.iter().enumerate() {
            let next = self.presses.get(at + 1).map_or(self.end, |next| next.down);
            let first = answers.iter().copied().find(|answer| *answer >= press.down);
            let up = press.up.unwrap_or(next);
            let wait = match first {
                Some(answer) if answer < up => Some(answer - press.down),
                // What a key does as it comes up is timed from there.
                Some(answer) if answer <= next => Some(answer - up),
                _ => None,
            };
            let words = format!("{:?} at {} s on {}", press.key, seconds(press.down), press.screen);
            match wait {
                Some(wait) => facts.waits.push((wait, words)),
                None => facts.unanswered.push(words),
            }
        }
        // The first of those that waited as long.
        facts.waits.sort_by_key(|(wait, _)| std::cmp::Reverse(*wait));
        facts
    }
}

/// What can be told of a film without looking at it.
#[derive(Default)]
pub struct Facts {
    end: u32,
    /// How many were not as the one before.
    pictures: usize,
    /// When the display was given what it had already.
    same: Vec<u32>,
    /// Those of them that were in the middle of a motion.
    still: Vec<u32>,
    /// How long each key had no answer, the longest first.
    waits: Vec<(u32, String)>,
    /// The keys after which nothing changed until the next one.
    unanswered: Vec<String>,
}

impl fmt::Display for Facts {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "{} s, {} pictures", seconds(self.end), self.pictures)?;
        if let Some((wait, words)) = self.waits.first() {
            write!(to, "\n  the longest wait for an answer: {wait} ms, {words}")?;
        }
        if !self.unanswered.is_empty() {
            write!(to, "\n  no answer: {}", some(&self.unanswered))?;
        }
        if !self.same.is_empty() {
            write!(to, "\n  drawn again without a change: {}", self.same.len())?;
        }
        if !self.still.is_empty() {
            let still: Vec<_> = self.still.iter().map(|at| format!("{} s", seconds(*at))).collect();
            write!(to, "\n  stood still in the middle of a motion: {}", some(&still))?;
        }
        Ok(())
    }
}

fn seconds(milliseconds: u32) -> String {
    format!("{:.2}", f64::from(milliseconds) / 1_000.0)
}

fn some(all: &[String]) -> String {
    let named = all[..all.len().min(NAMED)].join(", ");
    match all.len() - all.len().min(NAMED) {
        0 => named,
        others => format!("{named}, and {others} more"),
    }
}
