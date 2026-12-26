// SPDX-License-Identifier: GPL-3.0-only

//! What is dark on the display, for files of Momentum and for a `.bmp` of each kind.

use oxiflipper_design::Turn;
use oxiflipper_image_viewer::ImageViewer;
use oxiflipper_kit::{Card, Language};
use oxiflipper_stage::{Slot, Stage};

/// The dots of the display that this file makes dark, in its middle.
fn shown(ends: &str, file: &[u8], width: usize, height: usize) -> Vec<Vec<bool>> {
    let mut slot = Slot::new(Card::In(&[]));
    let name = format!("/ext/picture{ends}");
    slot.put(&name, file);
    let mut stage = Stage::<ImageViewer>::with_file(slot, &name, Language::English, Turn::Landscape);
    stage.wait(500);
    let frame = stage.draw();
    let (left, top) = ((128 - width) / 2, (64 - height) / 2);
    let row = |y| (0..width).map(|x| frame.is_dark(left + x, top + y)).collect();
    (0..height).map(row).collect()
}

#[test]
fn a_picture_of_momentum_has_the_same_dots() {
    for case in oxiflipper_golden::open("apps/image_viewer").cases() {
        let width: usize = case.get("width").parse().expect("a number");
        let picture = case.hex("picture");
        let rows = picture.chunks_exact(width.div_ceil(8));
        let height = rows.len();
        let wanted: Vec<Vec<bool>> =
            rows.map(|row| (0..width).map(|x| row[x / 8] & 0x80 >> (x % 8) != 0).collect()).collect();
        assert!(shown(case.get("ends"), &case.hex("file"), width, height) == wanted, "{}", case.name());
    }
}

/// As a program that paints saves it: black is 0 and white is the highest color.
fn bmp(picture: &[Vec<bool>], depth: usize, is_top_first: bool) -> Vec<u8> {
    let (width, height) = (picture[0].len(), picture.len());
    let colors: usize = if depth <= 8 { 1 << depth } else { 0 };
    let start = 54 + 4 * colors;
    let mut file = vec![0; start];
    file[..2].copy_from_slice(b"BM");
    file[10..14].copy_from_slice(&(start as u32).to_le_bytes());
    file[14] = 40;
    file[18] = width as u8;
    let signed = if is_top_first { -(height as i32) } else { height as i32 };
    file[22..26].copy_from_slice(&signed.to_le_bytes());
    (file[26], file[28]) = (1, depth as u8);
    if colors > 0 {
        file[start - 4..start].fill(0xff);
    }
    let mut rows: Vec<&Vec<bool>> = picture.iter().collect();
    if !is_top_first {
        rows.reverse();
    }
    for row in rows {
        let mut bytes = vec![0_u8; (width * depth).div_ceil(32) * 4];
        for bit in (0..width * depth).filter(|bit| !row[bit / depth]) {
            bytes[bit / 8] |= 0x80 >> (bit % 8);
        }
        file.extend(bytes);
    }
    file
}

#[test]
fn a_bmp_of_each_kind_has_the_same_dots() {
    let picture: Vec<Vec<bool>> =
        (0..20).map(|y: usize| (0..37).map(|x: usize| x * x / 9 % 5 < y % 7).collect()).collect();
    for depth in [1, 4, 8, 24, 32] {
        for is_top_first in [false, true] {
            let file = bmp(&picture, depth, is_top_first);
            assert!(shown(".bmp", &file, 37, 20) == picture, "{depth} bits, {is_top_first}");
        }
    }
}
