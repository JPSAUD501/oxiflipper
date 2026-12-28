// SPDX-License-Identifier: GPL-3.0-only

//! Plays the WAV files of the card, of any length. It is Momentum's WAV Player, with its volume and its way of going on.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod example;
mod icon;
mod settings;
mod volume;
mod wave;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, Line, List, Message, Name, Picture, Question, Row, Touch, View, step,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Group, Language, License, Origin, Scene, Shipped, Step, With, name_of,
};
use oxiflipper_player::{Heard, Mark, time};

use draw::{Player, TRACE};
use settings::Settings;
use wave::{Buffer, Wave, Wrong};
use words::{WORDS, Words};

const ENDS: &[&str] = &[".wav"];
/// Where Momentum's player keeps its sounds.
const SOUNDS: &str = "/ext/wav_player";
const CARD: &str = "/ext";
/// The sounds that come with the app, and where it reads them. `tools/codes/wav_samples.py` made them.
const SAMPLES: [Shipped; 2] = [
    Shipped::new("Ding dong.wav", include_bytes!("../files/Ding dong.wav")),
    Shipped::new("Bip bip.wav", include_bytes!("../files/Bip bip.wav")),
];
const OURS: &str = "/assets/";
/// How often the picture goes on, in milliseconds.
const PICTURE: u32 = 50;

pub struct WavPlayer {
    screen: Screen,
    home: usize,
    song: Option<Song>,
    settings: Settings,
    /// What the card has of them.
    saved: Settings,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
}

#[derive(Clone, Copy)]
enum Screen {
    Home,
    Samples {
        selected: usize,
    },
    Player,
    /// The answers are to play it again and to look for another.
    Over {
        selected: usize,
    },
    Problem(Wrong),
}

/// The sound that is open.
struct Song {
    file: Line,
    wave: Wave,
    ahead: Buffer,
    /// The sample that the speaker gets next. The person hears one from before.
    next: u32,
    /// While it plays.
    heard: Option<Heard>,
    /// The speaker has the last of it.
    is_whole: bool,
    trouble: Option<Wrong>,
    trace: [i8; TRACE],
    /// The sample that the picture says is heard.
    shown: u32,
    wakes: u32,
}

#[derive(Clone, Copy)]
enum Home {
    GoOn,
    Sounds,
    Card,
    Samples,
    Repeat,
}

const HOME: [Home; 5] = [Home::GoOn, Home::Sounds, Home::Card, Home::Samples, Home::Repeat];

impl Song {
    fn open(file: &str, with: &mut With<'_>) -> Result<Self, Wrong> {
        let wave = wave::open(with.files, file)?;
        Ok(Self {
            file: Line::from_format(format_args!("{file}")),
            wave,
            ahead: Buffer::new(wave.place(0), wave.end()),
            next: 0,
            heard: None,
            is_whole: false,
            trouble: None,
            trace: [0; TRACE],
            shown: 0,
            wakes: with.now,
        })
    }

    /// The sample that the person hears now.
    fn at(&self, now: u32) -> u32 {
        let waiting = self.heard.map_or(0, |heard| heard.waiting(now));
        let at = i64::from(self.next) - i64::from(waiting);
        // What waits may be from before it began again.
        let at = if at < 0 { at.rem_euclid(i64::from(self.wave.length)) } else { at };
        u32::try_from(at).unwrap_or(0)
    }

    fn play(&mut self, with: &mut With<'_>) {
        if self.next >= self.wave.length {
            self.next = 0;
        }
        self.ahead.go_to(self.wave.place(self.next));
        self.is_whole = false;
        self.shown = self.next;
        self.wakes = with.now;
        self.heard = with.sound.stream(self.wave.rate).then(|| Heard::new(self.wave.rate, with.now));
    }

    fn stop(&mut self, with: &mut With<'_>) {
        if self.heard.is_some() {
            self.next = self.at(with.now);
            self.shown = self.next;
            self.heard = None;
            with.sound.stop();
        }
    }

    /// Goes a hundredth of the sound back or forward, as Momentum's does.
    fn wind(&mut self, is_forward: bool, with: &mut With<'_>) {
        let part = (self.wave.length / 100).max(1);
        let at = self.at(with.now);
        let plays = self.heard.is_some();
        let last = self.wave.length - 1;
        self.next = if is_forward { at.saturating_add(part).min(last) } else { at.saturating_sub(part) };
        self.shown = self.next;
        if plays {
            self.play(with);
        }
    }

