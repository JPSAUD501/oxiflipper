// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_ports::mods::Listed;

/// The rows of a list around the selected one. The others stay with whoever has the mods, so a group of a thousand opens
/// as fast as one of ten.
#[derive(Default)]
pub(crate) struct Window {
    rows: [Option<Listed>; Self::ROOM],
    from: u16,
    /// Whether all that there is from there on was given.
    is_whole: bool,
    /// How many there are in all. None until somebody said so.
    pub count: Option<u16>,
}

impl Window {
    pub const ROOM: usize = 14;
    /// How far from the selected one a row can still be in sight, held upright.
    const NEAR: u16 = 5;

    pub fn get(&self, at: usize) -> Option<&Listed> {
        self.rows.get(at.checked_sub(self.from.into())?)?.as_ref()
    }

    /// Whether every row that can be in sight is here.
    pub fn covers(&self, selected: usize) -> bool {
        let Some(count) = self.count.filter(|_| self.is_whole) else { return false };
        let selected = Self::row(selected).min(count.saturating_sub(1));
        let last = selected.saturating_add(Self::NEAR).min(count.saturating_sub(1));
        selected.saturating_sub(Self::NEAR) >= self.from && last < self.from.saturating_add(Self::ROOM as u16)
    }

    /// Where to begin for this one to be in the middle.
    pub fn around(&self, selected: usize) -> u16 {
        Self::row(selected).saturating_sub(Self::ROOM as u16 / 2)
    }

    fn row(selected: usize) -> u16 {
        u16::try_from(selected).unwrap_or(u16::MAX)
    }

    /// The rows from here on are about to come. Those that are here already stay in sight until then.
    pub fn begins(&mut self, from: u16) {
        let by = usize::from(from.abs_diff(self.from));
        if by >= Self::ROOM {
            self.rows = Default::default();
        } else if from > self.from {
            self.rows.rotate_left(by);
            self.rows[Self::ROOM - by..].fill(None);
        } else {
            self.rows.rotate_right(by);
            self.rows[..by].fill(None);
        }
        (self.from, self.is_whole) = (from, false);
    }

    pub fn put(&mut self, at: u16, listed: Listed) {
        let place = at.checked_sub(self.from).and_then(|at| self.rows.get_mut(usize::from(at)));
        if let Some(place) = place {
            *place = Some(listed);
        }
    }

    pub fn ends(&mut self, count: u16) {
        (self.count, self.is_whole) = (Some(count), true);
    }

    /// Something changed, and the rows come again.
    pub fn again(&mut self) {
        self.is_whole = false;
    }
}
