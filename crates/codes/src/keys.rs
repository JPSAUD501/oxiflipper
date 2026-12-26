// SPDX-License-Identifier: GPL-3.0-only

use core::str;
use oxiflipper_stays::Stays;

use oxiflipper_files::{Error, Fault, Field, Header, Kind, Part};

use crate::Name;

/// A key that all remotes of a maker have in common.
///
/// The keys of real makers belong to them. They come from the card of whoever has them, and none is in this repository.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MakerKey {
    pub name: Name,
    pub learning: Learning,
    pub key: u64,
}

/// How a remote gets a key of its own from the one of its maker. The numbers are those in the files.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
#[repr(u8)]
pub enum Learning {
    /// Somebody found the key, and not how it is used.
    Unknown = 0,
    Simple = 1,
    Normal = 2,
    /// With a seed that only the remote knows.
    Secure = 3,
    MagicXor = 4,
    /// FAAC SLH, which has a protocol of its own.
    Faac = 5,
    MagicSerial1 = 6,
    MagicSerial2 = 7,
    MagicSerial3 = 8,
}

/// AES-256 with the key that the Flipper has for these files, which nobody can read out of the chip.
pub trait Cipher {
    /// Decrypts one block alone, without what comes before it.
    ///
    /// The words are as they lie in the memory of the chip, and go into the peripheral as they are, the first one first
    /// (upstream's `furi_hal_crypto.c`, with `CRYPTO_DATATYPE_32B`). For a cipher that reads bytes, each word is turned
    /// around.
    fn decrypt(&mut self, block: [u32; 4]) -> [u32; 4];

    /// The other way, for a file that somebody makes here.
    fn encrypt(&mut self, block: [u32; 4]) -> [u32; 4];
}

/// What a file with secrets has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Secrets {
    Key(MakerKey),
    /// The table of Nice FloR-S or of Alutech AT-4N. Which one it is depends on the file.
    Table([u8; 32]),
}

/// Reads a file with secrets, one line at a time, so that only one key is ever in memory.
#[derive(Debug)]
pub struct SecretReader {
    header: Header<Content>,
    content: Option<Content>,
    is_encrypted: Option<bool>,
    /// The block before the next one, which is mixed into it. None when nothing is encrypted.
    before: Option<[u8; 16]>,
    block: [u8; 16],
    /// How many digits of the block were read.
    digits: usize,
    line: [u8; 64],
    length: usize,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Content {
    Keys,
    /// It starts after a line that says so.
    TableLater,
    Table,
}

const KINDS: &[Kind<Content>] = &[
    Kind { name: KEYS, versions: 0..=0, kind: Content::Keys },
    Kind { name: TABLE, versions: 0..=0, kind: Content::TableLater },
];
pub(crate) const KEYS: &str = "Flipper SubGhz Keystore File";
pub(crate) const TABLE: &str = "Flipper SubGhz Keystore RAW File";

impl Learning {
    pub const fn from_number(number: u16) -> Option<Self> {
        Some(match number {
            0 => Self::Unknown,
            1 => Self::Simple,
            2 => Self::Normal,
            3 => Self::Secure,
            4 => Self::MagicXor,
            5 => Self::Faac,
            6 => Self::MagicSerial1,
            7 => Self::MagicSerial2,
            8 => Self::MagicSerial3,
            _ => return None,
        })
    }
}

impl Default for SecretReader {
    fn default() -> Self {
        Self {
            header: Header::new(KINDS),
            content: None,
            is_encrypted: None,
            before: None,
            block: [0; 16],
            digits: 0,
            line: [0; 64],
            length: 0,
        }
    }
}

impl SecretReader {
    /// What this part of the file completes.
    ///
    /// An error in the line of a key is only about that key, and the reader can go on with the next line. Any other is
    /// about the whole file.
    pub fn read(&mut self, part: &Part<'_>, cipher: &mut impl Cipher) -> Result<Option<Secrets>, Error> {
        let Some(content) = self.content else {
            self.content = self.header.read(part)?.map(|(content, _)| content);
            return Ok(None);
        };
        match (part.field, self.is_encrypted) {
            (Some(Field { key: "Encryption", value }), None) => {
                self.is_encrypted = Some(match value.numbers::<u32>().one()? {
                    0 => false,
                    1 => true,
                    _ => return Err(value.error(Fault::Unknown)),
                });
                return Ok(None);
            }
            (_, None) => return Ok(None),
            (Some(Field { key: "IV", value }), Some(true)) if self.before.is_none() => {
                self.before = Some(stir(value.bytes().all()?));
                return Ok(None);
            }
            (_, Some(true)) if self.before.is_none() => {
                return Err(Error { line: part.place.line, fault: Fault::Missing("IV") });
            }
            _ => {}
        }
        if content == Content::TableLater {
            if part.field.is_some_and(|field| field.key == "Encrypt_data") {
                self.content = Some(Content::Table);
            }
            return Ok(None);
        }
        let had_all = self.length >= 32;
        self.take(part, content, cipher);
        if content == Content::Table {
            let table = self.line.first_chunk().filter(|_| !had_all && self.length >= 32);
            return Ok(table.copied().map(Secrets::Table));
        }
        if !part.is_last {
            return Ok(None);
        }
        let key = parse(&self.line[..self.length]);
        (self.length, self.digits) = (0, 0);
        self.line = [0; 64];
        key.map(|key| key.map(Secrets::Key)).map_err(|fault| Error { line: part.place.line, fault })
    }