    fn give(&mut self, into: &mut [i16], settings: Settings, with: &mut With<'_>) -> usize {
        let mut given = 0;
        while given < into.len() && !self.is_whole {
            match self.wave.take(&mut self.ahead, with.files, self.file.as_str(), &mut into[given..]) {
                Ok(count) => {
                    given += count;
                    self.next += count as u32;
                    if given == into.len() {
                        break;
                    }
                    // It is over. A sound that lost its samples while it played has nothing to repeat.
                    self.is_whole = !settings.repeats || self.next == 0;
                    if !self.is_whole {
                        self.next = 0;
                        self.ahead.go_to(self.wave.place(0));
                    }
                }
                Err(trouble) => {
                    self.trouble = Some(trouble.into());
                    self.is_whole = true;
                }
            }
        }
        for (dot, samples) in self.trace.iter_mut().zip(into.chunks_exact(into.len().div_ceil(TRACE).max(1))) {
            *dot = (samples[0] >> 8) as i8;
        }
        for sample in &mut into[..given] {
            *sample = settings.volume.of(*sample);
        }
        if let Some(heard) = &mut self.heard {
            heard.gave(given, with.now);
        }
        given
    }
}

impl WavPlayer {
    fn load(&mut self, file: &str, with: &mut With<'_>) -> Change {
        self.screen = match Song::open(file, with) {
            Ok(mut song) => {
                song.play(with);
                self.song = Some(song);
                self.home = 0;
                Screen::Player
            }
            Err(wrong) => Screen::Problem(wrong),
        };
        Change::Opened
    }

    fn again(&mut self, with: &mut With<'_>) -> Change {
        let Some(song) = &mut self.song else { return Change::Stay };
        song.play(with);
        self.screen = Screen::Player;
        Change::Opened
    }

    fn stop(&mut self, with: &mut With<'_>) {
        if let Some(song) = &mut self.song {
            song.stop(with);
        }
        // What it could not save is not worth an interruption.
        if self.settings != self.saved && self.settings.save(with.files).is_ok() {
            self.saved = self.settings;
        }
    }

    fn rows(&self) -> &'static [Home] {
        if self.song.is_some() { &HOME } else { &HOME[1..] }
    }

    fn browse(&self, top: &'static str, words: &'static Words) -> Change {
        let at = self.song.as_ref().map(|song| song.file.clone()).filter(|file| file.as_str().starts_with(top));
        let (title, empty) = if top == SOUNDS { (words.sounds, words.no_sounds) } else { (words.card, words.nothing) };
        Change::Ask(Ask::Browse { title, ends: ENDS, empty, top, at })
    }

    fn touch_samples(&mut self, selected: usize, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match SAMPLES.get(selected) {
            Some(sample) if is_ok => self.load(Line::from_format(format_args!("{OURS}{}", sample.name)).as_str(), with),
            _ => {
                self.screen = Screen::Samples { selected: step(selected, SAMPLES.len(), touch) };
                Change::Moved
            }
        }
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let rows = self.rows();
        match rows.get(self.home) {
            Some(Home::GoOn) if is_ok => self.again(with),
            Some(Home::Sounds) if is_ok => self.browse(SOUNDS, words),
            Some(Home::Card) if is_ok => self.browse(CARD, words),
            Some(Home::Samples) if is_ok => {
                self.screen = Screen::Samples { selected: 0 };
                Change::Opened
            }
            Some(Home::Repeat) if is_ok || matches!(touch, Touch::Press(Key::Left | Key::Right)) => {
                self.settings.repeats = !self.settings.repeats;
                Change::Moved
            }
            _ => {
                self.home = step(self.home, rows.len(), touch);
                Change::Moved
            }
        }
    }

    fn touch_player(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let Some(song) = &mut self.song else { return Change::Stay };
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Change::Stay };
        match key {
            Key::Up => self.settings.volume = self.settings.volume.changed(1),
            Key::Down => self.settings.volume = self.settings.volume.changed(-1),
            Key::Left => song.wind(false, with),
            Key::Right => song.wind(true, with),
            Key::Ok if matches!(touch, Touch::Repeat(_)) => return Change::Stay,
            Key::Ok if song.heard.is_some() => song.stop(with),
            Key::Ok => song.play(with),
            Key::Back => return Change::Stay,
        }
        Change::Moved
    }

    fn show_home(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let rows = self.rows();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match rows[at] {
            Home::GoOn => {
                let Some(song) = &self.song else { return };
                let name = Name(name_of(song.file.as_str(), ENDS[0]));
                let at = time(song.next / song.wave.rate);
                show(
                    Row::new(name, Action::press(words.go_on))
                        .icon(Icon::Play)
                        .detail(Detail::Text(at.as_str().into())),
                );
            }
            Home::Sounds => show(Row::new(words.sounds, Action::press(words.open)).icon(Icon::Sound)),
            Home::Card => show(Row::new(words.card, Action::press(words.open)).icon(Icon::SdCard)),
            Home::Samples => show(Row::new(words.samples, Action::press(words.open)).icon(Icon::Play)),
            Home::Repeat => {
                let detail = Detail::Switch(self.settings.repeats);
                show(Row::new(words.repeat, Action::press(words.change)).icon(Icon::Turn).detail(detail));
            }
        };
        let list = List { count: rows.len(), selected: self.home, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }
}

