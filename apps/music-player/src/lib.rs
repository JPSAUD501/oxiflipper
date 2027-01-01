// SPDX-License-Identifier: GPL-3.0-only

//! Plays the songs on the card, in FMF and in RTTTL.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod icon;
mod player;
mod song;

use oxiflipper_design::{
    Action, Align, Area, Canvas, Content, Icon, Ink, Key, LINE, Line, List, Name, Row, Touch, View, Weight, step,
};
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Fault, Group, Language, License, Origin, Scene, Step, With,
};
use oxiflipper_tones::{Foot, beside, name_of_key};
use oxiflipper_tunes::Note;

use player::Player;
use song::Song;

struct Words {
    title: &'static str,
    songs: &'static str,
    open: &'static str,
    empty: &'static str,
    example: &'static str,
    play: &'static str,
    pause: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "Music Player",
        songs: "Songs",
        open: "Open",
        empty: "Copy songs to the card",
        example: "Ode to Joy",
        play: "Play",
        pause: "Pause",
    },
    portuguese: Words {
        title: "Tocador de música",
        songs: "Músicas",
        open: "Abrir",
        empty: "Copie músicas para o cartão",
        example: "À Alegria",
        play: "Tocar",
        pause: "Pausar",
    },
};

const FIRST_VOLUME: u8 = 75;
const VOLUME_STEP: u8 = 25;
/// How far Left and Right go, in microseconds.
const JUMP: i64 = 5_000_000;

#[expect(clippy::large_enum_variant, reason = "there is no heap, and one app is there at a time")]
enum Screen {
    Home,
    Player(Player),
    Problem(Fault),
}

pub struct MusicPlayer {
    screen: Screen,
    /// In the list of the start: the songs on the card, or the example.
    selected: usize,
    volume: u8,
    /// It was opened with a file, so there is nothing to go back to.
    has_no_home: bool,
}

impl MusicPlayer {
    fn load(&mut self, file: Option<Line>, with: &mut With<'_>) -> Change {
        self.screen = match Song::open(file, with.files) {
            Ok(song) => Screen::Player(Player::new(song, self.volume)),
            Err(fault) => Screen::Problem(fault),
        };
        self.with_player(with, |player, with| player.play(with.now, with.files, with.sound));
        Change::Opened
    }

