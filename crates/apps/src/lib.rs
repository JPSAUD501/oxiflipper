// SPDX-License-Identifier: GPL-3.0-only

//! Every external app of ours, for whatever goes through all of them: the pictures, the lint for the chip, and later
//! the program that packs them. A new app is a line here and a line in Cargo.toml, both in the order of the alphabet.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_kit::App;

/// What is done with each app. An app is a type, so this is how its type gets there.
pub trait Visit {
    fn visit<A: App>(&mut self);
}

pub fn each(visit: &mut impl Visit) {
    visit.visit::<oxiflipper_arkanoid::App>();
    visit.visit::<oxiflipper_barcode::Barcode>();
    visit.visit::<oxiflipper_counter::Counter>();
    visit.visit::<oxiflipper_flappy_bird::App>();
    visit.visit::<oxiflipper_geometry_flip::GeometryFlip>();
    visit.visit::<oxiflipper_jetpack_joyride::JetpackJoyride>();
    visit.visit::<oxiflipper_qrcode::QrCode>();
    visit.visit::<oxiflipper_scorched_tanks::ScorchedTanks>();
    visit.visit::<oxiflipper_t_rex_runner::App>();
    visit.visit::<oxiflipper_tetris::Tetris>();
    visit.visit::<oxiflipper_yapinvaders::App>();
    visit.visit::<oxiflipper_dtmf_dolphin::DtmfDolphin>();
    visit.visit::<oxiflipper_metronome::Metronome>();
    visit.visit::<oxiflipper_morse_code::MorseCode>();
    visit.visit::<oxiflipper_music_player::MusicPlayer>();
    visit.visit::<oxiflipper_tone_gen::ToneGen>();
    visit.visit::<oxiflipper_tuning_fork::TuningFork>();
}
