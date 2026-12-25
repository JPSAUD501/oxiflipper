// SPDX-License-Identifier: GPL-3.0-only

/// The longest line of the board that can take the place of a body.
const ROOM: usize = 96;
const ERROR: &[u8] = b"[ERROR] ";

/// The last bytes of a body, for as long as they may be the end of it and not a part of it.
///
/// A page can have `[GET/END]` in it, and the length of many is not known. So what looks like the end is only the end when
/// the board says nothing after it. The same goes for an `[ERROR]` in the place of the body: servers use that word too.
pub(crate) struct Hold {
    bytes: [u8; ROOM],
    length: usize,
    /// So many of them, from the first one, turned out to be of the body and were given out.
    released: usize,
    /// Nothing of the body was given out yet.
    is_first: bool,
}

/// What the bytes say if nothing follows them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Says {
    End,
    Error,
}

impl Hold {
    pub(crate) const fn new() -> Self {
        Self { bytes: [0; ROOM], length: 0, released: 0, is_first: true }
    }

    /// Forgets what was given out.
    pub(crate) fn settle(&mut self) {
        self.bytes.copy_within(self.released..self.length, 0);
        self.length -= self.released;
        self.released = 0;
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }

    pub(crate) fn released(&self) -> &[u8] {
        &self.bytes[..self.released]
    }

    pub(crate) const fn is_first(&self) -> bool {
        self.is_first
    }

    /// How many of these bytes are of the body, whatever follows.
    pub(crate) fn plain(&self, bytes: &[u8]) -> usize {
        match bytes {
            [b'[', ..] if self.is_first => 0,
            _ if self.length > 0 => 0,
            _ => bytes.iter().position(|byte| *byte == b'\r').unwrap_or(bytes.len()),
        }
    }

    pub(crate) fn pass(&mut self) {
        self.is_first = false;
    }

    /// Takes one more, and says if some turned out to be of the body.
    pub(crate) fn push(&mut self, byte: u8, mark: &[u8]) -> bool {
        if let Some(place) = self.bytes.get_mut(self.length) {
            *place = byte;
            self.length += 1;
        }
        let held = &self.bytes[..self.length];
        if self.is_first && self.length < ROOM && is_error(held) {
            return false;
        }
        // Read on 2.2.0: there is an empty line before the end. For 2.1.4 that is not sure, so it may be missing.
        let may_end = |from: &usize| mark.starts_with(&held[*from..]) || mark[2..].starts_with(&held[*from..]);
        self.released = (0..=self.length).find(may_end).unwrap_or(self.length);
        self.is_first &= self.released == 0;
        self.released > 0
    }

    /// The body is over, so all of them are of it.
    pub(crate) fn release(&mut self) {
        self.released = self.length;
        self.is_first = false;
    }

    pub(crate) fn says(&self, mark: &[u8]) -> Option<Says> {
        let held = &self.bytes[self.released..self.length];
        if held == mark || held == &mark[2..] {
            Some(Says::End)
        } else if self.is_first && is_error(held) && held.ends_with(b"\n") {
            Some(Says::Error)
        } else {
            None
        }
    }
}

/// It can still become one line that starts with the word for an error, or it is one.
fn is_error(held: &[u8]) -> bool {
    let is_begun = if held.len() < ERROR.len() { ERROR.starts_with(held) } else { held.starts_with(ERROR) };
    is_begun && !held[..held.len().saturating_sub(1)].contains(&b'\n')
}
