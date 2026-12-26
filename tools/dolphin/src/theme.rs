// SPDX-License-Identifier: GPL-3.0-only

//! The theme as it goes to the card: the list of the animations, and each of them in a file or in a folder.

use std::{collections::BTreeMap, fmt::Write as _};

use oxiflipper_packs::{FILM, make};

use crate::{
    picture::Picture,
    stage::{HOME, SEA},
};

pub const WIDTH: i32 = 128;
pub const HEIGHT: i32 = 64;

/// Its folder in `asset_packs` on the card.
pub const NAME: &str = "Oxi";

/// How an animation is on the card. docs/architecture/packs.md says what each is good for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    /// One file, which only this firmware reads.
    Films,
    /// A folder with a file for each picture, as Momentum has it.
    Folders,
}

pub struct Animation {
    pub name: &'static str,
    /// From 0, which is glad, to 14.
    pub anger: [u8; 2],
    /// From 1 to 30.
    pub level: [u8; 2],
    /// How often it comes, next to the others.
    pub weight: u8,
    pub per_second: u8,
    /// It goes round by itself. A picture that comes twice is there once.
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
}

/// The dolphin at rest, over the water. The waves may be anywhere on their way.
fn home() -> Picture {
    let mut home = Picture::new(WIDTH, HEIGHT);
    HOME.draw(&mut home);
    home
}

fn is_home(picture: &Picture, home: &Picture) -> bool {
    picture.places().filter(|(_, y)| *y < SEA - 1).all(|(x, y)| picture.is_dark(x, y) == home.is_dark(x, y))
}

/// All files of the theme, by their paths from its folder on. None when something is wrong with an animation.
pub fn files(animations: &[Animation], form: Form) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut files = BTreeMap::new();
    let mut list = String::from("Filetype: Flipper Animation Manifest\nVersion: 1\n");
    for animation in animations {
        animation.check()?;
        let Animation { name, anger, level, weight, .. } = animation;
        let _ = write!(
            list,
            "\nName: {name}\nMin butthurt: {}\nMax butthurt: {}\nMin level: {}\nMax level: {}\nWeight: {weight}\n",
            anger[0], anger[1], level[0], level[1]
        );
        let (pictures, order) = animation.pictures();
        let pictures: Vec<_> = pictures.into_iter().map(|picture| make::picture(&picture.rows())).collect();
        let text = animation.text(&order);
        match form {
            Form::Films => {
                let film = make::film(&text, &pictures, None).map_err(|flaw| format!("{name}: {flaw:?}"))?;
                files.insert(format!("Anims/{name}{FILM}"), film);
            }
            Form::Folders => {
                files.insert(format!("Anims/{name}/meta.txt"), text.into_bytes());
                let pictures = pictures.into_iter().enumerate();
                files.extend(pictures.map(|(at, picture)| (format!("Anims/{name}/frame_{at}.bm"), picture)));
            }
        }
    }
    files.insert("Anims/manifest.txt".into(), list.into_bytes());
    Ok(files)
}
