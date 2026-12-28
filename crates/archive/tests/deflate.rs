// SPDX-License-Identifier: GPL-3.0-only

//! What another packer makes comes out as it went in.

use miniz_oxide::deflate::{compress_to_vec, compress_to_vec_zlib};
use oxiflipper_archive::{Damaged, Unpacker, WINDOW, Zlib, ZlibFault};
use oxiflipper_hash::Crc32;
use proptest::prelude::*;

fn gzip(plain: &[u8], level: u8) -> Vec<u8> {
    let mut file = b"\x1f\x8b\x08\0\0\0\0\0\0\0".to_vec();
    file.extend(compress_to_vec(plain, level));
    file.extend(Crc32::of(plain).to_le_bytes());
    file.extend((plain.len() as u32).to_le_bytes());
    file
}

fn unpack(file: &[u8], piece: usize, window: &mut [u8]) -> Result<Vec<u8>, Damaged> {
    let (mut unpacker, mut plain) = (Unpacker::new("it.gz.tgz"), Vec::new());
    for mut bytes in file.chunks(piece) {
        while let new @ [_, ..] = unpacker.next(&mut bytes, window)? {
            plain.extend(new);
        }
    }
    unpacker.finish()?;
    Ok(plain)
}

/// Words that come again from near and from far, and between them what cannot be packed.
fn text() -> impl Strategy<Value = Vec<u8>> {
    let words = prop::collection::vec(prop::collection::vec(any::<u8>(), 1..400), 1..30);
    let order = prop::collection::vec((any::<prop::sample::Index>(), 1usize..40), 0..60);
    (words, order).prop_map(|(words, order)| {
        order.iter().flat_map(|(which, times)| words[which.index(words.len())].repeat(*times)).collect()
    })
}

fn unpack_zlib(file: &[u8], piece: usize, window: &mut [u8]) -> Result<Vec<u8>, ZlibFault> {
    let (mut stream, mut plain) = (Zlib::new(), Vec::new());
    for mut bytes in file.chunks(piece) {
        while let new @ [_, ..] = stream.next(&mut bytes, window)? {
            plain.extend(new);
        }
    }
    if stream.is_over() { Ok(plain) } else { Err(ZlibFault::Damaged) }
}

proptest! {
    #[test]
    fn it_comes_out_as_it_went_in(plain in text(), level in 0u8..=10, piece in 1usize..3000) {
        let mut window = vec![0xAA; WINDOW];
        prop_assert!(unpack(&gzip(&plain, level), piece, &mut window).as_ref() == Ok(&plain));
        prop_assert!(unpack_zlib(&compress_to_vec_zlib(&plain, level), piece, &mut window) == Ok(plain));
    }
}

/// As for who keeps the bytes of a stream elsewhere, and has little memory.
fn unpack_far(file: &[u8], piece: usize, window: &mut [u8]) -> Result<Vec<u8>, ZlibFault> {
    let (mut stream, mut plain) = (Zlib::new(), Vec::new());
    for mut bytes in file.chunks(piece) {
        loop {
            match stream.next(&mut bytes, window) {
                Ok([]) => break,
                Ok(new) => plain.extend(new),
                Err(fault) => {
                    let (back, count) = stream.wants(window).filter(|(back, _)| *back <= plain.len()).ok_or(fault)?;
                    let from = plain.len() - back;
                    let old = plain[from..plain.len().min(from + count)].to_vec();
                    stream.give(&old, window);
                    plain.extend(old);
                }
            }
        }
    }
    if stream.is_over() { Ok(plain) } else { Err(ZlibFault::Damaged) }
}

proptest! {
    #[test]
    fn what_is_further_back_than_the_window_can_be_given(
        plain in text(), level in 1u8..=10, piece in 1usize..3000, window in 1usize..2000,
    ) {
        let mut window = vec![0xAA; window];
        prop_assert!(unpack_far(&compress_to_vec_zlib(&plain, level), piece, &mut window) == Ok(plain));
    }
}

#[test]
fn a_smaller_window_is_enough_for_what_does_not_look_back_further() {
    let plain: Vec<u8> = (0..40_000_u32).map(|at| (at % 251 % 100) as u8).collect();
    let file = gzip(&plain, 6);
    assert!(unpack(&file, 512, &mut [0; 1024]) == Ok(plain));
    assert_eq!(unpack(&file, 512, &mut [0; 100]), Err(Damaged));
    assert_eq!(unpack(&file[..file.len() - 1], 512, &mut [0; 1024]), Err(Damaged));
}

#[test]
fn a_window_that_is_too_small_is_not_a_damaged_file() {
    let plain: Vec<u8> = (0..40_000_u32).map(|at| (at % 251 % 100) as u8).collect();
    let mut file = compress_to_vec_zlib(&plain, 6);
    assert!(unpack_zlib(&file, 512, &mut [0; 1024]) == Ok(plain));
    assert_eq!(unpack_zlib(&file, 512, &mut [0; 100]), Err(ZlibFault::NoRoom));
    *file.last_mut().expect("it has a sum") ^= 1;
    assert_eq!(unpack_zlib(&file, 512, &mut [0; 1024]), Err(ZlibFault::Damaged));
}
