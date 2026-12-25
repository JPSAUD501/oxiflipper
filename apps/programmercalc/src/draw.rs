// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, LINE, Line, Weight, wrap};
use oxiflipper_keypad::Base;

/// How wide the name of a base is while it is turned over.
const NAME: i32 = 17;
/// From the names to the values, with room for dots where there is any to spare.
const GAP: i32 = 7;
const NARROW_GAP: i32 = 2;

/// A line for each base, and more for what needs them. The one that is typed in has its name turned over. What has no
/// room keeps its end, which is what a digit changes, and "=" shows all of it.
pub fn draw(canvas: &mut Canvas<'_>, value: u64, base: Base, character: Option<&Line>, note: Option<&str>) {
    let mut room = canvas.area();
    room.take_top(1);
    let lines = room.height / LINE;
    if let Some(note) = note {
        let place = room.take_bottom(LINE);
        canvas.write(note, place.width / 2, place.y, Align::Center, Weight::Regular);
    }
    let texts = Base::ALL.map(|base| base.text(value));
    let mut left = room.height / LINE;
    for (of, text) in Base::ALL.into_iter().zip(&texts) {
        let after = Base::ALL.len() as i32 - 1 - of as i32;
        let taken = write(canvas, of.short(), text.as_str(), room, left - after, of == base);
        room.take_top(taken * LINE);
        left -= taken;
    }
    if let Some(character) = character.filter(|_| left > 0 && lines > 3) {
        write(canvas, "CHR", character.as_str(), room, 1, false);
    }
}

/// Says how many lines it took.
fn write(canvas: &mut Canvas<'_>, name: &str, text: &str, room: Area, most: i32, is_typed: bool) -> i32 {
    canvas.write(name, room.x + 2, room.y, Align::Left, Weight::Regular);
    if is_typed {
        canvas.select(Area::new(room.x, room.y - 1, NAME, LINE - 1));
    }
    let has_gap = !canvas.is_portrait();
    let x = room.x + NAME + if has_gap { GAP } else { NARROW_GAP };
    let lines = wrap(text, room.right() - x, Weight::Regular);
    let (count, most) = (lines.clone().count(), most.max(1) as usize);
    let mut hidden = count.saturating_sub(most);
    let mut y = room.y;
    if hidden > 0 && has_gap {
        canvas.write("…", x - 1, y, Align::Right, Weight::Regular);
    } else if hidden > 0 {
        // The dots take the place of a line.
        canvas.write("…", x, y, Align::Left, Weight::Regular);
        (hidden, y) = (hidden + 1, y + LINE);
    }
    for (line, at) in lines.skip(hidden).zip(0..) {
        canvas.write(line, x, y + at * LINE, Align::Left, Weight::Regular);
    }
    count.min(most) as i32
}
