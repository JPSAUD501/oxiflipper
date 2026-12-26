// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_design::{Align, Area, Canvas, Drawing, Ink, LINE, Line, Weight, drawing};

use crate::{
    album::{Album, Bitmap, Dot, Size},
    pen::{Pen, Tool},
    shape,
    words::Words,
};

const TO_LEFT: Drawing = drawing!("..#" ".##" "###" ".##" "..#");
const TO_RIGHT: Drawing = drawing!("#.." "##." "###" "##." "#..");

/// What is beside the picture where it is drawn, in each way to hold the device.
const BESIDE: i32 = 43;
const BELOW: i32 = 3 * LINE + 4;
/// From this size on there is a gap between two dots of the picture, so that each can be counted.
const APART: i32 = 4;
/// The bar that shows which part of the picture is in sight, and its air.
const BAR: i32 = 2;

/// How large each dot of the picture is where it is shown alone. In [`WHOLE`] what does not fit is made smaller.
pub const LARGEST: u8 = 9;
pub const WHOLE: u8 = 0;

fn sides(size: Size) -> (i32, i32) {
    (size.width.into(), size.height.into())
}

/// How large each dot can be, for all of them to be in sight. 0 is that they are not.
fn scale(size: Size, room: Area) -> i32 {
    let (width, height) = sides(size);
    (room.width / width).min(room.height / height)
}

/// Where a picture is seen alone, and the rows under it that say what Left and Right change.
fn split(mut room: Area, is_portrait: bool) -> (Area, Area) {
    let strip = room.take_bottom(if is_portrait { 2 * LINE + 4 } else { LINE + 2 });
    (Area { height: room.height - 1, ..room }, strip)
}

/// The same place before anything is drawn.
fn room(is_portrait: bool, has_strip: bool) -> Area {
    let all = if is_portrait { Area::new(0, 0, 64, 128) } else { Area::new(0, 0, 128, 64) };
    if has_strip { split(all, is_portrait).0 } else { all }
}

/// The largest that fits there. Only a picture that is `alone` may lie on its side: one of many would stand up again in
/// each pause, over its strip.
pub fn zoom(size: Size, is_portrait: bool, has_strip: bool, is_alone: bool) -> u8 {
    fitting(size, room(is_portrait, has_strip), is_alone) as u8
}

fn fitting(size: Size, room: Area, is_alone: bool) -> i32 {
    let size = if is_alone && is_turned(size, room) { turned(size) } else { size };
    scale(size, room).min(LARGEST.into())
}

const fn turned(size: Size) -> Size {
    Size { width: size.height, height: size.width }
}

/// Whether it lies on its side, because that is how all of its dots are in sight.
fn is_turned(size: Size, room: Area) -> bool {
    scale(size, room) == 0 && scale(turned(size), room) > 0
}

/// How many dots of the picture, across and down, are one of the display in [`WHOLE`].
fn shrink(size: Size, room: Area) -> i32 {
    let (width, height) = sides(size);
    let parts = |side: i32, room: i32| (side + room - 1) / room;
    parts(width, room.width).max(parts(height, room.height))
}

/// The part of a picture that is in sight.
struct Window {
    /// Where it is on the display.
    area: Area,
    scale: i32,
    /// The dot in its upper left corner.
    first: Dot,
}

impl Window {
    fn cell(&self, (x, y): Dot) -> Area {
        let (x, y) = (x - self.first.0, y - self.first.1);
        Area::new(self.area.x + x * self.scale, self.area.y + y * self.scale, self.scale, self.scale)
    }

    fn dots(&self) -> impl Iterator<Item = Dot> + use<> {
        let (first, columns, rows) = (self.first, self.area.width / self.scale, self.area.height / self.scale);
        (0..rows).flat_map(move |y| (0..columns).map(move |x| (first.0 + x, first.1 + y)))
    }

    fn has(&self, (x, y): Dot) -> bool {
        let (columns, rows) = (self.area.width / self.scale, self.area.height / self.scale);
        (0..columns).contains(&(x - self.first.0)) && (0..rows).contains(&(y - self.first.1))
    }

