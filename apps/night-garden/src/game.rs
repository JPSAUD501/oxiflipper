// SPDX-License-Identifier: GPL-3.0-only

//! The rules of Night Garden. How far a moth is along the garden is in sixteenths of a dot.

use oxiflipper_arcade::{ACROSS, ALONG};
use oxiflipper_kit::Random;

/// From the middle of the lamp to its side.
pub const LAMP: i32 = 4;
/// The same for a moth.
pub const MOTH: i32 = 3;
/// The flowers grow up to here. A moth that gets there eats one.
pub const FLOWERS: i32 = 9;

const DOT: i32 = 16;
/// Steps between two lights while OK is held.
const APART: u8 = 9;
/// How far a moth goes to each side of its way.
const SWAY: i32 = 8;

#[derive(Clone, Copy)]
pub struct Moth {
    along: i32,
    way: i32,
    time: i32,
    /// It takes two lights.
    pub is_large: bool,
}

impl Moth {
    pub const fn along(&self) -> i32 {
        self.along.div_euclid(DOT)
    }

    pub const fn across(&self) -> i32 {
        let at = (self.time / 2) % (4 * SWAY);
        self.way + (at - 2 * SWAY).abs() - SWAY
    }

    /// Its wings are open in every other moment.
    pub const fn is_open(&self) -> bool {
        self.time / 4 % 2 == 0
    }
}

pub struct Garden {
    pub moths: [Option<Moth>; 12],
    pub lights: [Option<(i32, i32)>; 3],
    pub lamp: i32,
    pub moving: i32,
    pub is_lit: bool,
    until_light: u8,
    pub flowers: u8,
    pub wave: u16,
    pub score: u16,
}

impl Garden {
    pub fn new(random: &mut Random) -> Self {
        let mut game = Self {
            moths: [None; 12],
            lights: [None; 3],
            lamp: ACROSS / 2,
            moving: 0,
            is_lit: false,
            until_light: 0,
            flowers: 3,
            wave: 0,
            score: 0,
        };
        game.come(random);
        game
    }

    /// The next wave. Each has one moth more, and from the third on some are large.
    fn come(&mut self, random: &mut Random) {
        self.wave = self.wave.saturating_add(1);
        let count = usize::from(self.wave).saturating_add(3).min(self.moths.len());
        let edge = SWAY + MOTH;
        for (at, moth) in self.moths.iter_mut().take(count).enumerate() {
            *moth = Some(Moth {
                along: (ALONG + 4 + 13 * at as i32) * DOT,
                way: edge + random.below((ACROSS - 2 * edge) as u32) as i32,
                time: random.below(64) as i32,
                is_large: self.wave > 2 && random.below(4) == 0,
            });
        }
    }

    /// Whether the game goes on.
    pub fn step(&mut self, random: &mut Random) -> bool {
        self.lamp = (self.lamp + 2 * self.moving).clamp(LAMP, ACROSS - 1 - LAMP);
        self.until_light = self.until_light.saturating_sub(1);
        if self.is_lit
            && self.until_light == 0
            && let Some(light) = self.lights.iter_mut().find(|light| light.is_none())
        {
            *light = Some((FLOWERS, self.lamp));
            self.until_light = APART;
        }
        for light in &mut self.lights {
            *light = light.map(|(along, across)| (along + 4, across)).filter(|(along, _)| *along < ALONG);
        }
        let pace = 7 + i32::from(self.wave.min(14));
        for place in &mut self.moths {
            let Some(moth) = place else { continue };
            moth.along -= pace;
            moth.time += 1;
            let (along, across) = (moth.along(), moth.across());
            let is_hit = |light: &(i32, i32)| (light.0 - along).abs() <= 4 && (light.1 - across).abs() <= MOTH + 1;
            if let Some(light) = self.lights.iter_mut().find(|light| light.as_ref().is_some_and(is_hit)) {
                *light = None;
                if moth.is_large {
                    moth.is_large = false;
                } else {
                    *place = None;
                    self.score = self.score.saturating_add(1);
                }
            } else if along <= FLOWERS {
                *place = None;
                self.flowers = self.flowers.saturating_sub(1);
            }
        }
        if self.moths.iter().all(Option::is_none) {
            self.come(random);
        }
        self.flowers > 0
    }
}
