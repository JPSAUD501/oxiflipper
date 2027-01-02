// SPDX-License-Identifier: GPL-3.0-only

//! What the display held upright shows of an animation that only has pictures for the display held across. Half of one
//! fits, and all of its dots count, so it is not made smaller: a camera looks at the half where something happens, and
//! goes to see the rest from time to time. The picture stands on the lower edge, and its sky goes on up to the top.

use oxiflipper_design::{Area, Canvas, Drawing, FRAME, Ink, LINE, Line, Motion, Weight, wrap};
use oxiflipper_packs::Tail;
use oxiflipper_stays::Stays;

use crate::{balloon, balloon_size};

/// How long it looks at the half that counts, and at another one, and how long it takes from one to the other. In
/// milliseconds.
const STAYS: u32 = 6_000;
const VISITS: u32 = 2_500;
const GOES: u32 = 1_600;

/// How many columns are counted together, and how many of these there are in a picture.
const PART: usize = 8;
const PARTS: usize = 16;
/// How many of them the display shows.
const SHOWN: usize = 8;

/// Where it looks. All of these are the first column of what one sees.
#[derive(Clone, Copy, Stays)]
pub(crate) struct Camera {
    home: u8,
    /// What there is to see at each end that does not show from there.
    ends: [Option<u8>; 2],
}

impl Camera {
    pub(crate) const NONE: Self = Self { home: 0, ends: [None; 2] };

    /// From a picture of an animation, and from the one before it when there is one: what moves is what the animation is
    /// about, and what has many lines counts half as much.
    pub(crate) fn new(picture: &Drawing<'_>, before: Option<&Drawing<'_>>) -> Self {
        let (mut lines, mut moves) = ([0_u32; PARTS], [0_u32; PARTS]);
        for y in 0..picture.height() {
            let mut was_dark = picture.is_dark(0, y);
            for x in 0..picture.width() {
                let part = (x as usize / PART).min(PARTS - 1);
                let is_dark = picture.is_dark(x, y);
                lines[part] += u32::from(is_dark != was_dark);
                was_dark = is_dark;
                moves[part] += u32::from(before.is_some_and(|before| before.is_dark(x, y) != is_dark));
            }
        }
        let (all_lines, all_moves) = (lines.iter().sum::<u32>().max(1), moves.iter().sum::<u32>().max(1));
        let last = (picture.width() as usize).div_ceil(PART).saturating_sub(SHOWN).min(PARTS - SHOWN);
        let score = |from: usize| {
            let sum = |of: &[u32; PARTS]| of[from..from + SHOWN].iter().sum::<u32>();
            // In thousandths of all.
            sum(&moves) * 2_000 / all_moves + sum(&lines) * 1_000 / all_lines
        };
        // The first one of those that are as good.
        let home = (0..=last).rev().max_by_key(|from| score(*from)).unwrap_or(0);
        let is_worth_it = |parts: &[u32]| parts.iter().sum::<u32>() * 10 > all_lines;
        let place = |part: usize| (part * PART) as u8;
        Self {
            home: place(home),
            ends: [
                is_worth_it(&lines[..home]).then_some(0),
                is_worth_it(&lines[home + SHOWN..]).then_some(place(last)),
            ],
        }
    }

    /// `time` is in milliseconds since the screen is there.
    fn looks_at(self, time: u32) -> i32 {
        let round = STAYS + VISITS + 2 * GOES;
        let count = self.ends.iter().flatten().count() as u32;
        let home = i32::from(self.home);
        if count == 0 {
            return home;
        }
        let time = time % (round * count);
        let Some(end) = self.ends.into_iter().flatten().nth((time / round) as usize) else { return home };
        // It leaves slowly and arrives slowly, in sixteenths of the way.
        let gone = match time % round {
            time if time < STAYS => 0,
            time if time < STAYS + GOES => (time - STAYS) * 16 / GOES,
            time if time < STAYS + GOES + VISITS => 16,
            time => (round - time) * 16 / GOES,
        } as i32;
        home + (i32::from(end) - home) * gone * gone * (48 - 2 * gone) / 4096
    }

    pub(crate) fn draw(self, canvas: &mut Canvas<'_>, picture: &Drawing<'_>, stays: bool, words: Option<&str>) {
        let moment = canvas.moment();
        let is_still = moment.motion == Motion::Less || self.ends == [None; 2];
        let from = if is_still { self.home.into() } else { self.looks_at(moment.age) };
        if !is_still {
            canvas.moves(FRAME);
        }
        let top = canvas.height() - picture.height();
        let is_night = 2 * (0..picture.width()).filter(|x| picture.is_dark(*x, 0)).count() as i32 > picture.width();
        if is_night {
            canvas.fill(Area::new(0, 0, canvas.width(), top), Ink::Dark);
        }
        canvas.draw(picture, -from, top);
        if stays {
            let sky = if is_night { 0 } else { top };
            canvas.part(Area::new(0, sky, canvas.width(), canvas.height() - sky)).keep();
        }
        if let Some(words) = words {
            say(canvas, words, top);
        }
    }
}

/// In the sky over the picture. It was written for a wider display, so its lines are broken again.
fn say(canvas: &mut Canvas<'_>, words: &str, top: i32) {
    let room = canvas.width() - 8;
    let mut lines = Line::default();
    for line in words.lines() {
        for line in wrap(line.trim(), room, Weight::Regular) {
            if !lines.as_str().is_empty() {
                lines.push('\n');
            }
            for letter in line.chars() {
                lines.push(letter);
            }
        }
    }
    let (width, height) = balloon_size(lines.as_str());
    let (x, y) = ((canvas.width() - width) / 2, (top - height - 6).max(LINE + 1));
    balloon(canvas, x, y, lines.as_str(), Some(Tail::CenterBottom));
}
