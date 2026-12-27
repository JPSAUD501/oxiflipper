// SPDX-License-Identifier: GPL-3.0-only

//! Every external app of ours, for whatever goes through all of them: the pictures, the lint for the chip, and later
//! the program that packs them. A new app is a line here and a line in Cargo.toml, both in the order of the alphabet.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::Icon;
use oxiflipper_kit::App;

/// What is done with each app. An app is a type, so this is how its type gets there.
pub trait Visit {
    fn visit<A: App + 'static>(&mut self);
}

/// Lets only an app with a picture through, or nothing that goes through all of them compiles.
struct Drawn<'a, V>(&'a mut V);

impl<V: Visit> Visit for Drawn<'_, V> {
    fn visit<A: App + 'static>(&mut self) {
        const {
            let icon = A::ICON.expect("an app of ours has a picture: see docs/design/app-icons.md");
            assert!(icon.width() == Icon::SIZE && icon.height() == Icon::SIZE, "the picture of an app has 9 by 9 dots");
        }
        self.0.visit::<A>();
    }
}

pub fn each(visit: &mut impl Visit) {
    let visit = &mut Drawn(visit);
    visit.visit::<oxiflipper_4inrow::FourInARow>();
    visit.visit::<oxiflipper_air_arkanoid::AirArkanoid>();
    visit.visit::<oxiflipper_air_labyrinth::AirLabyrinth>();
    visit.visit::<oxiflipper_arkanoid::App>();
    visit.visit::<oxiflipper_asteroids::Asteroids>();
    visit.visit::<oxiflipper_barcode::Barcode>();
    visit.visit::<oxiflipper_blackjack::Blackjack>();
    visit.visit::<oxiflipper_bomberduck::Bomberduck>();
    visit.visit::<oxiflipper_bpm_tapper::BpmTapper>();
    visit.visit::<oxiflipper_caesar_cipher::CaesarCipher>();
    visit.visit::<oxiflipper_calculator::Calculator>();
    visit.visit::<oxiflipper_can_tools::CanTools>();
    visit.visit::<oxiflipper_chess::Chess>();
    visit.visit::<oxiflipper_cntdown_tim::Countdown>();
    visit.visit::<oxiflipper_color_guess::ColorGuess>();
    visit.visit::<oxiflipper_combo_cracker::ComboCracker>();
    visit.visit::<oxiflipper_counter::Counter>();
    visit.visit::<oxiflipper_doom::Doom>();
    visit.visit::<oxiflipper_dtmf_dolphin::DtmfDolphin>();
    visit.visit::<oxiflipper_em4100_generator::Em4100Generator>();
    visit.visit::<oxiflipper_etch::App>();
    visit.visit::<oxiflipper_flappy_bird::App>();
    visit.visit::<oxiflipper_flip_crypt::FlipCrypt>();
    visit.visit::<oxiflipper_flipbip::FlipBip>();
    visit.visit::<oxiflipper_flipp_pomodoro::Pomodoro>();
    visit.visit::<oxiflipper_flizzer_tracker::FlizzerTracker>();
    visit.visit::<oxiflipper_fmatrix::App>();
    visit.visit::<oxiflipper_fmf_to_sub::FmfToSub>();
    visit.visit::<oxiflipper_fzspground::App>();
    visit.visit::<oxiflipper_game15::Game15>();
    visit.visit::<oxiflipper_game_2048::Game2048>();
    visit.visit::<oxiflipper_gameoflife::GameOfLife>();
    visit.visit::<oxiflipper_geometry_flip::GeometryFlip>();
    visit.visit::<oxiflipper_heap_defence::HeapDefence>();
    visit.visit::<oxiflipper_hex_editor::HexEditor>();
    visit.visit::<oxiflipper_hex_viewer::HexViewer>();
    visit.visit::<oxiflipper_ibutton_converter::IButtonConverter>();
    visit.visit::<oxiflipper_iconedit::IconEdit>();
    visit.visit::<oxiflipper_image_viewer::ImageViewer>();
    visit.visit::<oxiflipper_jetpack_joyride::JetpackJoyride>();
    visit.visit::<oxiflipper_key_copier::KeyCopier>();
    visit.visit::<oxiflipper_malveke_gb_photo::GbPhoto>();
    visit.visit::<oxiflipper_metronome::Metronome>();
    visit.visit::<oxiflipper_minesweeper_redux::MineSweeper>();
    visit.visit::<oxiflipper_morse_code::MorseCode>();
    visit.visit::<oxiflipper_multi_converter::MultiConverter>();
    visit.visit::<oxiflipper_multi_dice::MultiDice>();
    visit.visit::<oxiflipper_music_player::MusicPlayer>();
    visit.visit::<oxiflipper_nfc_maker::NfcMaker>();
    visit.visit::<oxiflipper_nightstand::Nightstand>();
    visit.visit::<oxiflipper_paint::App>();
    visit.visit::<oxiflipper_passgen::PasswordGenerator>();
    visit.visit::<oxiflipper_pinball0::Pinball0>();
    visit.visit::<oxiflipper_pong::Pong>();
    visit.visit::<oxiflipper_programmercalc::ProgrammerCalc>();
    visit.visit::<oxiflipper_qrcode::QrCode>();
    visit.visit::<oxiflipper_quadrastic::Quadrastic>();
    visit.visit::<oxiflipper_resistors::Resistors>();
    visit.visit::<oxiflipper_reversi::Reversi>();
    visit.visit::<oxiflipper_roots_of_life::RootsOfLife>();
    visit.visit::<oxiflipper_rubiks_cube_scrambler::Scrambler>();
    visit.visit::<oxiflipper_scorched_tanks::ScorchedTanks>();
    visit.visit::<oxiflipper_simon_says::SimonSays>();
    visit.visit::<oxiflipper_slotmachine::SlotMachine>();
    visit.visit::<oxiflipper_snake20::Snake20>();
    visit.visit::<oxiflipper_solitaire::Solitaire>();
    visit.visit::<oxiflipper_sub_analyzer::SubAnalyzer>();
    visit.visit::<oxiflipper_subghz_playlist_creator::PlaylistCreator>();
    visit.visit::<oxiflipper_t_rex_runner::App>();
    visit.visit::<oxiflipper_tama_p1::Tamagotchi>();
    visit.visit::<oxiflipper_tasks::Tasks>();
    visit.visit::<oxiflipper_tetris::Tetris>();
    visit.visit::<oxiflipper_text2sam::TextToSam>();
    visit.visit::<oxiflipper_text_viewer::TextViewer>();
    visit.visit::<oxiflipper_tictactoe::TicTacToe>();
    visit.visit::<oxiflipper_tone_gen::ToneGen>();
    visit.visit::<oxiflipper_totp::Authenticator>();
    visit.visit::<oxiflipper_tuning_fork::TuningFork>();
    visit.visit::<oxiflipper_umpire_indicator::UmpireIndicator>();
    visit.visit::<oxiflipper_video_player::VideoPlayer>();
    visit.visit::<oxiflipper_videopoker::VideoPoker>();
    visit.visit::<oxiflipper_voltcalc::VoltCalc>();
    visit.visit::<oxiflipper_wav_player::WavPlayer>();
    visit.visit::<oxiflipper_yapinvaders::App>();
    visit.visit::<oxiflipper_yatzee::Yatzee>();
    visit.visit::<oxiflipper_zombiez::Zombiez>();
}
