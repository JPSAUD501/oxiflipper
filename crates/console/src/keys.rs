// SPDX-License-Identifier: GPL-3.0-only

/// Escape alone is a key when nothing follows it for this long.
const ALONE_AFTER: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Letter(char),
    Up,
    Down,
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
    Backspace,
    Delete,
    EraseWord,
    Tab,
    Enter,
    Escape,
    /// Ctrl+C.
    Stop,
    /// Ctrl+L.
    Clear,
    Other,
}

#[derive(Clone, Copy)]
enum Coming {
    Nothing,
    Escape {
        since: u64,
    },
    /// `ESC O`, which some terminals send for Home, End and the arrows.
    Single,
    /// `ESC [`, and its numbers until now.
    Sequence {
        numbers: [u16; 2],
        is_second: bool,
    },
    /// A letter of several bytes.
    Letter {
        bytes: [u8; 4],
        count: usize,
        length: usize,
    },
}

/// Turns the bytes of a terminal into keys.
pub(crate) struct Keys {
    coming: Coming,
    was_enter: bool,
}

impl Keys {
    pub const fn new() -> Self {
        Self { coming: Coming::Nothing, was_enter: false }
    }

    pub fn feed(&mut self, byte: u8, now: u64) -> Option<Key> {
        // Some programs end a line with both bytes, and that is one line.
        let is_same_enter = core::mem::take(&mut self.was_enter) && byte == b'\n';
        self.was_enter = byte == b'\r';
        let key = match (core::mem::replace(&mut self.coming, Coming::Nothing), byte) {
            (Coming::Escape { .. }, 0x1B) => Key::Escape,
            (Coming::Escape { .. }, b'[') => {
                self.coming = Coming::Sequence { numbers: [0; 2], is_second: false };
                return None;
            }
            (Coming::Escape { .. }, b'O') => {
                self.coming = Coming::Single;
                return None;
            }
            (Coming::Escape { .. }, _) => Key::Other,
            (Coming::Sequence { mut numbers, is_second }, b'0'..=b'9') => {
                let number = &mut numbers[usize::from(is_second)];
                *number = number.saturating_mul(10).saturating_add(u16::from(byte - b'0'));
                self.coming = Coming::Sequence { numbers, is_second };
                return None;
            }
            (Coming::Sequence { numbers, .. }, b';') => {
                self.coming = Coming::Sequence { numbers, is_second: true };
                return None;
            }
            (Coming::Sequence { numbers, .. }, _) => ended(byte, numbers),
            (Coming::Single, _) => ended(byte, [1, 0]),
            (Coming::Letter { mut bytes, count, length }, 0x80..=0xBF) => {
                bytes[count] = byte;
                if count + 1 < length {
                    self.coming = Coming::Letter { bytes, count: count + 1, length };
                    return None;
                }
                let letter = str::from_utf8(&bytes[..length]).ok().and_then(|text| text.chars().next());
                letter.map_or(Key::Other, Key::Letter)
            }
            (Coming::Letter { .. }, _) => return self.feed(byte, now),
            (Coming::Nothing, _) => match byte {
                0x1B => {
                    self.coming = Coming::Escape { since: now };
                    return None;
                }
                0xC2..=0xF4 => {
                    let length = 2 + usize::from(byte >= 0xE0) + usize::from(byte >= 0xF0);
                    self.coming = Coming::Letter { bytes: [byte, 0, 0, 0], count: 1, length };
                    return None;
                }
                b' '..=b'~' => Key::Letter(char::from(byte)),
                b'\n' if is_same_enter => return None,
                b'\r' | b'\n' => Key::Enter,
                b'\t' => Key::Tab,
                0x03 => Key::Stop,
                0x08 | 0x7F => Key::Backspace,
                0x0C => Key::Clear,
                0x17 => Key::EraseWord,
                _ => Key::Other,
            },
        };
        Some(key)
    }

    /// When [`Keys::wait`] has a key.
    pub fn wakes_at(&self) -> Option<u64> {
        match self.coming {
            Coming::Escape { since } => Some(since + ALONE_AFTER),
            _ => None,
        }
    }

    pub fn wait(&mut self, now: u64) -> Option<Key> {
        self.wakes_at().filter(|at| now >= *at)?;
        self.coming = Coming::Nothing;
        Some(Key::Escape)
    }
}

fn ended(byte: u8, numbers: [u16; 2]) -> Key {
    // The second number is one more than the sum of the keys that are held, and Ctrl is 4.
    let with_control = numbers[1].wrapping_sub(1) & 4 != 0 && numbers[1] != 0;
    match (byte, numbers[0]) {
        (b'A', _) => Key::Up,
        (b'B', _) => Key::Down,
        (b'C', _) if with_control => Key::WordRight,
        (b'C', _) => Key::Right,
        (b'D', _) if with_control => Key::WordLeft,
        (b'D', _) => Key::Left,
        (b'H', _) | (b'~', 1 | 7) => Key::Home,
        (b'F', _) | (b'~', 4 | 8) => Key::End,
        (b'~', 3) => Key::Delete,
        _ => Key::Other,
    }
}
