// SPDX-License-Identifier: GPL-3.0-only

//! The device only says that it leaves a file out, and in a word why. Here is the same for whoever made the file: which of
//! theirs it is, what is wrong with it, and how to put it right.

use std::convert::Infallible;

use oxiflipper_area_look::{Found, Why};
use oxiflipper_files::{Error, Fault, Part, parts};
use oxiflipper_packs::{Animation, AnimationReader, Font, Form, ManifestReader, Size, TOGETHER, UPRIGHT};

use crate::Packed;

/// The file of the person, and what to say about it. `path` is as the device has it, without its start when it is long.
pub fn explain(packed: &Packed, path: &str, why: Why) -> (String, String) {
    let is_it = |own: &str| own == path || path.len() >= Found::PATH && own.ends_with(path);
    let Some((own, file)) = packed.files.iter().chain(&packed.inside).find(|(own, _)| is_it(own)) else {
        return (path.to_owned(), missing(packed, path, why));
    };
    let is_text = own.ends_with(".txt");
    let says = match why {
        _ if is_text => text(own, &file.bytes),
        Why::TooBig if own.ends_with(".u8f") => tall(&file.bytes),
        Why::TooBig => large(own, &file.bytes),
        Why::CutShort if own.ends_with(".u8f") => "it ends in the middle of a letter. Make it again".into(),
        Why::CutShort => "it ends before its last dot. It has another size than it should, or was cut off".into(),
        Why::WrongSize => "it says that it has no dots, or no pictures".into(),
        Why::NotAFont => "it is no font of u8g2. Make it with bdfconv, the program of u8g2, in format 1".into(),
        Why::Damaged => "it is packed in a way that cannot be read. Make it again from a PNG".into(),
        Why::Missing => "it is not there".into(),
    };
    (file.from.clone(), says)
}

/// Something that is asked for, and that no file was made for.
fn missing(packed: &Packed, path: &str, why: Why) -> String {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    let has = |file: String| packed.files.keys().any(|own| own.starts_with(&file));
    match (folder, name) {
        _ if why != Why::Missing => "the device cannot read it".into(),
        ("Anims", animation) => format!(
            "manifest.txt names it, and there is no such folder with a meta.txt in it. Take {animation} out of the list, or \
             put it there"
        ),
        (_, TOGETHER) => "there are no pictures beside its meta.txt".into(),
        (_, "meta.txt") if has(format!("{folder}/")) => {
            "it is missing. An animation is a folder of Anims itself, and the only one looked at in there is upright"
                .into()
        }
        (_, "meta.txt") => "it is missing. It says how the animation plays".into(),
        (_, "meta") => {
            "it is missing, because a .bm does not say its size. Give the icon its pictures as PNG, or its own meta"
                .into()
        }
        (_, "manifest.txt") => "it is missing. It says which animations there are".into(),
        _ if folder.starts_with("Anims") => {
            "meta.txt asks for it in \"Frames order\", and there is no picture with this number".into()
        }
        _ => "it is missing, and the icon says that it has so many pictures".into(),
    }
}

fn large(path: &str, bytes: &[u8]) -> String {
    let number =
        |at: usize| bytes.get(at * 4..).and_then(|rest| rest.first_chunk()).map(|four| u32::from_le_bytes(*four));
    let (Some(width), Some(height)) = (number(0), number(1)) else { return "it is too large".into() };
    let is_moving = path.ends_with("/meta");
    if Size::new(width, height).is_ok() && is_moving {
        return "an icon has at most 255 pictures, and shows at most 255 of them in a second".into();
    }
    format!("it has {width} by {height} dots, and the display has 128 by 64. Make it smaller")
}

fn tall(bytes: &[u8]) -> String {
    let size = bytes.len();
    match Font::new(bytes) {
        Ok(font) => {
            let tall = font.above() + font.below();
            format!(
                "its letters are up to {tall} dots tall, in {size} bytes, and there is no room for that. Take a smaller font, \
                 or fewer letters of it"
            )
        }
        Err(_) => format!("it has {size} bytes, and there is no room for so many"),
    }
}

/// The first thing that is wrong with a text file, by the line.
fn text(path: &str, bytes: &[u8]) -> String {
    let mut first = None;
    let mut each = |read: &mut dyn FnMut(&Part<'_>) -> Result<(), Error>| {
        let Ok(()) = parts(bytes, |part| {
            if let Err(error) = read(&part) {
                first.get_or_insert(error);
            }
            Ok::<_, Infallible>(())
        });
    };
    let last = if path == "Anims/manifest.txt" {
        let mut reader = ManifestReader::new();
        each(&mut |part| reader.read(part).map(|_| ()));
        reader.finish()
    } else {
        let is_upright = path.rsplit('/').nth(1) == Some(UPRIGHT);
        let mut reader = AnimationReader::of(if is_upright { Form::Upright } else { Form::Wide });
        each(&mut |part| reader.read(part));
        reader.unfinished().or(reader.finish().err())
    };
    // A line that cannot be read is also one that is missing at the end.
    match first.or(last) {
        Some(error) => said(error),
        None => "something in it makes no sense".into(),
    }
}

fn said(Error { line, fault }: Error) -> String {
    let what = match fault {
        Fault::OtherKind => "this is no file of this kind. Its first line has to be the Filetype".to_owned(),
        Fault::OtherVersion(version) => format!("it is of version {version}, and only version 1 is known"),
        Fault::Missing(key) => format!("\"{key}\" is missing"),
        Fault::Unknown => "this value is not known".to_owned(),
        Fault::NotText => "this is no text in UTF-8".to_owned(),
        Fault::NotNumber | Fault::NotHex | Fault::NotSwitch => "this is no number".to_owned(),
        Fault::OutOfRange => "this number is too large or too small".to_owned(),
        Fault::TooLong => "this text is too long".to_owned(),
        Fault::TooFew => "there are fewer numbers than frames, or no frames at all".to_owned(),
        Fault::TooMany => format!("there are too many. An animation has up to {} steps", Animation::MOST_STEPS),
    };
    format!("line {line}: {what}")
}
