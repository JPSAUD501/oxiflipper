// SPDX-License-Identifier: GPL-3.0-only

//! The dolphin: what the person did, what that is worth, and how it feels about it. The numbers are those of the other
//! firmware (Read, `applications/services/dolphin/helpers`), so a dolphin that comes from there goes on as it was.

use oxiflipper_stays::Stays;

/// What was done, said by the area that did it, and only once it was done.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deed {
    /// Somebody had a look: a list of cards, a radio that listens.
    Looked(Group),
    Read(Group),
    Saved(Group),
    /// Sent, or used in the place of the real one.
    Used(Group),
    /// Made by hand, from its number.
    Typed(Group),
    /// A tag that was made by hand is used.
    UsedTyped,
    /// A signal as it is, with no protocol that knows it.
    Recorded,
    FoundFrequency,
    HeardReader,
    AddedKey,
    WroteCard,
    RanScript,
    LoggedIn,
    /// The cable, joined to the pins.
    Bridged,
    OpenedMod,
}

/// Each has its own limit for a day, so that no single thing makes a level alone.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Group {
    Radio,
    Rfid,
    Nfc,
    Infrared,
    ContactKey,
    Script,
    Other,
}

impl Group {
    pub const ALL: [Self; 7] =
        [Self::Radio, Self::Rfid, Self::Nfc, Self::Infrared, Self::ContactKey, Self::Script, Self::Other];
}

impl Deed {
    const fn group(self) -> Group {
        match self {
            Self::Looked(group) | Self::Read(group) | Self::Saved(group) | Self::Used(group) | Self::Typed(group) => {
                group
            }
            Self::Recorded | Self::FoundFrequency => Group::Radio,
            Self::UsedTyped | Self::HeardReader | Self::AddedKey | Self::WroteCard => Group::Nfc,
            Self::RanScript => Group::Script,
            Self::LoggedIn | Self::Bridged | Self::OpenedMod => Group::Other,
        }
    }

    const fn worth(self) -> u8 {
        match self {
            Self::Looked(_) | Self::Read(Group::Radio) | Self::Used(Group::Infrared) | Self::Typed(Group::Nfc) => 1,
            Self::Recorded | Self::FoundFrequency | Self::UsedTyped | Self::HeardReader | Self::Bridged => 1,
            Self::Used(_) | Self::Typed(_) | Self::AddedKey | Self::OpenedMod => 2,
            Self::Read(_) | Self::Saved(_) | Self::WroteCard | Self::RanScript | Self::LoggedIn => 3,
        }
    }
}

/// The points at which each level ends. At exactly that many the next one waits for the person.
const ENDS: [u32; 29] = [
    100, 200, 300, 450, 600, 750, 950, 1150, 1350, 1600, 1850, 2100, 2400, 2700, 3000, 3350, 3700, 4050, 4450, 4850,
    5250, 5700, 6150, 6600, 7100, 7600, 8100, 8650, 9999,
];
/// What one group is worth in a day, at most.
const MOST_OF_GROUP: u8 = 69;
/// So many points of a day make it one step calmer, and all of them together no more than [`MOST_OF_DAY`] do.
const CALMS: u8 = 15;
const MOST_OF_DAY: u8 = 46;
/// The day begins at five in the morning, in seconds.
const DAWN: u64 = 5 * 3600;
const DAY: u64 = 24 * 3600;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mood {
    Happy,
    Calm,
    Angry,
}

/// Its state, as the file has it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Dolphin {
    points: u32,
    anger: u8,
    /// Of today, by group.
    today: [u8; Group::ALL.len()],
    /// Of today, for its mood.
    calmed: u8,
    flags: u32,
    /// Points that came while a level waits for the person. The file has them where the other firmware has nothing.
    waiting: u32,
    /// When something was last done, in seconds since 1970. 0 when nobody knew the time.
    last: u64,
    /// The file does not have it yet.
    is_new: bool,
}

