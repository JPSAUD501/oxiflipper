// SPDX-License-Identifier: GPL-3.0-only

/// Takes the keys for an Ultralight C out of a list, a byte at a time, so that the list can stay on the card.
///
/// A key is a line with 32 hexadecimal digits. Any other line is passed over, such as a comment with `#`.
#[derive(Clone, Default, Debug)]
pub struct Keys {
    key: [u8; 16],
    digits: u8,
    is_other: bool,
}

impl Keys {
    /// The key that ends with this byte. After the last byte of the list comes one `\n` more, for a list that ends without.
    pub fn next(&mut self, byte: u8) -> Option<[u8; 16]> {
        match (byte, char::from(byte).to_digit(16)) {
            (b'\n', _) => {
                let line = core::mem::take(self);
                return (line.digits == 32 && !line.is_other).then_some(line.key);
            }
            (b' ' | b'\t' | b'\r', _) => {}
            (_, Some(digit)) if self.digits < 32 => {
                let byte = &mut self.key[usize::from(self.digits / 2)];
                *byte = *byte << 4 | digit as u8;
                self.digits += 1;
            }
            _ => self.is_other = true,
        }
        None
    }
}
