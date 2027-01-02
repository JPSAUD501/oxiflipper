// SPDX-License-Identifier: GPL-3.0-only

//! What goes on beside the screen that is on: over other screens, behind the lock, or with no screen at all.

use oxiflipper_design::{Icon, Line, Mark};
use oxiflipper_ports::{
    Supply,
    disk::{State, User},
};
use oxiflipper_stays::Stays;

use crate::{gate::Like, memory::KeptPath, options::Number, words::Both};

/// All that can go on beside what the screen itself does. The list is closed, so the person can always see each of them:
/// it is what they look at, or it has a mark in the status line, and one that stays on after its screen has a row in the quick panel, too. There is
/// one of each kind at a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Beside {
    /// The 5 V on the header. The person turns them on and off, and a restart turns them off.
    FiveVolts,
    /// A file of the card that the computer at the cable has as a disk. It goes on until the person ends it on either side,
    /// and nothing lends it again after a restart.
    Disk,
    /// The signal by which others find this Flipper. It is a switch as well, and goes on after a restart.
    Beacon,
    /// A radio that listens while the area that wants it shows something else, such as its own options.
    Listening,
    /// The place from a GPS, for the area that puts it beside what it hears.
    Gps,
    /// What moves behind the lock, when the person chose that. It only goes on while the lock is what they see.
    Lock,
    /// An operation that a program asked for and that has no screen. Whatever is open stays open.
    Asked,
}

impl Beside {
    pub const ALL: [Self; 7] =
        [Self::FiveVolts, Self::Disk, Self::Beacon, Self::Listening, Self::Gps, Self::Lock, Self::Asked];

    /// Whether it is a switch of the device: it is on until somebody turns it off, whatever is open, also behind the panel
    /// and the lock.
    pub const fn lasts(self) -> bool {
        matches!(self, Self::FiveVolts | Self::Disk | Self::Beacon)
    }

    /// Whether it is on again when the device starts.
    pub const fn comes_back(self) -> bool {
        matches!(self, Self::Beacon)
    }

    pub(crate) const fn mark(self) -> Option<Mark> {
        match self {
            Self::FiveVolts => Some(Mark::FiveVolts),
            Self::Disk => Some(Mark::Disk),
            Self::Beacon => Some(Mark::Beacon),
            Self::Listening => Some(Mark::Listening),
            Self::Gps => Some(Mark::Gps),
            // It is a picture, and in sight.
            Self::Lock => None,
            // The edge of the display says that a program acts.
            Self::Asked => None,
        }
    }

    pub(crate) const fn icon(self) -> Icon {
        match self {
            Self::FiveVolts => Icon::Pins,
            Self::Beacon => Icon::Fob,
            Self::Disk => Icon::Disk,
            Self::Lock => Icon::Lock,
            Self::Listening | Self::Gps | Self::Asked => Icon::Radio,
        }
    }

    /// In the quick panel, where portrait leaves room for one short word beside the switch.
    pub(crate) const fn words(self) -> Both {
        match self {
            Self::FiveVolts => Both("5 V", "5 V"),
            Self::Disk => Both("PC disk", "Disco"),
            Self::Beacon => Both("Find", "Achar"),
            Self::Listening | Self::Gps | Self::Lock | Self::Asked => Both("", ""),
        }
    }
}

/// What one that [lasts](Beside::lasts) does. It goes on with no area open and while an app has all of the memory, so it is
/// kept as it is, with nothing of its area. The path is by far the largest thing in it, so who passes it on can have `P` in
/// its place, which says where the path is.
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the path in")]
#[derive(Clone, PartialEq, Debug, Stays)]
pub enum Lasting<P = Line> {
    FiveVolts,
    Beacon { every: Number<1, 10>, strength: Number<0, 6> },
    Disk { path: P, is_read_only: bool },
}

impl<P> Lasting<P> {
    /// The same with this in the place of the path.
    pub fn with_path<Q>(&self, path: impl FnOnce(&P) -> Q) -> Lasting<Q> {
        match self {
            Self::FiveVolts => Lasting::FiveVolts,
            Self::Beacon { every, strength } => Lasting::Beacon { every: *every, strength: *strength },
            Self::Disk { path: of, is_read_only } => Lasting::Disk { path: path(of), is_read_only: *is_read_only },
        }
    }
}

impl<P: KeptPath> Lasting<P> {
    /// The same with the path itself. None when that is gone.
    pub(crate) fn read(&self) -> Option<Lasting> {
        Some(match self {
            Self::FiveVolts => Lasting::FiveVolts,
            Self::Beacon { every, strength } => Lasting::Beacon { every: *every, strength: *strength },
            Self::Disk { path, is_read_only } => Lasting::Disk { path: path.read()?, is_read_only: *is_read_only },
        })
    }
}

impl Lasting {
    pub(crate) fn like(&self, now: &Self) -> Like {
        match (self, now) {
            (before, now) if before == now => Like::Same,
            (Self::Beacon { .. }, Self::Beacon { .. }) => Like::Becomes,
            _ => Like::Other,
        }
    }
}

/// What one of them finds out. The name is the largest thing in it, so who passes it on can have `U` in its place.
#[derive(Clone, PartialEq, Debug, Stays)]
pub enum Lasted<U = User> {
    Supply(Supply),
    Disk(State),
    /// Who has the cable.
    Cable(U),
}

impl<U> Lasted<U> {
    /// The same with this in the place of the name.
    pub fn with_user<V>(&self, user: impl FnOnce(&U) -> V) -> Lasted<V> {
        match self {
            Self::Supply(supply) => Lasted::Supply(*supply),
            Self::Disk(state) => Lasted::Disk(*state),
            Self::Cable(of) => Lasted::Cable(user(of)),
        }
    }
}

/// Which of them go on now.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Goes {
    on: [bool; Beside::ALL.len()],
    /// Something does it at this moment.
    at_work: [bool; Beside::ALL.len()],
}

impl Goes {
    pub(crate) fn of(is_on: impl Fn(Beside) -> bool, is_at_work: impl Fn(Beside) -> bool) -> Self {
        Self { on: Beside::ALL.map(is_on), at_work: Beside::ALL.map(is_at_work) }
    }

    pub const fn is_on(self, beside: Beside) -> bool {
        self.on[beside as usize]
    }

    pub const fn is_at_work(self, beside: Beside) -> bool {
        self.at_work[beside as usize]
    }
}

/// The marks of a status line, those that matter most first.
#[derive(Clone, Copy)]
pub struct Marks {
    marks: [Mark; Mark::ALL.len()],
    count: usize,
}

impl Default for Marks {
    fn default() -> Self {
        Self { marks: Mark::ALL, count: 0 }
    }
}

impl Marks {
    pub(crate) fn add(mut self, mark: Option<Mark>) -> Self {
        // Each is there once at most.
        if let Some((mark, place)) = mark.zip(self.marks.get_mut(self.count)) {
            *place = mark;
            self.count += 1;
        }
        self
    }

    pub(crate) fn goes(self, goes: Goes) -> Self {
        let on = Beside::ALL.into_iter().filter(|beside| goes.is_on(*beside));
        on.fold(self, |marks, beside| marks.add(beside.mark()))
    }

    pub fn all(&self) -> &[Mark] {
        &self.marks[..self.count]
    }
}
