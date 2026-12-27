// SPDX-License-Identifier: GPL-3.0-only

//! HMAC of RFC 2104, and one block of PBKDF2 of RFC 8018. None of it branches on what it is given.

use oxiflipper_hash::{Sha1, Sha256, Sha512};
use zeroize::Zeroizing;

/// The longest hash here.
const LONGEST: usize = 64;
/// The longest block of a hash.
const BLOCK: usize = 128;

#[derive(Clone)]
pub enum Hash {
    Sha1(Sha1),
    Sha256(Sha256),
    Sha512(Sha512),
}

/// The hash comes first, and what is left of it is zero.
type Digest = Zeroizing<[u8; LONGEST]>;

impl Hash {
    pub const SHA1: Self = Self::Sha1(Sha1::new());
    pub const SHA256: Self = Self::Sha256(Sha256::new());
    pub const SHA512: Self = Self::Sha512(Sha512::new());

    pub const fn length(&self) -> usize {
        match self {
            Self::Sha1(_) => 20,
            Self::Sha256(_) => 32,
            Self::Sha512(_) => 64,
        }
    }

    const fn block(&self) -> usize {
        if let Self::Sha512(_) = self { BLOCK } else { BLOCK / 2 }
    }

    fn update(&mut self, bytes: &[u8]) {
        match self {
            Self::Sha1(hash) => hash.update(bytes),
            Self::Sha256(hash) => hash.update(bytes),
            Self::Sha512(hash) => hash.update(bytes),
        }
    }

    fn finish(self) -> Digest {
        let mut digest = Digest::new([0; LONGEST]);
        match self {
            Self::Sha1(hash) => digest[..20].copy_from_slice(&hash.finish()),
            Self::Sha256(hash) => digest[..32].copy_from_slice(&hash.finish()),
            Self::Sha512(hash) => *digest = hash.finish(),
        }
        digest
    }
}

/// A key that is ready for any number of messages.
pub struct Mac {
    inner: Hash,
    outer: Hash,
}

impl Mac {
    pub fn new(hash: Hash, key: &[u8]) -> Self {
        let mut pad = Zeroizing::new([0; BLOCK]);
        let pad = &mut pad[..hash.block()];
        if key.len() > pad.len() {
            let mut short = hash.clone();
            short.update(key);
            pad[..LONGEST].copy_from_slice(&*short.finish());
        } else {
            pad[..key.len()].copy_from_slice(key);
        }
        let mut mac = Self { inner: hash.clone(), outer: hash };
        pad.iter_mut().for_each(|byte| *byte ^= 0x36);
        mac.inner.update(pad);
        pad.iter_mut().for_each(|byte| *byte ^= 0x36 ^ 0x5C);
        mac.outer.update(pad);
        mac
    }

    pub fn of(&self, message: &[u8]) -> Digest {
        let (mut inner, mut outer) = (self.inner.clone(), self.outer.clone());
        let length = inner.length();
        inner.update(message);
        outer.update(&inner.finish()[..length]);
        outer.finish()
    }

    /// The first block of PBKDF2, with this key as the password.
    pub fn stretch(&self, salt: &[u8; 16], rounds: u32) -> Digest {
        let mut first = [0; 20];
        first[..16].copy_from_slice(salt);
        first[19] = 1;
        let length = self.inner.length();
        let mut last = self.of(&first);
        let mut all = last.clone();
        for _ in 1..rounds {
            last = self.of(&last[..length]);
            all.iter_mut().zip(&*last).for_each(|(all, last)| *all ^= last);
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use hmac::{Hmac, KeyInit, Mac as _};
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn the_sums_are_those_of_other_programs(
            key in prop::collection::vec(any::<u8>(), 0..200),
            message in prop::collection::vec(any::<u8>(), 0..200),
            salt in any::<[u8; 16]>(),
        ) {
            let mut theirs = Hmac::<sha1::Sha1>::new_from_slice(&key).expect("any key is right");
            theirs.update(&message);
            prop_assert_eq!(&Mac::new(Hash::SHA1, &key).of(&message)[..20], &theirs.finalize().into_bytes()[..]);
            let mut theirs = Hmac::<sha2::Sha256>::new_from_slice(&key).expect("any key is right");
            theirs.update(&message);
            prop_assert_eq!(&Mac::new(Hash::SHA256, &key).of(&message)[..32], &theirs.finalize().into_bytes()[..]);
            let mut theirs = Hmac::<sha2::Sha512>::new_from_slice(&key).expect("any key is right");
            theirs.update(&message);
            let ours = Mac::new(Hash::SHA512, &key);
            prop_assert_eq!(&ours.of(&message)[..], &theirs.finalize().into_bytes()[..]);
            let mut theirs = [0; 64];
            pbkdf2::pbkdf2_hmac::<sha2::Sha512>(&key, &salt, 7, &mut theirs);
            prop_assert_eq!(*ours.stretch(&salt, 7), theirs);
        }
    }
}
