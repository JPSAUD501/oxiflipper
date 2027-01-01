// SPDX-License-Identifier: GPL-3.0-only

//! The keys that come from a phrase: the seed of BIP39 and the tree of BIP32. Two things here take longer than the
//! display may stand still, so they are done in pieces: [`Stretch`] and [`Multiply`].

use hmac::{Hmac, KeyInit, Mac};
use k256::{
    AffinePoint, ProjectivePoint, Scalar,
    elliptic_curve::{
        PrimeField,
        point::AffineCoordinates,
        subtle::{Choice, ConditionallySelectable},
    },
};
use oxiflipper_hash::{ripemd160, sha256};
use sha2::Sha512;
use zeroize::{Zeroize, Zeroizing};

use crate::{base58, phrase::Phrase, secret::Secret};

/// Added to the number of a child that only its private parent can have.
pub const HARD: u32 = 0x8000_0000;

/// What BIP39 asks for, so that who guesses phrases is slow.
const ROUNDS: u16 = 2048;
/// As many as take about a quarter of what a picture does.
const ROUNDS_IN_PIECE: u16 = 16;
const BITS_IN_PIECE: usize = 16;

pub type Seed = Zeroizing<[u8; 64]>;

fn keyed(key: &[u8]) -> Hmac<Sha512> {
    // A key of any length is right for it, so the other one is never there.
    Hmac::new_from_slice(key).unwrap_or_else(|_| Hmac::new(&Default::default()))
}

pub(crate) fn hmac(key: &[u8], parts: &[&[u8]]) -> Zeroizing<[u8; 64]> {
    let mut mac = keyed(key);
    parts.iter().for_each(|part| mac.update(part));
    Zeroizing::new(mac.finalize().into_bytes().into())
}

/// PBKDF2, from a phrase to its seed.
pub struct Stretch {
    mac: Hmac<Sha512>,
    last: Seed,
    sum: Seed,
    round: u16,
}

impl Stretch {
    /// The passphrase comes as [`crate::passphrase::spell`] gives it.
    pub fn new(phrase: &Phrase, passphrase: &str) -> Self {
        let mac = keyed(phrase.text().as_str().as_bytes());
        let mut first = mac.clone();
        first.update(b"mnemonic");
        crate::passphrase::spell(passphrase, &mut |part| first.update(part.as_bytes()));
        first.update(&1_u32.to_be_bytes());
        let last: Seed = Zeroizing::new(first.finalize().into_bytes().into());
        Self { mac, sum: last.clone(), last, round: 1 }
    }

    /// Goes on for a piece. It has the seed when it is done.
    pub fn go_on(&mut self) -> Option<Seed> {
        for _ in 0..ROUNDS_IN_PIECE.min(ROUNDS - self.round) {
            let mut mac = self.mac.clone();
            mac.update(&*self.last);
            *self.last = mac.finalize().into_bytes().into();
            self.sum.iter_mut().zip(self.last.iter()).for_each(|(sum, last)| *sum ^= last);
            self.round += 1;
        }
        (self.round == ROUNDS).then(|| self.sum.clone())
    }

    /// From 0 to 100.
    pub fn percent(&self) -> usize {
        usize::from(self.round) * 100 / usize::from(ROUNDS)
    }
}

/// From a private key to its public one, bit by bit. Each bit takes the same work, whatever it is.
pub struct Multiply {
    secret: Zeroizing<[u8; 32]>,
    point: ProjectivePoint,
    /// The next one, from the largest on.
    bit: usize,
}

impl Multiply {
    pub fn new(secret: &[u8; 32]) -> Self {
        Self { secret: Zeroizing::new(*secret), point: ProjectivePoint::IDENTITY, bit: 0 }
    }

    /// Goes on for a piece. It has the public key when it is done.
    pub fn go_on(&mut self) -> Option<Public> {
        for bit in (self.bit..256).take(BITS_IN_PIECE) {
            let is_one = self.secret[bit / 8] >> (7 - bit % 8) & 1;
            let double = self.point.double();
            let more = double + AffinePoint::GENERATOR;
            self.point = ProjectivePoint::conditional_select(&double, &more, Choice::from(is_one));
            self.bit += 1;
        }
        (self.bit == 256).then(|| {
            let point = self.point.to_affine();
            let mut short = [0; 33];
            short[0] = 2 + point.y_is_odd().unwrap_u8();
            short[1..].copy_from_slice(&point.x());
            Public { short, y: point.y().into() }
        })
    }

    /// From 0 to 100.
    pub const fn percent(&self) -> usize {
        self.bit * 100 / 256
    }
}

impl Drop for Multiply {
    fn drop(&mut self) {
        self.point.zeroize();
    }
}

