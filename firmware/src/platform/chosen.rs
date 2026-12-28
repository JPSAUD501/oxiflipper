// SPDX-License-Identifier: GPL-3.0-only

//! What the person chose in the settings: brought back before the first picture, made so, and kept.

use oxiflipper_choices::Choices;
use oxiflipper_design::Turn;
use oxiflipper_ports as ports;
use oxiflipper_services::glow;
use oxiflipper_ui::{App, Language, Settings, Shell};

use super::{
    comfort::{Comfort, apply},
    region::Country,
};
use crate::{
    calendar,
    ports::store::{Store, table::SETTINGS},
};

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

/// Who keeps the settings of the shell, and does what they say.
#[derive(Clone, Copy)]
pub struct Keepers {
    pub store: &'static Store,
    pub choices: &'static Choices,
    pub country: &'static Country,
}

pub struct Chosen {
    keepers: Keepers,
    comfort: Comfort,
}

impl Chosen {
    /// Gives the shell what is kept. It is for the time before [`Shell::start_up`].
    pub fn bring_back<A: App>(shell: &mut Shell<A>, keepers: Keepers) -> Self {
        Choices::bring_back(shell, keepers.store);
        keepers.country.follow(shell);
        let comfort = comfort_of(&shell.settings);
        apply(&comfort);
        Self { keepers, comfort }
    }

    /// For each time that the shell did something, and before anything begins that sends.
    pub fn look<A: App>(&mut self, shell: &mut Shell<A>) {
        let Keepers { store, choices, country } = self.keepers;
        // The store says in the log why there is no room, and the choices try again what can work the next time.
        let _ = choices.turn(shell, store, None);
        country.follow(shell);
        let comfort = comfort_of(&shell.settings);
        if comfort != self.comfort {
            self.comfort = comfort;
            apply(&comfort);
        }
    }

    /// Waits until a card has something for the shell. On a locked device that is so until it is open.
    pub async fn news(&self) {
        self.keepers.choices.waits().await;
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
