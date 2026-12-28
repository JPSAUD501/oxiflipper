// SPDX-License-Identifier: GPL-3.0-only

//! Themes that were drawn here: what is said about them, where they go, and how they look.

mod common;

use std::fs;

use common::Folder;
use oxiflipper_themes::{Kind, Plan, Report, State, Theme, find};

const META: &str = "Filetype: Flipper Animation\nVersion: 1\n\nWidth: 9\nHeight: 2\nPassive frames: 2\nActive frames: 1\n\
    Frames order: 0 1 2\nActive cycles: 1\nFrame rate: 2\nDuration: 3600\nActive cooldown: 0\n\nBubble slots: 0\n";

fn list(names: &[&str]) -> String {
    let entry = |name: &&str| {
        format!("\nName: {name}\nMin butthurt: 0\nMax butthurt: 14\nMin level: 1\nMax level: 30\nWeight: 3\n")
    };
    let entries: String = names.iter().map(entry).collect();
    format!("Filetype: Flipper Animation Manifest\nVersion: 1\n{entries}")
}

/// A PNG in colors, and dark where this says so.
fn png(width: u32, height: u32, is_dark: impl Fn(u32, u32) -> bool) -> Vec<u8> {
    let dots = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let dots: Vec<u8> = dots.flat_map(|(x, y)| if is_dark(x, y) { [0; 3] } else { [255; 3] }).collect();
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().expect("a header");
    writer.write_image_data(&dots).expect("the dots");
    writer.finish().expect("the end");
    file
}

/// An animation with a bar that goes to the right.
fn put_animation(folder: &Folder, name: &str) {
    folder.put(&format!("{name}/meta.txt"), META.as_bytes());
    for at in 0..3 {
        folder.put(&format!("{name}/frame_{at}.png"), &png(9, 2, |x, _| x == at));
    }
}

fn theme(folder: &Folder, name: &str) -> Theme {
    let mut found = find(&folder.path().join(name)).expect("a theme");
    found.pop().expect("one")
}

fn said(report: &Report, kind: Kind) -> Vec<&str> {
    let of_kind = report.problems.iter().filter(|problem| problem.kind == kind);
    let mut files: Vec<_> = of_kind.flat_map(|problem| &problem.files).map(String::as_str).collect();
    files.sort_unstable();
    files
}

#[test]
fn each_problem_names_the_file_that_the_person_has() {
    let folder = Folder::new("problems");
    let put = |path: &str, bytes: &[u8]| folder.put(&format!("Rain/{path}"), bytes);
    let picture = png(9, 2, |x, _| x == 0);
    put_animation(&folder, "Rain/Anims/Wave");
    put_animation(&folder, "Rain/Anims/Other");
    put_animation(&folder, "Rain/Anims/Short");
    fs::remove_file(folder.path().join("Rain/Anims/Short/frame_1.png")).expect("it is there");
    put_animation(&folder, "Rain/Anims/Large");
    put("Anims/Large/frame_2.PNG", &png(10, 2, |_, _| true));
    fs::remove_file(folder.path().join("Rain/Anims/Large/frame_2.png")).expect("it is there");
    put_animation(&folder, "Rain/Anims/Words");
    put("Anims/Words/meta.txt", META.replace("rate: 2", "rate: fast").as_bytes());
    put("Anims/manifest.txt", list(&["Wave", "Short", "Large", "Words", "Gone"]).as_bytes());
    put("Icons/Archive/dir_10px.png", &picture);
    put("Icons/Archive/ir_10px.png", &png(129, 1, |_, _| true));
    put("Icons/Archive/u2f_10px.png", &picture[..40]);
    put("Icons/Archive/Nfc_10px/frame_rate", b"often");
    put("Icons/Archive/Nfc_10px/frame_00.png", &picture);
    put("Icons/loose.png", &picture);
    put("Fonts/Primary.c", b"const uint8_t it[9] U8G2_FONT_SECTION(\"it\") = \n  \"\\400\";\n");
    put("Fonts/Secondary.u8f", b"these are no letters");
    let golden = oxiflipper_golden::open("packs/packer");
    let font = golden.cases()[0]
        .all("packed")
        .find_map(|file| file.strip_prefix("Fonts/Primary.u8f "))
        .expect("it was recorded");
    let font: Vec<u8> =
        (0..font.len()).step_by(2).map(|at| u8::from_str_radix(&font[at..at + 2], 16).expect("two digits")).collect();
    put("Fonts/Keyboard.u8f", &font);

    let report = theme(&folder, "Rain").pack().expect("it can be read").look();
    assert_eq!(
        said(&report, Kind::Stops),
        ["Fonts/Primary.c", "Icons/Archive/Nfc_10px/frame_rate", "Icons/Archive/u2f_10px.png"]
    );
    assert_eq!(
        said(&report, Kind::Wrong),
        [
            "Anims/Gone",
            "Anims/Large/frame_2.PNG",
            "Anims/Short/frame_1.bm",
            "Anims/Words/meta.txt",
            "Fonts/Secondary.u8f",
            "Icons/Archive/Nfc_10px/meta",
            "Icons/Archive/ir_10px.png",
            "Icons/loose.png",
        ]
    );
    assert_eq!(said(&report, Kind::Note), ["Anims/Other", "Fonts/Keyboard.u8f", "Fonts/Keyboard.u8f"]);
    let line = report.problems.iter().find(|problem| problem.files == ["Anims/Words/meta.txt"]).expect("it was said");
    assert!(line.says.contains("line 10"), "{}", line.says);
    assert_eq!((report.letters, report.icons), (1, 1));
    assert!(report.is_stopped());
}

