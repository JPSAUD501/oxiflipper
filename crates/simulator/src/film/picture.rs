// SPDX-License-Identifier: GPL-3.0-only

//! From what the display showed to files that a browser and a phone open: an animated PNG at true speed, and sheets with
//! the pictures side by side.

use std::{error::Error, fs, io::BufWriter, path::Path};

use oxiflipper_design::{Align, Canvas, Color, Frame, HEIGHT, LINE, Moment, Turn, WIDTH, Weight};
use oxiflipper_parts::keys::{Closed, KEYS};
use oxiflipper_pictures::{APART, DOT, EDGE, LIT, PAPER, is_dark};

use super::reel::{Reel, Shot};

/// Each dot of the film is a square this wide.
const SCALE: usize = 4;
/// The same on a sheet, where many are side by side.
const SHEET_SCALE: usize = 2;
/// How often the picture is taken while the dots of a slow display still change, in milliseconds. Most displays of a
/// computer show no more than this.
const SMEAR_STEP: u32 = 20;
/// The least time that a picture of the film stays, in milliseconds. A browser takes 10 or less for a mistake and stays
/// for 100, and then the film is slower than the device was.
const SHORTEST: u32 = 20;
/// How long the last picture stays before the film begins again, in milliseconds.
const END: u32 = 1_500;

/// The device around the display, as it is in landscape: the display on the left, and then the keys. In dots.
const DEVICE: (usize, usize) = (WIDTH + 2 * EDGE + 3 * APART + 3 * KEY + 14, HEIGHT + 2 * EDGE + 2 * APART);
/// How wide a key is.
const KEY: usize = 9;
/// Where the middle of OK is, and of Back.
const OK: (usize, usize) = (WIDTH + 2 * EDGE + 2 * APART + KEY + 4, 29);
const BACK: (usize, usize) = (DEVICE.0 - APART - KEY / 2, DEVICE.1 - APART - KEY / 2);
/// The corner of the light, and how wide it is.
const LAMP: (usize, usize) = (DEVICE.0 - APART - LAMP_SIZE, APART);
const LAMP_SIZE: usize = 5;

/// What a dot of the film can be. The first ones go from the light of the display to a dark dot, and then the same without
/// that light.
const SHADES: u8 = 16;
const UNLIT: u8 = SHADES;
const AROUND: u8 = 2 * SHADES;
const LINES: u8 = AROUND + 1;
const LAMPS: u8 = AROUND + 2;
const COLORS: [(Color, [u8; 3]); 6] = [
    (Color::Green, [0x2f, 0xb3, 0x44]),
    (Color::Red, [0xe0, 0x31, 0x31]),
    (Color::Blue, [0x1c, 0x7e, 0xd6]),
    (Color::Purple, [0xae, 0x3e, 0xc9]),
    (Color::Amber, [0xf0, 0x8c, 0x00]),
    (Color::White, [0xb8, 0xc4, 0xce]),
];
/// The display with its light off, in a room that is not dark.
const DIM: [u8; 3] = [0x8a, 0x5a, 0x33];

fn palette() -> Vec<u8> {
    let between = |from: [u8; 3], shade: u8| {
        let part = |at: usize| {
            let (from, to) = (u32::from(from[at]), u32::from(DOT[at]));
            let (shade, last) = (u32::from(shade), u32::from(SHADES - 1));
            ((from * (last - shade) + to * shade) / last) as u8
        };
        [part(0), part(1), part(2)]
    };
    let shades = [LIT, DIM].into_iter().flat_map(|from| (0..SHADES).map(move |shade| between(from, shade)));
    shades.chain([PAPER, DOT]).chain(COLORS.map(|(_, color)| color)).flatten().collect()
}

/// A picture of the film in dots, each a color of [`palette`].
#[derive(Clone, PartialEq, Eq)]
struct Picture {
    width: usize,
    dots: Vec<u8>,
}

