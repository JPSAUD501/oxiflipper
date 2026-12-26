// SPDX-License-Identifier: GPL-3.0-only

//! The curves of the body for the puppet that is in the firmware, which draws it in any pose while it moves. They are cut
//! into few points, close to each other where the body bends most, and written as whole numbers.

use std::fmt::Write as _;

use crate::dolphin::{BACK, BACK_FIN, BELLY, CHEST_FIN, SIDE, TAIL_FIN, along};

/// The size of the body in the numbers.
const WHOLE: f32 = 1024.0;

/// By the way from the beak to the tail. The forehead is steep, and the rest is not.
const STATIONS: [f32; 20] = [
    0.0, 0.02, 0.05, 0.08, 0.105, 0.125, 0.15, 0.175, 0.20, 0.25, 0.30, 0.37, 0.44, 0.52, 0.60, 0.68, 0.76, 0.84, 0.92,
    1.0,
];
/// The light of the belly begins behind the tip of the beak, and ends before the tail.
const LIGHT: [f32; 16] =
    [0.035, 0.07, 0.10, 0.125, 0.15, 0.185, 0.225, 0.26, 0.30, 0.37, 0.44, 0.52, 0.60, 0.68, 0.76, 0.84];

/// All of them, as a file of code.
pub fn code() -> String {
    let mut code = String::from(
        "// SPDX-License-Identifier: GPL-3.0-only\n\n\
         //! The curves of the dolphin. `cargo dolphin` writes them: change `tools/dolphin`, and not this. Each point is how\n\
         //! far it is from the beak, and how far to the back from the line of the body, where 1024 is the size.\n\n",
    );
    let back = STATIONS.map(|at| (at, along(&BACK, at)));
    let belly = STATIONS.map(|at| (at, -along(&BELLY, at)));
    let around: Vec<_> = back.into_iter().chain(belly.into_iter().rev()).collect();
    write(&mut code, "All around the body, without its fins.", "BODY", &around);
    let (side, under) = (LIGHT.map(|at| (at, along(&SIDE, at))), LIGHT.map(|at| (at, -along(&BELLY, at))));
    write(&mut code, "Where the light of the belly begins. It is the mouth, too.", "SIDE", &side);
    write(&mut code, "Where it ends, but for the line under it.", "UNDER", &under);
    write(&mut code, "The fin on its back.", "BACK_FIN", &BACK_FIN);
    write(&mut code, "The one at its end.", "TAIL_FIN", &TAIL_FIN);
    write(&mut code, "The one at its chest, from its root back.", "CHEST_FIN", &CHEST_FIN);
    code.truncate(code.trim_end().len());
    code.push('\n');
    code
}

fn write(code: &mut String, words: &str, name: &str, points: &[(f32, f32)]) {
    let count = points.len();
    let _ = write!(code, "/// {words}\n#[rustfmt::skip]\npub const {name}: [(i16, i16); {count}] = [\n");
    for row in points.chunks(8) {
        let whole = |part: &f32| (part * WHOLE).round() as i16;
        let row: Vec<String> = row.iter().map(|(at, up)| format!("({}, {})", whole(at), whole(up))).collect();
        let _ = writeln!(code, "    {},", row.join(", "));
    }
    code.push_str("];\n\n");
}
