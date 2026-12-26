// SPDX-License-Identifier: GPL-3.0-only

//! What somebody else packed comes out as it went in, and what nobody packed is refused.

use miniz_oxide::deflate::compress_to_vec;
use oxiflipper_rescue::Crc;
use oxiflipper_update::{Damaged, Unpacker, Workspace};
use proptest::prelude::*;

fn gzip(bytes: &[u8], level: u8) -> Vec<u8> {
    let mut sum = Crc::new();
    sum.add(bytes);
    let mut packed = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    packed.extend(compress_to_vec(bytes, level));
    packed.extend(sum.sum().to_le_bytes());
    packed.extend((bytes.len() as u32).to_le_bytes());
    packed
}

fn unpack(packed: &[u8], piece: usize) -> Result<Vec<u8>, Damaged> {
    let (mut unpacker, mut work) = (Unpacker::new("a.tar.gz"), Box::new(Workspace::new()));
    let mut all = Vec::new();
    for mut piece in packed.chunks(piece) {
        loop {
            let bytes = work.unpack(&mut unpacker, &mut piece)?;
            if bytes.is_empty() {
                break;
            }
            all.extend_from_slice(bytes);
        }
    }
    unpacker.finish().map(|()| all)
}

/// Pieces of noise that come again near and far, up to further back than the format can say.
fn archive() -> impl Strategy<Value = Vec<u8>> {
    let noise = prop::collection::vec(any::<u8>(), 1..3000);
    let again = prop::collection::vec((0..8_usize, 0..400_usize, 0..90_u8), 0..60);
    (noise, again).prop_map(|(noise, again)| {
        let mut all = noise.clone();
        for (from, times, letter) in again {
            all.extend_from_slice(&noise[noise.len() * from / 8..]);
            all.extend(std::iter::repeat_n(letter, times));
        }
        all
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(96))]

    #[test]
    fn what_was_packed_comes_out_as_it_was(bytes in archive(), level in 0..=10_u8, piece in 1..5000_usize) {
        prop_assert_eq!(unpack(&gzip(&bytes, level), piece), Ok(bytes));
    }

    #[test]
    fn a_packed_file_that_changed_on_its_way_is_refused(
        bytes in archive(),
        level in 0..=10_u8,
        at in any::<prop::sample::Index>(),
        bit in 0..8,
    ) {
        let mut packed = gzip(&bytes, level);
        let body = 10..packed.len();
        let at = body.start + at.index(body.len());
        packed[at] ^= 1_u8 << bit;
        // A bit that only fills the last byte of the body changes nothing.
        if let Ok(there) = unpack(&packed, 2048) {
            prop_assert_eq!(there, bytes);
        }
    }

    #[test]
    fn what_nobody_packed_ends_without_harm(noise in prop::collection::vec(any::<u8>(), 0..2000)) {
        let mut packed = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
        packed.extend(noise);
        let _ = unpack(&packed, 100);
    }
}