    fn paint(&self, dot: Dot, is_dark: bool, canvas: &mut Canvas<'_>) {
        if self.has(dot) {
            let mut cell = self.cell(dot);
            if self.scale >= APART {
                (cell.width, cell.height) = (self.scale - 1, self.scale - 1);
            }
            canvas.fill(cell, if is_dark { Ink::Dark } else { Ink::Clear });
        }
    }
}

/// The picture under the pen, and where that is.
pub fn draw_canvas(album: &Album, pen: &Pen, words: &Words, canvas: &mut Canvas<'_>) {
    let mut room = canvas.area();
    let beside = if canvas.is_portrait() { room.take_bottom(BELOW) } else { room.take_left(BESIDE) };
    let picture = album.current();
    let size = album.size();
    let (width, height) = sides(size);
    // The line around it.
    let room = room.inset(1, 1);
    let scale = scale(size, room).max(2);
    let mut seen = room;
    let is_wide = width * scale > room.width;
    let is_tall = height * scale > room.height;
    if is_wide {
        seen.take_bottom(BAR);
    }
    if is_tall {
        seen.take_right(BAR);
    }
    let (columns, rows) = (width.min(seen.width / scale), height.min(seen.height / scale));
    let first = |at: i32, count: i32, side: i32| (at - count / 2).clamp(0, side - count);
    let window = Window {
        area: seen.center(columns * scale, rows * scale),
        scale,
        first: (first(pen.at.0, columns, width), first(pen.at.1, rows, height)),
    };

    window.dots().filter(|dot| picture.is_dark(*dot)).for_each(|dot| window.paint(dot, true, canvas));
    if let Some(from) = pen.from {
        pen.tool.draw(from, pen.at, &mut |dot| {
            if size.has(dot) {
                window.paint(dot, pen.tool.is_dark(), canvas);
            }
        });
    }
    draw_edge(&window, (columns, rows), size, canvas);
    if is_wide {
        let long = (room.width * columns / width).max(4);
        let x = room.x + (room.width - long) * window.first.0 / (width - columns);
        canvas.fill(Area::new(x, room.bottom(), long, 1), Ink::Dark);
    }
    if is_tall {
        let long = (room.height * rows / height).max(4);
        let y = room.y + (room.height - long) * window.first.1 / (height - rows);
        canvas.fill(Area::new(room.right(), y, 1, long), Ink::Dark);
    }
    draw_cursor(&window, pen, picture, canvas);
    draw_beside(album, pen, words, beside, canvas);
}

/// A line where the picture ends, with a gap between two dots of it. There is none where it goes on.
fn draw_edge(window: &Window, (columns, rows): (i32, i32), size: Size, canvas: &mut Canvas<'_>) {
    let ((width, height), (left, top)) = (sides(size), window.first);
    let Area { x, y, .. } = window.area;
    let (right, bottom) = (x + columns * window.scale, y + rows * window.scale);
    // From this far on the last dot of each cell is its gap already.
    let gap = i32::from(window.scale >= APART);
    let length = if window.scale > 2 { window.scale - 1 } else { window.scale };
    for column in 0..columns {
        let x = x + column * window.scale;
        for (y, _) in [(y - 1, top == 0), (bottom - gap, top + rows == height)].iter().filter(|(_, is_end)| *is_end) {
            canvas.fill(Area::new(x, *y, length, 1), Ink::Dark);
        }
    }
    for row in 0..rows {
        let y = y + row * window.scale;
        for (x, _) in [(x - 1, left == 0), (right - gap, left + columns == width)].iter().filter(|(_, is_end)| *is_end)
        {
            canvas.fill(Area::new(*x, y, 1, length), Ink::Dark);
        }
    }
}

