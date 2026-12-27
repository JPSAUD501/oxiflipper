// SPDX-License-Identifier: GPL-3.0-only

use core::ops::Range;

use oxiflipper_bluetooth::{Characteristic, Properties, Security, Size, Uuid};

/// The services of an app, for a role that only the app knows. Each characteristic has a channel: its place, counted from
/// 0 through all of the services.
///
/// It is large, so it is in one place and not in the [`Role`](crate::Role).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Layout {
    /// The number of each, and where its characteristics end.
    services: [(Uuid, u8); Self::MOST_SERVICES],
    parts: [Characteristic; Self::MOST_PARTS],
    count: usize,
}

impl Layout {
    pub const MOST_SERVICES: usize = 4;
    pub const MOST_PARTS: usize = 16;
    /// The most bytes in one value, which is Bluetooth's own limit.
    pub const LONGEST_VALUE: usize = 512;

    pub const EMPTY: Self = Self {
        services: [(Uuid::Short(0), 0); Self::MOST_SERVICES],
        parts: [Characteristic {
            uuid: Uuid::Short(0),
            properties: Properties::READ,
            security: Security::Encrypted,
            size: Size::Always(0),
            report: None,
        }; Self::MOST_PARTS],
        count: 0,
    };

    /// None when there are more than it has room for.
    pub fn new<'a>(services: impl IntoIterator<Item = (Uuid, &'a [Characteristic])>) -> Option<Self> {
        let mut layout = Self::EMPTY;
        let mut end = 0;
        for (uuid, parts) in services {
            let start = end;
            end += parts.len();
            layout.parts.get_mut(start..end)?.copy_from_slice(parts);
            *layout.services.get_mut(layout.count)? = (uuid, end as u8);
            layout.count += 1;
        }
        Some(layout)
    }

    pub fn part(&self, channel: u8) -> Option<&Characteristic> {
        let (_, end) = self.services.get(..self.count)?.last()?;
        self.parts.get(usize::from(channel)).filter(|_| channel < *end)
    }

    pub(crate) const fn count(&self) -> usize {
        self.count
    }

    /// The number of a service, and the channels in it.
    pub(crate) fn service(&self, service: u8) -> (Uuid, Range<u8>) {
        let end_of = |at: usize| self.services.get(at).map_or(0, |(_, end)| *end);
        let at = usize::from(service);
        let start = at.checked_sub(1).map_or(0, end_of);
        (self.services.get(at).map_or(Uuid::Short(0), |(uuid, _)| *uuid), start..end_of(at))
    }
}
