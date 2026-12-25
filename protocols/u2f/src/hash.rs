// SPDX-License-Identifier: GPL-3.0-only

//! HMAC, and the secret number of a signature. None of it branches on what it is given.

use oxiflipper_hash::{Sha256, sha256};

/// How many numbers a private key of P-256 can be, and one more.
const ORDER: [u8; 32] = [
    0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xBC, 0xE6, 0xFA,
    0xAD, 0xA7, 0x17, 0x9E, 0x84, 0xF3, 0xB9, 0xCA, 0xC2, 0xFC, 0x63, 0x25, 0x51,
];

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
