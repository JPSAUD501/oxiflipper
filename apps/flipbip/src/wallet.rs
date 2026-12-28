// SPDX-License-Identifier: GPL-3.0-only

//! What a coin makes of a seed: BIP44, and the addresses of each.

use oxiflipper_design::Line;
use oxiflipper_hash::keccak256;

use crate::{
    base58,
    keys::{HARD, Known, Multiply, Node, Seed, Stretch, hash160, whole},
    phrase::Phrase,
    secret::Secret,
};

/// In the order of Momentum's app.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Coin {
    Bitcoin,
    Ethereum,
    Dogecoin,
    Zcash,
}

/// How many addresses Momentum's app shows of each wallet.
pub const ADDRESSES: usize = 6;

/// What a public key becomes in an address.
type Hash = [u8; 20];

impl Coin {
    pub const ALL: [Self; 4] = [Self::Bitcoin, Self::Ethereum, Self::Dogecoin, Self::Zcash];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Bitcoin => "Bitcoin",
            Self::Ethereum => "Ethereum",
            Self::Dogecoin => "Dogecoin",
            Self::Zcash => "Zcash",
        }
    }

    /// The short name, which the files of its codes begin with.
    pub const fn sign(self) -> &'static str {
        match self {
            Self::Bitcoin => "BTC",
            Self::Ethereum => "ETH",
            Self::Dogecoin => "DOGE",
            Self::Zcash => "ZEC",
        }
    }

    /// What a code begins with, so that a phone opens the right wallet.
    pub const fn link(self) -> &'static str {
        match self {
            Self::Bitcoin => "bitcoin:",
            Self::Ethereum => "ethereum:",
            Self::Dogecoin => "dogecoin:",
            Self::Zcash => "zcash:",
        }
    }

    /// Its number in SLIP-44.
    pub const fn number(self) -> u32 {
        match self {
            Self::Bitcoin => 0,
            Self::Ethereum => 60,
            Self::Dogecoin => 3,
            Self::Zcash => 133,
        }
    }

    /// The first letters of a key, which are how people tell one from the other.
    pub const fn beginning(self, key: Key) -> &'static str {
        match (self, key.is_private()) {
            (Self::Dogecoin, true) => "dgpv",
            (Self::Dogecoin, false) => "dgub",
            (_, true) => "xprv",
            (_, false) => "xpub",
        }
    }

    /// The numbers that make a private and a public key begin like that.
    const fn versions(self) -> (u32, u32) {
        match self {
            Self::Dogecoin => (0x02fa_c398, 0x02fa_cafd),
            _ => (0x0488_ade4, 0x0488_b21e),
        }
    }

    fn hash(self, public: &[u8; 33]) -> Hash {
        let Self::Ethereum = self else { return hash160(public) };
        let mut hash = [0; 20];
        if let Some(whole) = whole(public) {
            hash.copy_from_slice(&keccak256(&whole)[12..]);
        }
        hash
    }

    fn address(self, hash: &Hash) -> Line {
        let version: &[u8] = match self {
            Self::Ethereum => return checked(hash),
            Self::Bitcoin => &[0x00],
            Self::Dogecoin => &[0x1e],
            // Two bytes, for the "t1" of its public addresses.
            Self::Zcash => &[0x1c, 0xb8],
        };
        Line::from_format(format_args!("{}", base58::text(&[version, hash]).as_str()))
    }
}

/// An address of Ethereum. Its capitals tell when a letter is wrong, from EIP-55. Momentum's app writes all of them
/// small, which is the same address.
fn checked(hash: &Hash) -> Line {
    let mut digits = [0; 40];
    let nibbles = hash.iter().flat_map(|byte| [byte >> 4, byte & 0xf]);
    digits.iter_mut().zip(nibbles).for_each(|(digit, nibble)| *digit = b"0123456789abcdef"[usize::from(nibble)]);
    let check = keccak256(&digits);
    let mut line = Line::from_format(format_args!("0x"));
    for (digit, at) in digits.iter().zip(0..) {
        let is_large = check[at / 2] >> (4 * (1 - at % 2)) & 8 != 0;
        line.push(char::from(if is_large { digit.to_ascii_uppercase() } else { *digit }));
    }
    line
}

/// The keys of the first account of a coin, and its first addresses to receive with.
#[derive(Clone)]
pub struct Wallet {
    pub coin: Coin,
    /// The same for every coin. It takes the longest, so another coin goes on from it.
    pub seed: Seed,
    root: Node,
    account: Known,
    branch: Known,
    addresses: [Hash; ADDRESSES],
}

/// Which of the keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    RootPrivate,
    AccountPrivate,
    AccountPublic,
    BranchPrivate,
    BranchPublic,
}

impl Key {
    /// In the order of Momentum's app.
    pub const ALL: [Self; 5] =
        [Self::RootPrivate, Self::AccountPrivate, Self::AccountPublic, Self::BranchPrivate, Self::BranchPublic];

    pub const fn is_private(self) -> bool {
        !matches!(self, Self::AccountPublic | Self::BranchPublic)
    }
}

