// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_golden::open;
use oxiflipper_hash::{Crc32, Md5};

#[test]
fn a_file_has_the_sums_that_momentum_works_out() {
    for case in open("toolbox/sums").cases() {
        let bytes = case.hex("bytes");
        for piece in [1, 64, 100, 1000] {
            let (mut md5, mut crc) = (Md5::new(), Crc32::new());
            for bytes in bytes.chunks(piece) {
                md5.add(bytes);
                crc.add(bytes);
            }
            assert_eq!(str::from_utf8(&md5.letters()), Ok(case.get("md5")), "{}", case.name());
            assert_eq!(format!("{:08x}", crc.sum()), case.get("crc32"), "{}", case.name());
        }
    }
}
