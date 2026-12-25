// SPDX-License-Identifier: GPL-3.0-only

//! What goes on beside the screen that is on: over other screens, behind the lock, or with no screen at all.

use oxiflipper_design::Mark;

use crate::words::Both;

/// All that can go on beside what the screen itself does. The list is closed, so the person can always see each of them:
/// it has a mark in the status line, and one that stays on after its screen has a row in the quick panel, too. There is
/// one of each kind at a time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Beside {
    /// The 5 V on the header. The person turns them on and off, and a restart turns them off.
    FiveVolts,
    /// The signal by which others find this Flipper. It is a switch as well, and goes on after a restart.
    Beacon,
    /// A radio that listens while the area that wants it shows something else, such as its own options.
    Listening,
    /// The place from a GPS, for the area that puts it beside what it hears.
    Gps,
    /// An operation that a program asked for and that has no screen. Whatever is open stays open.
    Asked,
}

impl Beside {
    pub const ALL: [Self; 5] = [Self::FiveVolts, Self::Beacon, Self::Listening, Self::Gps, Self::Asked];

    /// Whether it is a switch of the device: it is on until somebody turns it off, whatever is open, also behind the panel
    /// and the lock.
    pub const fn lasts(self) -> bool {
        matches!(self, Self::FiveVolts | Self::Beacon)
    }

    /// Whether it is on again when the device starts.
    pub const fn comes_back(self) -> bool {
        matches!(self, Self::Beacon)
    }

    pub(crate) const fn mark(self) -> Option<Mark> {
        match self {
            Self::FiveVolts => Some(Mark::FiveVolts),
            Self::Beacon => Some(Mark::Beacon),
            Self::Listening => Some(Mark::Listening),
            Self::Gps => Some(Mark::Gps),
            // The edge of the display says that a program acts.
            Self::Asked => None,
        }
    }

    /// In the quick panel, where portrait leaves room for one short word beside the switch.
    pub(crate) const fn words(self) -> Both {
        match self {
            Self::FiveVolts => Both("5 V", "5 V"),
            Self::Beacon => Both("Find me", "Achar"),
            Self::Listening | Self::Gps | Self::Asked => Both("", ""),
        }
    }
}

/// Which of them go on now.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Goes([bool; Beside::ALL.len()]);

impl Goes {
    pub(crate) const NONE: Self = Self([false; _]);

    pub(crate) fn of(is_on: impl Fn(Beside) -> bool) -> Self {
        Self(Beside::ALL.map(is_on))
    }

    pub const fn is_on(self, beside: Beside) -> bool {
        self.0[beside as usize]
    }
}

/// The marks of a status line, the ones that matter most first.
#[derive(Clone, Copy, Default)]
pub(crate) struct Marks {
    all: [Option<Mark>; MOST],
}

/// Each of those that go on, one for the card and one for the sound.
const MOST: usize = 6;

impl Marks {
    pub fn add(mut self, mark: Option<Mark>) -> Self {
        if let Some(free) = self.all.iter_mut().find(|place| place.is_none()) {
            *free = mark;
        }
        self
    }

    pub fn of(goes: Goes) -> Self {
        let on = Beside::ALL.into_iter().filter(|beside| goes.is_on(*beside));
        on.fold(Self::default(), |marks, beside| marks.add(beside.mark()))
    }

    pub fn is_empty(&self) -> bool {
        self.all[0].is_none()
    }

    /// For as long as they are on the display.
    pub fn lend<T>(&self, to: impl FnOnce(&[Mark]) -> T) -> T {
        let mut marks = [Mark::Silent; MOST];
        let count = self.all.iter().flatten().zip(&mut marks).map(|(mark, place)| *place = *mark).count();
        to(&marks[..count])
    }
}
