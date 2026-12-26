// SPDX-License-Identifier: GPL-3.0-only

//! Signatures of real tags. Some are the samples that Proxmark3 publishes with the keys, and the others are in the card
//! files that come with Momentum's own tests.

use oxiflipper_nxp::{
    Check,
    Tags::{self, *},
};

const SIGNED: [(Tags, u64, u128, u128); 9] = [
    (UltralightEv1, 0x04C1285A373080, 0xCEA2EB0B3C95D0844A95B824A7553703, 0xB3702378033BF0987899DB70151A19E7),
    (UltralightEv1, 0x04C2285A373080, 0xA561506723D422D29ED9F93E60D20B9E, 0xD1E05CC1BF81DA19FE500CA0B81CC0ED),
    (UltralightEv1, 0x041574F2B05E81, 0xA4377DE58C2F88D80460416E3AC8CDDB, 0x19942612C5D012B0EB88057289F2A561),
    (Ntag21x, 0x04E10CDA993C80, 0x8B76052EE42F5567BEB53238B3E3F995, 0x0707C0DCC956B5C5EFCFDB709B2D82B3),
    (Ntag21x, 0x04515CFA6F7381, 0x4221E46C796A815EEA0D936D85EE4B0C, 0x2A00D577F1C567F36375F8EB86485E6B),
    (Ntag21x, 0x04AC6B72BA6C80, 0x2DAEBCAF84B88587C2FBFE7613588672, 0x8E1D3CB5DA242344E5634D4C82FBD718),
    (Ntag21x, 0x04D9650A325E80, 0x482AF2010FF2F5A79AD5796ECB145448, 0x98D1575D8A23A9B0E820023ECDC816DB),
    (Icode, 0xE0040118009B5FEE, 0x32D9E7579CD77E6F1FA11419231E8748, 0x26984C5F189FDE1421684563A9663377),
    (Icode, 0xE00401082AD28E83, 0xCAE8183CB4823C765AFDEB78C9D66C95, 0x9990FD52A5820E76E1D6E025D76EAD79),
];

fn check(tags: Tags, uid: u64, r: u128, s: u128) -> bool {
    let mut signature = [0; 32];
    signature[..16].copy_from_slice(&r.to_be_bytes());
    signature[16..].copy_from_slice(&s.to_be_bytes());
    let uid = uid.to_be_bytes();
    let mut check = Check::new(tags, if tags == Icode { &uid } else { &uid[1..] }, &signature);
    core::iter::repeat_with(|| check.go_on()).flatten().next() == Some(true)
}

#[test]
fn a_tag_of_nxp_has_a_signature_for_its_own_number() {
    for (tags, uid, r, s) in SIGNED {
        assert!(check(tags, uid, r, s), "{uid:014X}");
        assert!(!check(tags, uid ^ 0x100, r, s), "the number is another one");
        assert!(!check(tags, uid, r ^ 1, s));
        assert!(!check(tags, uid, r, s ^ 1));
        assert!(!check(tags, uid, 0, s) && !check(tags, uid, r, 0) && !check(tags, uid, u128::MAX, u128::MAX));
        let other = if tags == Ntag21x { UltralightEv1 } else { Ntag21x };
        assert!(!check(other, uid, r, s), "the key is another one");
    }
}