impl Picture {
    /// All that a person sees of the device. `levels` is how dark each dot of the display is by now, as it is built.
    fn new(shot: &Shot, levels: &[f32], (width, height): (usize, usize)) -> Self {
        let mut picture = Self { width, dots: vec![AROUND; width * height] };
        let (across, down) = held(shot.turn);
        let (left, top) = ((width - across) / 2, (height - down) / 2);
        for y in 0..down {
            for x in 0..across {
                let (device_x, device_y) = match shot.turn {
                    Turn::Landscape => (x, y),
                    Turn::LeftHanded => (DEVICE.0 - 1 - x, DEVICE.1 - 1 - y),
                    Turn::Portrait => (y, DEVICE.1 - 1 - x),
                };
                picture.dots[(top + y) * width + left + x] = dot(shot, levels, device_x, device_y);
            }
        }
        picture
    }

    /// The smallest part with all that is not as `before`: where it starts, and how large it is.
    fn change(&self, before: &Self) -> Option<Part> {
        let is_other = |at: &usize| self.dots[*at] != before.dots[*at];
        let first = (0..self.dots.len()).find(is_other)?;
        let last = (0..self.dots.len()).rev().find(is_other)?;
        let (top, bottom) = (first / self.width, last / self.width);
        let is_column = |x: &usize| (top..=bottom).any(|y| is_other(&(y * self.width + x)));
        let (left, right) = ((0..self.width).find(is_column)?, (0..self.width).rev().find(is_column)?);
        Some(Part { left, top, width: right + 1 - left, height: bottom + 1 - top })
    }

    /// The colors of a part, as a file has them.
    fn pixels(&self, part: &Part, scale: usize) -> Vec<u8> {
        let row = |y: usize| {
            let start = (part.top + y / scale) * self.width + part.left;
            self.dots[start..start + part.width].iter().flat_map(move |dot| std::iter::repeat_n(*dot, scale))
        };
        (0..part.height * scale).flat_map(row).collect()
    }
}

#[derive(Clone, Copy)]
struct Part {
    left: usize,
    top: usize,
    width: usize,
    height: usize,
}

/// How large the device is, as the person holds it.
fn held(turn: Turn) -> (usize, usize) {
    match turn {
        Turn::Portrait => (DEVICE.1, DEVICE.0),
        Turn::Landscape | Turn::LeftHanded => DEVICE,
    }
}

fn dot(shot: &Shot, levels: &[f32], x: usize, y: usize) -> u8 {
    let light = if shot.is_lit { 0 } else { UNLIT };
    if let Some((x, y)) = x.checked_sub(APART).zip(y.checked_sub(APART))
        && x < WIDTH + 2 * EDGE
        && y < HEIGHT + 2 * EDGE
    {
        let inside = x.checked_sub(EDGE).zip(y.checked_sub(EDGE)).filter(|(x, y)| *x < WIDTH && *y < HEIGHT);
        let level = inside.map_or(0.0, |(x, y)| levels[y * WIDTH + x]);
        return light + (level * f32::from(SHADES - 1)).round() as u8;
    }
    let is_edge = |at: (usize, usize), size: usize| {
        let (from_left, from_top) = (x.checked_sub(at.0)?, y.checked_sub(at.1)?);
        let is_inside = from_left < size && from_top < size;
        is_inside.then_some([from_left, from_top].iter().any(|at| *at == 0 || *at == size - 1))
    };
    if let Some(is_edge) = is_edge(LAMP, LAMP_SIZE) {
        let color = COLORS.iter().position(|(color, _)| Some(*color) == shot.lamp);
        return color.map_or(if is_edge { LINES } else { AROUND }, |at| LAMPS + at as u8);
    }
    for (at, (middle_x, middle_y)) in places().into_iter().enumerate() {
        if let Some(is_edge) = is_edge((middle_x - KEY / 2, middle_y - KEY / 2), KEY) {
            return if is_edge || shot.keys & 1 << at != 0 { LINES } else { AROUND };
        }
    }
    AROUND
}

/// The middle of each of [`KEYS`].
const fn places() -> [(usize, usize); KEYS.len()] {
    let (x, y) = OK;
    let apart = KEY + 1;
    [(x, y - apart), (x, y + apart), (x - apart, y), (x + apart, y), OK, BACK]
}

/// How dark each dot is, on a display that needs time to change one.
struct Dots {
    levels: Vec<f32>,
    /// The time in which a dot gets to all but a third of the way, in milliseconds. 0 is a display without any delay.
    smear: u32,
}

impl Dots {
    fn target(frame: &Frame) -> impl Iterator<Item = f32> {
        (0..HEIGHT).flat_map(move |y| (0..WIDTH).map(move |x| if frame.is_dark(x, y) { 1.0 } else { 0.0 }))
    }

