// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_bluetooth::{Address, AddressKind, Beacon, LONGEST, Pace, Power};
use oxiflipper_ports::{Store, Unkept};

const VERSION: u8 = 1;
/// The version, the kind and the bytes of the address, the pace, and the power. The data comes after them.
const START: usize = 1 + 1 + 6 + 4 + 1;

/// The beacon that the person left on. It is kept as it goes out, on the device, so it comes back with nothing else there:
/// no card, and nobody who knows what it is.
#[derive(Clone, Debug)]
pub struct LeftOn {
    kept: Option<Beacon>,
    now: Option<Beacon>,
}

impl LeftOn {
    /// What it is kept under in the store.
    pub const NAME: &str = "bluetooth.beacon";
    /// The most bytes that are kept.
    pub const LONGEST: usize = START + LONGEST;

    /// After a start, with what was kept.
    pub fn read(store: &dyn Store) -> Self {
        let mut bytes = [0; Self::LONGEST];
        let mut length = 0;
        store.show(Self::NAME, &mut |piece| {
            let room = bytes.get_mut(length..).unwrap_or_default();
            length += room.iter_mut().zip(piece).map(|(to, from)| *to = *from).count();
        });
        let kept = bytes.get(..length).and_then(read);
        Self { kept, now: kept }
    }

    /// What goes out now, or should.
    pub const fn beacon(&self) -> Option<Beacon> {
        self.now
    }

    pub const fn set(&mut self, beacon: Option<Beacon>) {
        self.now = beacon;
    }

    /// Whether it comes back after a restart.
    pub const fn comes_back(&self) -> bool {
        self.kept.is_some()
    }

    /// Keeps it as it is now, or forgets it. `is_left_on` is the switch of the person, so what a program turned on is
    /// forgotten. While the device turns off, the switch is still on and nothing goes out any more: then what was kept
    /// stays.
    ///
    /// Nothing is written when nothing changed. After an error the next call tries again.
    pub fn keep(&mut self, store: &dyn Store, is_left_on: bool) -> Result<(), Unkept> {
        let next = if is_left_on { self.now.or(self.kept) } else { None };
        if next == self.kept {
            return Ok(());
        }
        let mut bytes = next.iter().flat_map(bytes);
        store.keep(Self::NAME, &mut |room| room.iter_mut().zip(&mut bytes).map(|(to, from)| *to = from).count())?;
        self.kept = next;
        Ok(())
    }
}

fn bytes(beacon: &Beacon) -> impl Iterator<Item = u8> {
    let start = [VERSION, beacon.kind as u8].into_iter().chain(beacon.address.0);
    let pace = [beacon.pace.least, beacon.pace.most].into_iter().flat_map(u16::to_le_bytes);
    start.chain(pace).chain([beacon.power.step()]).chain(beacon.data().iter().copied())
}

fn read(bytes: &[u8]) -> Option<Beacon> {
    let (&[version, kind, a, b, c, d, e, f, least, least_high, most, most_high, step], data) =
        bytes.split_first_chunk::<START>()?;
    if version != VERSION {
        return None;
    }
    let kind = [AddressKind::Public, AddressKind::RandomStatic].into_iter().find(|known| *known as u8 == kind)?;
    let pace = Pace { least: u16::from_le_bytes([least, least_high]), most: u16::from_le_bytes([most, most_high]) };
    Beacon::new(Address([a, b, c, d, e, f]), kind, pace, Power::of_step(step)?, data)
}