pub struct Public {
    /// The form that is written and hashed nearly everywhere: whether the second coordinate is odd, and the first one.
    pub short: [u8; 33],
    y: [u8; 32],
}

impl Public {
    /// The two coordinates, which Ethereum hashes.
    pub fn whole(&self) -> [u8; 64] {
        let mut whole = [0; 64];
        whole[..32].copy_from_slice(&self.short[1..]);
        whole[32..].copy_from_slice(&self.y);
        whole
    }
}

/// How Bitcoin and its like hash a public key.
pub fn hash160(public: &[u8; 33]) -> [u8; 20] {
    ripemd160(&sha256(&[public]))
}

/// One private key of the tree.
#[derive(Clone)]
pub struct Node {
    secret: Zeroizing<[u8; 32]>,
    chain: Zeroizing<[u8; 32]>,
    depth: u8,
    parent: [u8; 4],
    number: u32,
}

/// One whose public key was worked out, with [`Multiply`].
#[derive(Clone)]
pub struct Known {
    pub node: Node,
    /// In its short form.
    pub public: [u8; 33],
}

/// A number under the order of the curve that is not zero, which is what a private key has to be.
fn scalar(bytes: &[u8; 32]) -> Option<Scalar> {
    let scalar = Option::<Scalar>::from(Scalar::from_repr((*bytes).into()))?;
    (!bool::from(scalar.is_zero())).then_some(scalar)
}

fn halves(bytes: &[u8; 64]) -> (Zeroizing<[u8; 32]>, Zeroizing<[u8; 32]>) {
    let (mut first, mut last) = (Zeroizing::new([0; 32]), Zeroizing::new([0; 32]));
    first.copy_from_slice(&bytes[..32]);
    last.copy_from_slice(&bytes[32..]);
    (first, last)
}

impl Node {
    pub fn root(seed: &[u8]) -> Self {
        const KEY: &[u8] = b"Bitcoin seed";
        let mut hash = hmac(KEY, &[seed]);
        // One in 2^127 is no key. As in Momentum's app, the hash of it is the next to try.
        while scalar(&halves(&hash).0).is_none() {
            hash = hmac(KEY, &[&*hash]);
        }
        let (secret, chain) = halves(&hash);
        Self { secret, chain, depth: 0, parent: [0; 4], number: 0 }
    }

    pub fn secret(&self) -> &[u8; 32] {
        &self.secret
    }

    /// One that only a private key can have. Written as a text it would not say who its parent is, because that takes
    /// the public key of this one: see [`Known::child`].
    pub fn hard_child(&self, number: u32) -> Self {
        self.child_from(&[&[0], &*self.secret], HARD | number, [0; 4])
    }

    /// `from` is what BIP32 hashes of the parent.
    fn child_from(&self, from: &[&[u8]; 2], number: u32, parent: [u8; 4]) -> Self {
        let number_bytes = number.to_be_bytes();
        let mut hash = hmac(&*self.chain, &[from[0], from[1], &number_bytes]);
        loop {
            let (more, chain) = halves(&hash);
            if let Some((more, own)) = scalar(&more).zip(scalar(&self.secret)) {
                let secret = Zeroizing::new((*Zeroizing::new(more + own)).to_bytes().into());
                if scalar(&secret).is_some() {
                    return Self { secret, chain, depth: self.depth.wrapping_add(1), parent, number };
                }
            }
            // One in 2^127 is no key here, too.
            hash = hmac(&*self.chain, &[&[1], &*chain, &number_bytes]);
        }
    }

    /// The private key as other wallets take it. `version` are its first bytes.
    pub fn text(&self, version: u32) -> Secret<{ base58::LETTERS_AT_MOST }> {
        let mut key = Zeroizing::new([0; 33]);
        key[1..].copy_from_slice(&*self.secret);
        self.text_of(version, &key)
    }

    fn text_of(&self, version: u32, key: &[u8; 33]) -> Secret<{ base58::LETTERS_AT_MOST }> {
        let (version, number) = (version.to_be_bytes(), self.number.to_be_bytes());
        base58::text(&[&version, &[self.depth], &self.parent, &number, &*self.chain, key])
    }
}

impl Known {
    /// From [`HARD`] on it is one that only the private key can have.
    pub fn child(&self, number: u32) -> Node {
        let mut parent = [0; 4];
        parent.copy_from_slice(&hash160(&self.public)[..4]);
        let from: [&[u8]; 2] = if number < HARD { [&self.public, &[]] } else { [&[0], &*self.node.secret] };
        self.node.child_from(&from, number, parent)
    }

    /// The public key as other wallets take it.
    pub fn text(&self, version: u32) -> Secret<{ base58::LETTERS_AT_MOST }> {
        self.node.text_of(version, &self.public)
    }
}
