// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Area, Canvas, Icon, Ink, Line};

/// What a player is doing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mark {
    Playing,
    Paused,
}

/// Rows of [`bar`].
const BAR: i32 = 6;

/// How far it is: a line with a knob on it, in the middle of the area. `total` may be zero.
pub fn bar(canvas: &mut Canvas<'_>, area: Area, done: u32, total: u32) {
    let line = area.center(area.width, BAR - 2);
    let room = i64::from(area.width - 4);
    let at = i64::from(done.min(total)) * room / i64::from(total.max(1));
    let at = i32::try_from(at).unwrap_or(0);
    canvas.outline(line);
    canvas.fill(Area::new(line.x + 1, line.y + 1, at, line.height - 2), Ink::Dark);
    let knob = Area::new(line.x + at, line.y - 1, 4, BAR);
    canvas.fill(Area::new(knob.x - 1, knob.y, knob.width + 2, knob.height), Ink::Clear);
    canvas.fill(knob, Ink::Dark);
}

/// How loud it is, from the bottom up when the area is tall, and else from the left.
pub fn level(canvas: &mut Canvas<'_>, area: Area, now: u8, most: u8) {
    canvas.outline(area);
    let mut inside = area.inset(1, 1);
    let part = |room: i32| (room * i32::from(now) + i32::from(most) / 2) / i32::from(most.max(1));
    let full = if area.height > area.width {
        let rows = part(inside.height);
        inside.take_bottom(rows)
    } else {
        let columns = part(inside.width);
        inside.take_left(columns)
    };
    canvas.fill(full, Ink::Dark);
}

/// What it is doing now, 9 dots wide and tall.
pub fn mark(canvas: &mut Canvas<'_>, x: i32, y: i32, mark: Mark) {
    match mark {
        Mark::Playing => canvas.draw(&Icon::Play.drawing(), x, y),
        Mark::Paused => {
            canvas.fill(Area::new(x + 1, y + 1, 2, 7), Ink::Dark);
            canvas.fill(Area::new(x + 5, y + 1, 2, 7), Ink::Dark);
        }
    }
}

/// Minutes and seconds, with hours when there are any: "3:07", "1:02:09".
pub fn time(seconds: u32) -> Line {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        Line::from_format(format_args!("{hours}:{minutes:02}:{seconds:02}"))
    } else {
        Line::from_format(format_args!("{minutes}:{seconds:02}"))
    }
}
