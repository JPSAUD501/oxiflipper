// SPDX-License-Identifier: GPL-3.0-only

use crate::{Area, Meaning, Text};

/// How the kind of a record is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    /// There is nothing in it.
    Empty,
    /// By the NFC Forum, such as `U` for a link.
    WellKnown,
    /// As in a letter or on the web, such as `text/vcard`.
    Media,
    /// The kind is a link itself.
    Link,
    /// By somebody else, after a name of theirs on the web.
    External,
    /// Nobody says what it is.
    Unknown,
    /// It has no right to be here.
    Wrong,
}

/// One thing that a message says.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Record<'m> {
    pub format: Format,
    pub kind: Payload<'m>,
    pub id: Payload<'m>,
    pub payload: Payload<'m>,
    /// Not all of it is there, or not all of it is known.
    pub is_cut: bool,
}

/// Bytes of a record. They can lie in several parts of the message, and are read as one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Payload<'m> {
    area: Area<'m>,
    at: usize,
    left: usize,
    /// The message ends here, when there is another part.
    end: Option<usize>,
    /// How many bytes it can have in all of its parts.
    most: usize,
}

/// The first bytes of a record.
struct Head {
    flags: u8,
    kind: usize,
    id: usize,
    payload: usize,
    /// Where the kind starts.
    start: usize,
}

const LAST: u8 = 0x40;
const CHUNK: u8 = 0x20;
const SHORT: u8 = 0x10;
const HAS_ID: u8 = 0x08;

impl Head {
    fn read(area: &Area<'_>, at: usize, end: usize) -> Option<Self> {
        if at >= end {
            return None;
        }
        let flags = area.at(at)?;
        let kind = area.at(at + 1)?.into();
        let (payload, next) = if flags & SHORT != 0 {
            (usize::from(area.at(at + 2)?), at + 3)
        } else {
            let mut length = 0;
            for place in at + 2..at + 6 {
                length = length << 8 | u32::from(area.at(place)?);
            }
            (length as usize, at + 6)
        };
        let (id, start) = if flags & HAS_ID != 0 { (area.at(next)?.into(), next + 1) } else { (0, next) };
        Some(Self { flags, kind, id, payload, start })
    }

    fn payload_start(&self) -> usize {
        self.start + self.kind + self.id
    }

    fn end(&self) -> usize {
        self.payload_start().saturating_add(self.payload)
    }
}

impl<'m> Record<'m> {
    /// The record that starts here, and where the next one does.
    pub(crate) fn read(area: Area<'m>, at: usize, end: usize) -> Option<(Self, Option<usize>)> {
        if at >= end {
            return None;
        }
        let part = |start: usize, length: usize| {
            let start = start.min(end);
            Payload { area, at: start, left: length.min(end - start), end: None, most: usize::MAX }
        };
        let Some(head) = Head::read(&area, at, end) else {
            let nothing = part(end, 0);
            let record = Self { format: Format::Wrong, kind: nothing, id: nothing, payload: nothing, is_cut: true };
            return Some((record, None));
        };

        let mut last = head.end();
        let mut flags = head.flags;
        let mut is_cut = last > end;
        while flags & CHUNK != 0 && !is_cut {
            // Another part of the same one has no kind of its own.
            match Head::read(&area, last, end).filter(|next| next.flags & 7 == 6 && next.end() <= end) {
                Some(next) => (last, flags) = (next.end(), next.flags),
                None => (is_cut, flags) = (true, flags & !CHUNK),
            }
        }

        let payload = part(head.payload_start(), head.payload);
        let format = match head.flags & 7 {
            0 => Format::Empty,
            1 => Format::WellKnown,
            2 => Format::Media,
            3 => Format::Link,
            4 => Format::External,
            5 => Format::Unknown,
            _ => Format::Wrong,
        };
        let record = Self {
            format,
            kind: part(head.start, head.kind),
            id: part(head.start + head.kind, head.id),
            payload: Payload { end: (head.flags & CHUNK != 0).then_some(end), ..payload },
            is_cut: is_cut || (at..last.min(end)).any(|at| area.at(at).is_none()),
        };
        let next = (!is_cut && flags & LAST == 0).then_some(last);
        Some((record, next))
    }

    pub fn meaning(&self) -> Meaning<'m> {
        Meaning::of(self)
    }
}

impl<'m> Payload<'m> {
    /// How many bytes there are, as far as they are known.
    pub fn length(&self) -> usize {
        (*self).count()
    }

    pub fn is_empty(mut self) -> bool {
        self.next().is_none()
    }

    /// The next bytes, when there are as many.
    pub(crate) fn take_bytes<const COUNT: usize>(&mut self) -> Option<[u8; COUNT]> {
        let mut all = [0; COUNT];
        for place in &mut all {
            *place = self.next()?;
        }
        Some(all)
    }

    /// The next part of it, and this one goes on after that. What is not there is left out.
    pub(crate) fn split(&mut self, length: usize) -> Self {
        let part = Self { most: self.most.min(length), ..*self };
        self.by_ref().take(length).for_each(drop);
        part
    }

    pub(crate) fn is(&self, name: &str) -> bool {
        (*self).map(|byte| byte.to_ascii_lowercase()).eq(name.bytes().map(|byte| byte.to_ascii_lowercase()))
    }

    pub fn as_text(self) -> Text<'m> {
        Text::utf_8(self)
    }

    /// The records inside of this one. It has them in one part, or none are found.
    pub(crate) fn records(self) -> impl Iterator<Item = Record<'m>> {
        let mut at = self.end.is_none().then_some(self.at);
        core::iter::from_fn(move || {
            let (record, next) = Record::read(self.area, at?, self.at + self.left.min(self.most))?;
            at = next;
            Some(record)
        })
    }
}

impl Iterator for Payload<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        self.most = self.most.checked_sub(1)?;
        while self.left == 0 {
            let end = self.end?;
            let next = Head::read(&self.area, self.at, end).filter(|next| next.flags & 7 == 6);
            let Some(next) = next else {
                self.end = None;
                return None;
            };
            (self.at, self.left) =
                (next.payload_start().min(end), next.payload.min(end - next.payload_start().min(end)));
            self.end = (next.flags & CHUNK != 0).then_some(end);
        }
        let byte = self.area.at(self.at);
        match byte {
            Some(_) => (self.at, self.left) = (self.at + 1, self.left - 1),
            // Nothing after it makes sense without it.
            None => (self.left, self.end) = (0, None),
        }
        byte
    }
}
