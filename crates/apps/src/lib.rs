// SPDX-License-Identifier: GPL-3.0-only

//! Every external app of ours, for whatever goes through all of them: the pictures, the lint for the chip, and the program
//! that packs them. A new app is a line here and a line in Cargo.toml, both in the order of the alphabet.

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

/// Makes everything about the apps from their one list. The first token is a dollar sign, which a macro cannot write into
/// another one by itself.
macro_rules! apps {
    ($dollar:tt $($name:ident::$app:ident),+ $(,)?) => {
        $(
            #[doc(hidden)]
            pub use $name;
        )+

        pub fn each(visit: &mut impl Visit) {
            let visit = &mut Drawn(visit);
            $(visit.visit::<$name::$app>();)+
        }

        /// Gives the list to another macro, for what a type alone cannot have, such as a static of its own: the crate and
        /// the type of each app.
        #[macro_export]
        macro_rules! every_app {
            ($dollar each:ident) => {
                $dollar each! { $($name, $crate::$name::$app;)+ }
            };
        }
    };
}

apps! {
    $
    oxiflipper_4inrow::FourInARow,
    oxiflipper_air_arkanoid::AirArkanoid,
    oxiflipper_air_labyrinth::AirLabyrinth,
    oxiflipper_arkanoid::App,
    oxiflipper_asteroids::Asteroids,
    oxiflipper_barcode::Barcode,
    oxiflipper_blackjack::Blackjack,
    oxiflipper_bomberduck::Bomberduck,
    oxiflipper_bpm_tapper::BpmTapper,
    oxiflipper_caesar_cipher::CaesarCipher,
    oxiflipper_calculator::Calculator,
    oxiflipper_can_tools::CanTools,
    oxiflipper_chess::Chess,
    oxiflipper_cntdown_tim::Countdown,
    oxiflipper_color_guess::ColorGuess,
    oxiflipper_combo_cracker::ComboCracker,
    oxiflipper_counter::Counter,
    oxiflipper_doom::Doom,
    oxiflipper_dtmf_dolphin::DtmfDolphin,
    oxiflipper_em4100_generator::Em4100Generator,
    oxiflipper_etch::App,
    oxiflipper_flappy_bird::App,
    oxiflipper_flip_crypt::FlipCrypt,
    oxiflipper_flipbip::FlipBip,
    oxiflipper_flipp_pomodoro::Pomodoro,
    oxiflipper_flizzer_tracker::FlizzerTracker,
    oxiflipper_fmatrix::App,
    oxiflipper_fmf_to_sub::FmfToSub,
    oxiflipper_fzspground::App,
    oxiflipper_game15::Game15,
    oxiflipper_game_2048::Game2048,
    oxiflipper_gameoflife::GameOfLife,
    oxiflipper_geometry_flip::GeometryFlip,
    oxiflipper_heap_defence::HeapDefence,
    oxiflipper_hex_editor::HexEditor,
    oxiflipper_hex_viewer::HexViewer,
    oxiflipper_ibutton_converter::IButtonConverter,
    oxiflipper_iconedit::IconEdit,
    oxiflipper_image_viewer::ImageViewer,
    oxiflipper_jetpack_joyride::JetpackJoyride,
    oxiflipper_key_copier::KeyCopier,
    oxiflipper_malveke_gb_photo::GbPhoto,
    oxiflipper_metronome::Metronome,
    oxiflipper_minesweeper_redux::MineSweeper,
    oxiflipper_morse_code::MorseCode,
    oxiflipper_multi_converter::MultiConverter,
    oxiflipper_multi_dice::MultiDice,
    oxiflipper_music_player::MusicPlayer,
    oxiflipper_nfc_maker::NfcMaker,
    oxiflipper_nightstand::Nightstand,
    oxiflipper_paint::App,
    oxiflipper_passgen::PasswordGenerator,
    oxiflipper_pinball0::Pinball0,
    oxiflipper_pong::Pong,
    oxiflipper_programmercalc::ProgrammerCalc,
    oxiflipper_qrcode::QrCode,
    oxiflipper_quadrastic::Quadrastic,
    oxiflipper_resistors::Resistors,
    oxiflipper_reversi::Reversi,
    oxiflipper_roots_of_life::RootsOfLife,
    oxiflipper_rubiks_cube_scrambler::Scrambler,
    oxiflipper_scorched_tanks::ScorchedTanks,
    oxiflipper_simon_says::SimonSays,
    oxiflipper_slotmachine::SlotMachine,
    oxiflipper_snake20::Snake20,
    oxiflipper_solitaire::Solitaire,
    oxiflipper_sub_analyzer::SubAnalyzer,
    oxiflipper_subghz_playlist_creator::PlaylistCreator,
    oxiflipper_t_rex_runner::App,
    oxiflipper_tama_p1::Tamagotchi,
    oxiflipper_tasks::Tasks,
    oxiflipper_tetris::Tetris,
    oxiflipper_text2sam::TextToSam,
    oxiflipper_text_viewer::TextViewer,
    oxiflipper_tictactoe::TicTacToe,
    oxiflipper_tone_gen::ToneGen,
    oxiflipper_totp::Authenticator,
    oxiflipper_tuning_fork::TuningFork,
    oxiflipper_umpire_indicator::UmpireIndicator,
    oxiflipper_video_player::VideoPlayer,
    oxiflipper_videopoker::VideoPoker,
    oxiflipper_voltcalc::VoltCalc,
    oxiflipper_wav_player::WavPlayer,
    oxiflipper_yapinvaders::App,
    oxiflipper_yatzee::Yatzee,
    oxiflipper_zombiez::Zombiez,
}
