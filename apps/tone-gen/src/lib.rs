// SPDX-License-Identifier: GPL-3.0-only

//! Plays one tone, as a sine or as a square, for as long as the person wants it.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;

use oxiflipper_design::{
    Action, Area, Canvas, Content, Detail, Icon, Ink, Key, Line, List, Row, Touch, View, Weight, step,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Glow, Group, Language, License, Note, Origin, Pitch,
};
use oxiflipper_kit::{Rgb, Scene, Step, With};
use oxiflipper_tones::{Foot, RATE, Sine, beside, loudness, sine};

struct Words {
    title: &'static str,
    play: &'static str,
    stop: &'static str,
    frequency: &'static str,
    kind: &'static str,
    volume: &'static str,
    wave: &'static str,
    change: &'static str,
    sine: &'static str,
    square: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "Tone Generator",
        play: "Play",
        stop: "Stop",
        frequency: "Pitch",
        kind: "Type",
        volume: "Volume",
        wave: "Wave",
        change: "Change",
        sine: "Sine",
        square: "Square",
    },
    portuguese: Words {
        title: "Gerador de tom",
        play: "Tocar",
        stop: "Parar",
        frequency: "Altura",
        kind: "Digitar",
        volume: "Volume",
        wave: "Onda",
        change: "Mudar",
        sine: "Senoidal",
        square: "Quadrada",
    },
};

/// In hertz. The arrows go in steps, and a number that is typed is taken as it is.
const LEAST: u32 = 100;
const MOST: u32 = 2500;
const STEP: u32 = 10;
const VOLUME_STEP: u8 = 10;
/// How often the wave moves, in milliseconds.
const PACE: u32 = 60;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Wave {
    /// Nothing but the tone itself.
    Sine,
    /// Louder and sharper, as everything else that this speaker plays.
    Square,
}

#[derive(Clone, Copy)]
enum Entry {
    Play,
    Frequency,
    Volume,
    Wave,
}

const HOME: [Entry; 4] = [Entry::Play, Entry::Frequency, Entry::Volume, Entry::Wave];

pub struct ToneGen {
    hertz: u32,
    volume: u8,
    wave: Wave,
    selected: usize,
    /// Since when it plays.
    playing: Option<u32>,
    /// When the wave moves next.
    moves: u32,
    tone: Sine,
}

impl ToneGen {
    fn pitch(&self) -> Pitch {
        Pitch::hertz(self.hertz)
    }

    fn start(&mut self, with: &mut With<'_>) {
        (self.playing, self.moves) = (Some(with.now), with.now.wrapping_add(PACE));
        match self.wave {
            Wave::Sine => {
                self.tone = Sine::new(self.pitch());
                if !with.sound.stream(RATE) {
                    self.playing = None;
                }
            }
            Wave::Square => _ = with.sound.play(&[Note::held(self.pitch()).at(self.volume)]),
        }
        with.device.light(self.playing.map(|_| Glow::new(Rgb::BLUE)));
    }

    fn stop(&mut self, with: &mut With<'_>) {
        self.playing = None;
        with.sound.stop();
        with.device.light(None);
    }

    /// What is heard is as the settings are now.
    fn follow(&mut self, with: &mut With<'_>) {
        match self.wave {
            _ if self.playing.is_none() => {}
            Wave::Sine => self.tone.tune(self.pitch()),
            Wave::Square => _ = with.sound.play(&[Note::held(self.pitch()).at(self.volume)]),
        }
    }

    fn step_pitch(&mut self, is_up: bool) {
        let next = if is_up { (self.hertz / STEP + 1) * STEP } else { (self.hertz - 1) / STEP * STEP };
        self.hertz = next.clamp(LEAST, MOST);
    }

    fn step_volume(&mut self, is_up: bool) {
        self.volume =
            if is_up { (self.volume + VOLUME_STEP).min(100) } else { self.volume.saturating_sub(VOLUME_STEP) };
    }

    fn change(&mut self, entry: Entry, is_up: bool) {
        match entry {
            Entry::Play => {}
            Entry::Frequency => self.step_pitch(is_up),
            Entry::Volume => self.step_volume(is_up),
            Entry::Wave => self.wave = if self.wave == Wave::Sine { Wave::Square } else { Wave::Sine },
        }
    }

    fn hertz(&self) -> Line {
        Line::from_format(format_args!("{} Hz", self.hertz))
    }

    fn percent(&self) -> Line {
        Line::from_format(format_args!("{}%", self.volume))
    }

    fn draw(&self, words: &Words, since: u32, canvas: &mut Canvas<'_>) {
        let mut area = Foot { ok: words.stop, down: "" }.draw(canvas);
        let (pitch, volume) = (self.hertz(), self.percent());
        if canvas.is_portrait() {
            let middle = area.width / 2;
            beside(canvas, [Key::Left, Key::Right], pitch.as_str(), middle, 3, Weight::Bold);
            beside(canvas, [Key::Down, Key::Up], volume.as_str(), middle, 15, Weight::Regular);
            area.take_top(26);
        } else {
            beside(canvas, [Key::Left, Key::Right], pitch.as_str(), 36, 3, Weight::Bold);
            beside(canvas, [Key::Down, Key::Up], volume.as_str(), 100, 3, Weight::Regular);
            area.take_top(13);
        }
        self.draw_wave(canvas, area.inset(2, 3), self.moves.wrapping_sub(since));
    }