/// Momentum's packer goes by the names alone, so there the tenth picture is the second one.
#[test]
fn the_pictures_of_an_icon_go_by_their_numbers() {
    let folder = Folder::new("numbers");
    folder.put("Rain/Icons/Archive/Nfc_10px/frame_rate", b"3\n");
    for at in 1..=11 {
        let picture = png(16, 1, |x, _| x == at);
        folder.put(&format!("Rain/Icons/Archive/Nfc_10px/frame_{at}.png"), &picture);
    }
    let packed = theme(&folder, "Rain").pack().expect("it can be read");
    for at in 0..11_u16 {
        let file = &packed.files[&format!("Icons/Archive/Nfc_10px/frame_{at:02}.bm")];
        assert_eq!(file.bytes, [&[0][..], &(2_u16 << at).to_le_bytes()].concat(), "{}", file.from);
    }
    assert!(packed.look().is_right());
}

#[test]
fn what_is_not_ours_stays_until_the_person_says_so() {
    let folder = Folder::new("places");
    folder.put("Rain/Icons/Archive/dir_10px.png", &png(9, 2, |x, _| x == 0));
    let own = folder.path().join("Rain");
    let icon = "Icons/Archive/dir_10px.bmx";
    let save = |is_over: bool| {
        let plan = Plan::new(&own, None, is_over).map_err(|error| error.path)?;
        let [planned] = &plan.themes[..] else { panic!("{plan:?}") };
        let packed = planned.theme.pack().expect("it can be read");
        plan.save(planned, &packed).expect("there is room");
        Ok((planned.state, fs::read(planned.to.join(icon)).expect("it was made")))
    };
    let made = folder.path().join("asset_packs/Rain");
    let (state, first) = save(false).expect("nothing is there");
    assert_eq!(state, State::Nothing);
    assert_eq!(save(false), Ok((State::Ours, first.clone())));

    // The device writes this one beside the files.
    folder.put("asset_packs/Rain/.oxi.theme", b"prepared");
    assert_eq!(save(false), Ok((State::Ours, first.clone())));

    folder.put("asset_packs/Rain/Icons/Archive/mine.bmx", b"mine");
    assert_eq!(save(false), Err(made.clone()));
    assert!(made.join("Icons/Archive/mine.bmx").exists());
    assert_eq!(save(true), Ok((State::Theirs, first)));
    assert!(!made.join("Icons/Archive/mine.bmx").exists());

    // Neither its own folder nor one around it or in it, whatever the person says.
    for to in [folder.path(), &own, &own.join("Rain/..")] {
        assert!(Plan::new(&own, Some(to), true).is_err(), "{}", to.display());
    }
    let mut left: Vec<_> = fs::read_dir(folder.path().join("asset_packs")).expect("it is there").collect();
    assert_eq!(left.drain(..).filter(Result::is_ok).count(), 2, "the theme and the record");
}

