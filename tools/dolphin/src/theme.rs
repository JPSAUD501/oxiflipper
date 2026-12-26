// SPDX-License-Identifier: GPL-3.0-only

//! A theme as whoever draws one has it: a folder for each animation, with its pictures as PNG and a text file that says how
//! they play, and the list of all of them. `oxi theme pack` makes what goes to the card from it.

use std::{fmt::Write as _, fs, io, path::Path};

use crate::picture::Picture;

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

/// How many seconds one stays, and how many go by before a key plays the active part again.
const STAYS: u16 = 420;
const RESTS: u16 = 4;

/// So many pictures, each drawn from its number.
pub fn film(steps: i32, draw: impl Fn(i32, &mut Picture)) -> Vec<Picture> {
    let picture = |step| {
        let mut picture = Picture::new(WIDTH, HEIGHT);
        draw(step, &mut picture);
        picture
    };
    (0..steps).map(picture).collect()
}

impl Animation {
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

    /// The sky is dark in it. Turned over it would be a day with black stars, so it stays as it is on a dark display.
    fn is_night(&self) -> bool {
        self.passive.first().is_some_and(|picture| {
            2 * picture.places().filter(|(x, y)| picture.is_dark(*x, *y)).count() as i32 > WIDTH * HEIGHT
        })
    }

    fn text(&self, order: &[usize]) -> String {
        let order: Vec<String> = order.iter().map(usize::to_string).collect();
        format!(
            "Filetype: Flipper Animation\nVersion: 1\n\n{}Width: {WIDTH}\nHeight: {HEIGHT}\nPassive frames: {}\n\
             Active frames: {}\nFrames order: {}\nActive cycles: 1\nFrame rate: {}\nDuration: {STAYS}\n\
             Active cooldown: {RESTS}\n\nBubble slots: 0\n",
            if self.is_night() { "Dark: keep\n" } else { "" },
            self.passive.len(),
            self.active.len(),
            order.join(" "),
            self.per_second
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
