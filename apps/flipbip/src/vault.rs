// SPDX-License-Identifier: GPL-3.0-only

//! The files of Momentum's app. The phrase is in two of them: its text, hidden by a key, and that key, hidden by another
//! one that is in the source of the app and so known to everybody. So the two files together are the phrase, and this
//! is no protection. The screen says so.
//!
//! Each has a copy, which Momentum's app writes and never reads. Here it is what opens when the first pair does not.

use oxiflipper_design::Line;
use oxiflipper_files::{Data, Line as FileLine, header};
use oxiflipper_kit::{Files, Over, Trouble, save_lines};
use zeroize::Zeroizing;

use crate::{
    keys::hmac,
    phrase::Phrase,
    wallet::{ADDRESSES, Coin, Wallet},
};

/// The one with the key, and the one with the phrase.
type Pair = [&'static str; 2];
const FIRST: Pair = [".flipbip.key", ".flipbip.dat"];
const COPY: Pair = [".flipbip.key.bak", ".flipbip.dat.bak"];

/// What both files begin with.
const MARK: &[u8; 4] = b"fb01";
const KEY: usize = 128;
const DATA: usize = 256;
/// The key that everybody knows.
const KNOWN: [u8; 64] = [
    0xfb, 0x01, 0x31, 0xd5, 0xcf, 0x68, 0x82, 0x21, 0xc1, 0x09, 0x16, 0x39, 0x08, 0xeb, 0xe5, 0x1d, 0xeb, 0xb4, 0x62,
    0x27, 0xc6, 0xcc, 0x8b, 0x37, 0x64, 0x19, 0x10, 0x83, 0x32, 0x22, 0x77, 0x2a, 0xba, 0xef, 0xe6, 0xd9, 0xce, 0xb6,
    0x51, 0x84, 0x22, 0x60, 0xe0, 0xd1, 0xe0, 0x5e, 0x3b, 0x90, 0xd1, 0x5e, 0x7d, 0x5f, 0xfa, 0xaa, 0xbc, 0x02, 0x07,
    0xbf, 0x20, 0x0a, 0x11, 0x77, 0x93, 0xa2,
];

/// Hides bytes, and shows them again.
fn rc4(key: &[u8], bytes: &mut [u8]) {
    let mut state = Zeroizing::new([0_u8; 256]);
    state.iter_mut().zip(0..=255).for_each(|(place, at)| *place = at);
    let mut other = 0_u8;
    for at in 0..256 {
        other = other.wrapping_add(state[at]).wrapping_add(key[at % key.len()]);
        state.swap(at, usize::from(other));
    }
    let (mut one, mut other) = (0_u8, 0_u8);
    for byte in bytes {
        one = one.wrapping_add(1);
        other = other.wrapping_add(state[usize::from(one)]);
        state.swap(usize::from(one), usize::from(other));
        *byte ^= state[usize::from(state[usize::from(one)].wrapping_add(state[usize::from(other)]))];
    }
}

/// A phrase with the key that hides it.
struct Vault {
    key: Zeroizing<[u8; KEY]>,
    phrase: Phrase,
}

/// Why there is no phrase.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lack {
    Nothing,
    /// There are files, and no phrase comes out of them.
    Broken,
    Card(Trouble),
}

impl Vault {
    /// The key comes from the phrase and not from chance. Who only has the file with the phrase still learns nothing from
    /// it, and the same phrase gives the same files.
    fn of(phrase: Phrase) -> Self {
        let text = phrase.text();
        let mut key = Zeroizing::new([0; KEY]);
        for (half, number) in key.chunks_mut(KEY / 2).zip([1_u8, 2]) {
            half.copy_from_slice(&*hmac(text.as_str().as_bytes(), &[b"FlipBIP file key", &[number]]));
        }
        Self { key, phrase }
    }

    fn open(mut key: Zeroizing<[u8; KEY]>, mut data: Zeroizing<[u8; DATA]>) -> Option<Self> {
        rc4(&KNOWN, &mut *key);
        rc4(&*key, &mut *data);
        let text = data.split(|byte| *byte == 0).next()?;
        let phrase = Phrase::read(str::from_utf8(text).ok()?)?;
        Some(Self { key, phrase })
    }