#[test]
fn a_theme_is_drawn_by_the_screen_of_the_device() {
    let folder = Folder::new("preview");
    put_animation(&folder, "Rain/Anims/Wave");
    put_animation(&folder, "Rain/Anims/Late");
    folder.put("Rain/Anims/manifest.txt", list(&["Wave", "Late"]).as_bytes());
    folder.put("Rain/Icons/Archive/dir_10px.png", &png(9, 2, |x, _| x == 0));
    let packed = theme(&folder, "Rain").pack().expect("it can be read");
    let preview = packed.preview(1).expect("it can be drawn").expect("there is something");
    assert_eq!((preview.rows, preview.left), (vec!["Wave".to_owned(), "icons".to_owned()], 1));

    let mut reader = png::Decoder::new(std::io::Cursor::new(preview.png)).read_info().expect("a PNG");
    let mut dots = vec![0; reader.output_buffer_size().expect("it fits")];
    let shape = reader.next_frame(&mut dots).expect("the dots");
    let row = &dots[(2 * (6 + 3 + 63)) as usize * shape.line_size..][..shape.line_size];
    // The lowest row of the display, in each of the pictures. Every dot is two wide, and 1 is a dark one.
    let bars: Vec<_> = (0..3)
        .map(|column| (0..9).filter(|x| row[2 * (6 + column * (128 + 6 + 6) + 3 + x)] == 1).collect::<Vec<_>>())
        .collect();
    assert_eq!(bars, [[0], [1], [2]], "both parts of the animation");
}

#[test]
fn the_pictures_for_a_display_held_upright_go_with_their_animation() {
    let folder = Folder::new("upright");
    put_animation(&folder, "Rain/Anims/Wave");
    put_animation(&folder, "Rain/Anims/Wave/upright");
    let tall = META.replace("Width: 9\nHeight: 2", "Width: 64\nHeight: 128");
    folder.put("Rain/Anims/Wave/upright/meta.txt", tall.as_bytes());
    for at in 0..3 {
        folder.put(&format!("Rain/Anims/Wave/upright/frame_{at}.png"), &png(64, 128, |x, _| x == at));
    }
    folder.put("Rain/Anims/manifest.txt", list(&["Wave"]).as_bytes());
    let report = theme(&folder, "Rain").pack().expect("it can be read").look();
    assert_eq!((report.animations, report.is_right()), (1, true), "{:?}", report.problems);

    // What fits only when the display is held across does not fit here.
    folder.put("Rain/Anims/Wave/upright/meta.txt", META.replace("Width: 9", "Width: 128").as_bytes());
    let report = theme(&folder, "Rain").pack().expect("it can be read").look();
    let wrong = said(&report, Kind::Wrong);
    assert!(wrong.contains(&"Anims/Wave/upright/meta.txt"), "{wrong:?}");
    assert_eq!(report.animations, 1, "it still plays with the others");
}

/// Our own theme goes to the card like this. A theme that a person packs for both firmwares does not.
#[test]
fn a_theme_with_its_pictures_together_plays_the_same_from_fewer_files() {
    let folder = Folder::new("together");
    put_animation(&folder, "Rain/Anims/Wave");
    folder.put("Rain/Anims/manifest.txt", list(&["Wave"]).as_bytes());
    let theme = theme(&folder, "Rain");
    let (each, together) = (theme.pack().expect("it can be read"), theme.pack_together().expect("it can be read"));
    assert_eq!(
        together.files.keys().collect::<Vec<_>>(),
        ["Anims/Wave/frames.bms", "Anims/Wave/meta.txt", "Anims/manifest.txt"]
    );
    let drawn = |packed: &oxiflipper_themes::Packed| packed.preview(1).expect("it can be drawn").expect("one").png;
    assert_eq!(drawn(&together), drawn(&each));
    assert_eq!((together.look().animations, together.look().is_right()), (1, true));

    // The same file is taken as it is.
    for (path, file) in &together.files {
        folder.put(&format!("Packed/{path}"), &file.bytes);
    }
    let again = self::theme(&folder, "Packed").pack().expect("it can be read");
    assert_eq!(again.files["Anims/Wave/frames.bms"].bytes, together.files["Anims/Wave/frames.bms"].bytes);

    // A picture that is not there has the name that whoever drew it knows.
    fs::remove_file(folder.path().join("Rain/Anims/Wave/frame_1.png")).expect("it is there");
    let report = theme.pack_together().expect("it can be read").look();
    assert_eq!(said(&report, Kind::Wrong), ["Anims/Wave/frame_1.bm"]);
}

#[test]
fn a_large_theme_is_looked_at_whole() {
    let folder = Folder::new("large");
    let icon = [&[9, 0, 0, 0, 2, 0, 0, 0, 0][..], &vec![0; 20 << 20]].concat();
    folder.put("Rain/Icons/Archive/dir_10px.bmx", &icon);
    let report = theme(&folder, "Rain").pack().expect("it can be read").look();
    assert_eq!((report.icons, report.is_right()), (1, true));
}
