// SPDX-License-Identifier: GPL-3.0-only

//! What the person chose in the settings: brought back before the first picture, made so, and kept.

use oxiflipper_design::{Text, Turn};
use oxiflipper_files::{Reader, Writer, header};
use oxiflipper_ports::{self as ports, Unkept};
use oxiflipper_services::glow;
use oxiflipper_ui::{App, Language, Settings, Shell};

use super::comfort::{Comfort, apply};
use crate::{
    calendar,
    ports::store::{Store, table::SETTINGS},
};

const KIND: &str = "Oxiflipper settings";

/// What a new device has, or what the person chose in another firmware as far as it is kept with the date. That counts
/// until there are settings of our own.
pub fn first(store: &Store) -> Settings {
    let new = Settings { sound: Some(true), ..Settings::default() };
    let mut has_own = false;
    ports::Store::show(store, SETTINGS.key.name(), &mut |_| has_own = true);
    if has_own {
        return new;
    }
    let system = calendar::system();
    let turn = if system.is_left_handed() { Turn::LeftHanded } else { Turn::Landscape };
    Settings { sound: Some(!system.is_silent()), ..Settings::new(Language::English, turn) }
}

pub struct Chosen {
    store: &'static Store,
    comfort: Comfort,
}

impl Chosen {
    /// Gives the shell what is kept. It is for the time before [`Shell::start_up`].
    pub fn bring_back<A: App>(shell: &mut Shell<A>, store: &'static Store) -> Self {
        let mut reader = Reader::<256>::new();
        ports::Store::show(store, SETTINGS.key.name(), &mut |mut text| {
            while let Some(part) = reader.next(&mut text) {
                part.field.iter().for_each(|field| shell.bring_back(field));
            }
        });
        if let Some(field) = reader.finish().and_then(|part| part.field) {
            shell.bring_back(&field);
        }
        let comfort = comfort_of(&shell.settings);
        apply(&comfort);
        Self { store, comfort }
    }

    /// For each time that the shell did something.
    pub fn look<A: App>(&mut self, shell: &mut Shell<A>) {
        let comfort = comfort_of(&shell.settings);
        if comfort != self.comfort {
            self.comfort = comfort;
            apply(&comfort);
        }
        if let Some(changed) = shell.has_settings_to_keep() {
            // When there is no room, the store says so in the log and the ones from before stay. The next change tries again.
            let _ = self.keep(shell);
            shell.settings_are_kept(changed);
        }
    }

    fn keep<A: App>(&self, shell: &Shell<A>) -> Result<(), Unkept> {
        let mut head = [0; 64];
        let length = Writer::new(header(KIND, 1)).fill(&mut head);
        let mut settings = (0..).map_while(|at| shell.setting_to_keep(at));
        let (mut line, mut left_of_head, mut given) = (Text::default(), &head[..length], 0);
        ports::Store::keep(self.store, SETTINGS.key.name(), &mut |room| {
            let mut length = left_of_head.len().min(room.len());
            room[..length].copy_from_slice(&left_of_head[..length]);
            left_of_head = &left_of_head[length..];
            while length < room.len() {
                let mut left = &line.as_str().as_bytes()[given..];
                if left.is_empty() {
                    let Some(next) = settings.next() else { break };
                    (line, given) = (next, 0);
                    left = line.as_str().as_bytes();
                }
                let count = left.len().min(room.len() - length);
                room[length..length + count].copy_from_slice(&left[..count]);
                (length, given) = (length + count, given + count);
            }
            length
        })
    }
}

/// What the drivers take, of the settings that the shell has.
fn comfort_of(settings: &Settings) -> Comfort {
    let likes = glow::Comfort {
        display: settings.display.light.get() as u8,
        volume: settings.speaker.volume.get() as u8,
        ..glow::Comfort::default()
    };
    Comfort { likes, is_silent: settings.sound == Some(false), ..Comfort::default() }
}
