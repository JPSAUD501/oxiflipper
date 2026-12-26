// SPDX-License-Identifier: GPL-3.0-only

/// The bytes of one key come together. When nothing follows for this long, in milliseconds, there is no more of it.
const TOGETHER: u64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// One that a person types. With Ctrl it is a small one: Ctrl+C is `c`.
    Letter(char),
    Enter,
    Tab,
    Escape,
    Backspace,
    Insert,
    Delete,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    /// F1 to F12.
    Function(u8),
    /// A sequence without a name here, or a letter that came broken.
    Unknown,
}

/// What is held with a key, as far as a terminal says it. Shift with a letter only makes it a capital one, and Ctrl with
/// Backspace is Ctrl+W in most of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    /// Another one, which few keyboards have.
    pub meta: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pressed {
    pub key: Key,
    pub held: Held,
}

#[derive(Clone, Copy, Debug)]
enum Coming {
    Nothing,
    Escape,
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
        held: Held,
    },
}

/// Turns the bytes of a terminal into keys. It is asked again at [`wakes_at`](Self::wakes_at), because Escape is also how
/// other keys start.
#[derive(Clone, Debug)]
pub struct Keys {
    coming: Coming,
    /// When the last byte came.
    since: u64,
    was_enter: bool,
}

impl Held {
    pub const NOTHING: Self = Self { shift: false, alt: false, ctrl: false, meta: false };
    pub const SHIFT: Self = Self { shift: true, ..Self::NOTHING };
    pub const ALT: Self = Self { alt: true, ..Self::NOTHING };
    pub const CTRL: Self = Self { ctrl: true, ..Self::NOTHING };

    /// The number in a sequence is one more than the sum of what is held.
    const fn of(number: u16) -> Self {
        let sum = number.saturating_sub(1);
        Self { shift: sum & 1 != 0, alt: sum & 2 != 0, ctrl: sum & 4 != 0, meta: sum & 8 != 0 }
    }
}

impl Default for Keys {
    fn default() -> Self {
        Self::new()
    }
}

impl Keys {
    pub const fn new() -> Self {
        Self { coming: Coming::Nothing, since: 0, was_enter: false }
    }

    /// The key that ends with this byte, if one does. The time is in milliseconds.
    pub fn feed(&mut self, byte: u8, now: u64) -> Option<Pressed> {
        self.since = now;
        // Some programs end a line with both bytes, and that is one line.
        let is_same_enter = core::mem::take(&mut self.was_enter) && byte == b'\n';
        self.was_enter = byte == b'\r';
        match (core::mem::replace(&mut self.coming, Coming::Nothing), byte) {
            (Coming::Nothing, b'\n') if is_same_enter => None,
            (Coming::Nothing, 0x1B) => self.wait_for(Coming::Escape),
            (Coming::Nothing, _) => self.plain(byte, Held::NOTHING),
            (Coming::Escape, 0x1B) => Some(Pressed { key: Key::Escape, held: Held::NOTHING }),
            (Coming::Escape, b'[') => self.wait_for(Coming::Sequence { numbers: [0; 2], is_second: false }),
            (Coming::Escape, b'O') => self.wait_for(Coming::Single),
            (Coming::Escape, _) => self.plain(byte, Held::ALT),
            (Coming::Sequence { mut numbers, is_second }, b'0'..=b'9') => {
                let number = &mut numbers[usize::from(is_second)];
                *number = number.saturating_mul(10).saturating_add(u16::from(byte - b'0'));
                self.wait_for(Coming::Sequence { numbers, is_second })
            }
            (Coming::Sequence { numbers, .. }, b';') => self.wait_for(Coming::Sequence { numbers, is_second: true }),
            (Coming::Sequence { numbers, .. }, _) => Some(ended(byte, numbers)),
            (Coming::Single, _) => Some(ended(byte, [1, 0])),
            (Coming::Letter { mut bytes, count, length, held }, 0x80..=0xBF) => {
                bytes[count] = byte;
                if count + 1 < length {
                    return self.wait_for(Coming::Letter { bytes, count: count + 1, length, held });
                }
                let letter = str::from_utf8(&bytes[..length]).ok().and_then(|text| text.chars().next());
                Some(Pressed { key: letter.map_or(Key::Unknown, Key::Letter), held })
            }
            // The rest of the letter was lost, and this is another key.
            (Coming::Letter { .. }, _) => self.feed(byte, now),
        }
    }