    /// What is missing, or too much, when the file is over.
    pub fn missing(&self) -> Option<Fault> {
        match self.content {
            None => self.header.missing(),
            Some(_) if self.is_encrypted.is_none() => Some(Fault::Missing("Encryption")),
            Some(Content::TableLater) => Some(Fault::Missing("Encrypt_data")),
            Some(Content::Table) if self.length < 32 => Some(Fault::TooFew),
            Some(Content::Table) if self.length > 32 => Some(Fault::TooMany),
            Some(_) => None,
        }
    }

    fn take(&mut self, part: &Part<'_>, content: Content, cipher: &mut impl Cipher) {
        let text = part.raw.iter().filter(|byte| !matches!(byte, b'\r' | b'\n'));
        if content == Content::Keys && self.is_encrypted == Some(false) {
            text.for_each(|byte| self.write(*byte));
            return;
        }
        for digit in text.filter_map(|byte| char::from(*byte).to_digit(16)) {
            let byte = &mut self.block[self.digits / 2];
            *byte = *byte << 4 | digit as u8;
            self.digits += 1;
            if self.digits == 32 {
                self.digits = 0;
                self.open(cipher);
            }
        }
    }

    fn open(&mut self, cipher: &mut impl Cipher) {
        let mut plain = self.block;
        if let Some(before) = self.before.replace(self.block) {
            plain = through(self.block, |words| cipher.decrypt(words));
            plain.iter_mut().zip(before).for_each(|(byte, other)| *byte ^= other);
        }
        plain.into_iter().for_each(|byte| self.write(byte));
    }

    /// What does not fit is only the end of a name that is too long, or what follows a table.
    fn write(&mut self, byte: u8) {
        if let Some(place) = self.line.get_mut(self.length) {
            *place = byte;
            self.length += 1;
        }
    }
}

/// One block through the cipher, which takes it as words.
pub(crate) fn through(block: [u8; 16], cipher: impl FnOnce([u32; 4]) -> [u32; 4]) -> [u8; 16] {
    let mut words = [0; 4];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    let mut out = [0; 16];
    for (bytes, word) in out.as_chunks_mut().0.iter_mut().zip(cipher(words)) {
        *bytes = word.to_le_bytes();
    }
    out
}

/// Upstream does not use the start value as the file has it: it adds to each byte the one before it.
pub(crate) fn stir(start: [u8; 16]) -> [u8; 16] {
    let mut stirred = start;
    for (byte, before) in stirred[1..].iter_mut().zip(start) {
        *byte = byte.wrapping_add(before);
    }
    stirred
}

/// `0123456789ABCDEF:1:Name`. None for a line that is empty or a comment.
fn parse(line: &[u8]) -> Result<Option<MakerKey>, Fault> {
    let end = line.iter().position(|byte| *byte == 0).unwrap_or(line.len());
    let text = str::from_utf8(&line[..end]).map_err(|_| Fault::NotText)?.trim();
    if text.is_empty() || text.starts_with('#') {
        return Ok(None);
    }
    let mut fields = text.splitn(3, ':');
    let key = u64::from_str_radix(fields.next().unwrap_or_default(), 16).map_err(|_| Fault::NotHex)?;
    let learning = fields.next().ok_or(Fault::TooFew)?.trim().parse().map_err(|_| Fault::NotNumber)?;
    let learning = Learning::from_number(learning).ok_or(Fault::Unknown)?;
    let name = fields.next().ok_or(Fault::TooFew)?.split_ascii_whitespace().next().ok_or(Fault::TooFew)?;
    Ok(Some(MakerKey { name: Name::new(name).ok_or(Fault::TooLong)?, learning, key }))
}