    /// Whether anybody could still see a difference.
    fn is_at(&self, frame: &Frame) -> bool {
        let least = 0.5 / f32::from(SHADES - 1);
        self.levels.iter().zip(Self::target(frame)).all(|(level, target)| (level - target).abs() < least)
    }

    fn go_on(&mut self, frame: &Frame, milliseconds: u32) {
        let left = if self.smear == 0 { 0.0 } else { (-(milliseconds as f32) / self.smear as f32).exp() };
        self.levels.iter_mut().zip(Self::target(frame)).for_each(|(level, target)| {
            *level = target + (*level - target) * left;
        });
    }
}

/// Writes the film, at the speed that it had. `smear` is how slow the display is: see [`Dots`].
pub fn write(reel: &Reel, smear: u32, path: &Path) -> Result<(), Box<dyn Error>> {
    let pictures = in_time(pictures(reel, smear));
    let Some((_, first)) = pictures.first() else { return Err("the film has no picture".into()) };
    let (width, height) = (first.width, first.dots.len() / first.width);
    let whole = Part { left: 0, top: 0, width, height };
    let file = BufWriter::new(fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, (width * SCALE) as u32, (height * SCALE) as u32);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_palette(palette());
    encoder.set_animated(pictures.len() as u32, 0)?;
    let mut writer = encoder.write_header()?;
    let mut before = None;
    for (at, (start, picture)) in pictures.iter().enumerate() {
        let end = pictures.get(at + 1).map_or(reel.end().max(start + 1) + END, |(next, _)| *next);
        let part = before.map_or(Some(whole), |before| picture.change(before)).unwrap_or(Part {
            width: 1,
            height: 1,
            ..whole
        });
        writer.set_frame_delay(u16::try_from(end - start).unwrap_or(u16::MAX), 1_000)?;
        writer.reset_frame_position()?;
        writer.set_frame_dimension((part.width * SCALE) as u32, (part.height * SCALE) as u32)?;
        writer.set_frame_position((part.left * SCALE) as u32, (part.top * SCALE) as u32)?;
        writer.write_image_data(&picture.pixels(&part, SCALE))?;
        before = Some(picture);
    }
    writer.finish()?;
    Ok(())
}

/// Each picture that is not as the one before, and when it comes.
fn pictures(reel: &Reel, smear: u32) -> Vec<(u32, Picture)> {
    let shots = reel.shots();
    let size = shots.iter().map(|shot| held(shot.turn)).fold((0, 0), |a, b| (a.0.max(b.0), a.1.max(b.1)));
    let mut dots = Dots { levels: shots.first().map_or(vec![], |shot| Dots::target(&shot.frame).collect()), smear };
    let mut all: Vec<(u32, Picture)> = Vec::new();
    let mut add = |at: u32, shot: &Shot, dots: &Dots| {
        let picture = Picture::new(shot, &dots.levels, size);
        if all.last().is_none_or(|(_, last)| *last != picture) {
            all.push((at, picture));
        }
    };
    for (at, shot) in shots.iter().enumerate() {
        let end = shots.get(at + 1).map_or(reel.end() + END, |next| next.at);
        if smear == 0 {
            dots.go_on(&shot.frame, 0);
        }
        let mut now = shot.at;
        add(now, shot, &dots);
        while now < end && !dots.is_at(&shot.frame) {
            let step = SMEAR_STEP.min(end - now);
            dots.go_on(&shot.frame, step);
            now += step;
            if now < end {
                add(now, shot, &dots);
            }
        }
    }
    all
}

/// None shorter than [`SHORTEST`]. What a short one needs is taken from the next, and one that has no time left is only in
/// the strip, so the film never falls behind.
fn in_time(all: Vec<(u32, Picture)>) -> Vec<(u32, Picture)> {
    let mut kept: Vec<(u32, Picture)> = Vec::new();
    let next: Vec<_> = all.iter().skip(1).map(|(at, _)| Some(*at)).chain([None]).collect();
    for ((at, picture), next) in all.into_iter().zip(next) {
        let start = kept.last().map_or(at, |(last, _)| at.max(last + SHORTEST));
        if next.is_none_or(|next| next > start) {
            kept.push((start, picture));
        }
    }
    kept
}

