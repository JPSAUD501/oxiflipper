// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin of the firmware as it stands in the water, in pieces, for the display held upright. The head turns, the
//! tail treads and the chest stays, so a few drawings give all that it does.

use std::fmt::Write as _;

use super::stands;
use crate::{
    dolphin::{Dolphin, Eye},
    picture::{Ink, Picture},
};

const SIZE: f32 = 60.0;
/// Where the middle of its body is while it is drawn. Each piece says how far from there it is.
const MIDDLE: (i32, i32) = (48, 48);
const ALL: (i32, i32) = (96, 112);
/// How far the head is turned from the body: down to what lies on the ground, ahead, and up.
const NODS: [f32; 3] = [-72.0, -52.0, -26.0];
const TAILS: [f32; 5] = [-28.0, -20.0, -12.0, -4.0, 4.0];
const FINS: [f32; 3] = [40.0, 68.0, 96.0];
/// Steeper than those of the display held across.
const STEEP: [f32; 2] = [86.0, -86.0];

/// All of them, as a file of code.
pub fn code() -> String {
    let mut code = String::from(
        "// SPDX-License-Identifier: GPL-3.0-only\n\n\
         //! The pieces of the dolphin that stands. `cargo dolphin` draws them: change `tools/dolphin`, and not this.\n\n\
         use oxiflipper_design::drawing;\n\n\
         use super::Part;\n\n",
    );
    let stood = Dolphin { eye: Eye::Open, ..stands(MIDDLE.0 as f32, MIDDLE.1 as f32, SIZE) };
    let body = |dolphin: Dolphin| drawn(|on| dolphin.draw_body(on, f32::MAX));
    let heads = NODS.map(|nod| body(Dolphin { nod, ..stood }));
    let tails = TAILS.map(|tail| body(Dolphin { tail, ..stood }));
    let chest = rows_that_differ(&heads).1..rows_that_differ(&tails).0;
    write(&mut code, "It looks down, ahead and up.", "HEADS", &heads.each_ref().map(|head| cut(head, 0..chest.start)));
    write(&mut code, "The part that never moves.", "CHEST", &[cut(&heads[1], chest.clone())]);
    write(&mut code, "From one side to the other.", "TAILS", &tails.map(|tail| cut(&tail, chest.end..ALL.1)));
    let fins = FINS.map(|fin| drawn(|on| Dolphin { fin, ..stood }.draw_fin(on, f32::MAX)));
    write(&mut code, "At its side, and up as it waves.", "FINS", &fins);

    let looks = |nod| {
        let (x, y) = Dolphin { nod, ..stood }.place(0.225, 0.082);
        ((x - 2.5).round() as i32 - MIDDLE.0, (y - 2.5).round() as i32 - MIDDLE.1)
    };
    let places = NODS.map(|nod| format!("{:?}", looks(nod))).join(", ");
    let _ =
        write!(code, "/// Where the eye is in each of the heads.\npub const EYES: [(i32, i32); 3] = [{places}];\n\n");
    let at = looks(NODS[1]);
    for (name, eye) in [
        ("OPEN", Eye::Open),
        ("LOOKS_UP", Eye::Up),
        ("LOOKS_DOWN", Eye::Down),
        ("SHUT", Eye::Shut),
        ("GLAD", Eye::Glad),
        ("TIRED", Eye::Tired),
    ] {
        // What is light of an eye, because the head behind it is dark.
        let seen = drawn(|on| {
            on.fill(0, 0, on.width, on.height, Ink::Dark);
            Dolphin { eye, ..stood }.draw_eye(on);
        });
        let light = drawn(|on| {
            // As far from its place in the head as the eye is, whichever head that is.
            let light = seen.places().filter(|(x, y)| !seen.is_dark(*x, *y));
            light.for_each(|(x, y)| on.dot(x - at.0, y - at.1, Ink::Dark));
        });
        write(&mut code, "The light part of its eye.", name, &[light]);
    }
    let steep = STEEP.map(|heading| {
        let bend = 48.0;
        let leaps = Dolphin { heading, bend, fin: 25.0, eye: Eye::Glad, size: 44.0, nod: 0.0, tail: 0.0, ..stood };
        drawn(|on| leaps.draw(on))
    });
    write(&mut code, "Straight up out of the water, and straight down.", "STEEP", &steep);
    code.truncate(code.trim_end().len());
    code.push('\n');
    code
}

fn drawn(draw: impl Fn(&mut Picture)) -> Picture {
    let mut picture = Picture::new(ALL.0, ALL.1);
    draw(&mut picture);
    picture
}

/// The first row that is not the same in all of them, and the one after the last.
fn rows_that_differ(pictures: &[Picture]) -> (i32, i32) {
    let differs = |row: &i32| {
        let is_other = |x| pictures.iter().any(|picture| picture.is_dark(x, *row) != pictures[0].is_dark(x, *row));
        (0..ALL.0).any(is_other)
    };
    let rows = || (0..ALL.1).filter(differs);
    (rows().next().unwrap_or(0), rows().next_back().map_or(0, |row| row + 1))
}

fn cut(picture: &Picture, rows: std::ops::Range<i32>) -> Picture {
    drawn(|on| {
        let dark = picture.places().filter(|(x, y)| rows.contains(y) && picture.is_dark(*x, *y));
        dark.for_each(|(x, y)| on.dot(x, y, Ink::Dark));
    })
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