impl Dolphin {
    pub const ANGRIEST: u8 = 14;
    pub const LEVELS: u8 = ENDS.len() as u8 + 1;
    /// One more than the end of the last level but one: that is how somebody gets to the last.
    pub const MOST: u32 = ENDS[ENDS.len() - 1] + 1;
    /// The size of the state in its file, without the header.
    pub const SIZE: usize = 32;

    pub const fn points(&self) -> u32 {
        self.points
    }

    pub const fn anger(&self) -> u8 {
        self.anger
    }

    pub const fn mood(&self) -> Mood {
        match self.anger {
            0..=4 => Mood::Happy,
            5..=9 => Mood::Calm,
            _ => Mood::Angry,
        }
    }

    /// The points of today, in the order of [`Group::ALL`].
    pub const fn today(&self) -> &[u8; Group::ALL.len()] {
        &self.today
    }

    /// From 1 to 30.
    pub fn level(&self) -> u8 {
        ENDS.iter().take_while(|end| self.points > **end).count() as u8 + 1
    }

    /// The points of this level, and how many it has. There are none at the last one.
    pub fn progress(&self) -> Option<(u32, u32)> {
        let at = usize::from(self.level()) - 1;
        let begins = at.checked_sub(1).map_or(0, |before| ENDS[before]);
        ENDS.get(at).map(|end| (self.points - begins, end - begins))
    }

    /// A level is full, and the next one waits for the person.
    pub fn is_ready(&self) -> bool {
        ENDS.contains(&self.points)
    }

    /// The person saw it. It says whether there was one.
    pub fn go_up(&mut self) -> bool {
        let is_ready = self.is_ready();
        if is_ready {
            // It may be full again at once.
            self.points += 1;
            let points = self.points + core::mem::take(&mut self.waiting);
            self.rise_to(points);
            self.is_new = true;
        }
        is_ready
    }

    /// Something was done at this time, in seconds since 1970.
    pub fn did(&mut self, deed: Deed, now: u64) {
        self.begin_day(now);
        let place = &mut self.today[deed.group() as usize];
        let worth = deed.worth().min(MOST_OF_GROUP.saturating_sub(*place));
        *place += worth;
        let before = self.calmed;
        self.calmed = (before + worth).min(MOST_OF_DAY);
        self.anger = self.anger.saturating_sub(self.calmed / CALMS - before / CALMS);
        // It stops at the end of a level, so that the person sees each one.
        self.rise_to(self.points + u32::from(worth));
        (self.last, self.is_new) = (now, true);
    }

    /// Not past the end of this level: the rest waits there.
    fn rise_to(&mut self, points: u32) {
        let end = ENDS.into_iter().find(|end| self.points <= *end).unwrap_or(Self::MOST);
        self.waiting = self.waiting.saturating_add(points.saturating_sub(end));
        self.points = points.min(end);
    }

    fn begin_day(&mut self, now: u64) {
        let day = |time: u64| time.saturating_sub(DAWN) / DAY;
        if day(now) != day(self.last) {
            (self.today, self.calmed) = ([0; _], 0);
        }
    }

    /// When nothing was done for as long as the person set, in seconds, it is one step angrier. Whoever has the clock says
    /// the time now and then.
    pub fn passes(&mut self, angrier_after: Option<u32>, now: u64) {
        let Some(after) = angrier_after.map(u64::from).filter(|_| now > 0) else { return };
        if self.last == 0 {
            self.last = now;
        } else if now.saturating_sub(self.last) >= after && self.anger < Self::ANGRIEST {
            (self.anger, self.last, self.is_new) = (self.anger + 1, now, true);
        }
    }

    /// To the first points of a level, so that no new one waits.
    pub fn set_level(&mut self, level: u8) {
        let before = usize::from(level.clamp(1, Self::LEVELS)).checked_sub(2);
        self.set_points(before.map_or(0, |at| ENDS[at] + 1));
    }

