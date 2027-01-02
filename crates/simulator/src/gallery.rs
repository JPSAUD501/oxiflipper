// SPDX-License-Identifier: GPL-3.0-only

//! The design system's own pictures: its letters, its icons, and every kind of screen.

use std::{error::Error, path::Path};

use oxiflipper_design::{Align, Canvas, Fit, Frame, Icon, Moment, Motion, Turn, Weight};
use oxiflipper_gallery::{
    ACTS, EXTREMES, Extreme, Gallery, MOTIONS, MOVING, PASSAGES, PICTURES, PIECES, Pose, SCENES, SCREENS, SHAPES,
};
use oxiflipper_ui::Language;

use oxiflipper_pictures::Sheet;

/// How many pictures there are of each thing that moves.
const MOMENTS: usize = 10;
/// The same for what the dolphin does, after the first one.
const OF_AN_ACT: u32 = 15;

/// Draws them, and refuses a screen with words that cannot be read.
pub fn write(folder: &Path) -> Result<(), Box<dyn Error>> {
    for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
        for (turn, name, columns) in [(Turn::Landscape, "landscape", 4), (Turn::Portrait, "portrait", 8)] {
            let draw_pose = |pose: &Pose| (pose.0, pose.1(Gallery::new(turn, language)).draw());
            let screens = SCREENS.iter().map(draw_pose).collect::<Vec<_>>();
            let draw_extreme = |(name, moment, draw): &Extreme| {
                let mut frame = Frame::new();
                draw(&mut Canvas::new(&mut frame, turn, *moment), language);
                (*name, frame)
            };
            let [extremes, pieces] = [EXTREMES, PIECES].map(|all| all.iter().map(draw_extreme).collect());
            for (kind, frames) in [("", screens), ("extremes.", extremes), ("pieces.", pieces)] {
                for (pose, frame) in &frames {
                    check(&format!("{pose} in {name}, {suffix}"), frame, Fit::Shortened)?;
                }
                let frames = frames.into_iter().map(|(_, frame)| frame).collect::<Vec<_>>();
                Sheet { scale: 3, columns, turn }.save(&frames, &folder.join(format!("{kind}{name}.{suffix}.png")))?;
            }
        }
    }
    // One row for each thing that moves, from left to right.
    for (turn, name) in [(Turn::Landscape, "landscape"), (Turn::Portrait, "portrait")] {
        let mut frames = Vec::new();
        for (pose, begin, apart) in MOTIONS {
            let mut gallery = begin(Gallery::new(turn, Language::English));
            for _ in 0..MOMENTS {
                frames.push(gallery.draw());
                check(&format!("{pose} in {name}, as it moves"), &frames[frames.len() - 1], Fit::Shortened)?;
                gallery = gallery.after(*apart);
            }
        }
        Sheet { scale: 2, columns: MOMENTS, turn }.save(&frames, &folder.join(format!("motion.{name}.png")))?;
        // What is on its way is no screen to read.
        let film = |language| PASSAGES.iter().flat_map(move |passage| passage.film(Gallery::new(turn, language)));
        let frames = film(Language::English).collect::<Vec<_>>();
        Sheet { scale: 2, columns: PICTURES, turn }.save(&frames, &folder.join(format!("passages.{name}.png")))?;
        let mut frames = Vec::new();
        for played in SCENES {
            for language in [Language::Portuguese, Language::English] {
                let ages = (0..MOMENTS as u32).map(|at| at * played.apart);
                let scene = played.draw(turn, language, Motion::Full, ages);
                for frame in &scene {
                    check(&format!("{} in {name}, as it goes on", played.name), frame, Fit::Whole)?;
                }
                if language == Language::English {
                    frames.extend(scene);
                }
            }
        }
        Sheet { scale: 2, columns: MOMENTS, turn }.save(&frames, &folder.join(format!("scenes.{name}.png")))?;
        let mut frames = Vec::new();
        for (act, lasts, draw) in ACTS {
            for moment in 0..=OF_AN_ACT {
                let age = lasts * moment / OF_AN_ACT;
                let mut frame = Frame::new();
                draw(
                    &mut Canvas::new(
                        &mut frame,
                        turn,
                        Moment { now: age, age, motion: Motion::Full, ..Moment::default() },
                    ),
                    Language::English,
                );
                check(&format!("{act} in {name}, after {age} ms"), &frame, Fit::Shortened)?;
                frames.push(frame);
            }
        }
        Sheet { scale: 2, columns: OF_AN_ACT as usize + 1, turn }
            .save(&frames, &folder.join(format!("acts.{name}.png")))?;
    }
    let sketch = |draw: fn(&mut Canvas<'_>), time: u32| {
        let mut frame = Frame::new();
        let moment = Moment { now: time, age: time, ..Moment::default() };
        draw(&mut Canvas::new(&mut frame, Turn::Landscape, moment));
        check("the drawings of an app", &frame, Fit::Whole).map(|()| frame)
    };
    let frames = SHAPES.iter().map(|draw| sketch(*draw, 0)).collect::<Result<Vec<_>, _>>()?;
    Sheet { scale: 4, columns: 2, turn: Turn::Landscape }.save(&frames, &folder.join("shapes.png"))?;
    let times = (0..MOMENTS as u32).map(|at| at * 120);
    let moving = MOVING.iter().flat_map(|draw| times.clone().map(|time| sketch(*draw, time)));
    let frames = moving.collect::<Result<Vec<_>, _>>()?;
    Sheet { scale: 2, columns: MOMENTS, turn: Turn::Landscape }.save(&frames, &folder.join("moving.png"))?;

    let letters = REGULAR.map(|lines| letters(Weight::Regular, lines)).into_iter();
    let frames = letters.chain(BOLD.map(|lines| self::letters(Weight::Bold, lines))).chain([icons(), large_icons()]);
    let frames = frames.collect::<Vec<_>>();
    for frame in &frames {
        check("the letters", frame, Fit::Whole)?;
    }
    Sheet { scale: 4, columns: 2, turn: Turn::Landscape }.save(&frames, &folder.join("letters-and-icons.png"))
}

