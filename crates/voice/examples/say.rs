// SPDX-License-Identifier: GPL-3.0-only

//! Reads a text into a sound file, to listen to: `cargo run -p oxiflipper-voice --example say -- en "Hello" hello.wav`.

use std::process::ExitCode;

use oxiflipper_voice::{RATE, Speech, Tongue, Voice};

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let [tongue, text, file] = arguments.as_slice() else {
        eprintln!("say en|pt TEXT FILE.wav");
        return ExitCode::FAILURE;
    };
    let tongue = if tongue == "pt" { Tongue::Portuguese } else { Tongue::English };
    let Some(mut speech) = Speech::new(text, tongue, Voice::default()) else {
        eprintln!("There is nothing to say, or too much.");
        return ExitCode::FAILURE;
    };
    let mut samples = Vec::new();
    let mut piece = [0; 512];
    loop {
        let written = speech.fill(&mut piece);
        samples.extend(piece[..written].iter().flat_map(|sample| sample.to_le_bytes()));
        if written < piece.len() {
            break;
        }
    }
    let length = u32::try_from(samples.len()).unwrap_or(u32::MAX);
    let mut wav = Vec::from(*b"RIFF");
    wav.extend((length + 36).to_le_bytes());
    wav.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(b"\x02\0\x10\0data");
    wav.extend(length.to_le_bytes());
    wav.extend(samples);
    match std::fs::write(file, wav) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