    /// Does this with the song. When the card has no more of it, that is what the screen says next.
    fn with_player<T>(
        &mut self,
        with: &mut With<'_>,
        act: impl FnOnce(&mut Player, &mut With<'_>) -> Result<T, Fault>,
    ) -> Option<T> {
        let Screen::Player(player) = &mut self.screen else { return None };
        match act(player, with) {
            Ok(done) => Some(done),
            Err(fault) => {
                with.sound.stop();
                self.screen = Screen::Problem(fault);
                None
            }
        }
    }

    fn touch_player(&mut self, key: Key, is_first: bool, with: &mut With<'_>) -> Change {
        let done = match key {
            Key::Ok if is_first => self.with_player(with, |player, with| {
                if player.is_playing {
                    player.pause(with.sound);
                    return Ok(());
                }
                player.play(with.now, with.files, with.sound)
            }),
            Key::Up | Key::Down => {
                let most = 100 - VOLUME_STEP;
                self.volume = match key {
                    Key::Up => self.volume.min(most) + VOLUME_STEP,
                    _ => self.volume.saturating_sub(VOLUME_STEP),
                };
                let volume = self.volume;
                self.with_player(with, |player, _| {
                    player.volume = volume;
                    Ok(())
                })
            }
            Key::Left | Key::Right => self.with_player(with, |player, with| {
                let was_playing = player.is_playing;
                let by = if key == Key::Right { JUMP } else { -JUMP };
                player.jump(by, with.now, with.files, with.sound)?;
                if was_playing { player.play(with.now, with.files, with.sound) } else { Ok(()) }
            }),
            _ => return Change::Stay,
        };
        if done.is_some() { Change::Moved } else { Change::Opened }
    }
}

fn draw(player: &Player, words: &Words, canvas: &mut Canvas<'_>) {
    let is_portrait = canvas.is_portrait();
    let ok = if player.is_playing { words.pause } else { words.play };
    let mut area = Foot { ok, down: "" }.draw(canvas);
    let volume = Line::from_format(format_args!("{}%", player.volume));

    let name = area.take_top(LINE + 1).inset(1, 1);
    let align = if is_portrait { Align::Center } else { Align::Left };
    canvas.write_lines(name_of(player, words), Area { height: LINE, ..name }, align, Weight::Bold);

    let left = if is_portrait { area.take_top(41) } else { area.take_left(64) };
    draw_piano(canvas, Area { height: 25, ..left }, player.note().and_then(|note| note.key));
    let began = player.began();
    let bar = Area::new(left.x, left.y + 27, left.width, 3);
    let done = (began * 64).checked_div(player.song.tune.microseconds).unwrap_or(0) as i32;
    canvas.fill(Area { y: bar.y + 1, height: 1, ..bar }, Ink::Dark);
    canvas.fill(Area { width: done.clamp(1, bar.width), ..bar }, Ink::Dark);
    let seconds = began / 1_000_000;
    let time = Line::from_format(format_args!("{}:{:02}", seconds / 60, seconds % 60));
    let middle = left.x + left.width / 2;
    beside(canvas, [Key::Left, Key::Right], time.as_str(), middle, left.y + 32, Weight::Regular);

    if is_portrait {
        let place = area.take_bottom(LINE + 1);
        beside(canvas, [Key::Down, Key::Up], volume.as_str(), middle, place.y + 1, Weight::Regular);
    } else {
        // In the strip at the end, where OK has the other side.
        beside(canvas, [Key::Down, Key::Up], volume.as_str(), 24, canvas.height() - 9, Weight::Regular);
        area.take_left(4);
    }
    draw_notes(canvas, area, player);
}

fn name_of<'a>(player: &'a Player, words: &'a Words) -> oxiflipper_design::Label<'a> {
    match player.song.name() {
        Some(name) => Name(name).into(),
        None => words.example.into(),
    }
}

/// One octave, with the key that is down.
fn draw_piano(canvas: &mut Canvas<'_>, area: Area, down: Option<u8>) {
    const WHITE: [u8; 7] = [0, 2, 4, 5, 7, 9, 11];
    /// Each with the white key before it.
    const BLACK: [(u8, i32); 5] = [(1, 0), (3, 1), (6, 3), (8, 4), (10, 5)];
    const WIDE: i32 = 9;
    let down = down.map(|key| key % 12);
    for (semitone, at) in WHITE.iter().zip(0..) {
        let key = Area::new(area.x + at * WIDE, area.y, WIDE + 1, area.height);
        canvas.outline(key);
        if down == Some(*semitone) {
            canvas.fill(key.inset(2, 2), Ink::Dark);
        }
    }
    for (semitone, before) in BLACK {
        let key = Area::new(area.x + (before + 1) * WIDE - 2, area.y, 5, area.height * 3 / 5);
        // White around it keeps it apart from a white key that is down.
        canvas.fill(Area { x: key.x - 1, width: key.width + 2, height: key.height + 1, ..key }, Ink::Clear);
        canvas.fill(Area { height: 1, x: key.x - 1, width: key.width + 2, ..key }, Ink::Dark);
        if down == Some(semitone) {
            canvas.fill(key, Ink::Dark);
        } else {
            canvas.outline(key);
        }
    }
}

/// The last notes with how long each one is, and at the end the one that is on now.
fn draw_notes(canvas: &mut Canvas<'_>, area: Area, player: &Player) {
    let [last, before, first] = player.before;
    let notes = [first, before, last, player.note()];
    let top = area.y + (area.height - notes.len() as i32 * LINE) / 2;
    for (note, at) in notes.iter().zip(0..) {
        let place = Area::new(area.x, top + at * LINE, area.width, LINE);
        let is_now = at == 3;
        if let Some(Note { key, part, dots, .. }) = note {
            let weight = if is_now { Weight::Bold } else { Weight::Regular };
            let name = key.map_or(Line::from_format(format_args!("−")), name_of_key);
            // Nobody writes more than three, and there is no room for them.
            let dots = &"..."[..usize::from(*dots).min(3)];
            let time = Line::from_format(format_args!("1/{part}{dots}"));
            canvas.write(name.as_str(), place.x + 3, place.y + 1, Align::Left, weight);
            canvas.write(time.as_str(), place.right() - 3, place.y + 1, Align::Right, Weight::Regular);
        }
        if is_now && note.is_some() {
            canvas.select(place);
        }
    }
}

impl App for MusicPlayer {
    const ABOUT: About = About {
        id: "music_player",
        name: Both { english: "Music Player", portuguese: "Tocador de música" },
        purpose: Both { english: "Plays songs in FMF and RTTTL", portuguese: "Toca músicas em FMF e RTTTL" },
        group: Group::Media,
        folder: "music_player",
        old_folder: Some("music_player"),
        origin: Origin::Follows {
            source: "https://github.com/flipperdevices/flipperzero-good-faps",
            authors: "Flipper Devices Inc.",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[".fmf", "apps_data/music_player/*.txt"];

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: SONGS, steps: &[] },
        Scene { name: "the songs", card: SONGS, steps: &[Step::Press(Key::Ok)] },
        Scene {
            name: "a song that plays",
            card: SONGS,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok), Step::Wait(1400)],
        },
        Scene { name: "a black key", card: SONGS, steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)] },
        Scene {
            name: "the example, paused and quiet",
            card: Card::Out,
            steps: &[
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
                Step::Press(Key::Right),
                Step::Press(Key::Down),
                Step::Press(Key::Down),
                Step::Press(Key::Ok),
            ],
        },
        Scene {
            name: "a song in the format of phones",
            card: SONGS,
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Down), Step::Press(Key::Ok)],
        },
        Scene { name: "no songs yet", card: Card::In(&[]), steps: &[Step::Press(Key::Ok)] },
        Scene { name: "no card", card: Card::Out, steps: &[Step::Press(Key::Ok)] },
        Scene {
            name: "a file that is no song",
            card: Card::In(&[("Shopping.txt", "Milk, bread and eggs\n")]),
            steps: &[Step::Press(Key::Ok), Step::Press(Key::Ok)],
        },
    ];

    fn open(file: Option<&str>, with: &mut With<'_>) -> Self {
        let has_no_home = file.is_some();
        let mut app = Self { screen: Screen::Home, selected: 0, volume: FIRST_VOLUME, has_no_home };
        if let Some(file) = file {
            app.load(Some(Line::from_format(format_args!("{file}"))), with);
        }
        app
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        match &self.screen {
            Screen::Home => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match at {
                        0 => Row::new(words.songs, Action::press(words.open)).icon(Icon::Folder),
                        _ => Row::new(words.example, Action::press(words.play)).icon(Icon::Sound),
                    });
                };
                let list = List { count: 2, selected: self.selected, row: &row, empty: None };
                show(&View::new(words.title, Content::List(list)));
            }
            Screen::Player(player) => {
                show(&View::new(name_of(player, words), Content::Drawing(&|canvas| draw(player, words, canvas))));
            }
            Screen::Problem(fault) => show(&View::new(words.title, Content::Message(fault.message(language)))),
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        match (&self.screen, touch) {
            (Screen::Home, _) if is_ok && self.selected == 0 => {
                let words = WORDS.of(with.language);
                Change::Ask(Ask::File { title: words.songs, ends: "", empty: words.empty })
            }
            (Screen::Home, _) if is_ok => self.load(None, with),
            (Screen::Home, _) => {
                self.selected = step(self.selected, 2, touch);
                Change::Moved
            }
            (Screen::Player(_), Touch::Press(key)) => self.touch_player(key, true, with),
            (Screen::Player(_), Touch::Repeat(key)) => self.touch_player(key, false, with),
            _ => Change::Stay,
        }
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        with.sound.stop();
        if self.has_no_home || matches!(self.screen, Screen::Home) {
            return None;
        }
        self.screen = Screen::Home;
        Some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        match answer {
            Answer::File(file) => self.load(Some(file.clone()), with),
            _ => Change::Returned,
        }
    }

    fn wakes(&self) -> Option<u32> {
        match &self.screen {
            Screen::Player(player) => player.wakes(),
            _ => None,
        }
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        match self.with_player(with, |player, with| player.go_on(with.now, with.files, with.sound)) {
            Some(true) => Change::Progress,
            Some(false) => Change::Stay,
            None => Change::Opened,
        }
    }

    /// It is silent under whatever else is on the screen, so it waits there for the person.
    fn pause(&mut self, with: &mut With<'_>) {
        if let Screen::Player(player) = &mut self.screen {
            player.pause(with.sound);
        }
    }
}

const SONGS: Card = Card::In(&[
    (
        "Elise.fmf",
        "Filetype: Flipper Music Format\nVersion: 0\nBPM: 70\nDuration: 16\nOctave: 5\nNotes: \
            E, D#, E, D#, E, B4, D, C, 8A4., C4, E4, A4, 8B4., E4, G#4, B4, 8C., E4, E, D#, E, D#, E, B4, D, C, 8A4.\n",
    ),
    ("Rings.txt", "Rings:d=16,o=6,b=140:c,e,c,e,c,e,4p,c,e,c,e,c,e,2p\n"),
]);

#[cfg(test)]
mod tests;
