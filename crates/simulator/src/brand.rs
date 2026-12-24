// SPDX-License-Identifier: GPL-3.0-only

//! The brand's files, made from the same pixels the display shows. docs/design/brand.md says how to use them.

use std::{error::Error, fmt::Write as _, fs, path::Path};

use embedded_graphics::{
    image::{Image, ImageRaw},
    pixelcolor::BinaryColor,
    prelude::*,
};
use oxiflipper_ui::{
    Frame, HEIGHT, WIDTH,
    brand::{MARK, WORDMARK},
};

const RUST: &str = "#B7410E";
const EMBER: &str = "#F08A4B";
const INK: &str = "#1B120C";
const FOAM: &str = "#FFF6EC";

pub fn write(folder: &Path) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(folder)?;
    let mark = |x, y, color| shape(&MARK, Point::new(x, y), color);
    let name = |x, y, color| shape(&WORDMARK, Point::new(x, y), color);

    let files = [
        ("mark.svg", svg(32, 32, &mark(0, 0, RUST))),
        ("mark-on-dark.svg", svg(32, 32, &mark(0, 0, EMBER))),
        ("logo.svg", svg(112, 32, &(mark(0, 0, RUST) + &name(40, 11, INK)))),
        ("logo-on-dark.svg", svg(112, 32, &(mark(0, 0, EMBER) + &name(40, 11, FOAM)))),
        (
            "icon.svg",
            svg(48, 48, &(format!(r#"<rect width="48" height="48" rx="11" fill="{RUST}"/>"#) + &mark(7, 8, FOAM))),
        ),
    ];
    for (file, content) in files {
        fs::write(folder.join(file), content)?;
    }
    Ok(())
}

fn svg(width: u32, height: u32, content: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" \
         shape-rendering=\"crispEdges\">{content}</svg>\n"
    )
}

/// The picture as one path, a rectangle for each run of pixels.
fn shape(picture: &ImageRaw<'_, BinaryColor>, at: Point, color: &str) -> String {
    let mut frame = Frame::new();
    let Ok(()) = Image::new(picture, at).draw(&mut frame);

    let mut path = String::new();
    for y in 0..HEIGHT as i32 {
        let mut x = 0;
        while x < WIDTH as i32 {
            let run = (x..WIDTH as i32).take_while(|x| frame.is_on(Point::new(*x, y))).count() as i32;
            if run > 0 {
                let Ok(()) = write!(path, "M{x} {y}h{run}v1h-{run}z") else { unreachable!("a String takes any text") };
            }
            x += run + 1;
        }
    }
    format!(r#"<path fill="{color}" d="{path}"/>"#)
}