/// Writes all pictures that were not as the one before, with the time in seconds and the keys that were down, as many
/// sheets as it takes. It gives how many.
pub fn write_strip(reel: &Reel, name: &str, folder: &Path) -> Result<usize, Box<dyn Error>> {
    let mut shots: Vec<&Shot> = Vec::new();
    for shot in reel.shots() {
        if shots.last().is_none_or(|last| !last.shows_the_same(shot)) {
            shots.push(shot);
        }
    }
    let is_upright = shots.first().is_some_and(|shot| shot.turn == Turn::Portrait);
    let (columns, rows) = if is_upright { (12, 4) } else { (6, 8) };
    let sheets = shots.chunks(columns * rows);
    let count = sheets.len();
    for (number, shots) in (1..).zip(sheets) {
        sheet(shots, columns).save(&folder.join(format!("{name}.strip.{number}.png")))?;
    }
    Ok(count)
}

/// These, from left to right and from top to bottom.
fn sheet(shots: &[&Shot], columns: usize) -> Sheet {
    let words = LINE as usize;
    let size = |shot: &&Shot| match shot.turn {
        Turn::Portrait => (HEIGHT, WIDTH),
        Turn::Landscape | Turn::LeftHanded => (WIDTH, HEIGHT),
    };
    let (width, height) = shots.iter().map(size).fold((0, 0), |a, b| (a.0.max(b.0), a.1.max(b.1)));
    let (across, down) = (width + 2 * EDGE + APART, words + height + 2 * EDGE + APART);
    let columns = columns.min(shots.len());
    let mut sheet = Sheet::new(columns * across + APART, shots.len().div_ceil(columns) * down + APART);
    for (at, shot) in shots.iter().enumerate() {
        let (left, top) = (APART + at % columns * across, APART + at / columns * down);
        let says = format!("{:.2} {}", f64::from(shot.at) / 1_000.0, names(shot.keys, shot.turn));
        let mut label = Frame::default();
        Canvas::new(&mut label, Turn::Landscape, Moment::default()).write(&says, 0, 0, Align::Left, Weight::Regular);
        for y in 0..words {
            for x in (0..width).filter(|x| label.is_dark(*x, y)) {
                sheet.put(left + x, top + y, 1);
            }
        }
        let (width, height) = size(shot);
        for y in 0..height + 2 * EDGE {
            for x in 0..width + 2 * EDGE {
                let inside = x.checked_sub(EDGE).zip(y.checked_sub(EDGE)).filter(|(x, y)| *x < width && *y < height);
                let is_dark = inside.is_some_and(|(x, y)| is_dark(&shot.frame, shot.turn, x, y));
                let light = if shot.is_lit { 0 } else { 3 };
                sheet.put(left + x, top + words + y, if is_dark { 1 } else { light });
            }
        }
    }
    sheet
}

struct Sheet {
    width: usize,
    /// Each is one of light, dark, paper, and light that is off.
    dots: Vec<u8>,
}

impl Sheet {
    fn new(width: usize, height: usize) -> Self {
        Self { width, dots: vec![2; width * height] }
    }

    fn put(&mut self, x: usize, y: usize, color: u8) {
        self.dots[y * self.width + x] = color;
    }

    fn save(self, path: &Path) -> Result<(), Box<dyn Error>> {
        let (width, height) = (self.width, self.dots.len() / self.width);
        let picture = Picture { width, dots: self.dots };
        let file = BufWriter::new(fs::File::create(path)?);
        let mut encoder = png::Encoder::new(file, (width * SHEET_SCALE) as u32, (height * SHEET_SCALE) as u32);
        encoder.set_color(png::ColorType::Indexed);
        encoder.set_palette([LIT, DOT, PAPER, DIM].concat());
        let pixels = picture.pixels(&Part { left: 0, top: 0, width, height }, SHEET_SCALE);
        encoder.write_header()?.write_image_data(&pixels)?;
        Ok(())
    }
}

/// The keys that are down, as the person sees them.
fn names(keys: Closed, turn: Turn) -> String {
    let down = KEYS.iter().enumerate().filter(|(at, _)| keys & 1 << at != 0);
    down.map(|(_, key)| format!("{:?}", turn.key(*key))).collect::<Vec<_>>().join(" ")
}