/// `worst` is how bad it may be.
pub fn check(name: &str, frame: &Frame, worst: Fit) -> Result<(), Box<dyn Error>> {
    if frame.fit() > worst { Err(format!("the words of {name} are {:?}", frame.fit()).into()) } else { Ok(()) }
}

const REGULAR: [[&str; 5]; 2] = [
    ["ABCDEFGHIJKLMNOP", "QRSTUVWXYZ", "abcdefghijklmnopqrs", "tuvwxyz", "0123456789"],
    [
        "ÁÂÃÀ ÉÊ Í ÓÔÕ Ú Ç",
        "áâãà éê í óôõ úü ç",
        "!\"#$%&'()*+,-./:;<=>?",
        "@[\\]^_`{|}~ ° • …",
        "Garagem 433.92 MHz 23°",
    ],
];
const BOLD: [[&str; 5]; 2] = [
    ["ABCDEFGHIJKLMN", "OPQRSTUVWXYZ", "abcdefghijklmno", "pqrstuvwxyz", "0123456789"],
    ["ÁÂÃÀ ÉÊ Í ÓÔÕ Ú", "áâãà éê í óôõ ú ç", "!\"#$%&'()*+,-./", ":;<=>?@[]^_{|}~", "Água Configurações"],
];

fn letters(weight: Weight, lines: [&str; 5]) -> Frame {
    let mut frame = Frame::new();
    let mut canvas = Canvas::new(&mut frame, Turn::Landscape, Moment::default());
    for (line, row) in lines.into_iter().zip(0..) {
        canvas.write(line, 2, 3 + row * 12, Align::Left, weight);
    }
    frame
}

fn icons() -> Frame {
    let mut frame = Frame::new();
    let mut canvas = Canvas::new(&mut frame, Turn::Landscape, Moment::default());
    for (icon, at) in Icon::ALL.iter().zip(0..) {
        canvas.draw(&icon.drawing(), 1 + at % 12 * 10, 1 + at / 12 * 11);
    }
    frame
}

/// As they are beside a heading.
fn large_icons() -> Frame {
    let mut frame = Frame::new();
    let mut canvas = Canvas::new(&mut frame, Turn::Landscape, Moment::default());
    let some = [Icon::Gate, Icon::Badge, Icon::Card, Icon::Remote, Icon::Warning, Icon::Usb];
    let some = some.into_iter().chain([Icon::Devices, Icon::Program, Icon::File, Icon::Mod]);
    for (icon, at) in some.zip(0..) {
        canvas.draw_large(&icon.drawing(), 2 + at % 5 * 26, 8 + at / 5 * 28);
    }
    frame
}
