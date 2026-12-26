// SPDX-License-Identifier: GPL-3.0-only

//! A picture of dots, and the shapes that are drawn on it. Places are in dots, from the upper left corner on, and a shape
//! may be anywhere between them.

use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

pub type Point = (f32, f32);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    Dark,
    Light,
}

use Ink::{Dark, Light};

#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    dots: Vec<bool>,
}

/// So many places in a dot are looked at, along each side.
const PARTS: i32 = 4;

impl Picture {
    pub fn new(width: i32, height: i32) -> Self {
        Self { width, height, dots: vec![false; (width * height) as usize] }
    }

    /// Outside of it all is light.
    pub fn is_dark(&self, x: i32, y: i32) -> bool {
        self.at(x, y).is_some_and(|at| self.dots[at])
    }

    /// All places of it, row by row.
    pub fn places(&self) -> impl Iterator<Item = (i32, i32)> + use<> {
        let width = self.width;
        (0..self.height).flat_map(move |y| (0..width).map(move |x| (x, y)))
    }

    fn at(&self, x: i32, y: i32) -> Option<usize> {
        let is_inside = (0..self.width).contains(&x) && (0..self.height).contains(&y);
        is_inside.then_some((y * self.width + x) as usize)
    }

    pub fn dot(&mut self, x: i32, y: i32, ink: Ink) {
        if let Some(at) = self.at(x, y) {
            self.dots[at] = ink == Dark;
        }
    }

    pub fn fill(&mut self, x: i32, y: i32, width: i32, height: i32, ink: Ink) {
        for row in y..y + height {
            (x..x + width).for_each(|column| self.dot(column, row, ink));
        }
    }

    /// All dots of which at least half is in the shape. `within` says whether a place is.
    pub fn shape(&mut self, ink: Ink, within: impl Fn(Point) -> bool) {
        for at in self.covered(&within) {
            self.dots[at] = ink == Dark;
        }
    }

    /// The same, with a light line around it that keeps it apart from what is behind. The line is thicker over it when light
    /// comes from there.
    pub fn shape_in_front(&mut self, ink: Ink, is_lit: bool, within: impl Fn(Point) -> bool) {
        const AROUND: [(i32, i32); 7] = [(1, 0), (-1, 0), (0, 1), (0, -1), (0, -2), (1, -1), (-1, -1)];
        let covered = self.covered(&within);
        for at in &covered {
            let (x, y) = (*at as i32 % self.width, *at as i32 / self.width);
            for (dx, dy) in &AROUND[..if is_lit { 7 } else { 4 }] {
                self.dot(x + dx, y + dy, Light);
            }
        }
        for at in covered {
            self.dots[at] = ink == Dark;
        }
    }

    fn covered(&self, within: &impl Fn(Point) -> bool) -> Vec<usize> {
        let count = |x: i32, y: i32| {
            let part = |at: i32| (at as f32 + 0.5) / PARTS as f32;
            let places = (0..PARTS * PARTS).map(|at| (x as f32 + part(at % PARTS), y as f32 + part(at / PARTS)));
            places.filter(|place| within(*place)).count() as i32
        };
        self.places().filter(|(x, y)| 2 * count(*x, *y) >= PARTS * PARTS).filter_map(|(x, y)| self.at(x, y)).collect()
    }

    pub fn disc(&mut self, middle: Point, radius: f32, ink: Ink) {
        self.shape(ink, |place| distance(place, middle) <= radius);
    }

    /// A line as wide as a dot, or wider.
    pub fn line(&mut self, from: Point, to: Point, width: f32, ink: Ink) {
        if width > 1.0 {
            return self.shape(ink, |place| distance_to_line(place, from, to) <= width / 2.0);
        }
        let steps = (to.0 - from.0).abs().max((to.1 - from.1).abs()).ceil().max(1.0) as i32;
        for step in 0..=steps {
            let far = step as f32 / steps as f32;
            let place = (from.0 + (to.0 - from.0) * far, from.1 + (to.1 - from.1) * far);
            self.dot(place.0.floor() as i32, place.1.floor() as i32, ink);
        }
    }

    pub fn lines(&mut self, points: &[Point], width: f32, ink: Ink) {
        points.windows(2).for_each(|ends| self.line(ends[0], ends[1], width, ink));
    }

    pub fn polygon(&mut self, points: &[Point], ink: Ink) {
        self.shape(ink, |place| is_inside(points, place));
    }

    pub fn ring(&mut self, middle: Point, radius: f32, ink: Ink) {
        self.shape(ink, |place| (distance(place, middle) - radius).abs() <= 0.55);
    }

    /// Puts another picture over this one, so many dots further down, and hides what was there.
    pub fn put(&mut self, other: &Self, down: i32) {
        for (x, y) in self.places() {
            if (0..other.height).contains(&(y - down)) {
                self.dot(x, y, if other.is_dark(x, y - down) { Dark } else { Light });
            }
        }
    }

    pub fn mirrored(&self) -> Self {
        let mut other = Self::new(self.width, self.height);
        for (x, y) in self.places() {
            if self.is_dark(x, y) {
                other.dot(self.width - 1 - x, y, Dark);
            }
        }
        other
    }

    /// Black on white.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        self.write(BufWriter::new(File::create(path)?))
    }

    pub fn write(&self, to: impl Write) -> std::io::Result<()> {
        let mut encoder = png::Encoder::new(to, self.width as u32, self.height as u32);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(png::BitDepth::One);
        encoder.write_header()?.write_image_data(&self.bits())?;
        Ok(())
    }

    /// As the device has it on the card: the first dot of a row is the lowest bit, and 1 is dark.
    pub fn rows(&self) -> Vec<u8> {
        self.bits().into_iter().map(|byte| !byte.reverse_bits()).collect()
    }

    /// Row by row, eight dots in a byte, and 1 for a light one.
    pub fn bits(&self) -> Vec<u8> {
        let row = |dots: &[bool]| -> Vec<u8> {
            let byte = |dots: &[bool]| (0..8).fold(0, |byte, at| byte << 1 | u8::from(dots.get(at) != Some(&true)));
            dots.chunks(8).map(byte).collect()
        };
        self.dots.chunks(self.width as usize).flat_map(row).collect()
    }
}

pub fn distance(one: Point, other: Point) -> f32 {
    (one.0 - other.0).hypot(one.1 - other.1)
}

pub fn distance_to_line(place: Point, from: Point, to: Point) -> f32 {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let along = ((place.0 - from.0) * dx + (place.1 - from.1) * dy) / (dx * dx + dy * dy).max(f32::EPSILON);
    let along = along.clamp(0.0, 1.0);
    distance(place, (from.0 + dx * along, from.1 + dy * along))
}

pub fn is_inside(points: &[Point], place: Point) -> bool {
    let mut is_inside = false;
    let mut before = points[points.len() - 1];
    for &point in points {
        let crosses = (point.1 > place.1) != (before.1 > place.1);
        if crosses && place.0 < (before.0 - point.0) * (place.1 - point.1) / (before.1 - point.1) + point.0 {
            is_inside = !is_inside;
        }
        before = point;
    }
    is_inside
}