    pub fn set_points(&mut self, points: u32) {
        (self.points, self.waiting, self.is_new) = (points.min(Self::MOST), 0, true);
    }

    pub fn set_anger(&mut self, anger: u8) {
        (self.anger, self.is_new) = (anger.min(Self::ANGRIEST), true);
    }

    /// Whether it is to be written, once.
    pub fn take_new(&mut self) -> bool {
        core::mem::take(&mut self.is_new)
    }

    /// What is after the header of `.dolphin.state`, as the compiler of the other firmware lays it out.
    pub fn read(bytes: &[u8; Self::SIZE]) -> Self {
        let four = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        let mut today = [0; _];
        today.copy_from_slice(&bytes[..Group::ALL.len()]);
        let points = four(12).min(Self::MOST);
        let is_ours = ENDS.contains(&points) && four(20) >> 16 == !points & 0xffff;
        Self {
            points,
            anger: four(16).min(u32::from(Self::ANGRIEST)) as u8,
            today,
            calmed: bytes[7].min(MOST_OF_DAY),
            flags: four(8),
            waiting: if is_ours { four(20) & 0xffff } else { 0 },
            last: u64::from(four(24)) | u64::from(four(28)) << 32,
            is_new: false,
        }
    }

    pub fn write(&self) -> [u8; Self::SIZE] {
        let mut bytes = [0; Self::SIZE];
        bytes[..Group::ALL.len()].copy_from_slice(&self.today);
        bytes[7] = self.calmed;
        bytes[8..12].copy_from_slice(&self.flags.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.points.to_le_bytes());
        bytes[16..20].copy_from_slice(&u32::from(self.anger).to_le_bytes());
        // Four bytes that only fill the state up there (Assumed: what the other firmware writes to them is by chance). With
        // the points beside them they say of which level they are, so none of another one count.
        if self.waiting > 0 {
            let ours = self.waiting.min(0xffff) | (!self.points & 0xffff) << 16;
            bytes[20..24].copy_from_slice(&ours.to_le_bytes());
        }
        bytes[24..].copy_from_slice(&self.last.to_le_bytes());
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MORNING: u64 = 20_000 * DAY + DAWN;

    #[test]
    fn a_full_level_waits_for_the_person_and_a_group_has_a_limit_for_each_day() {
        let mut dolphin = Dolphin::default();
        for _ in 0..100 {
            dolphin.did(Deed::Saved(Group::Nfc), MORNING);
        }
        assert_eq!(dolphin.points(), u32::from(MOST_OF_GROUP));
        for _ in 0..100 {
            dolphin.did(Deed::Saved(Group::Rfid), MORNING + DAY - 1);
        }
        assert_eq!((dolphin.points(), dolphin.level(), dolphin.is_ready()), (100, 1, true));
        // The device was off in the meantime.
        dolphin = Dolphin::read(&dolphin.write());
        assert!(dolphin.go_up());
        assert_eq!((dolphin.level(), dolphin.progress()), (2, Some((39, 100))));
        dolphin.did(Deed::Saved(Group::Nfc), MORNING + DAY);
        assert_eq!(dolphin.points(), 142);
    }

    #[test]
    fn it_gets_angry_alone_and_calmer_with_what_is_done() {
        let mut dolphin = Dolphin::default();
        dolphin.passes(Some(3600), MORNING);
        for hour in 1..=6 {
            dolphin.passes(Some(3600), MORNING + hour * 3600);
        }
        assert_eq!((dolphin.anger(), dolphin.mood()), (6, Mood::Calm));
        for _ in 0..5 {
            dolphin.did(Deed::RanScript, MORNING + 7 * 3600);
        }
        assert_eq!(dolphin.anger(), 5);
        assert_eq!(Dolphin::read(&dolphin.write()), Dolphin { is_new: false, ..dolphin });
    }
}
