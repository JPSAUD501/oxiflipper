// SPDX-License-Identifier: GPL-3.0-only

//! Plays the notes that an instrument is tuned with, one string at a time.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;
mod tunings;

use oxiflipper_design::{Action, Content, Detail, Key, Line, List, Row, Touch, View, step};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Note, Origin, Scene, Step, With};
use oxiflipper_tones::name_of_key;

use tunings::{INSTRUMENTS, Instrument, Notes, Tuning};

struct Words {
    title: &'static str,
    open: &'static str,
    play: &'static str,
    stop: &'static str,
    volume: &'static str,
    change: &'static str,
    string: &'static str,
    strings: &'static str,
    /// Between a number and its half.
    point: char,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "Tuning Fork",
        open: "Open",
        play: "Play",
        stop: "Stop",
        volume: "Volume",
        change: "Change",
        string: "String",
        strings: "strings",
        point: '.',
    },
    portuguese: Words {
        title: "Diapasão",
        open: "Abrir",
        play: "Tocar",
        stop: "Parar",
        volume: "Volume",
        change: "Mudar",
        string: "Corda",
        strings: "cordas",
        point: ',',
    },
};

const VOLUME_STEP: u8 = 10;

pub struct TuningFork {
    screen: Screen,
    instrument: usize,
    tuning: usize,
    volume: u8,
    /// Which note is heard. It goes with the selected row, and stays while that one is the volume.
    playing: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Instruments,
    Tunings,
    /// The last row is the volume.
    Notes {
        selected: usize,
    },
}

impl TuningFork {
    fn instrument(&self) -> &'static Instrument {
        &INSTRUMENTS[self.instrument]
    }

    fn tuning(&self) -> &'static Tuning {
        &self.instrument().tunings[self.tuning]
    }

    fn play(&mut self, note: usize, with: &mut With<'_>) {
        self.playing = self.tuning().notes.pitch(note).map(|pitch| {
            with.sound.play(&[Note::held(pitch).at(self.volume)]);
            note
        });
    }

    fn stop(&mut self, with: &mut With<'_>) {
        self.playing = None;
        with.sound.stop();
    }

    fn set_volume(&mut self, volume: u8, with: &mut With<'_>) {
        self.volume = volume;
        if let Some(note) = self.playing {
            self.play(note, with);
        }
    }

    fn show_notes(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let (words, instrument, tuning) = (WORDS.of(language), self.instrument(), self.tuning());
        let volume = Line::from_format(format_args!("{}%", self.volume));
        let count = tuning.notes.count();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if at == count {
                let choice = Detail::Choice(volume.as_str().into());
                return show(Row::new(words.volume, Action::press(words.change)).detail(choice));
            }
            let action = Action::press(if self.playing == Some(at) { words.stop } else { words.play });
            match &tuning.notes {
                Notes::Strings(keys) => {
                    let name = Line::from_format(format_args!("{} {}", words.string, at + 1));
                    let key = name_of_key(keys[at]);
                    show(Row::new(name.as_str(), action).detail(Detail::Text(key.as_str().into())));
                }
                Notes::Tones(tones) => {
                    let (hertz, part) = (tones[at].pitch.0 / 100, tones[at].pitch.0 % 100 / 10);
                    let pitch = if part == 0 {
                        Line::from_format(format_args!("{hertz} Hz"))
                    } else {
                        Line::from_format(format_args!("{hertz}{}{part} Hz", words.point))
                    };
                    show(Row::new(*tones[at].name.of(language), action).detail(Detail::Text(pitch.as_str().into())));
                }
            }
        };
        let title = if instrument.tunings.len() > 1 { &tuning.name } else { &instrument.name };
        let list = List { count: count + 1, selected, row: &row, empty: None };
        show(&View::new(*title.of(language), Content::List(list)));
    }
}

