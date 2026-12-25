// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_infrared::{Decoder, Editor, Playback, Raw, Signal, SignalReader, name};
use oxiflipper_signal::{Decoder as _, Encoder as _};

pub fn call() {
    keep![Decoder::default, Decoder::feed, Decoder::silence, Decoder::reset];
    keep![
        Signal::play,
        Signal::carrier,
        Signal::least_sends,
        Signal::lines,
        Raw::new,
        Raw::carrier,
        Raw::lengths,
        Playback::next,
        Playback::again
    ];
    keep![SignalReader::new, SignalReader::read, SignalReader::finish, Editor::new, Editor::scan, pieces, name];
}

fn pieces(editor: &Editor<'_>) {
    if let Some(pieces) = editor.pieces() {
        crate::iterator(pieces);
    }
}
