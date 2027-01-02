// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Characteristic, Properties, Security, Size, Uuid};

/// The services of an app, for a role that only the app knows. Each characteristic has a channel: its place, counted from
/// 0 through all of the services.
///
/// It is large, so it is in one place and not in the [`Role`](crate::Role).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout(Text<{ Row::LONGEST * (Layout::MOST_SERVICES + Layout::MOST_PARTS) }>);

/// Services, each before its characteristics. See [`Row`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Text<const N: usize> {
    length: u16,
    bytes: [u8; N],
}

/// A service or a characteristic, as it is in a [`Text`]: the head, the number as the second core reads it, and the value
/// before anybody writes it or it changes.
#[derive(Clone, Copy)]
pub(crate) struct Row<'t> {
    pub tag: Tag,
    /// The bits of the [`Properties`], with [`PROVEN`] and [`VARIES`].
    can: u8,
    /// The most bytes of a value, or how many places a service takes.
    pub size: [u8; 2],
    report: [u8; 2],
    pub uuid: &'t [u8],
    pub first_value: &'t [u8],
}

/// Which value it is, of all that some role has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Tag(pub u8);

/// Its length, its tag, what it can, the size and the report.
const HEAD: usize = 7;
const PROVEN: u8 = 0x01;
const VARIES: u8 = 0x40;
const _: () = assert!(Properties::from_bits(PROVEN).is_none() && Properties::from_bits(VARIES).is_none());
/// The kind of a number, which goes before it.
const SHORT: u8 = 1;
const LONG: u8 = 2;

impl Layout {
    pub const MOST_SERVICES: usize = 4;
    pub const MOST_PARTS: usize = 16;
    /// The most bytes in one value, which is Bluetooth's own limit.
    pub const LONGEST_VALUE: usize = 512;

    pub const EMPTY: Self = Self(Text::EMPTY);

    /// None when there are more than it has room for.
    pub fn new<'a>(services: impl IntoIterator<Item = (Uuid, &'a [Characteristic])>) -> Option<Self> {
        let mut layout = Self::EMPTY;
        let (mut count, mut channels) = (0, 0);
        for (uuid, parts) in services {
            count += 1;
            if count > Self::MOST_SERVICES || channels + parts.len() > Self::MOST_PARTS {
                return None;
            }
            layout.0.service(uuid, 1 + parts.iter().map(Characteristic::places).sum::<u8>());
            for part in parts {
                layout.0.part(Tag::own(channels as u8), part, &[]);
                channels += 1;
            }
        }
        Some(layout)
    }

    /// Of the value of this channel.
    pub fn size(&self, channel: u8) -> Option<Size> {
        let row = self.row(channel)?;
        let length = u16::from_le_bytes(row.size);
        Some(if row.varies() { Size::UpTo(length) } else { Size::Always(length) })
    }

    /// Whether the other side can ask for this.
    pub(crate) fn can(&self, channel: u8, what: Properties) -> bool {
        self.row(channel).is_some_and(|row| row.properties().has(what))
    }

    fn row(&self, channel: u8) -> Option<Row<'_>> {
        let mut rest = self.text();
        while let Some((row, after)) = Row::first(rest) {
            if row.tag == Tag::own(channel) {
                return Some(row);
            }
            rest = after;
        }
        None
    }

    pub(crate) fn text(&self) -> &[u8] {
        self.0.bytes.get(..self.0.length.into()).unwrap_or_default()
    }
}

impl Tag {
    pub const SERVICE: Self = Self(0xFF);
    const OWN: u8 = 0x40;
    /// No value has it.
    const NOBODY: Self = Self(Self::OWN + Layout::MOST_PARTS as u8);

    /// The one of an app with this channel.
    pub const fn own(channel: u8) -> Self {
        if (channel as usize) < Layout::MOST_PARTS { Self(Self::OWN + channel) } else { Self::NOBODY }
    }

    pub const fn channel(self) -> Option<u8> {
        if self.0 < Self::NOBODY.0 { self.0.checked_sub(Self::OWN) } else { None }
    }
}

impl<'t> Row<'t> {
    /// Of an app, which gives no first value.
    const LONGEST: usize = HEAD + 1 + 16;

    /// The one that `text` begins with, and what comes after it.
    pub fn first(text: &'t [u8]) -> Option<(Self, &'t [u8])> {
        let (row, after) = text.split_at_checked(usize::from(*text.first()?))?;
        let (&[_, tag, can, low, high, number, way], rest) = row.split_first_chunk::<HEAD>()?;
        let (uuid, first_value) = rest.split_at_checked(if rest.first() == Some(&SHORT) { 3 } else { 17 })?;
        let row = Self { tag: Tag(tag), can, size: [low, high], report: [number, way], uuid, first_value };
        Some((row, after))
    }

    pub fn properties(&self) -> Properties {
        Properties::from_bits(self.can & !(PROVEN | VARIES)).unwrap_or(Properties::READ)
    }

    pub const fn is_proven(&self) -> bool {
        self.can & PROVEN != 0
    }

    pub const fn varies(&self) -> bool {
        self.can & VARIES != 0
    }

    /// Which report of a keyboard it is.
    pub fn report(&self) -> Option<[u8; 2]> {
        Some(self.report).filter(|[_, way]| *way != 0)
    }
}

impl<const N: usize> Text<N> {
    pub const EMPTY: Self = Self { length: 0, bytes: [0; N] };

    pub const fn length(&self) -> usize {
        self.length as usize
    }

    /// Without the room that is left.
    pub const fn cut<const M: usize>(&self) -> [u8; M] {
        assert!(M == self.length());
        let mut bytes = [0; M];
        bytes.copy_from_slice(self.bytes.split_at(M).0);
        bytes
    }

    pub const fn service(&mut self, uuid: Uuid, places: u8) {
        self.length = put(&mut self.bytes, self.length, [Tag::SERVICE.0, 0, places, 0, 0, 0], uuid, &[]);
    }

    pub const fn part(&mut self, tag: Tag, it: &Characteristic, first_value: &[u8]) {
        let needs = if let Security::Authenticated = it.security { PROVEN } else { 0 };
        let varies = if let Size::UpTo(_) = it.size { VARIES } else { 0 };
        let [low, high] = it.size.longest().to_le_bytes();
        let [number, way] = if let Some(report) = it.report { report.bytes() } else { [0; 2] };
        let head = [tag.0, it.properties.bits() | needs | varies, low, high, number, way];
        self.length = put(&mut self.bytes, self.length, head, it.uuid, first_value);
    }
}

/// Gives where it ends. There is room: who writes one has counted.
#[inline(never)]
const fn put(bytes: &mut [u8], start: u16, head: [u8; HEAD - 1], uuid: Uuid, first_value: &[u8]) -> u16 {
    let (kind, number, count) = match uuid {
        Uuid::Short(number) => (SHORT, number as u128, 2),
        Uuid::Long(number) => (LONG, number, 16),
    };
    let number = number.to_le_bytes();
    let (_, row) = bytes.split_at_mut(start as usize);
    let length = HEAD + 1 + count + first_value.len();
    row[0] = length as u8;
    row.split_at_mut(1).1.split_at_mut(HEAD - 1).0.copy_from_slice(&head);
    row[HEAD] = kind;
    let (to, rest) = row.split_at_mut(HEAD + 1).1.split_at_mut(count);
    to.copy_from_slice(number.split_at(count).0);
    rest.split_at_mut(first_value.len()).0.copy_from_slice(first_value);
    start + length as u16
}