    fn wait_for(&mut self, coming: Coming) -> Option<Pressed> {
        self.coming = coming;
        None
    }

    /// A byte that is a key by itself, or the first of a letter that has more.
    fn plain(&mut self, byte: u8, held: Held) -> Option<Pressed> {
        let with_ctrl = Held { ctrl: true, ..held };
        let (key, held) = match byte {
            0xC2..=0xF4 => {
                let length = 2 + usize::from(byte >= 0xE0) + usize::from(byte >= 0xF0);
                return self.wait_for(Coming::Letter { bytes: [byte, 0, 0, 0], count: 1, length, held });
            }
            b' '..=b'~' => (Key::Letter(char::from(byte)), held),
            b'\r' | b'\n' => (Key::Enter, held),
            b'\t' => (Key::Tab, held),
            0x08 | 0x7F => (Key::Backspace, held),
            // Ctrl takes the high bits of a letter away.
            0x00 => (Key::Letter(' '), with_ctrl),
            0x01..=0x1A => (Key::Letter(char::from(byte | 0x60)), with_ctrl),
            0x1B..=0x1F => (Key::Letter(char::from(byte | 0x40)), with_ctrl),
            0x80.. => (Key::Unknown, held),
        };
        Some(Pressed { key, held })
    }

    /// When to call [`wait`](Self::wait), if nothing comes before.
    pub fn wakes_at(&self) -> Option<u64> {
        match self.coming {
            Coming::Escape | Coming::Single | Coming::Sequence { .. } => Some(self.since + TOGETHER),
            Coming::Nothing | Coming::Letter { .. } => None,
        }
    }

    /// The key that turned out to be whole when nothing followed. The start of a sequence is none, and is forgotten, so that
    /// it does not take the next key with it.
    pub fn wait(&mut self, now: u64) -> Option<Pressed> {
        self.wakes_at().filter(|at| now >= *at)?;
        match core::mem::replace(&mut self.coming, Coming::Nothing) {
            Coming::Escape => Some(Pressed { key: Key::Escape, held: Held::NOTHING }),
            Coming::Single => Some(Pressed { key: Key::Letter('O'), held: Held::ALT }),
            Coming::Nothing | Coming::Sequence { .. } | Coming::Letter { .. } => None,
        }
    }
}

fn ended(byte: u8, numbers: [u16; 2]) -> Pressed {
    let key = match (byte, numbers[0]) {
        (b'A', _) => Key::Up,
        (b'B', _) => Key::Down,
        (b'C', _) => Key::Right,
        (b'D', _) => Key::Left,
        (b'H', _) | (b'~', 1 | 7) => Key::Home,
        (b'F', _) | (b'~', 4 | 8) => Key::End,
        (b'Z', _) => return Pressed { key: Key::Tab, held: Held::SHIFT },
        (b'P'..=b'S', _) => Key::Function(byte - b'P' + 1),
        (b'~', 2) => Key::Insert,
        (b'~', 3) => Key::Delete,
        (b'~', 5) => Key::PageUp,
        (b'~', 6) => Key::PageDown,
        // 16 and 22 are not there, as on the terminal that had these keys first.
        (b'~', number @ 11..=15) => Key::Function((number - 10) as u8),
        (b'~', number @ 17..=21) => Key::Function((number - 11) as u8),
        (b'~', number @ 23..=24) => Key::Function((number - 12) as u8),
        _ => Key::Unknown,
    };
    Pressed { key, held: Held::of(numbers[1]) }
}
