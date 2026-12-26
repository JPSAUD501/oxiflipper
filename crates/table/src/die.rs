// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Area, Canvas, Ink};

/// A die of six faces, from this corner. It looks best with 14 or 19 dots on a side. A dark one is a die that the person
/// put aside, and one with no face was not rolled yet.
pub fn draw_die(canvas: &mut Canvas<'_>, x: i32, y: i32, size: i32, face: Option<u8>, is_dark: bool) {
    let area = Area::new(x, y, size, size);
    canvas.outline(area);
    let pip = 2 + size % 2;
    if is_dark {
        canvas.fill(area.inset(1, 1), Ink::Dark);
    }
    let (middle, far) = ((size - pip) / 2, size - 2 * pip);
    let places: &[(i32, i32)] = match face {
        Some(1) => &[(middle, middle)],
        Some(2) => &[(far, pip), (pip, far)],
        Some(3) => &[(far, pip), (middle, middle), (pip, far)],
        Some(4) => &[(pip, pip), (far, pip), (pip, far), (far, far)],
        Some(5) => &[(pip, pip), (far, pip), (middle, middle), (pip, far), (far, far)],
        Some(6) => &[(pip, pip), (far, pip), (pip, middle), (far, middle), (pip, far), (far, far)],
        _ => &[],
    };
    let ink = if is_dark { Ink::Clear } else { Ink::Dark };
    for (column, row) in places {
        canvas.fill(Area::new(x + column, y + row, pip, pip), ink);
    }
}