fn draw_cursor(window: &Window, pen: &Pen, picture: Bitmap<'_>, canvas: &mut Canvas<'_>) {
    let cell = window.cell(pen.at);
    if window.scale < APART {
        // It hides the dots beside it, so that it is seen on anything.
        ring(cell.inset(-1, -1), Ink::Clear, canvas);
        ring(cell.inset(-2, -2), Ink::Dark, canvas);
        return;
    }
    // It is in the gaps around the dot. One that is dark has light in it again, or it would be lost among others.
    ring(Area::new(cell.x - 1, cell.y - 1, cell.width + 1, cell.height + 1), Ink::Dark, canvas);
    let mut is_dark = picture.is_dark(pen.at);
    if let Some(from) = pen.from {
        pen.tool.draw(from, pen.at, &mut |dot| {
            if dot == pen.at {
                is_dark = pen.tool.is_dark();
            }
        });
    }
    if is_dark {
        ring(Area::new(cell.x, cell.y, cell.width - 1, cell.height - 1), Ink::Clear, canvas);
    }
}

fn ring(area: Area, ink: Ink, canvas: &mut Canvas<'_>) {
    let Area { x, y, width, height } = area;
    for side in [
        Area::new(x, y, width, 1),
        Area::new(x, area.bottom() - 1, width, 1),
        Area::new(x, y + 1, 1, height - 2),
        Area::new(area.right() - 1, y + 1, 1, height - 2),
    ] {
        canvas.fill(side, ink);
    }
}

/// The tool, where it is, how large what it draws is, and the picture as small as it will be.
fn draw_beside(album: &Album, pen: &Pen, words: &Words, area: Area, canvas: &mut Canvas<'_>) {
    let part = &mut canvas.part(area);
    let is_portrait = part.is_portrait();
    let place = Line::from_format(format_args!("{}, {}", pen.at.0 + 1, pen.at.1 + 1));
    let long = |one: i32, other: i32| (one - other).abs() + 1;
    let size = match (pen.from, pen.tool) {
        (Some(from), Tool::Circle) => {
            Line::from_format(format_args!("{} {}", words.radius, shape::radius(from, pen.at)))
        }
        (Some(from), _) => Line::from_format(format_args!("{}x{}", long(from.0, pen.at.0), long(from.1, pen.at.1))),
        (None, _) => Line::from_format(format_args!("{}x{}", album.size().width, album.size().height)),
    };
    let frame = Line::from_format(format_args!("{}/{}", album.open() + 1, album.count()));
    let has_frames = album.count() > 1;
    let tool = words.tool(pen.tool);
    if is_portrait {
        let right = part.width() - 1;
        part.write(tool, 1, 3, Align::Left, Weight::Bold);
        part.write(place.as_str(), 1, 3 + LINE, Align::Left, Weight::Regular);
        part.write(size.as_str(), 1, 3 + 2 * LINE, Align::Left, Weight::Regular);
        if has_frames {
            part.write(frame.as_str(), right, 3 + 2 * LINE, Align::Right, Weight::Regular);
        }
        return;
    }
    part.write(tool, 1, 1, Align::Left, Weight::Bold);
    part.write(place.as_str(), 1, 3 + LINE, Align::Left, Weight::Regular);
    part.write(size.as_str(), 1, 3 + 2 * LINE, Align::Left, Weight::Regular);
    if has_frames {
        part.write(frame.as_str(), 1, 3 + 3 * LINE, Align::Left, Weight::Regular);
    }
    let left = Area::new(1, 4 + 4 * LINE, area.width - 3, area.height - 4 * LINE - 4);
    let (width, height) = sides(album.size());
    if width <= left.width && height <= left.height {
        draw_small(album.current(), left.x, left.bottom() - height, 1, part);
    }
}

fn draw_small(picture: Bitmap<'_>, x: i32, y: i32, scale: i32, canvas: &mut Canvas<'_>) {
    let (width, height) = sides(picture.size);
    for dot in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).filter(|dot| picture.is_dark(*dot)) {
        canvas.fill(Area::new(x + dot.0 * scale, y + dot.1 * scale, scale, scale), Ink::Dark);
    }
}

