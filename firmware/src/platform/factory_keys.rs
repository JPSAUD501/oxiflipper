// SPDX-License-Identifier: GPL-3.0-only

//! Whether the keys that the factory put into the chip are all there. Nobody can read them, so each works on a block whose
//! answer is known. Nothing here writes a key.

use core::sync::atomic::{AtomicU8, Ordering::Relaxed};

use oxiflipper_ports::{Block, KeySlot, Keys, NoCipher};

/// For each slot, from the first on: the start, a block, and what the right key makes of it (Read in upstream's
/// `furi_hal_crypto.c`).
static PROOFS: [[Block; 3]; 10] = [
    [
        turned(0xac5d_68b8_7974_fc7f_4502_82f1_487e_758a),
        turned(0x9f5c_b143_1753_188c_663d_3945_9013_a9de),
        turned(0xe99a_cee9_4de1_7f55_cb8a_bff2_4d98_2767),
    ],
    [
        turned(0x38e6_6a90_5e5b_8aa6_7030_0472_c242_eaaf),
        turned(0xc598_e917_b897_9e03_3314_138f_ce74_0d54),
        turned(0x3427_a7ea_a898_669b_ed43_d393_b5a2_878e),
    ],
    [
        turned(0x73d5_8efb_0f4b_a979_0fde_0e53_447d_aafd),
        turned(0x34ba_9959_9f70_67e9_09ee_640e_b3ba_fb75),
        turned(0x6cf3_0178_531b_1132_f027_2fe3_7da6_e2fd),
    ],
    [
        turned(0x3c9a_f443_2bfe_eaae_8cc6_d160_d296_64a9),
        turned(0xdcfa_6c9a_6f0a_3edc_42f6_ae0d_3cf7_83af),
        turned(0xdf7f_3765_2fdb_7ccf_5bb6_e49c_63c5_0fe0),
    ],
    [
        turned(0x10ac_7b63_037f_4318_ec9d_9cc4_01dc_35a7),
        turned(0xea2d_e31f_0299_1a7e_6d93_4cb5_42f0_7a9b),
        turned(0x9b5c_ee44_0ed1_cb5f_289f_1217_5964_40bb),
    ],
    [
        turned(0x2621_64e6_d0f2_4749_dc36_cd68_0c91_0344),
        turned(0x535e_04a2_49a0_7349_56b0_888c_12a0_e418),
        turned(0x94c2_0998_62a7_2b93_ed36_1f10_bc26_bd41),
    ],
    [
        turned(0x7abd_ce9c_247a_2ab1_3c4f_5a7d_803e_fc0d),
        turned(0x7da7_c521_7f12_95dd_4d77_01fa_7188_2b7f),
        turned(0x4db2_2bc5_9647_61f4_16e0_81c3_8eb9_9c9b),
    ],
    [
        turned(0xcddd_d302_8565_4383_f9ac_752f_21ef_286b),
        turned(0xdc9b_c5a7_6b84_5c37_7cec_05a1_9f91_173b),
        turned(0xc36b_8355_9038_0fea_d165_bf32_4f8e_625b),
    ],
    [
        turned(0xab73_70e8_e256_0f58_ab29_a5b1_1347_5ee8),
        turned(0xeacf_d99b_86cd_2b43_5445_82c6_fe73_1a1a),
        turned(0x8d5e_27bc_144f_08a8_2b14_895e_df77_0431),
    ],
    [
        turned(0x4f3c_4377_deed_79a1_8d4c_1ffd_db96_872e),
        turned(0x77b8_1b90_b4b7_3276_8f8a_5706_c7dd_0890),
        turned(0xc9f7_03f1_6c65_ad49_74be_0054_fda6_9c32),
    ],
];

/// Each four bytes the other way round, because upstream hands the chip numbers as they lie in memory.
const fn turned(block: u128) -> Block {
    // All sixteen, and then the four words.
    let block = block.swap_bytes();
    (block >> 96 | (block >> 64 & 0xffff_ffff) << 32 | (block >> 32 & 0xffff_ffff) << 64 | block << 96).to_be_bytes()
}

const NOT_COUNTED: u8 = u8::MAX;
static GOOD: AtomicU8 = AtomicU8::new(NOT_COUNTED);

/// How many are good, and whether that is all. None while nobody looked with [`are_there`].
pub fn good() -> Option<(u8, bool)> {
    let good = GOOD.load(Relaxed);
    (good != NOT_COUNTED).then_some((good, usize::from(good) == PROOFS.len()))
}

/// It is [`NoCipher::Silent`] when the part of the chip that has them does not answer.
pub async fn are_there(keys: Keys<'_>) -> Result<bool, NoCipher> {
    let mut good = 0;
    for (slot, [start, plain, expected]) in (1..).filter_map(KeySlot::new).zip(&PROOFS) {
        let mut block = [*plain];
        match keys.encrypt(slot, start, &mut block).await {
            Ok(()) if block[0] == *expected => good += 1,
            Ok(()) | Err(NoCipher::NoKey) => {}
            Err(NoCipher::Silent) => return Err(NoCipher::Silent),
        }
    }
    GOOD.store(good, Relaxed);
    Ok(usize::from(good) == PROOFS.len())
}
