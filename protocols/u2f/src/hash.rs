// SPDX-License-Identifier: GPL-3.0-only

//! SHA-256, HMAC, and the secret number of a signature. The chip has no peripheral for the first, and the usual crate
//! takes 7 KB there because it writes out every round. None of it branches on what it is given.

const START: [u32; 8] =
    [0x6A09E667, 0xBB67AE85, 0x3C6EF372, 0xA54FF53A, 0x510E527F, 0x9B05688C, 0x1F83D9AB, 0x5BE0CD19];

const ROUNDS: [u32; 64] = [
    0x428A2F98, 0x71374491, 0xB5C0FBCF, 0xE9B5DBA5, 0x3956C25B, 0x59F111F1, 0x923F82A4, 0xAB1C5ED5, 0xD807AA98,
    0x12835B01, 0x243185BE, 0x550C7DC3, 0x72BE5D74, 0x80DEB1FE, 0x9BDC06A7, 0xC19BF174, 0xE49B69C1, 0xEFBE4786,
    0x0FC19DC6, 0x240CA1CC, 0x2DE92C6F, 0x4A7484AA, 0x5CB0A9DC, 0x76F988DA, 0x983E5152, 0xA831C66D, 0xB00327C8,
    0xBF597FC7, 0xC6E00BF3, 0xD5A79147, 0x06CA6351, 0x14292967, 0x27B70A85, 0x2E1B2138, 0x4D2C6DFC, 0x53380D13,
    0x650A7354, 0x766A0ABB, 0x81C2C92E, 0x92722C85, 0xA2BFE8A1, 0xA81A664B, 0xC24B8B70, 0xC76C51A3, 0xD192E819,
    0xD6990624, 0xF40E3585, 0x106AA070, 0x19A4C116, 0x1E376C08, 0x2748774C, 0x34B0BCB5, 0x391C0CB3, 0x4ED8AA4A,
    0x5B9CCA4F, 0x682E6FF3, 0x748F82EE, 0x78A5636F, 0x84C87814, 0x8CC70208, 0x90BEFFFA, 0xA4506CEB, 0xBEF9A3F7,
    0xC67178F2,
];

/// How many numbers a private key of P-256 can be, and one more.
const ORDER: [u8; 32] = [
    0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xBC, 0xE6, 0xFA,
    0xAD, 0xA7, 0x17, 0x9E, 0x84, 0xF3, 0xB9, 0xCA, 0xC2, 0xFC, 0x63, 0x25, 0x51,
];

struct Sha256 {
    state: [u32; 8],
    block: [u8; 64],
    length: usize,
}

impl Sha256 {
    fn new() -> Self {
        Self { state: START, block: [0; 64], length: 0 }
    }

    fn update(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.block[self.length % 64] = *byte;
            self.length += 1;
            if self.length.is_multiple_of(64) {
                self.compress();
            }
        }
    }

    fn finish(mut self) -> [u8; 32] {
        let bits = 8 * self.length as u64;
        self.update(&[0x80]);
        while self.length % 64 != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        let mut digest = [0; 32];
        for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *bytes = word.to_be_bytes();
        }
        digest
    }

    fn compress(&mut self) {
        let mut words = [0; 16];
        for (word, bytes) in words.iter_mut().zip(self.block.as_chunks().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for (round, constant) in ROUNDS.iter().enumerate() {
            let word = words[round % 16];
            let choice = (e & f) ^ (!e & g);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let first = h
                .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
                .wrapping_add(choice)
                .wrapping_add(*constant)
                .wrapping_add(word);
            let second = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22)).wrapping_add(majority);
            (h, g, f, e) = (g, f, e, d.wrapping_add(first));
            (d, c, b, a) = (c, b, a, first.wrapping_add(second));

            let (older, newer) = (words[(round + 1) % 16], words[(round + 14) % 16]);
            words[round % 16] = word
                .wrapping_add(older.rotate_right(7) ^ older.rotate_right(18) ^ (older >> 3))
                .wrapping_add(words[(round + 9) % 16])
                .wrapping_add(newer.rotate_right(17) ^ newer.rotate_right(19) ^ (newer >> 10));
        }
        for (word, new) in self.state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(new);
        }
    }
}

/// The hash of the parts, one after the other.
pub fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut hash = Sha256::new();
    parts.iter().for_each(|part| hash.update(part));
    hash.finish()
}

/// HMAC with SHA-256 of the parts, one after the other.
pub fn hmac(key: &[u8; 32], parts: &[&[u8]]) -> [u8; 32] {
    let pad = |with: u8| {
        let mut pad = [with; 64];
        pad.iter_mut().zip(key).for_each(|(pad, key)| *pad ^= key);
        pad
    };
    let mut inner = Sha256::new();
    inner.update(&pad(0x36));
    parts.iter().for_each(|part| inner.update(part));
    sha256(&[&pad(0x5C), &inner.finish()])
}

