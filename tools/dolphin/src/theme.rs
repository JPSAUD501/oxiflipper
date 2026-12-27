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

/// The display as it is held, and what is at the same place in it whenever a story begins or ends.
pub struct Held {
    pub width: i32,
    pub height: i32,
    pub home: fn() -> Picture,
    pub sea: i32,
    /// Below this row it is only the water that moves.
    pub acts: i32,
}

pub const ACROSS: Held = Held { width: WIDTH, height: HEIGHT, home, sea: SEA, acts: SEA };

fn home() -> Picture {
    let mut home = Picture::new(WIDTH, HEIGHT);
    let mut water = Water::new(0.0, 1.0);
    water.show(&mut home, HOME);
    water.draw(&mut home, Light::Day);
    home
}

pub struct Animation {
    pub name: &'static str,
    /// From 0, which is glad, to 14.
    pub anger: [u8; 2],
    /// From 1 to 30.
    pub level: [u8; 2],
    /// How often it comes, next to the others.
    pub weight: u8,
    pub film: Film,
}

/// The pictures of an animation for one way to hold the display, and how they play.
pub struct Film {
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
pub fn film(held: &Held, seconds: u8, per_second: u8, draw: fn(&mut Picture, f32)) -> Vec<Picture> {
    let picture = |step| {
        let mut picture = Picture::new(held.width, held.height);
        draw(&mut picture, step as f32 / f32::from(per_second));
        picture
    };
    let mut pictures: Vec<Picture> = (0..u16::from(seconds) * u16::from(per_second)).map(picture).collect();
    let (mut waited, last) = (0, pictures.len() - 1);
    // The last one is home, and is always shown.
    for step in 1..last {
        // Each picture costs battery, and room on the card. What is quick gets one for each step, what is slow does not.
        let waits = match changes(&pictures[step], &pictures[step - 1], held.acts) {
            0 => 4,
            1..=SMALL => 1,
            _ => 0,
        };
        waited = if waited < waits { waited + 1 } else { 0 };
        if waited > 0 {
            pictures[step] = pictures[step - 1].clone();
        }
    }
    pictures
}

/// So many dots are a small change: the dolphin drifts by about one dot, or something small moves by a few.
const SMALL: usize = 100;

/// How many dots differ over this row.
fn changes(one: &Picture, other: &Picture, row: i32) -> usize {
    let there = one.places().take_while(|(_, y)| *y < row);
    there.filter(|(x, y)| one.is_dark(*x, *y) != other.is_dark(*x, *y)).count()
}

impl Film {
    /// What each firmware that reads these can play, and what makes one go over into the next.
    pub fn check(&self, held: &Held) -> Result<(), String> {
        let steps = self.passive.len() + self.active.len();
        if steps > MOST_STEPS {
            return Err(format!("it has {steps} steps, and {MOST_STEPS} is the most"));
        }
        let home = (held.home)();
        let ends = [self.passive.first(), self.passive.last(), self.active.first(), self.active.last()];
        let names = ["first", "last", "first after a key", "last after a key"];
        let is_away = |picture: &Option<&Picture>| picture.is_none_or(|picture| !is_home(picture, &home, held.sea));
        match ends.iter().zip(names).find(|(picture, _)| is_away(picture)) {
            Some((_, name)) => Err(format!("its {name} picture is not at home")),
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

    /// It goes from day to night and back. Turned over, the night would be a day with black stars.
    fn has_night(&self) -> bool {
        self.passive.iter().chain(&self.active).any(Picture::is_night)
    }

    fn text(&self, (width, height): (i32, i32), order: &[usize]) -> String {
        let order: Vec<String> = order.iter().map(usize::to_string).collect();
        format!(
            "Filetype: Flipper Animation\nVersion: 1\n\n{}Width: {width}\nHeight: {height}\nPassive frames: {}\n\
             Active frames: {}\nFrames order: {}\nActive cycles: 1\nFrame rate: {}\nDuration: {}\n\
             Active cooldown: {RESTS}\n\nBubble slots: 0\n",
            if self.has_night() { "Dark: night\n" } else { "" },
            self.passive.len(),
            self.active.len(),
            order.join(" "),
            self.per_second,
            STAYS.next_multiple_of(self.passive.len() / usize::from(self.per_second))
        )
    }

    /// A folder with the pictures and the text that says how they play.
    pub fn save(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        let (pictures, order) = self.pictures();
        for (number, picture) in pictures.iter().enumerate() {
            picture.save(&folder.join(format!("frame_{number}.png")))?;
        }
        fs::write(folder.join("meta.txt"), self.text((pictures[0].width, pictures[0].height), &order))
    }
}

/// The dolphin is on its way with the waves, so it may be as far from home as it gets in one step.
fn is_home(picture: &Picture, home: &Picture, sea: i32) -> bool {
    changes(picture, home, sea) < SMALL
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
        animation.film.save(&folder.join(name))?;
    }
    fs::write(folder.join("manifest.txt"), list)
}