fn show_samples(selected: usize, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
        let name = Name(name_of(SAMPLES[at].name, ENDS[0]));
        show(Row::new(name, Action::press(words.play)).icon(Icon::Sound));
    };
    let list = List { count: SAMPLES.len(), selected, row: &row, empty: None };
    show(&View::new(words.samples, Content::List(list)));
}

impl App for WavPlayer {
    const ABOUT: About = About {
        id: "wav_player",
        name: Both { english: "WAV Player", portuguese: "Tocador WAV" },
        purpose: Both {
            english: "Plays the sound files of the card", portuguese: "Toca os arquivos de som do cartão"
        },
        group: Group::Media,
        folder: "wav_player",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/xMasterX/all-the-plugins/tree/dev/base_pack/wav_player",
            authors: "DrZlo13, xMasterX, LTVA1",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const FILES: &'static [Shipped] = &SAMPLES;

    const OPENS: &'static [&'static str] = ENDS;

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: SONGS, steps: &[] },
        Scene { name: "the sounds", card: SONGS, steps: &[OK] },
        Scene { name: "a sound that plays", card: SONGS, steps: PLAY },
        Scene {
            name: "further on, quieter and paused",
            card: SONGS,
            steps: &[
                OK,
                OK,
                Step::Hold(Key::Right),
                Step::Hold(Key::Right),
                Step::Hold(Key::Right),
                Step::Hold(Key::Down),
                Step::Hold(Key::Down),
                OK,
            ],
        },
        Scene { name: "to go on with it", card: SONGS, steps: &[OK, OK, Step::Wait(2_600), Step::Press(Key::Back)] },
        Scene {
            name: "at its end",
            card: SONGS,
            steps: &[Step::Press(Key::Up), OK, Step::Press(Key::Down), OK, OK, Step::Wait(9_000)],
        },
        Scene { name: "to try", card: Card::In(&[]), steps: TRY },
        Scene {
            name: "one of ours that plays",
            card: Card::In(&[]),
            steps: &[Step::Press(Key::Up), Step::Press(Key::Up), OK, OK, Step::Wait(200)],
        },
        Scene { name: "a file that is not one", card: OTHER, steps: PLAY },
        Scene { name: "a file that is packed", card: PACKED, steps: PLAY },
        Scene { name: "a file with nothing in it", card: EMPTY, steps: PLAY },
        Scene { name: "none yet", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "where they go", card: Card::In(&[]), steps: &[OK, Step::Press(Key::Down)] },
        Scene { name: "no card", card: Card::Out, steps: &[OK] },
        Scene { name: "the card is pulled out", card: SONGS, steps: &[OK, OK, Step::PullCard, Step::Wait(4_000)] },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let settings = Settings::read(with.files);
        let has_no_home = file.is_some();
        let mut app = Self { screen: Screen::Home, home: 0, song: None, settings, saved: settings, has_no_home };
        if let Some(file) = file {
            app.load(file, with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let name = self.song.as_ref().map_or("", |song| name_of(song.file.as_str(), ENDS[0]));
        match (self.screen, &self.song) {
            (Screen::Home, _) => self.show_home(words, show),
            (Screen::Samples { selected }, _) => show_samples(selected, words, show),
            (Screen::Player, Some(song)) => {
                let player = Player {
                    name,
                    trace: &song.trace,
                    mark: if song.heard.is_some() { Mark::Playing } else { Mark::Paused },
                    at: song.shown,
                    length: song.wave.length,
                    rate: song.wave.rate,
                    volume: self.settings.volume,
                };
                show(&View::new(Name(name), Content::Drawing(&|canvas: &mut Canvas<'_>| player.draw(canvas))));
            }
            (Screen::Player, None) => {}
            (Screen::Over { selected }, _) => {
                let answers = [Action::press(words.again), Action::press(words.other)];
                let question =
                    Question { icon: Icon::Sound, thing: Name(name), words: "", by: "", answers: &answers, selected };
                show(&View::new(words.over, Content::Question(question)));
            }
            (Screen::Problem(wrong), _) => {
                let [heading, body] = match wrong {
                    Wrong::Card(trouble) => {
                        return show(&View::new(words.title, Content::Message(trouble.message(language))));
                    }
                    Wrong::NotWave => words.not_wave,
                    Wrong::Packed => words.packed,
                    Wrong::Rate => words.rate,
                    Wrong::Empty => words.empty,
                };
                let message = Message { picture: Picture::Icon(Icon::Warning), heading, body, progress: None };
                show(&View::new(words.title, Content::Message(message)));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match &mut self.screen {
            Screen::Home => self.touch_home(touch, is_ok, with),
            Screen::Samples { selected } => {
                let selected = *selected;
                self.touch_samples(selected, touch, is_ok, with)
            }
            Screen::Player => self.touch_player(touch, with),
            Screen::Over { selected: 0 } if is_ok => self.again(with),
            Screen::Over { .. } if is_ok => {
                let file = self.song.as_ref().map_or("", |song| song.file.as_str());
                if let Some(name) = file.strip_prefix(OURS) {
                    let selected = SAMPLES.iter().position(|sample| sample.name == name).unwrap_or(0);
                    self.screen = Screen::Samples { selected };
                    return Change::Returned;
                }
                let top = if file.starts_with(SOUNDS) { SOUNDS } else { CARD };
                self.browse(top, WORDS.of(with.language))
            }
            Screen::Over { selected } => {
                *selected = step(*selected, 2, touch);
                Change::Moved
            }
            Screen::Problem(_) => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        self.stop(with);
        if self.has_no_home || matches!(self.screen, Screen::Home) {
            return None;
        }
        self.screen = Screen::Home;
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.load(file.as_str(), with),
            _ => Change::Returned,
        }
    }

    fn wakes(&self) -> Option<u32> {
        self.song.as_ref().filter(|song| song.heard.is_some()).map(|song| song.wakes)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let Some(song) = &mut self.song else { return Change::Stay };
        let Some(heard) = song.heard else { return Change::Stay };
        song.wakes = with.now.wrapping_add(PICTURE);
        if song.is_whole && heard.is_silent(with.now) {
            song.stop(with);
            self.screen = match song.trouble.take() {
                Some(wrong) => {
                    self.song = None;
                    Screen::Problem(wrong)
                }
                None => Screen::Over { selected: 0 },
            };
            return Change::Opened;
        }
        // The card has time now. A trouble that it has comes again when the samples are needed.
        if song.ahead.is_hungry() && song.trouble.is_none() {
            let _ = song.ahead.read(with.files, song.file.as_str());
        }
        song.shown = song.at(with.now);
        Change::Progress
    }

    fn samples(&mut self, into: &mut [i16], with: &mut With<'_>) -> usize {
        let settings = self.settings;
        self.song.as_mut().map_or(0, |song| song.give(into, settings, with))
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.stop(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.stop(with);
    }

    /// As in Momentum: who listens looks at the wave.
    fn keeps_light(&self) -> bool {
        self.song.as_ref().is_some_and(|song| song.heard.is_some())
    }
}

const OK: Step = Step::Press(Key::Ok);
const TRY: &[Step] = &[Step::Press(Key::Up), Step::Press(Key::Up), OK];
const PLAY: &[Step] = &[OK, OK, Step::Wait(400)];

const SONGS: Card =
    Card::In(&[("/ext/wav_player/Bells.wav", example::BELLS), ("/ext/wav_player/Door.wav", example::BELLS)]);
const OTHER: Card = Card::In(&[("/ext/wav_player/Song.wav", "ID3 is how an MP3 begins")]);
const PACKED: Card = Card::In(&[(
    "/ext/wav_player/Call.wav",
    "RIFF\x40\0\0\0WAVEfmt \x10\0\0\0\x55\0\x01\0\0\x1F\0\0\0\x1F\0\0\x01\0\x08\0",
)]);
const EMPTY: Card = Card::In(&[(
    "/ext/wav_player/Cut.wav",
    "RIFF\x40\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\0\x1F\0\0\0\x1F\0\0\x01\0\x08\0",
)]);
