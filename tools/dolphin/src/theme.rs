// SPDX-License-Identifier: GPL-3.0-only

//! A theme as whoever draws one has it: a folder for each animation, with its pictures as PNG and a text file that says how
//! they play, and the list of all of them. `oxi theme pack` makes what goes to the card from it.

use std::{fmt::Write as _, fs, io, path::Path};

use crate::{
    picture::Picture,
    stage::{HOME, Light, SEA, Water},
};

pub const WIDTH: i32 = 128;
pub const HEIGHT: i32 = 64;

pub struct Animation {
    pub name: &'static str,
    /// From 0, which is glad, to 14.
    pub anger: [u8; 2],
    /// From 1 to 30.
    pub level: [u8; 2],
    /// How often it comes, next to the others.
    pub weight: u8,
    pub per_second: u8,
    /// It goes round by itself. A picture that is there twice is one file.
    pub passive: Vec<Picture>,
    /// It plays once when a key is pressed.
    pub active: Vec<Picture>,
}

/// How many seconds one stays, or a little more: always a whole number of its rounds. So the next one comes when the
/// dolphin is where that one begins.
const STAYS: usize = 160;
/// How many seconds go by before a key plays the active part again.
const RESTS: u16 = 4;
/// Upstream counts the steps of both parts in one byte, and has one number less than that.
const MOST_STEPS: usize = 254;

/// So many seconds, each picture drawn from its time.
pub fn film(seconds: u8, per_second: u8, draw: fn(&mut Picture, f32)) -> Vec<Picture> {
    let picture = |step| {
        let mut picture = Picture::new(WIDTH, HEIGHT);
        draw(&mut picture, step as f32 / f32::from(per_second));
        picture
    };
    let mut pictures: Vec<Picture> = (0..u16::from(seconds) * u16::from(per_second)).map(picture).collect();
    let (mut held, last) = (0, pictures.len() - 1);
    // The last one is home, and is always shown.
    for step in 1..last {
        // Each picture costs battery, and room on the card. What is quick gets one for each step, what is slow does not.
        let waits = match changes(&pictures[step], &pictures[step - 1]) {
            0 => 4,
            1..=SMALL => 1,
            _ => 0,
        };
        held = if held < waits { held + 1 } else { 0 };
        if held > 0 {
            pictures[step] = pictures[step - 1].clone();
        }
    }
    pictures
}

/// So many dots are a small change: the dolphin drifts by about one dot, or something small moves by a few.
const SMALL: usize = 100;

/// How many dots differ over the water.
fn changes(one: &Picture, other: &Picture) -> usize {
    let over_water = one.places().take_while(|(_, y)| *y < SEA);
    over_water.filter(|(x, y)| one.is_dark(*x, *y) != other.is_dark(*x, *y)).count()
}

impl Animation {
    /// What each firmware that reads these can play, and what makes one go over into the next.
    pub fn check(&self) -> Result<(), String> {
        let steps = self.passive.len() + self.active.len();
        if steps > MOST_STEPS {
            return Err(format!("{} has {steps} steps, and {MOST_STEPS} is the most", self.name));
        }
        let home = home();
        let ends = [self.passive.first(), self.passive.last(), self.active.first(), self.active.last()];
        let names = ["first", "last", "first after a key", "last after a key"];
        match ends.iter().zip(names).find(|(picture, _)| picture.is_none_or(|picture| !is_home(picture, &home))) {
            Some((_, name)) => Err(format!("the {name} picture of {} is not at home", self.name)),
            None => Ok(()),
        }
    }

    /// The pictures that differ, and which of them each step shows.
    pub fn pictures(&self) -> (Vec<&Picture>, Vec<usize>) {
        let mut pictures: Vec<&Picture> = Vec::new();
        let number = |picture| {
            pictures.iter().position(|one| *one == picture).unwrap_or_else(|| {
                pictures.push(picture);
                pictures.len() - 1
            })
        };
        let order = self.passive.iter().chain(&self.active).map(number).collect();
        (pictures, order)
    }

    fn text(&self, order: &[usize]) -> String {
        let order: Vec<String> = order.iter().map(usize::to_string).collect();
        format!(
            "Filetype: Flipper Animation\nVersion: 1\n\nWidth: {WIDTH}\nHeight: {HEIGHT}\nPassive frames: {}\n\
             Active frames: {}\nFrames order: {}\nActive cycles: 1\nFrame rate: {}\nDuration: {}\n\
             Active cooldown: {RESTS}\n\nBubble slots: 0\n",
            self.passive.len(),
            self.active.len(),
            order.join(" "),
            self.per_second,
            STAYS.next_multiple_of(self.passive.len() / usize::from(self.per_second))
        )
    }

    fn save(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        let (pictures, order) = self.pictures();
        for (number, picture) in pictures.iter().enumerate() {
            picture.save(&folder.join(format!("frame_{number}.png")))?;
        }
        fs::write(folder.join("meta.txt"), self.text(&order))
    }
}

/// The dolphin at rest in the water, as each story begins.
fn home() -> Picture {
    let mut home = Picture::new(WIDTH, HEIGHT);
    let mut water = Water::new(0.0, 1.0);
    water.show(&mut home, HOME);
    water.draw(&mut home, Light::Day);
    home
}

/// It is on its way with the waves, so it may be as far from there as it gets in one step.
fn is_home(picture: &Picture, home: &Picture) -> bool {
    changes(picture, home) < SMALL
}

/// Writes all of them in the place of what is there.
pub fn save(animations: &[Animation], folder: &Path) -> io::Result<()> {
    let folder = folder.join("Anims");
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    let mut list = String::from("Filetype: Flipper Animation Manifest\nVersion: 1\n");
    for animation in animations {
        let Animation { name, anger, level, weight, .. } = animation;
        let _ = write!(
            list,
            "\nName: {name}\nMin butthurt: {}\nMax butthurt: {}\nMin level: {}\nMax level: {}\nWeight: {weight}\n",
            anger[0], anger[1], level[0], level[1]
        );
        animation.save(&folder.join(name))?;
    }
    fs::write(folder.join("manifest.txt"), list)
}
