// SPDX-License-Identifier: GPL-3.0-only

/// The last lines of something that goes on, in at most so many bytes. When there is no room, the first ones go.
use oxiflipper_ui::Stays;
#[derive(Stays)]
pub(crate) struct Lines<const BYTES: usize> {
    bytes: [u8; BYTES],
    length: usize,
    /// How many bytes went away before the first one that is here.
    gone: usize,
}

impl<const BYTES: usize> Default for Lines<BYTES> {
    fn default() -> Self {
        Self { bytes: [0; BYTES], length: 0, gone: 0 }
    }
}

impl<const BYTES: usize> Lines<BYTES> {
    /// Without the end of the line. One that is longer than all the room is left out.
    pub fn push(&mut self, line: &str) {
        let needs = line.len() + 1;
        if needs > BYTES {
            return;
        }
        while BYTES - self.length < needs {
            let first = self.bytes[..self.length].iter().position(|byte| *byte == b'\n');
            let first = first.map_or(self.length, |end| end + 1);
            self.bytes.copy_within(first..self.length, 0);
            self.length -= first;
            self.gone += first;
        }
        let room = &mut self.bytes[self.length..self.length + needs];
        room[..line.len()].copy_from_slice(line.as_bytes());
        room[line.len()] = b'\n';
        self.length += needs;
    }

    pub fn as_str(&self) -> &str {
        // Only whole lines come in and go out.
        core::str::from_utf8(&self.bytes[..self.length]).unwrap_or_default()
    }

    pub const fn gone(&self) -> usize {
        self.gone
    }

    pub const fn is_empty(&self) -> bool {
        self.length == 0
    }
}
