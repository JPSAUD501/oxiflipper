// SPDX-License-Identifier: GPL-3.0-only

//! Plays the tones of telephones: those of the keys, and those that the exchanges and the coins of other times had.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;
mod pads;
mod voice;

use oxiflipper_design::{
    Action, Align, Area, Canvas, Content, Detail, Key, Line, List, Row, Touch, View, Weight, step,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With};
use oxiflipper_tones::{Foot, RATE};

use pads::{COLUMNS, PADS, ROWS, go};
use voice::Voice;

struct Words {
    title: &'static str,
    open: &'static str,
    play: &'static str,
    playing: &'static str,
    once: &'static str,
    times: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "DTMF Dolphin",
        open: "Open",
        play: "Play",
        playing: "Playing",
        once: "once",
        times: "times",
    },
    portuguese: Words {
        title: "DTMF Dolphin",
        open: "Abrir",
        play: "Tocar",
        playing: "Tocando",
        once: "uma vez",
        times: "vezes",
    },
};

pub struct DtmfDolphin {
    pad: usize,
    /// The selected key, while the pad is on the screen.
    key: Option<usize>,
    is_down: bool,
    voice: Option<Voice>,
}

impl DtmfDolphin {
    fn stop(&mut self, with: &mut With<'_>) {
        (self.is_down, self.voice) = (false, None);
        with.sound.stop();
    }

    fn draw(&self, words: &Words, selected: usize, canvas: &mut Canvas<'_>) {
        let keys = PADS[self.pad].keys;
        let mut area = canvas.area();
        let (pad, beside) = if canvas.is_portrait() {
            let pad = area.take_top(64);
            (pad, area)
        } else {
            let pad = area.take_left(72);
            (pad, area)
        };
        let (wide, tall) = (pad.width / COLUMNS, pad.height / ROWS);
        for (at, key) in keys.iter().enumerate() {
            let (row, column, width) = (i32::from(key.row), i32::from(key.column), i32::from(key.width));
            let place = Area::new(pad.x + column * wide, pad.y + row * tall, width * wide, tall).inset(1, 1);
            let is_narrow = Weight::Bold.width(key.name) > place.width - 4;
            let weight = if is_narrow { Weight::Regular } else { Weight::Bold };
            canvas.write(key.name, place.x + place.width / 2, place.y + 4, Align::Center, weight);
            if at == selected {
                canvas.select(place);
            } else {
                canvas.outline(place);
            }
        }

        let key = &keys[selected];
        let [first, second] = key.tones.map(|hertz| Line::from_format(format_args!("{hertz} Hz")));
        let [time, count] = key.pulses.map_or([const { None }; 2], |pulses| {
            let count = match pulses.count {
                1 => Line::from_format(format_args!("{}", words.once)),
                count => Line::from_format(format_args!("{count} {}", words.times)),
            };
            [Some(Line::from_format(format_args!("{} ms", pulses.time))), Some(count)]
        });
        let lines = [Some(first), (key.tones[1] > 0).then_some(second), time, count];
        let part = &mut canvas.part(beside);
        let ok = if self.is_down { words.playing } else { words.play };
        let mut left = Foot { ok, down: "" }.draw(part);
        left.take_top(1);
        for line in lines.iter().flatten() {
            let place = left.take_top(12);
            part.write(line.as_str(), place.width / 2, place.y + 2, Align::Center, Weight::Regular);
        }
    }
}

impl App for DtmfDolphin {
    const ABOUT: About = About {
        id: "dtmf_dolphin",
        name: Both { english: "DTMF Dolphin", portuguese: "DTMF Dolphin" },
        purpose: Both { english: "Plays the tones of telephones", portuguese: "Toca os tons dos telefones" },
        group: Group::Tools,
        folder: "dtmf_dolphin",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/litui/dtmf_dolphin",
            authors: "litui, xMasterX",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene {
            name: "the keys of a telephone",
            card: Card::Out,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Right), Step::Press(Key::Down)],
        },
        Scene {
            name: "the blue box",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Right),
                Step::Press(Key::Right),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
            ],
        },
        Scene {
            name: "the coins of the US",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
            ],
        },
        Scene {
            name: "those of the UK",
            card: Card::Out,
            steps: &[Step::Press(Key::Up), Step::Press(Key::Up), Step::Press(Key::Up), Step::Press(Key::Ok)],
        },
        Scene {
            name: "those of Canada",
            card: Card::Out,
            steps: &[Step::Press(Key::Up), Step::Press(Key::Up), Step::Press(Key::Ok), Step::Press(Key::Down)],
        },
        Scene {
            name: "other tones",
            card: Card::Out,
            steps: &[Step::Press(Key::Up), Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Down)],
        },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { pad: 0, key: None, is_down: false, voice: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        if let Some(selected) = self.key {
            let pad = &PADS[self.pad];
            let (name, key) = (pad.name.of(language), pad.keys[selected].name);
            let title = match &pad.country {
                Some(country) => Line::from_format(format_args!("{name}, {}: {key}", country.of(language))),
                None => Line::from_format(format_args!("{name}: {key}")),
            };
            return show(&View::new(title.as_str(), Content::Drawing(&|canvas| self.draw(words, selected, canvas))));
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let row = Row::new(*PADS[at].name.of(language), Action::press(words.open));
            show(match &PADS[at].country {
                Some(country) => row.detail(Detail::Text((*country.of(language)).into())),
                None => row,
            });
        };
        let list = List { count: PADS.len(), selected: self.pad, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let Some(selected) = self.key else {
            if is_ok {
                self.key = Some(0);
                return Change::Opened;
            }
            self.pad = step(self.pad, PADS.len(), touch);
            return Change::Moved;
        };
        let keys = PADS[self.pad].keys;
        match touch {
            Touch::Press(Key::Ok) => {
                self.is_down = true;
                // A coin that is still falling is heard to its end first.
                if self.voice.is_none() && with.sound.stream(RATE) {
                    self.voice = Some(Voice::new(&keys[selected]));
                }
            }
            Touch::Release(Key::Ok) => {
                self.is_down = false;
                if self.voice.is_some_and(|voice| !voice.has_end()) {
                    self.stop(with);
                }
            }
            Touch::Press(arrow) | Touch::Repeat(arrow) if !self.is_down => {
                self.key = Some(go(keys, selected, arrow));
            }
            _ => return Change::Stay,
        }
        Change::Progress
    }

    /// A tone lasts as long as the finger is on OK, and quick keys are dialed one after the other.
    fn is_playing(&self) -> bool {
        self.key.is_some()
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.key.take().map(|_| {
            self.stop(with);
            Change::Returned
        })
    }

    fn samples(&mut self, into: &mut [i16], _with: &mut With<'_>) -> usize {
        let Some(voice) = &mut self.voice else { return 0 };
        for (count, sample) in into.iter_mut().enumerate() {
            let Some(next) = voice.next() else {
                self.voice = None;
                return count;
            };
            *sample = next;
        }
        into.len()
    }

    /// Something else is on the screen, and there no key would be heard.
    fn pause(&mut self, with: &mut With<'_>) {
        self.stop(with);
        self.key = None;
    }

    /// Whoever dials looks at the keys, and maybe holds the device to a telephone.
    fn keeps_light(&self) -> bool {
        self.key.is_some()
    }
}

#[cfg(test)]
mod tests;
