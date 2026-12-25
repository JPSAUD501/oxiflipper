// SPDX-License-Identifier: GPL-3.0-only

//! What the Flipper says. In Momentum it is a voice, which is the app text2sam. Until that is one of ours, each sentence
//! is a few notes, and [`say`] is all that changes.

use oxiflipper_kit::{Note, Pitch, Sound};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phrase {
    /// "Shall we play a game?"
    Greeting,
    /// "Which side do you want?"
    Sides,
    /// "How about a nice game of chess?"
    NewGame,
    /// "A strange game. The only winning move is not to play."
    End,
}

pub fn say(phrase: Phrase, sound: &mut dyn Sound) {
    // A note for each beat of the sentence. A question goes up at its end.
    let notes: &[Note] = match phrase {
        Phrase::Greeting => &[note(60, 160), note(64, 160), note(67, 160), note(64, 160), note(72, 320)],
        Phrase::Sides => &[note(64, 120), note(67, 240)],
        Phrase::NewGame => &[note(60, 120), note(67, 120), note(64, 120), note(72, 240)],
        Phrase::End => &[note(67, 200), note(64, 200), note(60, 400), Note::rest(200), note(62, 200), note(55, 500)],
    };
    sound.play(notes);
}

const fn note(key: u8, milliseconds: u16) -> Note {
    Note::new(Pitch::key(key), milliseconds).at(50)
}
