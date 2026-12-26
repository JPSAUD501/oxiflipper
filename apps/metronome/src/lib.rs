// SPDX-License-Identifier: GPL-3.0-only

//! Beats time, to play music to: heard, felt or only seen.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod beat;
mod icon;
mod settings;

use oxiflipper_design::{
    Action, Align, Area, Canvas, Content, Detail, Ink, Key, Line, List, NUMERAL_HEIGHT, Row, Touch, View, Weight,
    numerals_width, step,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, Origin, Rgb, Scene, Step, With};
use oxiflipper_tones::Foot;

use beat::Beats;
use settings::{Settings, Signal};

struct Words {
    title: &'static str,
    tempo: &'static str,
    start: &'static str,
    stop: &'static str,
    options: &'static str,
    change: &'static str,
    beats: &'static str,
    note: &'static str,
    signal: &'static str,
    /// In the order of [`Signal`].
    signals: [&'static str; 3],
    /// Between a number and its half.
    point: char,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "Metronome",
        tempo: "a minute",
        start: "Start",
        stop: "Stop",
        options: "Options",
        change: "Change",
        beats: "Beats",
        note: "Each one",
        signal: "Signal",
        signals: ["Sound", "Vibration", "Silent"],
        point: '.',
    },
    portuguese: Words {
        title: "Metrônomo",
        tempo: "por minuto",
        start: "Começar",
        stop: "Parar",
        options: "Opções",
        change: "Mudar",
        beats: "Tempos",
        note: "Cada um",
        signal: "Sinal",
        signals: ["Som", "Vibração", "Silencioso"],
        point: ',',
    },
};

/// How long the light shows a beat, in milliseconds, and how long the first one of a bar and the others are felt.
const FLASH: u16 = 50;
const STRONG: u16 = 50;
const WEAK: u16 = 25;

#[derive(Clone, Copy)]
enum Setting {
    Beats,
    Note,
    Signal,
}

const SETTINGS: [Setting; 3] = [Setting::Beats, Setting::Note, Setting::Signal];

pub struct Metronome {
    settings: Settings,
    /// As the card has them.
    saved: Settings,
    /// None while it stands still.
    beats: Option<Beats>,
    /// The selected setting, while they are on the screen.
    options: Option<usize>,
}

impl Metronome {
    /// A beat began. The first one of a bar stands out for whoever looks and for whoever feels it.
    fn struck(&self, with: &mut With<'_>) -> Change {
        let is_first = self.beats.as_ref().is_some_and(|beats| beats.now == Some(0));
        let (color, long) = if is_first { (Rgb::RED, STRONG) } else { (Rgb::GREEN, WEAK) };
        with.device.blink(color, FLASH);
        if self.settings.signal == Signal::Vibration {
            with.device.vibrate(&[long]);
        }
        Change::Progress
    }

    fn change(&mut self, setting: Setting, is_back: bool, with: &mut With<'_>) {
        match setting {
            Setting::Beats => self.settings.step_beats(is_back),
            Setting::Note => self.settings.step_note(is_back),
            Setting::Signal => {
                self.settings.step_signal(is_back);
                if let Some(beats) = &mut self.beats {
                    beats.change_signal(with.now, &self.settings, with.sound);
                }
            }
        }
    }

    fn draw(&self, words: &Words, canvas: &mut Canvas<'_>) {
        let Settings { tempo, beats, note, signal } = self.settings;
        let is_portrait = canvas.is_portrait();
        let ok = if self.beats.is_some() { words.stop } else { words.start };
        let area = Foot { ok, down: words.options }.draw(canvas);
        let middle = area.width / 2;

        let bar = Line::from_format(format_args!("{beats}/{}", note as u8));
        let signal = words.signals[signal as usize];
        let number = if tempo % 2 == 0 {
            Line::from_format(format_args!("{}", tempo / 2))
        } else {
            Line::from_format(format_args!("{}{}5", tempo / 2, words.point))
        };
        let top = if is_portrait {
            canvas.write(bar.as_str(), middle, 3, Align::Center, Weight::Bold);
            canvas.write(signal, middle, 14, Align::Center, Weight::Regular);
            33
        } else {
            canvas.write(bar.as_str(), 2, 2, Align::Left, Weight::Bold);
            canvas.write(signal, area.width - 2, 2, Align::Right, Weight::Regular);
            8
        };
        let width = numerals_width(number.as_str());
        let left = middle - width / 2;
        canvas.write_numerals(number.as_str(), left, top);
        let [less, more] = [Key::Left, Key::Right].map(Key::mark);
        let marks = top + (NUMERAL_HEIGHT - less.height()) / 2;
        canvas.draw(less, left - 5 - less.width(), marks);
        canvas.draw(more, left + width + 5, marks);
        canvas.write(words.tempo, middle, top + NUMERAL_HEIGHT + 3, Align::Center, Weight::Regular);

        let mut places = area;
        places.take_top(top + NUMERAL_HEIGHT + 13);
        self.draw_bar(canvas, places);
    }

