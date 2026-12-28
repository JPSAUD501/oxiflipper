// SPDX-License-Identifier: GPL-3.0-only

//! What the dolphin of the firmware does, with the code of the firmware, to be looked at: as a film at its true speed, and
//! as a sheet of the pictures one after the other.

use std::{
    fs::File,
    io::{self, BufWriter},
    path::Path,
};

use oxiflipper_animations::{Does, Hour, Ours, Says, Thing, World};
use oxiflipper_design::{Canvas, Content, Frame, Journey, Key, Moment, Motion, Turn, View};
use oxiflipper_gallery::ACTS;
use oxiflipper_ui::Language;

/// As far apart as what moves fast is drawn, in milliseconds.
const APART: u32 = 33;
/// How large a dot is in a film, and how many pictures are beside each other on a sheet. There each is this much later
/// than the one before it.
const SCALE: usize = 4;
const COLUMNS: usize = 8;
const LATER: u32 = 165;

/// One film.
struct Scene {
    name: &'static str,
    /// In milliseconds.
    long: u32,
    world: World,
    says: Option<Says<'static>>,
    /// What it is told to do, and when.
    told: &'static [(u32, Does)],
    /// The time at which it comes. Another one has it do other things.
    begins: u32,
}

const DAY: World = World { hour: Hour::Day, is_charging: false, is_weary: false, points: 0 };
const WORRIED: Says<'static> =
    Says { words: "No SD card", press: Some("Press"), thing: Some(Thing::NoCard), lasts: Some(12_000) };

const fn scene(name: &'static str, long: u32, world: World, told: &'static [(u32, Does)]) -> Scene {
    Scene { name, long, world, says: None, told, begins: 100_000 }
}

const fn looks(key: Key) -> Does {
    Does::Looks(key)
}

const SCENES: [Scene; 17] = [
    scene("a-visit", 32_000, DAY, &[]),
    Scene { begins: 700_000, ..scene("another-visit", 22_000, DAY, &[]) },
    Scene { begins: 1_300_000, ..scene("a-third-visit", 22_000, DAY, &[]) },
    scene("in-the-morning", 10_000, World { hour: Hour::Morning, ..DAY }, &[]),
    scene("in-the-evening", 5_000, World { hour: Hour::Evening, ..DAY }, &[]),
    scene("at-night", 24_000, World { hour: Hour::Night, ..DAY }, &[]),
    Scene { begins: 129_000, ..scene("with-a-calf", 6_000, DAY, &[]) },
    Scene { begins: 129_000, ..scene("with-a-star", 6_000, World { hour: Hour::Night, ..DAY }, &[]) },
    scene("at-the-charger", 12_000, World { is_charging: true, ..DAY }, &[]),
    scene("not-seen-for-days", 8_000, World { is_weary: true, ..DAY }, &[]),
    scene(
        "arrows",
        14_000,
        DAY,
        &[(3_000, looks(Key::Up)), (5_500, looks(Key::Down)), (8_000, looks(Key::Left)), (10_500, looks(Key::Right))],
    ),
    scene(
        "arrows-in-a-hurry",
        5_000,
        DAY,
        &[
            (2_000, looks(Key::Up)),
            (2_200, looks(Key::Down)),
            (2_330, looks(Key::Left)),
            (2_600, looks(Key::Right)),
            (2_800, Does::Leaps),
            (3_300, looks(Key::Up)),
        ],
    ),
    scene("wakes", 34_000, DAY, &[(29_000, looks(Key::Left))]),
    scene("leaps", 7_000, DAY, &[(2_400, Does::Leaps)]),
    Scene { says: Some(WORRIED), ..scene("worried", 20_000, DAY, &[(6_000, looks(Key::Up))]) },
    Scene {
        says: Some(Says { words: "The card\nworks", press: None, thing: None, lasts: None }),
        ..scene("glad", 5_000, DAY, &[])
    },
    scene("asleep-and-woken-by-a-leap", 32_000, DAY, &[(28_000, Does::Leaps)]),
];

/// The rest of what is drawn by its age alone, beside the acts of the gallery.
const UPDATE: (&str, u32, fn(&mut Canvas<'_>, Language)) = ("takes-an-update", 12_000, |canvas, _| {
    let percent = (canvas.moment().age * 100 / 12_000) as u8;
    let journey = Journey { heading: "Installing", body: "Do not turn it off", percent };
    View::new("Update", Content::Journey(journey)).draw(canvas);
});

