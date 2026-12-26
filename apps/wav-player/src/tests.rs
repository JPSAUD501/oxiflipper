// SPDX-License-Identifier: GPL-3.0-only

extern crate std;

use std::format;
use std::vec::Vec;

use oxiflipper_design::{Key, Turn};
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

use crate::volume::Volume;
use crate::{Screen, WavPlayer};

const FILE: &str = "/ext/wav_player/Song.wav";

struct Format {
    tag: u16,
    channels: u16,
    rate: u32,
    bits: u16,
}

const PLAIN: Format = Format { tag: 1, channels: 1, rate: 8_000, bits: 16 };

/// A file with these chunks between what it is and its samples.
fn wav(format: &Format, chunks: &[u8], data: &[u8]) -> Vec<u8> {
    let step = format.channels * format.bits / 8;
    let mut what = Vec::new();
    what.extend(format.tag.to_le_bytes());
    what.extend(format.channels.to_le_bytes());
    what.extend(format.rate.to_le_bytes());
    what.extend((format.rate * u32::from(step)).to_le_bytes());
    what.extend(step.to_le_bytes());
    what.extend(format.bits.to_le_bytes());
    if format.tag == 0xFFFE {
        what.extend([22, 0, 24, 0, 3, 0, 0, 0, 1, 0]);
        what.extend(b"\0\0\0\0\x10\0\x80\0\0\xAA\0\x38\x9B\x71");
    }
    let mut file = Vec::from(*b"RIFF\0\0\0\0WAVEfmt ");
    file.extend((what.len() as u32).to_le_bytes());
    file.extend(what);
    file.extend(chunks);
    file.extend(b"data");
    file.extend((data.len() as u32).to_le_bytes());
    file.extend(data);
    file
}

fn open(file: &[u8], settings: &str) -> Stage<WavPlayer> {
    let mut slot = Slot::new(Card::In(&[]));
    slot.put("player.txt", settings.as_bytes());
    slot.choose(FILE, file);
    Stage::with_file(slot, FILE, Language::English, Turn::Landscape)
}

fn settings(volume: u8, repeats: bool) -> std::string::String {
    let repeats = u8::from(repeats);
    format!("Filetype: Oxiflipper WAV Player Settings\nVersion: 1\nVolume: {volume}\nRepeat: {repeats}\n")
}

fn ramp(count: i16) -> Vec<i16> {
    (0..count).map(|sample| sample.wrapping_mul(7)).collect()
}

fn bytes(samples: &[i16]) -> Vec<u8> {
    samples.iter().flat_map(|sample| sample.to_le_bytes()).collect()
}

/// As the speaker gets it, which is what the samples of a test are compared as.
fn heard(samples: &[i16], volume: u8) -> Vec<i16> {
    samples.iter().map(|sample| Volume::new(volume).of(*sample)).collect()
}

/// Files of 8 bits are not the same on purpose. The middle of such a sample is 128, and Momentum's player takes it for
/// 127, so what is silent in the file is a hum there.
#[test]
fn it_is_as_loud_as_in_momentum() {
    for case in oxiflipper_golden::open("apps/wav_player").cases() {
        let [channels, bits, down] = ["channels", "bits", "down"].map(|key| case.get(key).parse::<u16>().expect(key));
        let steps = Volume::MOST - down as u8;
        let file = case.hex("file");
        let ours: Vec<i16> = if bits == 16 {
            let stage = open(&wav(&Format { channels, bits, ..PLAIN }, b"", &file), &settings(steps, false));
            stage.samples().to_vec()
        } else {
            let middle =
                |bytes: &[u8]| bytes.iter().map(|byte| i32::from(*byte)).sum::<i32>() / i32::from(channels) - 127;
            let samples = file.chunks(channels.into()).map(|bytes| (middle(bytes) * 258).min(32_767) as i16);
            samples.map(|sample| Volume::new(steps).of(sample)).collect()
        };
        let theirs = case.hex("speaker");
        assert_eq!(ours.len(), theirs.len(), "{}", case.name());
        for (ours, theirs) in ours.iter().zip(theirs) {
            let ours = i32::from(*ours) * 127 / 32_767 + 127;
            assert!((ours - i32::from(theirs)).abs() <= 2, "{}: {ours} and {theirs}", case.name());
        }
    }
}