/// Whether a private key of P-256 can be this number.
pub fn is_private_key(number: &[u8; 32]) -> bool {
    *number != [0; 32] && *number < ORDER
}

/// The secret numbers to try for one signature, as RFC 6979 has them. Two signatures with the same one give the key
/// away, so it comes from the key and the message and not from chance.
pub struct SecretNumbers {
    key: [u8; 32],
    value: [u8; 32],
}

impl SecretNumbers {
    pub fn new(private: &[u8; 32], digest: &[u8; 32]) -> Self {
        let digest = below_order(digest);
        let mut numbers = Self { key: [0; 32], value: [1; 32] };
        for step in [0, 1] {
            numbers.key = hmac(&numbers.key, &[&numbers.value, &[step], private, &digest]);
            numbers.value = hmac(&numbers.key, &[&numbers.value]);
        }
        numbers
    }
}

impl Iterator for SecretNumbers {
    type Item = [u8; 32];

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            self.value = hmac(&self.key, &[&self.value]);
            let number = self.value;
            self.key = hmac(&self.key, &[&self.value, &[0]]);
            self.value = hmac(&self.key, &[&self.value]);
            if is_private_key(&number) {
                return Some(number);
            }
        }
    }
}

/// The rest of dividing by the order. The number has as many bits, so it holds the order once at most.
fn below_order(number: &[u8; 32]) -> [u8; 32] {
    if *number < ORDER {
        return *number;
    }
    let mut rest = [0; 32];
    let mut borrow = false;
    for ((rest, digit), order) in rest.iter_mut().zip(number).zip(ORDER).rev() {
        (*rest, borrow) = digit.borrowing_sub(order, borrow);
    }
    rest
}

#[cfg(test)]
mod tests {
    use ecdsa::hazmat::sign_prehashed;
    use p256::NonZeroScalar;
    use p256::ecdsa::signature::hazmat::PrehashSigner;
    use p256::ecdsa::{Signature, SigningKey};
    use proptest::prelude::*;
    use sha2::Digest;

    use super::*;

    fn hex<const COUNT: usize>(digits: &str) -> [u8; COUNT] {
        core::array::from_fn(|at| u8::from_str_radix(&digits[2 * at..2 * at + 2], 16).expect("it is hex"))
    }

    /// Test case 2 of RFC 4231, whose key is filled with zeros, as HMAC does itself with a short one.
    #[test]
    fn hmac_is_that_of_rfc_4231() {
        let mut key = [0; 32];
        key[..4].copy_from_slice(b"Jefe");
        let mac = hmac(&key, &[b"what do ya want ", b"for nothing?"]);
        assert_eq!(mac, hex("5BDCC146BF60754E6A042426089575C75A003F089D2739839DEC58B964EC3843"));
    }

    /// Appendix A.2.5 of RFC 6979, with SHA-256.
    #[test]
    fn the_secret_number_is_that_of_rfc_6979() {
        let private = hex("C9AFA9D845BA75166B5C215767B1D6934E50C3DB36E89B127B8A622B120F6721");
        for (message, number) in [
            ("sample", "A6E3C57DD01ABE90086538398355DD4C3B17AA873382B0F24D6129493D8AAD60"),
            ("test", "D16B6AE827F17175E040871A1C7EC3500192C4C92677336EC2537ACAEE0008E0"),
        ] {
            let mut numbers = SecretNumbers::new(&private, &sha256(&[message.as_bytes()]));
            assert_eq!(numbers.next(), Some(hex(number)));
        }
    }

    proptest! {
        #[test]
        fn the_hash_is_that_of_another_program(bytes in prop::collection::vec(any::<u8>(), 0..300), cut in 0usize..300) {
            let (first, second) = bytes.split_at(cut.min(bytes.len()));
            prop_assert_eq!(sha256(&[first, second]), <[u8; 32]>::from(sha2::Sha256::digest(&bytes)));
        }

        /// The digest can be larger than the order, and only then it is made smaller.
        #[test]
        fn a_signature_is_that_of_another_program(
            private in any::<[u8; 32]>(),
            digest in prop_oneof![any::<[u8; 32]>(), any::<[u8; 28]>().prop_map(|low| {
                let mut digest = [0xFF; 32];
                digest[4..].copy_from_slice(&low);
                digest
            })],
        ) {
            prop_assume!(is_private_key(&private));
            let key = SigningKey::from_slice(&private).expect("it is a key");
            let theirs: Signature = key.sign_prehash(&digest).expect("it signs");
            let number = SecretNumbers::new(&private, &digest).next().expect("there is always another");
            let scalar = |number: &[u8; 32]| NonZeroScalar::try_from(&number[..]).expect("it is below the order");
            let (ours, _) = sign_prehashed(&scalar(&private), &scalar(&number), &digest).expect("it signs");
            prop_assert_eq!(ours, theirs);
        }
    }
}