/// On its side, with its top where the top is once the keys are on the right.
fn draw_turned(picture: Bitmap<'_>, scale: i32, canvas: &mut Canvas<'_>) {
    let (width, height) = sides(picture.size);
    let place = canvas.area().center(height * scale, width * scale);
    for (x, y) in (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).filter(|dot| picture.is_dark(*dot)) {
        let (column, row) = (height - 1 - y, x);
        canvas.fill(Area::new(place.x + column * scale, place.y + row * scale, scale, scale), Ink::Dark);
    }
}

/// In the middle of the canvas.
fn draw_scaled(picture: Bitmap<'_>, scale: i32, is_alone: bool, canvas: &mut Canvas<'_>) {
    let (width, height) = sides(picture.size);
    if scale > 0 && is_alone && is_turned(picture.size, canvas.area()) {
        return draw_turned(picture, scale, canvas);
    }
    if scale > 0 {
        let place = canvas.area().center(width * scale, height * scale);
        return draw_small(picture, place.x, place.y, scale, canvas);
    }
    let of = shrink(picture.size, canvas.area());
    let (columns, rows) = ((width + of - 1) / of, (height + of - 1) / of);
    let place = canvas.area().center(columns, rows);
    for (x, y) in (0..rows).flat_map(|y| (0..columns).map(move |x| (x, y))) {
        let dots = (0..of * of).map(|at| (x * of + at % of, y * of + at / of));
        if 2 * dots.filter(|dot| picture.is_dark(*dot)).count() as i32 >= of * of {
            canvas.dot(place.x + x, place.y + y, Ink::Dark);
        }
    }
}

/// How large the picture is seen: 5x.
pub fn zoom_text(size: Size, zoom: u8, is_portrait: bool, has_strip: bool) -> Line {
    if zoom == WHOLE {
        return Line::from_format(format_args!("1:{}", shrink(size, room(is_portrait, has_strip))));
    }
    Line::from_format(format_args!("{zoom}x"))
}

/// The picture alone, as large as fits or as the person wants it. The note is over it, and only for a moment.
pub fn draw_view(picture: Bitmap<'_>, zoom: Option<u8>, is_alone: bool, note: Option<&str>, canvas: &mut Canvas<'_>) {
    let scale = zoom.map_or_else(|| fitting(picture.size, canvas.area(), is_alone), i32::from);
    draw_scaled(picture, scale, is_alone, canvas);
    if let Some(note) = note {
        let area = Area::new(0, canvas.height() - LINE - 1, Weight::Regular.width(note) + 4, LINE + 1);
        canvas.fill(area, Ink::Clear);
        canvas.write(note, 2, area.y + 1, Align::Left, Weight::Regular);
    }
}

/// The picture, and under it what Left and Right change.
pub fn draw_choice(
    picture: Bitmap<'_>,
    zoom: Option<u8>,
    note: Option<&str>,
    name: &str,
    value: &str,
    ways: [bool; 2],
    canvas: &mut Canvas<'_>,
) {
    let is_portrait = canvas.is_portrait();
    let (room, strip) = split(canvas.area(), is_portrait);
    draw_view(picture, zoom, false, note, &mut canvas.part(room));
    canvas.fill(Area::new(0, strip.y, strip.width, 1), Ink::Dark);
    let part = &mut canvas.part(strip);
    let (middle, right) = (part.width() / 2, part.width() - 4);
    let y = if is_portrait {
        part.write(name, middle, 3, Align::Center, Weight::Bold);
        part.write(value, middle, 3 + LINE, Align::Center, Weight::Regular);
        3 + LINE
    } else {
        let all = Line::from_format(format_args!("{name} {value}"));
        part.write(all.as_str(), middle, 2, Align::Center, Weight::Regular);
        2
    };
    for (arrow, x, is_open) in [(&TO_LEFT, 1, ways[0]), (&TO_RIGHT, right, ways[1])] {
        if is_open {
            part.draw(arrow, x, y + 1);
        }
    }
}