impl App for TuningFork {
    const ABOUT: About = About {
        id: "tuning_fork",
        name: Both { english: "Tuning Fork", portuguese: "Diapasão" },
        purpose: Both {
            english: "Plays the notes to tune an instrument by",
            portuguese: "Toca as notas para afinar um instrumento",
        },
        group: Group::Media,
        folder: "tuning_fork",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/besya/flipperzero-tuning-fork",
            authors: "besya",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene {
            name: "the tunings of a guitar",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
            ],
        },
        Scene { name: "its strings", card: Card::Out, steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)] },
        Scene {
            name: "one of them is heard",
            card: Card::Out,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Press(Key::Down)],
        },
        Scene {
            name: "quieter, while it is heard",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Ok),
                Step::Press(Key::Up),
                Step::Press(Key::Left),
                Step::Press(Key::Left),
            ],
        },
        Scene {
            name: "the tuning forks",
            card: Card::Out,
            steps: &[Step::Press(Key::Up), Step::Press(Key::Up), Step::Press(Key::Ok), Step::Press(Key::Down)],
        },
        Scene { name: "all octaves", card: Card::Out, steps: &[Step::Press(Key::Up), Step::Press(Key::Ok)] },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { screen: Screen::Instruments, instrument: 0, tuning: 0, volume: 100, playing: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let open = Action::press(words.open);
        match self.screen {
            Screen::Instruments => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(Row::new(*INSTRUMENTS[at].name.of(language), open));
                };
                let list = List { count: INSTRUMENTS.len(), selected: self.instrument, row: &row, empty: None };
                show(&View::new(words.title, Content::List(list)));
            }
            Screen::Tunings => {
                let tunings = self.instrument().tunings;
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let (tuning, count) = (&tunings[at], tunings[at].notes.count());
                    let row = Row::new(*tuning.name.of(language), open);
                    // As many as the instrument usually has go without saying.
                    if count == tunings[0].notes.count() {
                        return show(row);
                    }
                    let strings = Line::from_format(format_args!("{count} {}", words.strings));
                    show(row.detail(Detail::Text(strings.as_str().into())));
                };
                let list = List { count: tunings.len(), selected: self.tuning, row: &row, empty: None };
                show(&View::new(*self.instrument().name.of(language), Content::List(list)));
            }
            Screen::Notes { selected } => self.show_notes(selected, language, show),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match self.screen {
            Screen::Instruments if is_ok => {
                self.tuning = 0;
                let has_one = self.instrument().tunings.len() == 1;
                self.screen = if has_one { Screen::Notes { selected: 0 } } else { Screen::Tunings };
                return Change::Opened;
            }
            Screen::Instruments => self.instrument = step(self.instrument, INSTRUMENTS.len(), touch),
            Screen::Tunings if is_ok => {
                self.screen = Screen::Notes { selected: 0 };
                return Change::Opened;
            }
            Screen::Tunings => self.tuning = step(self.tuning, self.instrument().tunings.len(), touch),
            Screen::Notes { selected } => {
                let count = self.tuning().notes.count();
                match touch {
                    _ if is_ok && selected == count => {
                        let next = if self.volume < 100 { self.volume + VOLUME_STEP } else { 0 };
                        self.set_volume(next, with);
                    }
                    _ if is_ok && self.playing == Some(selected) => self.stop(with),
                    _ if is_ok => self.play(selected, with),
                    Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right)) => {
                        if selected < count {
                            return Change::Stay;
                        }
                        let louder = (self.volume + VOLUME_STEP).min(100);
                        let quieter = self.volume.saturating_sub(VOLUME_STEP);
                        self.set_volume(if key == Key::Right { louder } else { quieter }, with);
                    }
                    _ => {
                        let next = step(selected, count + 1, touch);
                        self.screen = Screen::Notes { selected: next };
                        if self.playing.is_some_and(|playing| playing != next) && next < count {
                            self.play(next, with);
                        }
                    }
                }
            }
        }
        Change::Moved
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.screen = match self.screen {
            Screen::Instruments => return None,
            // The first Back ends what is heard, as everywhere.
            Screen::Notes { .. } if self.playing.is_some() => {
                self.stop(with);
                return Some(Change::Moved);
            }
            Screen::Notes { .. } if self.instrument().tunings.len() > 1 => Screen::Tunings,
            Screen::Notes { .. } | Screen::Tunings => Screen::Instruments,
        };
        Some(Change::Returned)
    }

    /// Something else is on the screen, and there the note would not be heard.
    fn pause(&mut self, with: &mut With<'_>) {
        self.stop(with);
    }
}

#[cfg(test)]
mod tests;
