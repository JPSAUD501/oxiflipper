// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin of the firmware, in pieces: what of it moves is a drawing of its own, so that a few of them give all that it
//! does. They are the same body as in the theme, drawn by the same puppet, and are written as code that a person can read.

use std::fmt::Write as _;

use crate::{
    dolphin::{Dolphin, Eye},
    picture::{Ink, Picture},
};

const SIZE: f32 = 48.0;
/// Where the middle of its body is while it is drawn. Each piece says how far from there it is.
const MIDDLE: (i32, i32) = (48, 40);
const NO_SEA: f32 = f32::MAX;

/// All of them, as a file of code.
pub fn code() -> String {
    let mut code = String::from(
        "// SPDX-License-Identifier: GPL-3.0-only\n\n\
         //! The pieces of the dolphin. `cargo dolphin` draws them: change `tools/dolphin`, and not this.\n\n\
         use oxiflipper_design::drawing;\n\n\
         use super::Part;\n\n",
    );
    let rests = Dolphin { heading: 5.0, ..Dolphin::new(MIDDLE.0 as f32, MIDDLE.1 as f32, SIZE) };
    let bodies = [-14.0, 0.0, 14.0].map(|tail| drawn(|on| Dolphin { tail, ..rests }.draw_body(on, NO_SEA)));
    // The tail is what differs, and the first column from which nothing does is where it ends.
    let differs = |column: i32| {
        (0..bodies[0].height)
            .any(|row| bodies.iter().any(|body| body.is_dark(column, row) != bodies[0].is_dark(column, row)))
    };
    let end = (0..bodies[0].width).rev().find(|column| differs(*column)).map_or(0, |column| column + 1);
    let cut = |body: &Picture, from: i32, to: i32| {
        drawn(|on| {
            for (x, y) in body.places().filter(|(x, y)| (from..to).contains(x) && body.is_dark(*x, *y)) {
                on.dot(x, y, Ink::Dark);
            }
        })
    };
    write(
        &mut code,
        "The head and the back, which are the same in all that it does in the water.",
        "BODY",
        &[cut(&bodies[1], end, bodies[1].width)],
    );
    write(&mut code, "Down, straight and up.", "TAILS", &bodies.map(|body| cut(&body, 0, end)));
    let fins = [40.0, 75.0].map(|fin| drawn(|on| Dolphin { fin, ..rests }.draw_fin(on, NO_SEA)));
    write(&mut code, "At its side, and as it waves.", "FINS", &fins);
    for (name, eye) in [
        ("OPEN", Eye::Open),
        ("LOOKS_UP", Eye::Up),
        ("LOOKS_DOWN", Eye::Down),
        ("SHUT", Eye::Shut),
        ("GLAD", Eye::Glad),
        ("TIRED", Eye::Tired),
    ] {
        // What is light of an eye, because the head behind it is dark.
        let head = |on: &mut Picture| on.fill(0, 0, on.width, on.height, Ink::Dark);
        let eye = drawn(|on| {
            head(on);
            Dolphin { eye, ..rests }.draw_eye(on);
        });
        let light = drawn(|on| {
            for (x, y) in eye.places().filter(|(x, y)| !eye.is_dark(*x, *y)) {
                on.dot(x, y, Ink::Dark);
            }
        });
        write(&mut code, "The light part of its eye.", name, &[light]);
    }
    let leaps = [62.0, 32.0, 0.0, -32.0, -62.0].map(|heading| {
        drawn(|on| Dolphin { heading, bend: 48.0, fin: 25.0, eye: Eye::Glad, size: 44.0, ..rests }.draw(on))
    });
    write(&mut code, "Up out of the water, over the top and down again.", "LEAPS", &leaps);
    code.truncate(code.trim_end().len());
    code.push('\n');
    code
}

fn drawn(draw: impl Fn(&mut Picture)) -> Picture {
    let mut picture = Picture::new(96, 80);
    draw(&mut picture);
    picture
}

/// One part, or a list of them when there are more, each without what is empty around it.
fn write(code: &mut String, words: &str, name: &str, pictures: &[Picture]) {
    let (kind, open, close) = match pictures {
        [_] => ("Part".to_owned(), "", ""),
        _ => (format!("[Part; {}]", pictures.len()), "[\n", "]"),
    };
    let _ = write!(code, "/// {words}\n#[rustfmt::skip]\npub const {name}: {kind} = {open}");
    for picture in pictures {
        let dark = || picture.places().filter(|(x, y)| picture.is_dark(*x, *y));
        let (left, right) = (dark().map(|(x, _)| x).min().unwrap_or(0), dark().map(|(x, _)| x).max().unwrap_or(0));
        let (top, bottom) = (dark().map(|(_, y)| y).min().unwrap_or(0), dark().map(|(_, y)| y).max().unwrap_or(0));
        let _ = writeln!(code, "Part::new({}, {}, drawing!(", left - MIDDLE.0, top - MIDDLE.1);
        for y in top..=bottom {
            let row: String = (left..=right).map(|x| if picture.is_dark(x, y) { '#' } else { '.' }).collect();
            let _ = writeln!(code, "    \"{row}\"");
        }
        code.push_str(if pictures.len() == 1 { "))" } else { ")),\n" });
    }
    let _ = write!(code, "{close};\n\n");
}
