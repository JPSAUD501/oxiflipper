// SPDX-License-Identifier: GPL-3.0-only

//! The water that the dolphin is in. It has a swell that carries whatever floats, and whatever falls into it makes a ring
//! that runs away from there. All of it comes from the time alone, so nothing has to be kept from one picture to the next.

use oxiflipper_design::{Area, Canvas, Ink, dolphin::sine};

/// How often drops fall, in dots for each second twice: a drop goes up 14 dots in less than half a second.
const FALLS: f32 = 190.0;

/// Where something hit the water, or water was blown up.
#[derive(Clone, Copy)]
pub struct Splash {
    /// By the clock of the [`Sea`].
    pub at: u32,
    pub x: i16,
    /// So far over the water, when it is breath and not a hit.
    pub over: u8,
    /// From 1 to 3. None at all is 0.
    pub strength: u8,
}

impl Splash {
    pub const NONE: Self = Self { at: 0, x: 0, over: 0, strength: 0 };
    /// After this the water is as before, in milliseconds.
    const LASTS: u32 = 1_600;

    pub fn is_on(&self, clock: u32) -> bool {
        self.strength > 0 && clock.wrapping_sub(self.at) < Self::LASTS
    }
}

pub struct Sea<'a> {
    /// The row of the surface, when it is calm.
    pub row: i32,
    /// In milliseconds. It stands still while the water does.
    pub clock: u32,
    pub splashes: &'a [Splash],
}

impl Sea<'_> {
    /// How far the surface is under its row here, in dots.
    pub fn sinks(&self, x: f32) -> f32 {
        let swell = 1.5 * sine(x / 104.0 + turns(self.clock, 5_200)) + 0.5 * sine(x / 37.0 - turns(self.clock, 3_700));
        let hits = self.splashes.iter().filter(|splash| splash.over == 0 && splash.is_on(self.clock));
        hits.fold(swell, |sum, splash| sum + ring(splash, x, self.clock.wrapping_sub(splash.at)))
    }

    /// Which way something as long as a dolphin lies on it, in degrees.
    pub fn slope(&self, x: f32) -> f32 {
        // Small enough that the angle is as good as its tangent.
        (self.sinks(x - 12.0) - self.sinks(x + 12.0)) / 24.0 * 57.3
    }

    /// The row of the surface here, with its small waves.
    pub fn surface(&self, x: i32) -> i32 {
        const WAVES: [i32; 12] = [-1, -1, -1, -1, 0, 0, 1, 1, 1, 1, 0, 0];
        self.row + 1 + nearest(self.sinks(x as f32)) + WAVES[(x + self.drift()).rem_euclid(12) as usize]
    }

    /// How far the small waves went, in dots.
    pub fn drift(&self) -> i32 {
        (self.clock / 280) as i32
    }

    /// The surface, and nothing of what is under it.
    pub fn draw(&self, canvas: &mut Canvas<'_>) {
        let drift = self.drift();
        for x in 0..canvas.width() {
            let row = self.surface(x);
            canvas.fill(Area::new(x, row, 1, canvas.height() - row), Ink::Clear);
            canvas.dot(x, row, Ink::Dark);
            // Further away it is slower.
            for (under, most, apart, slower) in [(5, 5, 14, 2), (8, 3, 22, 3)] {
                if (x + drift / slower + 3 * under).rem_euclid(apart) < most {
                    canvas.dot(x, row.max(self.row + under - 1), Ink::Dark);
                }
            }
        }
    }

    /// The drops of every splash. What the water covers is drawn before it.
    pub fn draw_drops(&self, canvas: &mut Canvas<'_>) {
        for splash in self.splashes.iter().filter(|splash| splash.is_on(self.clock)) {
            let time = self.clock.wrapping_sub(splash.at) as f32 / 1000.0;
            let strength = f32::from(splash.strength);
            let is_breath = splash.over > 0;
            let count = if is_breath { 9 } else { 3 * i32::from(splash.strength) };
            for drop in 0..count {
                // From -1 on the left to 1 on the right, and no two of them alike.
                let aside = (2 * drop + 1 - count) as f32 / count as f32;
                let own = (drop * 37 % 11) as f32 / 11.0;
                let (across, up) = if is_breath {
                    (aside * 17.0, 40.0 + 26.0 * own)
                } else {
                    (aside * (12.0 + 9.0 * strength), 24.0 + (10.0 + 12.0 * own) * strength)
                };
                // Breath comes for a moment, and not at once.
                let time = if is_breath { time - own * 0.2 } else { time };
                let over = f32::from(splash.over) + up * time - FALLS / 2.0 * time * time;
                if time < 0.0 || over < 0.0 {
                    continue;
                }
                let (x, y) = (f32::from(splash.x) + across * time, self.row as f32 - over);
                // What is fast is long.
                let is_long = (up - FALLS * time).abs() > 28.0;
                let wide = if splash.strength > 2 && own > 0.5 { 2 } else { 1 };
                let long = if is_long { 2 } else { 1 };
                canvas.fill(Area::new(nearest(x), nearest(y), wide, long), Ink::Dark);
            }
        }
    }
}

/// Runs away from where it began, and gets lower as it does.
fn ring(splash: &Splash, x: f32, age: u32) -> f32 {
    const PACE: f32 = 42.0;
    const LONG: f32 = 15.0;
    let time = age as f32 / 1000.0;
    let behind = PACE * time - (x - f32::from(splash.x)).abs();
    let left = 1.0 - age as f32 / Splash::LASTS as f32;
    if !(0.0..2.0 * LONG).contains(&behind) || left <= 0.0 {
        return 0.0;
    }
    // The first of the two waves is the high one, and nothing begins with a step.
    let edge = 1.0 - behind / (2.0 * LONG);
    -(0.6 + 0.9 * f32::from(splash.strength)) * left * edge * sine(behind / LONG)
}

/// How often this time went by, without what is whole: it stays small enough to be exact.
pub fn turns(clock: u32, each: u32) -> f32 {
    (clock % each) as f32 / each as f32
}

pub fn nearest(number: f32) -> i32 {
    (if number < 0.0 { number - 0.5 } else { number + 0.5 }) as i32
}
