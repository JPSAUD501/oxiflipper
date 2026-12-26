// SPDX-License-Identifier: GPL-3.0-only

//! What the Flipper says, with the robot voice of our Text to SAM.

use oxiflipper_kit::Language;
use oxiflipper_voice::{Speech, Tongue, Voice};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phrase {
    Greeting,
    /// Another player for one of the sides.
    Sides,
    NewGame,
    End,
}

pub fn speech(phrase: Phrase, language: Language) -> Option<Speech> {
    let (tongue, text) = match language {
        Language::English => (
            Tongue::English,
            match phrase {
                Phrase::Greeting => "Shall we play a game?",
                Phrase::Sides => "Which side do you want?",
                Phrase::NewGame => "How about a nice game of chess?",
                Phrase::End => "A strange game. The only winning move is not to play.",
            },
        ),
        Language::Portuguese => (
            Tongue::Portuguese,
            match phrase {
                Phrase::Greeting => "Vamos jogar uma partida?",
                Phrase::Sides => "De que lado você quer jogar?",
                Phrase::NewGame => "Que tal uma boa partida de xadrez?",
                Phrase::End => "Um jogo estranho. A única jogada que vence é não jogar.",
            },
        ),
    };
    Speech::new(text, tongue, Voice::default())
}