    fn write(&self, files: &mut dyn Files, [key, data]: Pair, name: &str) -> Result<(), Trouble> {
        if name == key {
            let mut bytes = self.key.clone();
            rc4(&KNOWN, &mut *bytes);
            write(files, name, &*bytes)
        } else {
            debug_assert!(name == data, "a pair has two files");
            let text = self.phrase.text();
            let mut bytes = Zeroizing::new([0; DATA]);
            bytes.iter_mut().zip(text.as_str().bytes()).for_each(|(place, byte)| *place = byte);
            rc4(&*self.key, &mut *bytes);
            write(files, name, &*bytes)
        }
    }
}

/// The mark, two digits for each byte, and the end of the line.
fn write(files: &mut dyn Files, name: &str, bytes: &[u8]) -> Result<(), Trouble> {
    let mut at = 0;
    files.save(name, Over::Itself, &mut |piece| {
        let digit = |at: usize| {
            let digit = bytes.get(at / 2).map(|byte| byte >> (4 * (1 - at % 2)) & 0xf)?;
            Some(b"0123456789abcdef"[usize::from(digit)])
        };
        let letter = |at: usize| match at.checked_sub(MARK.len()) {
            None => Some(MARK[at]),
            Some(at) => digit(at).or((at == 2 * bytes.len()).then_some(b'\n')),
        };
        let mut count = 0;
        for (place, letter) in piece.iter_mut().zip((at..).map_while(letter)) {
            *place = letter;
            count += 1;
        }
        at += count;
        count
    })
}

/// Whether it begins with the mark. What comes after its first line does not count, nor whether the digits are
/// capitals. What is missing stays as it is.
fn read(files: &mut dyn Files, name: &str, bytes: &mut [u8]) -> Result<bool, Trouble> {
    let mut at = 0;
    loop {
        let mut piece = Zeroizing::new([0; 64]);
        let count = files.read(name, at as u32, &mut *piece)?;
        for letter in &piece[..count] {
            if letter.is_ascii_whitespace() {
                return Ok(at >= MARK.len());
            }
            match at.checked_sub(MARK.len()) {
                None if *letter != MARK[at] => return Ok(false),
                None => {}
                Some(at) => {
                    let digit = char::from(*letter).to_digit(16).unwrap_or(0) as u8;
                    if let Some(byte) = bytes.get_mut(at / 2) {
                        *byte |= digit << (4 * (1 - at % 2));
                    }
                }
            }
            at += 1;
        }
        if count == 0 {
            return Ok(at >= MARK.len());
        }
    }
}

fn open(files: &mut dyn Files, pair: Pair) -> Result<Vault, Lack> {
    let (mut key, mut data) = (Zeroizing::new([0; KEY]), Zeroizing::new([0; DATA]));
    match (read(files, pair[0], &mut *key), read(files, pair[1], &mut *data)) {
        (Ok(true), Ok(true)) => Vault::open(key, data).ok_or(Lack::Broken),
        (Err(Trouble::Gone), Err(Trouble::Gone)) => Err(Lack::Nothing),
        (Err(trouble), _) | (_, Err(trouble)) if trouble != Trouble::Gone => Err(Lack::Card(trouble)),
        _ => Err(Lack::Broken),
    }
}

/// The phrase on the card, and the pair that has it.
fn find(files: &mut dyn Files) -> Result<(Vault, Pair), Lack> {
    let first = match open(files, FIRST) {
        Ok(vault) => return Ok((vault, FIRST)),
        Err(lack) => lack,
    };
    match open(files, COPY) {
        Ok(vault) => Ok((vault, COPY)),
        // What says the most about it.
        Err(Lack::Card(trouble)) => Err(Lack::Card(trouble)),
        Err(lack) => Err(if first == Lack::Nothing { lack } else { first }),
    }
}