    /// A place for each beat, the first one taller. The one that is on now is full.
    fn draw_bar(&self, canvas: &mut Canvas<'_>, area: Area) {
        const TALL: i32 = 10;
        let beats = i32::from(self.settings.beats);
        let in_row = if canvas.is_portrait() { 8 } else { 16 };
        let rows = (beats + in_row - 1) / in_row;
        let now = self.beats.as_ref().and_then(|beats| beats.now).map(i32::from);
        let each = (area.width / beats.min(in_row)).min(12);
        let top = area.y + (area.height - rows * (TALL + 2)) / 2;
        for beat in 0..beats {
            let in_this_row = (beats - beat / in_row * in_row).min(in_row);
            let left = area.x + (area.width - in_this_row * each) / 2 + beat % in_row * each;
            let tall = if beat == 0 { TALL } else { 6 };
            let place = Area::new(left + 1, top + beat / in_row * (TALL + 2) + TALL - tall, each - 2, tall);
            if now == Some(beat) {
                canvas.fill(place, Ink::Dark);
            } else {
                canvas.outline(place);
            }
        }
    }
}

impl App for Metronome {
    const ABOUT: About = About {
        id: "metronome",
        name: Both { english: "Metronome", portuguese: "Metrônomo" },
        purpose: Both { english: "Beats time, to play music to", portuguese: "Marca o tempo para tocar música" },
        group: Group::Media,
        folder: "metronome",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/metronome",
            authors: "panki27, xMasterX",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::In(&[]), steps: &[] },
        Scene { name: "the first beat", card: Card::Out, steps: &[Step::Press(Key::Ok), Step::Wait(1200)] },
        Scene {
            name: "the options",
            card: Card::Out,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Right), Step::Press(Key::Down)],
        },
        Scene {
            name: "the longest bar and half a beat",
            card: Card::In(&[("settings.txt", LONG)]),
            steps: &[Step::Press(Key::Ok), Step::Wait(560)],
        },
        Scene {
            name: "silent, at its slowest",
            card: Card::Out,
            steps: &[
                Step::Hold(Key::Left),
                Step::Hold(Key::Left),
                Step::Hold(Key::Left),
                Step::Hold(Key::Left),
                Step::Hold(Key::Left),
                Step::Press(Key::Down),
                Step::Press(Key::Left),
                Step::Press(Key::Left),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Left),
                Step::Press(Key::Back),
            ],
        },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        let settings = Settings::read(with.files);
        Self { settings, saved: settings, beats: None, options: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let Some(selected) = self.options else {
            return show(&View::new(words.title, Content::Drawing(&|canvas| self.draw(words, canvas))));
        };
        let Settings { beats, note, signal, .. } = self.settings;
        let beats = Line::from_format(format_args!("{beats}"));
        let note = Line::from_format(format_args!("1/{}", note as u8));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (name, value) = match SETTINGS[at] {
                Setting::Beats => (words.beats, beats.as_str()),
                Setting::Note => (words.note, note.as_str()),
                Setting::Signal => (words.signal, words.signals[signal as usize]),
            };
            show(Row::new(name, Action::press(words.change)).detail(Detail::Choice(value.into())));
        };
        let list = List { count: SETTINGS.len(), selected, row: &row, empty: None };
        show(&View::new(words.options, Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Some(selected) = self.options {
            match touch {
                Touch::Press(key @ (Key::Left | Key::Right)) => {
                    self.change(SETTINGS[selected], key == Key::Left, with);
                }
                _ if is_ok => self.change(SETTINGS[selected], false, with),
                _ => self.options = Some(step(selected, SETTINGS.len(), touch)),
            }
            return Change::Moved;
        }
        match touch {
            Touch::Press(Key::Ok) if self.beats.is_some() => {
                with.sound.stop();
                self.beats = None;
                Change::Moved
            }
            Touch::Press(Key::Ok) => {
                self.beats = Some(Beats::new(with.now, &self.settings, with.sound));
                self.struck(with)
            }
            Touch::Press(Key::Down) => {
                self.options = Some(0);
                Change::Opened
            }
            Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right)) => {
                self.settings.step_tempo(key == Key::Right, matches!(touch, Touch::Repeat(_)));
                Change::Moved
            }
            _ => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        if self.options.take().is_some() {
            return Some(Change::Returned);
        }
        // The first Back ends what goes on, as everywhere.
        self.beats.take().map(|_| {
            with.sound.stop();
            Change::Moved
        })
    }

    fn wakes(&self) -> Option<u32> {
        self.beats.as_ref().map(Beats::wakes)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let Some(beats) = &mut self.beats else { return Change::Stay };
        if beats.go_on(with.now, &self.settings, with.sound) { self.struck(with) } else { Change::Stay }
    }

    /// The beat goes on under the panel, and is heard again after it.
    fn pause(&mut self, _with: &mut With<'_>) {
        if let Some(beats) = &mut self.beats {
            beats.silenced();
        }
    }

    /// Without a card they are as at first the next time, and that is no reason to keep the person here.
    fn leave(&mut self, with: &mut With<'_>) {
        if self.settings != self.saved && self.settings.save(with.files).is_ok() {
            self.saved = self.settings;
        }
    }
}

const LONG: &str = "Filetype: Oxiflipper Metronome\nVersion: 1\nTempo: 187.5\nBeats: 16\nNote: 16\nSignal: Vibration\n";

#[cfg(test)]
mod tests;
