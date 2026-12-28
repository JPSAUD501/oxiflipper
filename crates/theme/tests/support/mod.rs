// SPDX-License-Identifier: GPL-3.0-only

//! A theme that is made here.

use oxiflipper_theme::{Block, Header, Kind, Summary};

/// A letter as a full box, so many dots wide and high, on the line that letters stand on.
#[derive(Clone, Copy)]
pub struct Boxed {
    pub code: u8,
    pub width: u8,
    pub height: u8,
    pub below: u8,
}

/// Letters in the format of u8g2, one dot apart.
pub fn font(letters: &[Boxed]) -> Vec<u8> {
    const RUN: u8 = 8;
    const NUMBER: u8 = 6;
    let mut list = Vec::new();
    let (mut capitals, mut small) = (None, None);
    for Boxed { code, width, height, below } in letters.iter().copied() {
        if code >= b'A' {
            capitals.get_or_insert(list.len());
        }
        if code >= b'a' {
            small.get_or_insert(list.len());
        }
        let mut bits = Vec::new();
        let mut push = |number: u8, count: u8| bits.extend((0..count).map(|at| number >> at & 1));
        for number in [width, height] {
            push(number, NUMBER);
        }
        for signed in [0, -(below as i8), width as i8 + 1] {
            push((signed + (1 << (NUMBER - 1))) as u8, NUMBER);
        }
        if width * height > 0 {
            push(0, RUN);
            push(width * height, RUN);
            push(0, 1);
        }
        let dots =
            bits.chunks(8).map(|bits| bits.iter().rev().fold(0, |byte, bit| byte << 1 | bit)).collect::<Vec<_>>();
        list.extend([code, 2 + dots.len() as u8]);
        list.extend(dots);
    }
    let end = list.len();
    list.extend([0, 0]);
    let mut font = vec![letters.len() as u8, 0, RUN, RUN, NUMBER, NUMBER, NUMBER, NUMBER, NUMBER];
    font.resize(17, 0);
    font.extend((capitals.unwrap_or(end) as u16).to_be_bytes());
    font.extend((small.unwrap_or(end) as u16).to_be_bytes());
    font.extend([0, 0]);
    font.extend(list);
    font
}

/// The prepared file of a theme with these letters, and icons that are all dark, by their names and sizes.
pub fn prepared(digest: u32, fonts: &[(&str, Vec<u8>)], icons: &[(&str, u8, u8)]) -> Vec<u8> {
    let summary = Summary { letters: fonts.len() as u8, icons: icons.len() as u8, ..Summary::default() };
    let mut file = Header { summary, digest }.write().to_vec();
    let mut add = |kind, name: &str, bytes: &[u8]| {
        file.extend(Block { kind, name: name.len() as u8, bytes: bytes.len() as u16 }.write());
        file.extend(name.as_bytes());
        file.extend(bytes);
    };
    for (name, font) in fonts {
        add(Kind::Letters, name, font);
    }
    for (name, width, height) in icons {
        let mut icon = vec![*width, *height];
        icon.resize(2 + usize::from(width.div_ceil(8)) * usize::from(*height), 0xff);
        add(Kind::Icon, name, &icon);
    }
    file
}