/// It changes nothing on the card, also when only the copy opens.
pub fn load(files: &mut dyn Files) -> Result<Phrase, Lack> {
    find(files).map(|(vault, _)| vault.phrase)
}

/// Puts the phrase in the place of the one that is there. The codes of that one go, because what is sent to them would
/// go to a wallet that is not here any more. Without one that opens, nobody can say whose the codes are, and they go too.
/// They go before the new phrase is the one that opens, and at each step the card has a pair that opens, so when the
/// power goes away there is one wallet and no code of another.
pub fn save(files: &mut dyn Files, phrase: &Phrase) -> Result<(), Trouble> {
    let before = match find(files) {
        Ok(found) => Some(found),
        Err(Lack::Card(trouble)) => return Err(trouble),
        Err(Lack::Broken | Lack::Nothing) => None,
    };
    let is_same = before.as_ref().is_some_and(|(vault, _)| vault.phrase == *phrase);
    // The pair that opens now is the last to change. The new phrase opens when the first pair changes, so the codes go
    // right before that.
    let pairs = if before.as_ref().is_some_and(|(_, pair)| *pair == FIRST) { [COPY, FIRST] } else { [FIRST, COPY] };
    let [first, last] = pairs.map(|pair| pair.map(|name| (pair, name)));
    let names = [first[0], first[1], last[0], last[1]];
    let vault = Vault::of(phrase.clone());
    for (at, (pair, name)) in names.into_iter().enumerate() {
        let codes = if !is_same && name == FIRST[0] { delete_codes(files) } else { Ok(()) };
        let Err(trouble) = codes.and_then(|()| vault.write(files, pair, name)) else { continue };
        for (pair, name) in names.into_iter().take(at + 1) {
            // What cannot be done here either leaves the pair that nobody touched.
            let _ = match &before {
                Some((vault, _)) => vault.write(files, pair, name),
                None => files.delete(name),
            };
        }
        return Err(trouble);
    }
    Ok(())
}

/// The codes, the phrase and its copy, in this order: when the card is pulled out halfway there is still a wallet, and so
/// a way to delete the rest. One code that cannot be deleted does not keep the phrase.
pub fn delete(files: &mut dyn Files) -> Result<(), Trouble> {
    let codes = delete_codes(files);
    let [[key, data], [key_copy, data_copy]] = [FIRST, COPY];
    [data, data_copy, key, key_copy].into_iter().try_for_each(|name| delete_one(files, name))?;
    codes
}

fn delete_one(files: &mut dyn Files, name: &str) -> Result<(), Trouble> {
    match files.delete(name) {
        Err(Trouble::Gone) => Ok(()),
        done => done,
    }
}

/// `BTC00.qrcode`, for the QR Code app.
fn code_name(coin: Coin, at: usize) -> Line {
    Line::from_format(format_args!("{}{at:02x}.qrcode", coin.sign()))
}

/// All that can be, also when one cannot.
fn delete_codes(files: &mut dyn Files) -> Result<(), Trouble> {
    let mut all = Ok(());
    for coin in Coin::ALL {
        for at in 0..ADDRESSES {
            all = all.and(delete_one(files, code_name(coin, at).as_str()));
        }
    }
    all
}

/// All of the addresses, each in a file. When one cannot be written, the new ones before it go again.
pub fn save_codes(files: &mut dyn Files, wallet: &Wallet) -> Result<(), Trouble> {
    let mut is_new = [false; ADDRESSES];
    for at in 0..ADDRESSES {
        let name = code_name(wallet.coin, at);
        is_new[at] = files.read(name.as_str(), 0, &mut [0]) == Err(Trouble::Gone);
        let link = wallet.link(at);
        let lines = header("QRCode", 0).into_iter().chain([FileLine::Field("Message", Data::Text(link.as_str()))]);
        if let Err(trouble) = save_lines(files, name.as_str(), Over::Itself, lines) {
            for at in (0..at).filter(|at| is_new[*at]) {
                let _ = files.delete(code_name(wallet.coin, at).as_str());
            }
            return Err(trouble);
        }
    }
    Ok(())
}
