// SPDX-License-Identifier: GPL-3.0-only

extern crate std;

use std::string::String;
use std::vec::Vec;

use oxiflipper_design::{HOLD, Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

use crate::{Screen, VideoPlayer};

const FILE: &str = "/ext/Film.bnd";

/// As the converter of Momentum's player writes it. All dots of a picture are its number, and all its samples too.
fn film(frames: u8, chunk: u16, rate: u16, height: u8, width: u8) -> Vec<u8> {
    let mut file = Vec::from(*b"BND!VID\x01");
    file.extend(u32::from(frames).to_le_bytes());
    file.extend(chunk.to_le_bytes());
    file.extend(rate.to_le_bytes());
    file.extend([height, width]);
    for frame in 0..frames {
        file.extend(std::iter::repeat_n(frame, usize::from(height) * usize::from(width) / 8 + usize::from(chunk)));
    }
    file
}

fn open(file: &[u8]) -> Stage<VideoPlayer> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose(FILE, file);
    Stage::with_file(slot, FILE, Language::English, Turn::Landscape)
}

fn shown(stage: &Stage<VideoPlayer>) -> (u32, u8) {
    let reel = &stage.app().film.as_ref().expect("it is open").reel;
    (reel.at(), reel.bits()[0])
}

/// With each rate that people convert to: whole, in order, and never the picture of another sound.
#[test]
fn the_picture_is_that_of_the_sound() {
    for (chunk, rate, times) in [(1470, 44_100, 1), (267, 8_000, 4), (735, 22_050, 2), (4_000, 32_000, 1)] {
        let mut stage = open(&film(100, chunk, rate, 64, 128));
        let start = 700;
        for step in 1..20_u32 {
            stage.wait(70);
            let time = start + step * 70;
            let heard = time * u32::from(rate) / 1000 / u32::from(chunk);
            let (frame, dots) = shown(&stage);
            assert_eq!(frame, u32::from(dots));
            assert!(frame.abs_diff(heard) <= 60 * u32::from(rate) / 1000 / u32::from(chunk) + 1, "{frame}, {heard}");
        }
        stage.wait(20_000);
        assert!(matches!(stage.app().screen, Screen::Over { .. }));
        let step = usize::from(chunk) * times;
        assert_eq!(stage.samples().len(), step * 100);
        for (frame, samples) in stage.samples().chunks(step).enumerate() {
            assert!(samples.iter().all(|sample| *sample == (frame as i16 - 128) * 256), "frame {frame} at {rate}");
        }
    }
}

#[test]
fn it_winds_and_stays_where_it_was() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("Film.bnd", &film(200, 1470, 44_100, 64, 128));
    let mut stage = Stage::<VideoPlayer>::new(slot, Language::English, Turn::Landscape);
    stage.press(Key::Ok);
    stage.press(Key::Ok);
    stage.press(Key::Ok);
    assert!(!stage.is_sounding());
    let before = shown(&stage);
    stage.press(Key::Right);
    assert_eq!(shown(&stage), (before.0 + 4, before.1 + 4));
    stage.press(Key::Left);
    assert_eq!(shown(&stage), before);
    stage.press(Key::Down);
    stage.press(Key::Back);
    assert_eq!(stage.slot().text("player.txt").map(|text| text.contains("Volume: 24")), Some(true));
    let samples = stage.samples().len();
    // The first row goes on with it.
    stage.press(Key::Ok);
    assert!(stage.is_sounding() && shown(&stage).0 > before.0);
    assert_eq!(stage.samples()[samples], ((i32::from(before.1) - 128) * 256 * 24 / 25) as i16);
}

/// The picture lies along the display in portrait, and whoever turned the device to see it has the keys on the right.
#[test]
fn the_keys_turn_with_the_picture() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose(FILE, &film(200, 1470, 44_100, 64, 128));
    let mut stage = Stage::<VideoPlayer>::with_file(slot, FILE, Language::English, Turn::Portrait);
    stage.press(Key::Ok);
    let start = shown(&stage).0;
    stage.hold(Key::Ok, HOLD);
    let mut goes = |pressed: Key| {
        stage.press(Turn::Portrait.key(pressed));
        (shown(&stage).0 - start, stage.app().volume)
    };
    assert_eq!([Key::Right, Key::Down, Key::Up, Key::Left].map(&mut goes), [(4, 25), (4, 24), (4, 25), (0, 25)]);
}

#[test]
fn what_is_no_video_is_told() {
    let long = |file: Vec<u8>| Vec::from(&file[..file.len() - 5]);
    for (file, name) in [
        (Vec::from(*b"BND!VID"), "NotVideo"),
        (film(1, 100, 8_000, 65, 128), "TooLarge"),
        (film(3, 0, 8_000, 64, 128), "Empty"),
        (long(film(1, 100, 8_000, 64, 128)), "Empty"),
    ] {
        let stage = open(&file);
        let Screen::Problem(wrong) = stage.app().screen else { panic!("{name} opened") };
        assert_eq!(String::from(name), std::format!("{wrong:?}"));
    }
    let stage = open(&long(film(3, 1_000, 8_000, 64, 128)));
    assert_eq!(stage.app().film.as_ref().map(|film| film.reel.video.frames), Some(2));
}
