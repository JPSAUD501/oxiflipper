// SPDX-License-Identifier: GPL-3.0-only

//! The files with secrets, encrypted as upstream writes them (`lib/subghz/subghz_keystore.c`), so that both firmwares read
//! them back with [`SecretReader`](crate::SecretReader).

use core::fmt::{self, Write};

use oxiflipper_files::{Data, Line, header};

use crate::keys::{KEYS, TABLE, stir};
use crate::{Cipher, Secrets};

/// Encrypts one secret after the other. Each block is mixed with the one before it, over all lines.
#[derive(Debug)]
pub struct Sealer {
    start: [u8; 16],
    /// As the cipher takes it.
    before: [u32; 4],
}

/// The digits of one secret, with the end of its line.
#[derive(Clone, Copy, Debug)]
pub struct Sealed {
    digits: [u8; Sealed::LONGEST],
    length: usize,
}

struct Plain {
    bytes: [u8; 64],
    length: usize,
}

impl Write for Plain {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let room = self.bytes.get_mut(self.length..self.length + text.len()).ok_or(fmt::Error)?;
        room.copy_from_slice(text.as_bytes());
        self.length += text.len();
        Ok(())
    }
}

impl Sealed {
    /// The most that a reader keeps of a line is 64 bytes.
    const LONGEST: usize = 2 * 64 + 1;

    pub fn as_bytes(&self) -> &[u8] {
        &self.digits[..self.length]
    }
}

impl Sealer {
    /// The start value is as the file will say it.
    pub fn new(start: [u8; 16]) -> Self {
        Self { start, before: stir(start) }
    }

    /// What the file begins with, when this is the first of its secrets.
    pub fn header(&self, first: &Secrets) -> impl Iterator<Item = Line<'_>> + use<'_> {
        let (name, ends) = match first {
            Secrets::Key(_) => (KEYS, None),
            Secrets::Table(_) => (TABLE, Some(Line::Field("Encrypt_data", Data::Text("RAW")))),
        };
        let how = [Line::Field("Encryption", Data::Number(1)), Line::Field("IV", Data::Bytes(&self.start))];
        header(name, 0).into_iter().chain(how).chain(ends)
    }

    pub fn seal(&mut self, secret: &Secrets, cipher: &mut dyn Cipher) -> Sealed {
        let mut sealed = Sealed { digits: [0; Sealed::LONGEST], length: 0 };
        match secret {
            Secrets::Key(key) => {
                let mut line = Plain { bytes: [0; 64], length: 0 };
                // It has room for the longest name.
                let _ = write!(line, "{:016X}:{}:{}", key.key, key.learning as u8, key.name.as_str());
                self.add(&line.bytes[..line.length], &mut sealed, cipher);
                sealed.digits[sealed.length] = b'\n';
                sealed.length += 1;
            }
            Secrets::Table(table) => self.add(table, &mut sealed, cipher),
        }
        sealed
    }

    fn add(&mut self, plain: &[u8], to: &mut Sealed, cipher: &mut dyn Cipher) {
        const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
        for block in plain.chunks(16) {
            // What is left of the last one is zeros.
            for (at, plain) in block.iter().enumerate() {
                self.before[at / 4] ^= u32::from(*plain) << (8 * (at % 4));
            }
            self.before = cipher.encrypt(self.before);
            for byte in self.before.into_iter().flat_map(u32::to_le_bytes) {
                to.digits[to.length] = DIGITS[usize::from(byte >> 4)];
                to.digits[to.length + 1] = DIGITS[usize::from(byte & 0xF)];
                to.length += 2;
            }
        }
    }
}