impl Wallet {
    pub fn address(&self, at: usize) -> Line {
        self.coin.address(&self.addresses[at % ADDRESSES])
    }

    /// What is in the code of an address, on the display and in the file.
    pub fn link(&self, at: usize) -> Line {
        Line::from_format(format_args!("{}{}", self.coin.link(), self.address(at).as_str()))
    }

    pub fn key(&self, key: Key) -> Secret<{ base58::LETTERS_AT_MOST }> {
        let (private, public) = self.coin.versions();
        match key {
            Key::RootPrivate => self.root.text(private),
            Key::AccountPrivate => self.account.node.text(private),
            Key::AccountPublic => self.account.text(public),
            Key::BranchPrivate => self.branch.node.text(private),
            Key::BranchPublic => self.branch.text(public),
        }
    }

    /// Where a key is in the tree.
    pub fn path(&self, key: Key) -> Line {
        let coin = self.coin.number();
        match key {
            Key::RootPrivate => Line::from_format(format_args!("m")),
            Key::AccountPrivate | Key::AccountPublic => Line::from_format(format_args!("m/44'/{coin}'/0'")),
            Key::BranchPrivate | Key::BranchPublic => Line::from_format(format_args!("m/44'/{coin}'/0'/0")),
        }
    }
}

/// A wallet that is being worked out, piece by piece. Whoever no longer wants it drops it.
#[expect(clippy::large_enum_variant, reason = "there is no heap, and there is one of it")]
pub enum Work {
    Seed(Coin, Stretch),
    Keys(Keys),
}

pub struct Keys {
    coin: Coin,
    seed: Seed,
    root: Node,
    account: Option<Known>,
    branch: Option<Known>,
    addresses: [Hash; ADDRESSES],
    /// The one whose public key is next.
    at: At,
    node: Node,
    point: Multiply,
}

/// The ones that need their public key: to be shown, or because their children come from it.
#[derive(Clone, Copy)]
enum At {
    Coin,
    Account,
    Branch,
    Address(usize),
}

impl At {
    const COUNT: usize = 3 + ADDRESSES;

    const fn place(self) -> usize {
        match self {
            Self::Coin => 0,
            Self::Account => 1,
            Self::Branch => 2,
            Self::Address(at) => 3 + at,
        }
    }
}

impl Keys {
    fn new(coin: Coin, seed: Seed) -> Self {
        let root = Node::root(&*seed);
        let node = root.hard_child(44).hard_child(coin.number());
        let point = Multiply::new(node.secret());
        let addresses = [[0; 20]; ADDRESSES];
        Self { coin, seed, root, account: None, branch: None, addresses, at: At::Coin, node, point }
    }

    fn go_on(&mut self) -> Option<Wallet> {
        let known = Known { public: self.point.go_on()?, node: self.node.clone() };
        (self.at, self.node) = match self.at {
            At::Coin => (At::Account, known.child(HARD)),
            At::Account => (At::Branch, self.account.insert(known).child(0)),
            At::Branch => (At::Address(0), self.branch.insert(known).child(0)),
            At::Address(at) => {
                self.addresses[at] = self.coin.hash(&known.public);
                match &self.branch {
                    Some(branch) if at + 1 < ADDRESSES => (At::Address(at + 1), branch.child(at as u32 + 1)),
                    _ => return self.wallet(),
                }
            }
        };
        self.point = Multiply::new(self.node.secret());
        None
    }

    fn wallet(&self) -> Option<Wallet> {
        Some(Wallet {
            coin: self.coin,
            seed: self.seed.clone(),
            root: self.root.clone(),
            account: self.account.clone()?,
            branch: self.branch.clone()?,
            addresses: self.addresses,
        })
    }
}

impl Work {
    pub fn new(coin: Coin, phrase: &Phrase, passphrase: &str) -> Self {
        Self::Seed(coin, Stretch::new(phrase, passphrase))
    }

    /// From the seed that another coin already took the time for.
    pub fn with_seed(coin: Coin, seed: Seed) -> Self {
        Self::Keys(Keys::new(coin, seed))
    }

    pub const fn coin(&self) -> Coin {
        match self {
            Self::Seed(coin, _) | Self::Keys(Keys { coin, .. }) => *coin,
        }
    }

    /// Goes on for a piece, which takes less than a picture. It has the wallet when it is done.
    pub fn go_on(&mut self) -> Option<Wallet> {
        match self {
            Self::Seed(coin, stretch) => {
                let seed = stretch.go_on()?;
                *self = Self::with_seed(*coin, seed);
                None
            }
            Self::Keys(keys) => keys.go_on(),
        }
    }

    /// From 0 to 100. The seed is a little more than half of the work.
    pub fn percent(&self) -> u8 {
        const SEED: usize = 53;
        let percent = match self {
            Self::Seed(_, stretch) => stretch.percent() * SEED / 100,
            Self::Keys(keys) => {
                SEED + (keys.at.place() * 100 + keys.point.percent()) * (100 - SEED) / (At::COUNT * 100)
            }
        };
        percent as u8
    }
}