/// Those with these names, or all of them.
pub fn save(folder: &Path, names: &[&str]) -> io::Result<()> {
    for scene in SCENES.iter().filter(|scene| names.is_empty() || names.contains(&scene.name)) {
        for (turn, held) in [(Turn::Landscape, "landscape"), (Turn::Portrait, "portrait")] {
            save_one(&draw(scene, turn), turn, folder, &format!("{}.{held}", scene.name))?;
        }
    }
    for (name, long, act) in ACTS.iter().chain([&UPDATE]).filter(|(name, ..)| names.is_empty() || names.contains(name))
    {
        for (turn, held) in [(Turn::Landscape, "landscape"), (Turn::Portrait, "portrait")] {
            let ages = (0..long / APART).map(|picture| picture * APART);
            let pictures: Vec<Frame> = ages
                .map(|age| {
                    let mut frame = Frame::new();
                    let moment = Moment { now: age, age, motion: Motion::Full, ..Moment::default() };
                    act(&mut Canvas::new(&mut frame, turn, moment), Language::English);
                    frame
                })
                .collect();
            save_one(&pictures, turn, folder, &format!("{name}.{held}"))?;
        }
    }
    Ok(())
}

fn save_one(pictures: &[Frame], turn: Turn, folder: &Path, name: &str) -> io::Result<()> {
    film(pictures, turn, &folder.join(format!("{name}.png")))?;
    let some: Vec<&Frame> = pictures.iter().step_by((LATER / APART) as usize).collect();
    sheet(&some, turn, &folder.join(format!("{name}.sheet.png")))
}

fn draw(scene: &Scene, turn: Turn) -> Vec<Frame> {
    let mut ours = Ours::new();
    let mut told = scene.told.iter().peekable();
    (0..scene.long / APART)
        .map(|picture| {
            let age = picture * APART;
            let now = scene.begins + age;
            while let Some((_, does)) = told.next_if(|(at, _)| *at <= age) {
                ours.turns_to(*does, now);
            }
            let mut frame = Frame::new();
            let moment = Moment { now, age, motion: Motion::Full, ..Moment::default() };
            ours.draw(&mut Canvas::new(&mut frame, turn, moment), scene.world, scene.says);
            frame
        })
        .collect()
}

fn size(turn: Turn) -> (usize, usize) {
    if matches!(turn, Turn::Portrait) { (64, 128) } else { (128, 64) }
}

/// As the person sees it, whichever way the device is held.
fn is_dark(frame: &Frame, turn: Turn, x: usize, y: usize) -> bool {
    if matches!(turn, Turn::Portrait) { frame.is_dark(y, 63 - x) } else { frame.is_dark(x, y) }
}

/// An animated picture, which a browser plays.
fn film(pictures: &[Frame], turn: Turn, path: &Path) -> io::Result<()> {
    let (width, height) = size(turn);
    let mut encoder = encoder(path, width * SCALE, height * SCALE)?;
    encoder.set_animated(pictures.len() as u32, 0)?;
    encoder.set_frame_delay(APART as u16, 1000)?;
    let mut writer = encoder.write_header()?;
    for picture in pictures {
        let dots = (0..height * SCALE)
            .flat_map(|y| (0..width * SCALE).map(move |x| (x / SCALE, y / SCALE)))
            .map(|(x, y)| u8::from(is_dark(picture, turn, x, y)));
        writer.write_image_data(&packed(dots, width * SCALE))?;
    }
    Ok(writer.finish()?)
}

fn sheet(pictures: &[&Frame], turn: Turn, path: &Path) -> io::Result<()> {
    const GAP: usize = 4;
    const ZOOM: usize = 2;
    let (width, height) = size(turn);
    let columns = if matches!(turn, Turn::Portrait) { 2 * COLUMNS } else { COLUMNS };
    let (across, down) = (columns * (width + GAP), pictures.len().div_ceil(columns) * (height + GAP));
    let dots = (0..down * ZOOM).flat_map(|y| (0..across * ZOOM).map(move |x| (x / ZOOM, y / ZOOM))).map(|(x, y)| {
        let picture = pictures.get(y / (height + GAP) * columns + x / (width + GAP));
        let (x, y) = (x % (width + GAP), y % (height + GAP));
        match picture {
            Some(picture) if x < width && y < height => u8::from(is_dark(picture, turn, x, y)),
            _ => 2,
        }
    });
    encoder(path, across * ZOOM, down * ZOOM)?.write_header()?.write_image_data(&packed(dots, across * ZOOM))?;
    Ok(())
}

/// In the colors of the display. The third one is for what is between two pictures.
fn encoder(path: &Path, width: usize, height: usize) -> io::Result<png::Encoder<'static, BufWriter<File>>> {
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width as u32, height as u32);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_depth(png::BitDepth::Two);
    encoder.set_palette(vec![0xff, 0x8c, 0x29, 0x1c, 0x10, 0x04, 0xff, 0xff, 0xff]);
    Ok(encoder)
}

/// Four dots in each byte, and each row on a byte of its own.
fn packed(dots: impl Iterator<Item = u8>, width: usize) -> Vec<u8> {
    let dots: Vec<u8> = dots.collect();
    let four = |dots: &[u8]| (0..4).fold(0, |byte, at| byte << 2 | dots.get(at).copied().unwrap_or(0));
    dots.chunks(width).flat_map(|row| row.chunks(4).map(four)).collect()
}
