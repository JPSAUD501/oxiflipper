// SPDX-License-Identifier: GPL-3.0-only

//! The game that goes on, in the two files of Momentum's app, and the settings, in one of ours.

use oxiflipper_design::Line as Text;
use oxiflipper_files::{Data, Header, Kind, Line, header};
use oxiflipper_kit::{Files, NotSaved, Over, Seen, Trouble, read_lines, save_lines};

use crate::{board::Board, mind::Level};

const GAME: &str = "board_fen.txt";
/// The same text once more. Momentum writes it and never reads it.
const COPY: &str = "board_fen.bak";

const SETTINGS: &str = "settings.txt";
const KINDS: &[Kind<()>] = &[Kind { name: "Oxiflipper Chess Settings", versions: 1..=1, kind: () }];
const WHITE: &str = "White";
const BLACK: &str = "Black";
const SOUND: &str = "Sound";
const VIBRATION: &str = "Vibration";

/// Who moves the pieces of one color.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Player {
    Person,
    Flipper(Level),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Settings {
    pub white: Player,
    pub black: Player,
    pub has_sound: bool,
    pub has_vibration: bool,
}

impl Player {
    pub const ALL: [Self; 4] =
        [Self::Person, Self::Flipper(Level::One), Self::Flipper(Level::Two), Self::Flipper(Level::Three)];

    const fn name(self) -> &'static str {
        match self {
            Self::Person => "Person",
            Self::Flipper(Level::One) => "Level 1",
            Self::Flipper(Level::Two) => "Level 2",
            Self::Flipper(Level::Three) => "Level 3",
        }
    }
}

impl Settings {
    /// As in Momentum.
    pub const DEFAULT: Self =
        Self { white: Player::Person, black: Player::Flipper(Level::One), has_sound: true, has_vibration: true };
}

/// The game on the card. The copy is there for when the file itself makes no sense.
pub fn open(files: &mut dyn Files) -> (Option<Board>, Seen) {
    Seen::open(GAME, files, |files| {
        for name in [GAME, COPY] {
            let mut bytes = [0; 128];
            let count = match files.read(name, 0, &mut bytes) {
                Err(Trouble::Gone) => 0,
                count => count?,
            };
            let text = bytes.get(..count).and_then(|bytes| core::str::from_utf8(bytes).ok());
            if let Some(board) = text.and_then(Board::from_fen) {
                return Ok(Some(board));
            }
        }
        Ok(None)
    })
}

pub fn write(files: &mut dyn Files, seen: &mut Seen, board: &Board) -> Result<(), NotSaved> {
    let mut text = Text::default();
    board.to_fen(|letter| _ = text.push(letter));
    // Momentum leaves out the last letter of the file, so there has to be this one.
    text.push('\n');
    let mut rest = text.as_str().as_bytes();
    seen.save_bytes(files, rest)?;
    Ok(files.save(COPY, Over::Itself, &mut |piece| {
        let (now, later) = rest.split_at(piece.len().min(rest.len()));
        piece[..now.len()].copy_from_slice(now);
        rest = later;
        now.len()
    })?)
}

/// What the file does not say is as in Momentum.
pub fn read_settings(files: &mut dyn Files) -> Settings {
    let mut start = Header::new(KINDS);
    let (mut white, mut black, mut sound, mut vibration) = (None, None, None, None);
    let result = read_lines::<64>(files, SETTINGS, |part| {
        start.read(&part)?;
        let Some(field) = part.field else { return Ok(()) };
        let text = field.value.beginning().trim();
        let player = Player::ALL.into_iter().find(|player| player.name() == text);
        // Of two lines for the same, the first one counts.
        match field.key {
            WHITE => white = white.or(player),
            BLACK => black = black.or(player),
            SOUND => sound = sound.or(Some(text != "false")),
            VIBRATION => vibration = vibration.or(Some(text != "false")),
            _ => {}
        }
        Ok(())
    });
    let usual = Settings::DEFAULT;
    if result.is_err() || start.missing().is_some() {
        return usual;
    }
    Settings {
        white: white.unwrap_or(usual.white),
        black: black.unwrap_or(usual.black),
        has_sound: sound.unwrap_or(usual.has_sound),
        has_vibration: vibration.unwrap_or(usual.has_vibration),
    }
}

pub fn write_settings(files: &mut dyn Files, settings: &Settings) -> Result<(), Trouble> {
    let lines = [
        Line::Field(WHITE, Data::Text(settings.white.name())),
        Line::Field(BLACK, Data::Text(settings.black.name())),
        Line::Field(SOUND, Data::Switch(settings.has_sound)),
        Line::Field(VIBRATION, Data::Switch(settings.has_vibration)),
    ];
    save_lines(files, SETTINGS, Over::Itself, header(KINDS[0].name, 1).into_iter().chain(lines))
}
