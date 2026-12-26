// SPDX-License-Identifier: GPL-3.0-only

//! Finds how fast a song is: the person taps along, on any key. It follows Momentum's BPM Tapper: see NOTICE.

#![no_std]
#![forbid(unsafe_code)]

mod icon;
pub mod tempo;

use oxiflipper_design::{Action, Content, Icon, Key, Line, List, Row, Touch, View, step};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With};
use oxiflipper_timepiece::Face;

use tempo::{Bpm, Tempo};

struct Words {
    title: &'static str,
    tap: &'static str,
    begin: &'static str,
    another: &'static str,
    beats: &'static str,
    done: &'static str,
    go_on: &'static str,
    again: &'static str,
    double: &'static str,
    half: &'static str,
    taps: &'static str,
    gap: &'static str,
    point: char,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "BPM Tapper",
        tap: "Tap",
        begin: "Tap any key along with the music",
        another: "Once more",
        beats: "beats",
        done: "Done",
        go_on: "Go on",
        again: "Start over",
        double: "Double",
        half: "Half",
        taps: "Taps",
        gap: "Last gap",
        point: '.',
    },
    portuguese: Words {
        title: "Batidas por minuto",
        tap: "Tocar",
        begin: "Toque qualquer tecla junto com a música",
        another: "Mais uma vez",
        beats: "batidas",
        done: "Pronto",
        go_on: "Continuar",
        again: "Recomeçar",
        double: "Dobro",
        half: "Metade",
        taps: "Toques",
        gap: "Intervalo",
        point: ',',
    },
};

pub struct BpmTapper {
    tempo: Tempo,
    /// Every key is a tap now. When it is not, there is what came of it.
    is_tapping: bool,
    selected: usize,
}

/// What can be done, and then what there is to read.
#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    Again,
    Bpm,
    Double,
    Half,
    Taps,
    Gap,
}

const ENTRIES: [Entry; 7] =
    [Entry::GoOn, Entry::Again, Entry::Bpm, Entry::Double, Entry::Half, Entry::Taps, Entry::Gap];

fn written(bpm: Option<Bpm>, words: &Words) -> Line {
    let Some(Bpm(hundredths)) = bpm else { return Line::from_format(format_args!("--")) };
    Line::from_format(format_args!("{}{}{:02}", hundredths / 100, words.point, hundredths % 100))
}

impl BpmTapper {
    /// Without a beat there is nothing to read.
    fn entries(&self) -> &'static [Entry] {
        if self.tempo.bpm().is_some() { &ENTRIES } else { &ENTRIES[..1] }
    }

    fn show_tapping(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let tempo = &self.tempo;
        let digits = written(tempo.bpm(), words);
        let face = Face {
            title: words.title,
            digits: digits.as_str(),
            action: Some(Action::at_once(words.tap)),
            back: (tempo.taps() > 0).then_some(words.done),
            ..Face::default()
        };
        match (tempo.gap(), tempo.taps()) {
            (Some(gap), taps) => {
                let (double, half) = (written(tempo.double(), words), written(tempo.half(), words));
                let double = Line::from_format(format_args!("x2 {}", double.as_str()));
                let half = Line::from_format(format_args!("/2 {}", half.as_str()));
                let beats = Line::from_format(format_args!("{taps} {}", words.beats));
                let gap = Line::from_format(format_args!("{gap} ms"));
                let pairs = &[[double.as_str(), half.as_str()], [beats.as_str(), gap.as_str()]];
                Face { pairs, ..face }.show(show);
            }
            (None, 0) => Face { under: &[words.begin], ..face }.show(show),
            (None, _) => Face { under: &[words.another], ..face }.show(show),
        }
    }

    fn show_result(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let tempo = &self.tempo;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let mut fact = |name, value: Line| show(Row::fact(name, value.as_str()));
            match self.entries()[at] {
                Entry::GoOn => show(Row::of(Action::press(words.go_on)).icon(Icon::Play)),
                Entry::Again => show(Row::of(Action::press(words.again)).icon(Icon::Turn)),
                Entry::Bpm => fact("BPM", written(tempo.bpm(), words)),
                Entry::Double => fact(words.double, written(tempo.double(), words)),
                Entry::Half => fact(words.half, written(tempo.half(), words)),
                Entry::Taps => fact(words.taps, Line::from_format(format_args!("{}", tempo.taps()))),
                Entry::Gap => {
                    fact(words.gap, Line::from_format(format_args!("{} ms", tempo.gap().unwrap_or_default())));
                }
            }
        };
        let title = match tempo.bpm() {
            Some(bpm) => Line::from_format(format_args!("{} BPM", written(Some(bpm), words).as_str())),
            None => Line::from_format(format_args!("{}", words.title)),
        };
        let list = List { count: self.entries().len(), selected: self.selected, row: &row, empty: None };
        show(&View::new(title.as_str(), Content::List(list)));
    }
}

impl App for BpmTapper {
    const ABOUT: About = About {
        id: "bpm_tapper",
        name: Both { english: "BPM Tapper", portuguese: "Batidas por minuto" },
        purpose: Both { english: "Finds how fast a song is", portuguese: "Descobre a velocidade de uma música" },
        group: Group::Media,
        folder: "bpm_tapper",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/panki27/bpm-tapper",
            authors: "@panki27",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "after one tap", card: Card::Out, steps: &[Step::Press(Key::Up)] },
        Scene { name: "it has a beat", card: Card::Out, steps: BEATS },
        Scene {
            name: "what came of it",
            card: Card::Out,
            steps: &[Step::Press(Key::Ok), Step::Wait(29), Step::Press(Key::Ok), Step::Press(Key::Back)],
        },
        Scene {
            name: "the last of it",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Ok),
                Step::Wait(29),
                Step::Press(Key::Ok),
                Step::Press(Key::Back),
                Step::Press(Key::Up),
            ],
        },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { tempo: Tempo::default(), is_tapping: true, selected: 0 }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        if self.is_tapping { self.show_tapping(words, show) } else { self.show_result(words, show) }
    }

    fn is_playing(&self) -> bool {
        self.is_tapping
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if self.is_tapping {
            let Touch::Press(_) = touch else { return Change::Stay };
            self.tempo.tap(with.now);
            return Change::Moved;
        }
        match self.entries()[self.selected] {
            Entry::GoOn if is_ok => {}
            Entry::Again if is_ok => self.tempo = Tempo::default(),
            _ => {
                self.selected = step(self.selected, self.entries().len(), touch);
                return Change::Moved;
            }
        }
        self.is_tapping = true;
        Change::Returned
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        if !self.is_tapping || self.tempo.taps() == 0 {
            return None;
        }
        (self.is_tapping, self.selected) = (false, 0);
        Some(Change::Opened)
    }

    fn pause(&mut self, _with: &mut With<'_>) {
        if self.is_tapping {
            (self.is_tapping, self.selected) = (false, 0);
        }
    }
}

/// A key takes 60 ms, and as much until the next one.
const BEATS: &[Step] = &[
    Step::Press(Key::Ok),
    Step::Wait(29),
    Step::Press(Key::Up),
    Step::Wait(29),
    Step::Press(Key::Ok),
    Step::Wait(29),
    Step::Press(Key::Down),
    Step::Wait(29),
    Step::Press(Key::Ok),
];
