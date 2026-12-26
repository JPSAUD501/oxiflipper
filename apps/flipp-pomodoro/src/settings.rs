// SPDX-License-Identifier: GPL-3.0-only

//! What the person chose, in the file of Momentum's app: a byte for the minutes of each kind of stage, and one for how
//! its end is told.

use oxiflipper_kit::{Files, Over, Trouble};

use crate::stage::Kind;

const FILE: &str = "pomodoro_timer.conf";
const FIRST: Settings = Settings { minutes: [25, 5, 30], call: Call::Once };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    /// In the order of [`Kind`].
    minutes: [u8; 3],
    pub call: Call,
}

/// How the person is told that a stage is over. The number in the file is the place in this list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Call {
    /// The next stage begins by itself.
    GoesOn,
    Once,
    FourTimes,
    Light,
    Vibration,
    SoftBeep,
    LoudBeep,
}

impl Call {
    pub const ALL: [Self; 7] =
        [Self::GoesOn, Self::Once, Self::FourTimes, Self::Light, Self::Vibration, Self::SoftBeep, Self::LoudBeep];
}

impl Settings {
    /// Whatever cannot be read is as if there were no file. A file of 3 bytes is from an older version of Momentum's
    /// app, and has no way to be told.
    pub fn read(files: &mut dyn Files) -> Self {
        let mut bytes = [0; 4];
        match files.read(FILE, 0, &mut bytes) {
            Ok(count @ 3..) => {
                let [focus, short, long, call] = bytes;
                // Momentum lets a stage of no minutes end as it begins.
                let mut minutes = [focus, short, long];
                for (minutes, first) in minutes.iter_mut().zip(FIRST.minutes) {
                    *minutes = if *minutes == 0 { first } else { *minutes };
                }
                let call = Call::ALL.get(usize::from(call)).filter(|_| count > 3);
                Self { minutes, call: *call.unwrap_or(&FIRST.call) }
            }
            _ => FIRST,
        }
    }

    pub fn save(&self, files: &mut dyn Files) -> Result<(), Trouble> {
        let [focus, short, long] = self.minutes;
        let bytes = [focus, short, long, self.call as u8];
        let mut left = &bytes[..];
        files.save(FILE, Over::Itself, &mut |piece| {
            let count = left.len().min(piece.len());
            let (now, then) = left.split_at(count);
            piece[..count].copy_from_slice(now);
            left = then;
            count
        })
    }

    pub const fn minutes(&self, kind: Kind) -> u8 {
        self.minutes[kind as usize]
    }

    /// One minute more or less, from 1 to 99. A file can have more, and that holds until it is changed.
    pub fn step(&mut self, kind: Kind, is_more: bool) {
        let minutes = &mut self.minutes[kind as usize];
        *minutes = if is_more { *minutes + u8::from(*minutes < 99) } else { (*minutes - 1).clamp(1, 99) };
    }

    pub fn step_call(&mut self, is_more: bool) {
        let count = Call::ALL.len();
        self.call = Call::ALL[(self.call as usize + if is_more { 1 } else { count - 1 }) % count];
    }
}
