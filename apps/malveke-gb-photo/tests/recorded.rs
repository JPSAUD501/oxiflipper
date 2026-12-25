// SPDX-License-Identifier: GPL-3.0-only

//! The colors and the images against those of Momentum's app.

use oxiflipper_golden::open;
use oxiflipper_kit::Card;
use oxiflipper_malveke_gb_photo::{
    palettes::PALETTES,
    photo::{Image, Photo},
};
use oxiflipper_stage::Slot;

#[test]
fn each_palette_has_the_colors_of_momentum() {
    let golden = open("apps/gb_photo");
    let theirs = golden.cases().iter().filter(|case| case.name().starts_with("palette"));
    let theirs: Vec<(String, String)> = theirs
        .map(|case| (String::from_utf8(case.quoted("name")).expect("text"), case.get("colors").to_owned()))
        .collect();
    let ours = PALETTES.iter().map(|palette| {
        let colors = palette.colors.map(|color| format!("{color:06X}"));
        (palette.code.to_owned(), colors.join(" "))
    });
    assert_eq!(ours.collect::<Vec<_>>(), theirs);
}

#[test]
fn an_image_is_the_one_that_momentum_makes() {
    let golden = open("apps/gb_photo");
    let case = golden.cases().iter().find(|case| case.name().starts_with("image")).expect("an image");
    // The first picture of a save is after this many bytes.
    let picture = (0..3584_usize).map(|at| ((7 * at + 13 * (at / 16)) % 256) as u8);
    let save: Vec<u8> = std::iter::repeat_n(0, 0x2000).chain(picture).collect();
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("Camera.sav", &save);
    let mut photo = Photo::EMPTY;
    photo.load(&mut slot, "Camera.sav", 0).expect("it is there");

    let mut image = Image::new(&photo, &PALETTES[1].colors);
    let mut file = Vec::new();
    let mut piece = [0; 101];
    loop {
        match image.fill(&mut piece) {
            0 => break,
            count => file.extend_from_slice(&piece[..count]),
        }
    }
    assert_eq!(file.len().to_string(), case.get("length"));
    assert_eq!(file[..54], case.hex("head"));
    for row in [0, 13, 111] {
        let start = 54 + 384 * row;
        assert_eq!(file[start..start + 384], case.hex(&format!("row {row}")), "row {row}");
    }
}