    /// The wave goes by, tighter for a higher tone and flatter for a quiet one.
    fn draw_wave(&self, canvas: &mut Canvas<'_>, area: Area, time: u32) {
        let across = (24 << 24) + self.hertz * 32_768;
        let half = (area.height / 2 - 1).min(18) * (30 + i32::from(self.volume) * 7 / 10) / 100;
        let middle = area.y + area.height / 2;
        let height = |column: i32| {
            let phase = (column as u32).wrapping_mul(across).wrapping_add((time / PACE).wrapping_mul(2 * across));
            match self.wave {
                Wave::Sine => middle - (i32::from(sine(phase)) * half + 16_384) / 32_768,
                Wave::Square => middle - if phase >> 31 == 0 { half } else { -half },
            }
        };
        for column in 0..area.width {
            // Down or up to where the column before it was, so that the line has no gap.
            let (here, before) = (height(column), height(column - 1));
            let (top, bottom) = if here < before { (here, before - 1) } else { (before.min(here - 1) + 1, here) };
            let line = Area::new(area.x + column, top, 1, (bottom - top + 1).max(1));
            canvas.fill(line, Ink::Dark);
        }
    }
}

impl App for ToneGen {
    const ABOUT: About = About {
        id: "tone_gen",
        name: Both { english: "Tone Generator", portuguese: "Gerador de tom" },
        purpose: Both { english: "Plays one tone of any pitch", portuguese: "Toca um tom de qualquer altura" },
        group: Group::Tools,
        folder: "tone_gen",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/GEMISIS/tone_gen",
            authors: "Gerald McAlister",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene {
            name: "another pitch",
            card: Card::Out,
            steps: &[Step::Press(Key::Down), Step::Press(Key::Right), Step::Press(Key::Right)],
        },
        Scene { name: "a pitch to type", card: Card::Out, steps: &[Step::Press(Key::Down), Step::Press(Key::Ok)] },
        Scene { name: "a sine", card: Card::Out, steps: &[Step::Press(Key::Ok)] },
        Scene {
            name: "a square, high and quiet",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Up),
                Step::Press(Key::Right),
                Step::Press(Key::Up),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
                Step::Type("2500"),
                Step::Press(Key::Up),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
            ],
        },
    ];

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self {
            hertz: 440,
            volume: 100,
            wave: Wave::Sine,
            selected: 0,
            playing: None,
            moves: with.now,
            tone: Sine::default(),
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        if let Some(since) = self.playing {
            return show(&View::new(words.title, Content::Drawing(&|canvas| self.draw(words, since, canvas))));
        }
        let (pitch, volume) = (self.hertz(), self.percent());
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (name, action, value) = match HOME[at] {
                Entry::Play => return show(Row::of(Action::press(words.play)).icon(Icon::Play)),
                Entry::Frequency => (words.frequency, words.kind, pitch.as_str()),
                Entry::Volume => (words.volume, words.change, volume.as_str()),
                Entry::Wave => {
                    (words.wave, words.change, if self.wave == Wave::Sine { words.sine } else { words.square })
                }
            };
            show(Row::new(name, Action::press(action)).detail(Detail::Choice(value.into())));
        };
        let list = List { count: HOME.len(), selected: self.selected, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if self.playing.is_some() {
            match touch {
                Touch::Press(Key::Ok) => {
                    self.stop(with);
                    return Change::Returned;
                }
                Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right)) => {
                    self.step_pitch(key == Key::Right);
                }
                Touch::Press(key @ (Key::Up | Key::Down)) | Touch::Repeat(key @ (Key::Up | Key::Down)) => {
                    self.step_volume(key == Key::Up);
                }
                _ => return Change::Stay,
            }
            self.follow(with);
            return Change::Moved;
        }
        let entry = HOME[self.selected];
        match (entry, touch) {
            (Entry::Play, _) if is_ok => {
                self.start(with);
                return Change::Opened;
            }
            (Entry::Frequency, _) if is_ok => {
                let title = WORDS.of(with.language).frequency;
                let [least, most, number] = [LEAST, MOST, self.hertz].map(|hertz| hertz as i32);
                return Change::Ask(Ask::Number { title, least, most, number, unit: "Hz" });
            }
            _ if is_ok && self.volume == 100 && matches!(entry, Entry::Volume) => self.volume = 0,
            _ if is_ok => self.change(entry, true),
            (_, Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right))) => {
                self.change(entry, key == Key::Right);
            }
            _ => self.selected = step(self.selected, HOME.len(), touch),
        }
        Change::Moved
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.playing.map(|_| {
            self.stop(with);
            Change::Returned
        })
    }

    fn answered(&mut self, answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        if let Answer::Number(hertz) = answer {
            self.hertz = hertz.unsigned_abs().clamp(LEAST, MOST);
        }
        Change::Returned
    }

    fn wakes(&self) -> Option<u32> {
        self.playing.map(|_| self.moves)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.moves = with.now.wrapping_add(PACE);
        Change::Progress
    }

    fn samples(&mut self, into: &mut [i16], _with: &mut With<'_>) -> usize {
        let part = loudness(self.volume);
        for sample in &mut *into {
            *sample = ((i32::from(self.tone.sample()) * part) >> 15) as i16;
        }
        into.len()
    }

    /// Something else is on the screen, and there the tone would not be heard.
    fn pause(&mut self, with: &mut With<'_>) {
        self.stop(with);
    }
}

#[cfg(test)]
mod tests;
