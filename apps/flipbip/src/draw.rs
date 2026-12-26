// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Ink, LINE, Weight};
use oxiflipper_qr::{Code, Level, Mode};

/// The code of an address has 29 dots on a side, so each can be two of the display.
const VERSION: u8 = 3;
const DOT: i32 = 2;

/// With as much to correct errors as there is room for.
pub fn code(link: &str) -> Option<Code> {
    let level = Level::ALL.into_iter().rev().find(|level| level.fits(Mode::Bytes, VERSION, link.len()))?;
    Code::new(link.as_bytes(), Mode::Bytes, VERSION, level)
}

/// The code for a phone, and the letters for whoever compares them. The display is half code and half letters, side by
/// side or one over the other. The letters are in groups of four, two to a line, so a line is easy to find again.
pub fn address(code: &Code, place: &str, address: &str, canvas: &mut Canvas<'_>) {
    let mut area = canvas.area();
    let half = if canvas.is_portrait() { area.take_top(area.height / 2) } else { area.take_left(area.width / 2) };
    let side = code.side() as i32 * DOT;
    let place_of_code = half.center(side, side);
    for (y, top) in (0..code.side()).zip((place_of_code.y..).step_by(DOT as usize)) {
        for (x, left) in (0..code.side()).zip((place_of_code.x..).step_by(DOT as usize)) {
            if code.is_dark(x, y) {
                canvas.fill(Area::new(left, top, DOT, DOT), Ink::Dark);
            }
        }
    }

    // What every address of Ethereum begins with is in the first line, where there is room for it.
    let (start, rest) =
        address.split_at_checked(if address.starts_with("0x") { 2 } else { 0 }).unwrap_or(("", address));
    let columns = [area.x + 1, area.x + 1 + area.width / 2];
    let rows = 1 + rest.len().div_ceil(8) as i32;
    // The last line needs no air under it.
    let top = area.y + (area.height - rows * LINE + 3) / 2;
    canvas.write(place, columns[0], top, Align::Left, Weight::Bold);
    canvas.write(start, columns[1], top, Align::Left, Weight::Regular);
    for (at, group) in rest.as_bytes().chunks(4).enumerate() {
        let y = top + (1 + at as i32 / 2) * LINE;
        canvas.write(str::from_utf8(group).unwrap_or_default(), columns[at % 2], y, Align::Left, Weight::Regular);
    }
}
