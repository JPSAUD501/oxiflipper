// SPDX-License-Identifier: GPL-3.0-only

//! What an app locks with a key of its own, and what it opens with one that is inside the chip.

mod common;
#[path = "common/plain.rs"]
mod plain;

use aes_gcm::{Aes256Gcm, KeyInit, Nonce, Tag, aead::AeadInOut};
use oxiflipper_design::Key;
use oxiflipper_kit::{Block, Crypt, NoKey, Rights, With};
use plain::{Does, stage};

const DIARY: &str = "diary.bin";
const TEXT: &[u8] = b"Dear diary";

/// OK locks a text with the key of the app and saves it, and Down opens it. Right and Left lock and open some blocks with
/// a key of the chip.
struct Diary {
    read: Option<Vec<u8>>,
    slot: u8,
    blocks: [Block; 4],
    trouble: Option<NoKey>,
}

impl Diary {
    fn lock(with: &mut With<'_>) -> Result<(), NoKey> {
        let cipher = Aes256Gcm::new(&with.device.own_key()?.into());
        let (mut nonce, mut text) = ([0; 12], TEXT.to_vec());
        with.device.random_bytes(&mut nonce).expect("the chip gives some");
        let tag = cipher.encrypt_inout_detached(&Nonce::from(nonce), b"", (&mut text[..]).into()).expect("it is short");
        let file = [&nonce[..], &tag, &text].concat();
        with.files.add(DIARY, &file).expect("there is room");
        Ok(())
    }

    /// None is that somebody else locked it, or changed it.
    fn unlock(with: &mut With<'_>) -> Result<Option<Vec<u8>>, NoKey> {
        let cipher = Aes256Gcm::new(&with.device.own_key()?.into());
        let mut file = [0; 100];
        let count = with.files.read(DIARY, 0, &mut file).expect("it is there");
        let (nonce, rest) = file[..count].split_first_chunk::<12>().expect("it is longer");
        let (tag, text) = rest.split_first_chunk::<16>().expect("it is longer");
        let mut text = text.to_vec();
        let tag = Tag::from(*tag);
        let opened = cipher.decrypt_inout_detached(&Nonce::from(*nonce), b"", (&mut text[..]).into(), &tag);
        Ok(opened.ok().map(|()| text))
    }
}

impl Does for Diary {
    const RIGHTS: Rights = Rights::NONE;

    fn open(_with: &mut With<'_>) -> Self {
        Self { read: None, slot: 12, blocks: PLAIN, trouble: None }
    }

    fn key(&mut self, key: Key, with: &mut With<'_>) {
        let crypt = if key == Key::Right { Crypt::Encrypt } else { Crypt::Decrypt };
        let done = match key {
            Key::Ok => Self::lock(with),
            Key::Down => Self::unlock(with).map(|read| self.read = read),
            Key::Up => {
                self.slot = 11;
                Ok(())
            }
            _ => with.device.use_slot(self.slot, crypt, &START, &mut self.blocks),
        };
        self.trouble = done.err();
    }
}

#[test]
fn what_an_app_locks_opens_only_on_the_same_device() {
    let mut stage = stage::<Diary>();
    stage.press(Key::Ok);
    let file = stage.slot().bytes(DIARY).expect("it was saved");
    assert!(!file.windows(4).any(|bytes| bytes == &TEXT[..4]));
    stage.press(Key::Down);
    assert_eq!(stage.app().0.read.as_deref(), Some(TEXT));
    stage.change_body(|body| body.own_key = Some([1; 32]));
    stage.press(Key::Down);
    assert_eq!((&stage.app().0.read, stage.app().0.trouble), (&None, None));
    stage.change_body(|body| body.own_key = None);
    stage.press(Key::Ok);
    assert_eq!(stage.app().0.trouble, Some(NoKey::Silent));
}

/// AES-256 in CBC, from NIST SP 800-38A, F.2.5.
const KEY: u128 = 0x603d_eb10_15ca_71be_2b73_aef0_857d_7781;
const KEY_ENDS: u128 = 0x1f35_2c07_3b61_08d7_2d98_10a3_0914_dff4;
const START: Block = 0x0001_0203_0405_0607_0809_0a0b_0c0d_0e0f_u128.to_be_bytes();
const PLAIN: [Block; 4] = [
    0x6bc1_bee2_2e40_9f96_e93d_7e11_7393_172a_u128.to_be_bytes(),
    0xae2d_8a57_1e03_ac9c_9eb7_6fac_45af_8e51_u128.to_be_bytes(),
    0x30c8_1c46_a35c_e411_e5fb_c119_1a0a_52ef_u128.to_be_bytes(),
    0xf69f_2445_df4f_9b17_ad2b_417b_e66c_3710_u128.to_be_bytes(),
];
const LOCKED: [Block; 4] = [
    0xf58c_4c04_d6e5_f1ba_779e_abfb_5f7b_fbd6_u128.to_be_bytes(),
    0x9cfc_4e96_7edb_808d_679f_777b_c670_2c7d_u128.to_be_bytes(),
    0x39f2_3369_a9d9_bacf_a530_e263_0423_1461_u128.to_be_bytes(),
    0xb2eb_05e2_c39b_e9fc_da6c_1907_8c6a_9d1b_u128.to_be_bytes(),
];

#[test]
fn a_key_inside_the_chip_locks_and_opens_as_the_standard_says() {
    let mut stage = stage::<Diary>();
    let mut key = [0; 32];
    key[..16].copy_from_slice(&KEY.to_be_bytes());
    key[16..].copy_from_slice(&KEY_ENDS.to_be_bytes());
    stage.change_body(|body| body.slots.extend([(11, key), (12, key)]));
    stage.press(Key::Right);
    assert_eq!((stage.app().0.blocks, stage.app().0.trouble), (LOCKED, None));
    stage.press(Key::Left);
    assert_eq!(stage.app().0.blocks, PLAIN);
    // This one is not for apps. What is still open does not go on as if it was locked.
    stage.press(Key::Up);
    stage.press(Key::Right);
    assert_eq!((stage.app().0.blocks, stage.app().0.trouble), ([[0; 16]; 4], Some(NoKey::Empty)));
}