#[test]
fn every_way_to_write_the_samples_is_heard_the_same() {
    let samples = ramp(300);
    let more = |sign: usize, sample: &i16| {
        let mut bytes = std::vec![0x55; sign];
        bytes.extend(sample.to_le_bytes());
        bytes
    };
    let two: Vec<u8> = samples.iter().flat_map(|sample| bytes(&[*sample; 2])).collect();
    let three: Vec<u8> = samples.iter().flat_map(|sample| more(1, sample)).collect();
    let four: Vec<u8> = samples.iter().flat_map(|sample| more(2, sample)).collect();
    let float: Vec<u8> = samples.iter().flat_map(|sample| (f32::from(*sample) / 32_766.5).to_le_bytes()).collect();
    let cover = b"LIST\x05\0\0\0INFOx\0junk\0\0\0\0";
    let mut cut = wav(&PLAIN, b"", &bytes(&samples));
    cut[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
    for (name, file) in [
        ("plain", wav(&PLAIN, b"", &bytes(&samples))),
        ("with a cover", wav(&PLAIN, cover, &bytes(&samples))),
        ("never finished", cut),
        ("two channels", wav(&Format { channels: 2, ..PLAIN }, b"", &two)),
        ("24 bits, in the long form", wav(&Format { tag: 0xFFFE, bits: 24, ..PLAIN }, b"", &three)),
        ("32 bits", wav(&Format { bits: 32, ..PLAIN }, b"", &four)),
        ("numbers with a point", wav(&Format { tag: 3, bits: 32, ..PLAIN }, b"", &float)),
        ("twice too fast", wav(&Format { rate: 192_000, ..PLAIN }, b"", &two)),
    ] {
        assert_eq!(open(&file, &settings(10, false)).samples(), heard(&samples, 10), "{name}");
    }
    let quiet = open(&wav(&Format { bits: 8, ..PLAIN }, b"", &[128; 100]), &settings(25, false));
    assert_eq!(quiet.samples(), [0; 100]);
}

#[test]
fn a_long_file_is_heard_whole() {
    let samples = ramp(i16::MAX);
    let stereo: Vec<u8> = samples.iter().flat_map(|sample| bytes(&[*sample; 2])).collect();
    let format = Format { channels: 2, rate: 44_100, ..PLAIN };
    let mut stage = open(&wav(&format, b"", &stereo), &settings(25, false));
    stage.wait(1_000);
    assert!(!stage.is_sounding());
    assert_eq!(stage.samples(), heard(&samples, 25));
    assert!(matches!(stage.app().screen, Screen::Over { .. }));
}

#[test]
fn nothing_is_lost_or_heard_twice_in_a_pause() {
    let samples = ramp(30_000);
    let mut stage = open(&wav(&PLAIN, b"", &bytes(&samples)), &settings(3, false));
    stage.wait(200);
    stage.press(Key::Ok);
    assert!(!stage.is_sounding());
    let (before, at) = (stage.samples().len(), stage.app().song.as_ref().expect("it is open").next as usize);
    // It was heard up to a little before what the speaker had.
    assert!(at < before && before - at <= 2048);
    stage.wait(3_000);
    stage.press(Key::Ok);
    let heard = heard(&samples, 3);
    assert_eq!(stage.samples()[before..before + 512], heard[at..at + 512]);
}

#[test]
fn it_begins_again_or_ends_as_the_person_likes() {
    let samples = ramp(800);
    let mut stage = open(&wav(&PLAIN, b"", &bytes(&samples)), &settings(3, true));
    stage.wait(500);
    assert!(stage.is_sounding());
    assert_eq!(stage.samples()[800..1600], heard(&samples, 3));
    let at = stage.app().song.as_ref().expect("it is open").shown;
    assert!(at < 800);
}

#[test]
fn the_volume_and_the_place_stay() {
    let mut slot = Slot::new(Card::In(&[]));
    slot.choose(FILE, &wav(&PLAIN, b"", &bytes(&ramp(32_000))));
    let mut stage = Stage::<WavPlayer>::new(slot, Language::English, Turn::Portrait);
    stage.press(Key::Ok);
    stage.press(Key::Ok);
    stage.press(Key::Down);
    stage.press(Key::Down);
    stage.press(Key::Ok);
    let place = |stage: &Stage<WavPlayer>| stage.app().song.as_ref().expect("it is open").next;
    let before = place(&stage);
    stage.press(Key::Right);
    assert_eq!(place(&stage), before + 320);
    stage.press(Key::Left);
    stage.press(Key::Back);
    assert_eq!(place(&stage), before);
    assert_eq!(stage.slot().text("player.txt"), Some(settings(23, true).as_str()));
    // The first row goes on with it.
    stage.press(Key::Ok);
    assert!(stage.is_sounding());
    assert!(place(&stage) > before);
}

#[test]
fn the_sounds_that_come_with_it_are_heard_to_their_end() {
    for (number, sample) in crate::SAMPLES.iter().enumerate() {
        let mut stage = Stage::<WavPlayer>::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape);
        // They are not to repeat.
        [Key::Up, Key::Ok, Key::Up, Key::Ok].into_iter().for_each(|key| stage.press(key));
        (0..number).for_each(|_| stage.press(Key::Down));
        stage.press(Key::Ok);
        stage.wait(2_000);
        assert!(matches!(stage.app().screen, Screen::Over { .. }), "{}", sample.name);
        assert_eq!(stage.samples().len(), sample.bytes.len() - 44, "{}", sample.name);
        // Another one is right there.
        [Key::Down, Key::Ok].into_iter().for_each(|key| stage.press(key));
        assert!(matches!(stage.app().screen, Screen::Samples { selected } if selected == number));
    }
}
