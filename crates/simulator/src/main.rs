// SPDX-License-Identifier: GPL-3.0-only

//! Draws on a computer what the firmware draws on the Flipper, with the same code.

use std::{env, error::Error, fs, io::BufWriter, path::Path};

use oxiflipper_ui::{Frame, HEIGHT, Key, Language, System, WIDTH};

mod brand;

/// Each pixel of the display becomes a square this wide.
const SCALE: usize = 4;
/// The display's own light, and its dots.
const LIT: [u8; 3] = [0xff, 0x8c, 0x29];
const DOT: [u8; 3] = [0x1b, 0x12, 0x0c];

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize()?;
    match env::args().nth(1).as_deref() {
        Some("screens") => screens(&root.join("docs/screens")),
        Some("brand") => brand::write(&root.join("assets/brand")),
        _ => Err("say what to draw: screens or brand".into()),
    }
}

fn screens(folder: &Path) -> Result<(), Box<dyn Error>> {
    const PATHS: [(&str, &[Key]); 4] = [
        ("home", &[]),
        ("menu", &[Key::Ok]),
        ("language", &[Key::Ok, Key::Ok]),
        ("about", &[Key::Ok, Key::Down, Key::Ok]),
    ];
    for (language, suffix) in [(Language::English, "en"), (Language::Portuguese, "pt-BR")] {
        for (name, keys) in PATHS {
            let mut system = System::new(language);
            keys.iter().for_each(|key| system.press(*key));
            save(&system.draw(), &folder.join(format!("{name}.{suffix}.png")))?;
        }
    }
    Ok(())
}

fn save(frame: &Frame, path: &Path) -> Result<(), Box<dyn Error>> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut pixels = Vec::with_capacity(WIDTH * HEIGHT * SCALE * SCALE);
    for y in 0..HEIGHT * SCALE {
        for x in 0..WIDTH * SCALE {
            pixels.push(u8::from(frame.is_on(((x / SCALE) as i32, (y / SCALE) as i32).into())));
        }
    }
    let file = BufWriter::new(fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, (WIDTH * SCALE) as u32, (HEIGHT * SCALE) as u32);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_palette([LIT, DOT].concat());
    encoder.write_header()?.write_image_data(&pixels)?;
    Ok(())
}
