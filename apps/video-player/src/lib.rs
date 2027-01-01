// SPDX-License-Identifier: GPL-3.0-only

//! Shows the videos of the card, with their sound and of any length. The files are the .bnd of Momentum's Video Player.

#![no_std]
#![forbid(unsafe_code)]

mod draw;
mod example;
mod icon;
mod reel;
mod words;

#[cfg(test)]
mod tests;

use oxiflipper_design::{
    Action, Canvas, Content, Detail, Icon, Key, Line, List, Message, Name, Page, Picture, Question, Row, Scroll, Touch,
    Turn, View, step,
};
use oxiflipper_files::Kind;
use oxiflipper_kit::{
    About, Answer, App, Ask, Both, Card, Change, Group, Language, License, Origin, Scene, Step, With, name_of,
};
use oxiflipper_player::{Kept, Mark, time};

use draw::Player;
use reel::{LOUDEST, Reel, Wrong};
use words::{WORDS, Words};

const ENDS: &str = ".bnd";
/// How long the place and the loudness stay over the picture after a key, in milliseconds.
const LOOK: u32 = 1_500;
/// Momentum's player keeps nothing, and always begins as loud as it can.
static KEPT: Kept<1> = Kept {
    kind: Kind { name: "Oxiflipper Video Player Settings", versions: 1..=1, kind: () },
    names: ["Volume"],
    first: [LOUDEST],
};

pub struct VideoPlayer {
    screen: Screen,
    home: usize,
    film: Film,
    /// There is one in `film`.
    has_film: bool,
    volume: u8,
    /// What the card has of it.
    saved: u8,
    /// In portrait, whether a wide video has the whole display and lies along it.
    is_whole: bool,
    /// Which list the last video came from.
    is_from_card: bool,
    /// It was opened with a file, so there is no first screen to go back to.
    has_no_home: bool,
}

enum Screen {
    Home,
    How(Scroll),
    Player,
    /// The answers are to play it again and to look for another.
    Over {
        selected: usize,
    },
    Problem(Wrong),
}

/// The video that is open.
struct Film {
    file: Line,
    reel: Reel,
    wakes: u32,
    /// Until when the place and the loudness lie over the picture.
    place_until: Option<u32>,
    volume_until: Option<u32>,
}

#[derive(Clone, Copy)]
enum Home {
    GoOn,
    Videos,
    Card,
    How,
}

const HOME: [Home; 4] = [Home::GoOn, Home::Videos, Home::Card, Home::How];

impl Film {
    const NONE: Self = Self { file: Line::EMPTY, reel: Reel::EMPTY, wakes: 0, place_until: None, volume_until: None };

    /// Takes the place of the one that was here, when it is a video. All of it is too large to be there twice.
    fn open(&mut self, file: &str, with: &mut With<'_>) -> Result<(), Wrong> {
        self.reel.open(with.files, file)?;
        self.reel.go_to(0, file, with);
        self.file = Line::from_format(format_args!("{file}"));
        (self.wakes, self.place_until, self.volume_until) = (with.now, None, None);
        Ok(())
    }

    fn play(&mut self, with: &mut With<'_>) {
        self.wakes = with.now;
        self.reel.play(with);
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.reel.pause(self.file.as_str(), with);
    }

    /// Goes a fiftieth of the video back or forward. In Momentum a tap does about as much.
    fn wind(&mut self, is_forward: bool, with: &mut With<'_>) {
        let part = (self.reel.video.frames / 50).max(1);
        let at = self.reel.at();
        let to = if is_forward { at.saturating_add(part) } else { at.saturating_sub(part) };
        self.reel.go_to(to, self.file.as_str(), with);
        self.place_until = Some(with.now.wrapping_add(LOOK));
        self.wakes = with.now;
    }

    /// Takes away what lay over the picture long enough, and says whether there was any.
    fn clear(&mut self, now: u32) -> bool {
        let mut has_changed = false;
        for until in [&mut self.place_until, &mut self.volume_until] {
            if until.take_if(|until| now.wrapping_sub(*until).cast_signed() >= 0).is_some() {
                has_changed = true;
            }
        }
        has_changed
    }
}

impl VideoPlayer {
    fn film(&self) -> Option<&Film> {
        self.has_film.then_some(&self.film)
    }

    fn film_mut(&mut self) -> Option<&mut Film> {
        self.has_film.then_some(&mut self.film)
    }

    fn load(&mut self, file: &str, with: &mut With<'_>) -> Change {
        self.screen = match self.film.open(file, with) {
            Ok(()) => {
                self.film.play(with);
                (self.has_film, self.home) = (true, 0);
                Screen::Player
            }
            Err(wrong) => Screen::Problem(wrong),
        };
        Change::Opened
    }

    fn again(&mut self, from: Option<u32>, with: &mut With<'_>) -> Change {
        let Some(film) = self.film_mut() else { return Change::Stay };
        if let Some(from) = from {
            film.reel.go_to(from, film.file.as_str(), with);
        }
        film.play(with);
        self.screen = Screen::Player;
        Change::Opened
    }

    fn stop(&mut self, with: &mut With<'_>) {
        if let Some(film) = self.film_mut() {
            film.pause(with);
        }
        // What it could not save is not worth an interruption.
        if self.volume != self.saved && KEPT.save(with.files, [self.volume]).is_ok() {
            self.saved = self.volume;
        }
    }

    fn rows(&self) -> &'static [Home] {
        if self.has_film { &HOME } else { &HOME[1..] }
    }

    fn browse(&mut self, is_from_card: bool, words: &'static Words) -> Change {
        self.is_from_card = is_from_card;
        Change::Ask(if is_from_card {
            let at = self.film().map(|film| film.file.clone());
            Ask::Browse { title: words.card, ends: &[ENDS], empty: words.nothing, top: "/ext", at }
        } else {
            Ask::File { title: words.videos, ends: ENDS, empty: words.no_videos }
        })
    }

    fn touch_home(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let words = WORDS.of(with.language);
        let rows = self.rows();
        match rows.get(self.home) {
            Some(Home::GoOn) if is_ok => self.again(None, with),
            Some(Home::Videos) if is_ok => self.browse(false, words),
            Some(Home::Card) if is_ok => self.browse(true, words),
            Some(Home::How) if is_ok => {
                self.screen = Screen::How(Scroll::default());
                Change::Opened
            }
            _ => {
                self.home = step(self.home, rows.len(), touch);
                Change::Moved
            }
        }
    }

    fn touch_player(&mut self, touch: Touch, with: &mut With<'_>) -> Change {
        let Some(film) = self.has_film.then_some(&mut self.film) else { return Change::Stay };
        let can_turn = with.turn == Turn::Portrait && film.reel.video.is_wide();
        if can_turn && touch == Touch::Hold(Key::Ok) {
            self.is_whole = !self.is_whole;
            return Change::Moved;
        }
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Change::Stay };
        // The person turned the device to see it, and the keys with it.
        let key = if can_turn && self.is_whole { with.turn.pressed(key) } else { key };
        match key {
            Key::Up | Key::Down => {
                self.volume =
                    if key == Key::Up { (self.volume + 1).min(LOUDEST) } else { self.volume.saturating_sub(1) };
                film.volume_until = Some(with.now.wrapping_add(LOOK));
                film.wakes = with.now;
            }
            Key::Left => film.wind(false, with),
            Key::Right => film.wind(true, with),
            Key::Ok if matches!(touch, Touch::Repeat(_)) => return Change::Stay,
            Key::Ok if film.reel.is_playing() => film.pause(with),
            Key::Ok => film.play(with),
            Key::Back => return Change::Stay,
        }
        Change::Moved
    }

    fn show_home(&self, words: &Words, show: &mut dyn FnMut(&View<'_>)) {
        let rows = self.rows();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match rows[at] {
            Home::GoOn => {
                let Some(film) = self.film() else { return };
                let name = Name(name_of(film.file.as_str(), ENDS));
                let at = time(film.reel.video.seconds(film.reel.at()));
                show(
                    Row::new(name, Action::press(words.go_on))
                        .icon(Icon::Play)
                        .detail(Detail::Text(at.as_str().into())),
                );
            }
            Home::Videos => show(Row::new(words.videos, Action::press(words.open)).icon(Icon::Tv)),
            Home::Card => show(Row::new(words.card, Action::press(words.open)).icon(Icon::SdCard)),
            Home::How => show(Row::new(words.help, Action::press(words.read)).icon(Icon::Info)),
        };
        let list = List { count: rows.len(), selected: self.home, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }
}

impl App for VideoPlayer {
    const ABOUT: About = About {
        id: "video_player",
        name: Both { english: "Video Player", portuguese: "Tocador de vídeo" },
        purpose: Both {
            english: "Shows the videos of the card, with their sound",
            portuguese: "Mostra os vídeos do cartão, com o som deles",
        },
        group: Group::Media,
        folder: "video_player",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/LTVA1/flipper_video_player",
            authors: "LTVA1",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const OPENS: &'static [&'static str] = &[ENDS];

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: FILMS, steps: &[] },
        Scene { name: "the videos", card: FILMS, steps: &[OK] },
        Scene { name: "a video that plays", card: FILMS, steps: &[OK, OK, Step::Wait(700)] },
        Scene {
            name: "it goes further and quieter",
            card: FILMS,
            steps: &[OK, OK, Step::Hold(Key::Down), Step::Hold(Key::Right), Step::Hold(Key::Down)],
        },
        Scene { name: "in its pause", card: FILMS, steps: &[OK, OK, OK] },
        Scene { name: "over the whole display", card: FILMS, steps: &[OK, OK, WHOLE, Step::Wait(700)] },
        Scene {
            name: "it goes further there",
            card: FILMS,
            steps: &[OK, OK, WHOLE, Step::Hold(Key::Left), Step::Press(Key::Down)],
        },
        Scene { name: "to go on with it", card: FILMS, steps: &[OK, OK, Step::Press(Key::Back)] },
        Scene { name: "at its end", card: FILMS, steps: &[OK, OK, Step::Wait(5_000)] },
        Scene { name: "how to make one", card: FILMS, steps: &[Step::Press(Key::Up), OK] },
        Scene { name: "a file that is not one", card: OTHER, steps: &[OK, OK] },
        Scene { name: "one that is too large", card: LARGE, steps: &[OK, OK] },
        Scene { name: "one with no frame", card: EMPTY, steps: &[OK, OK] },
        Scene { name: "none yet", card: Card::In(&[]), steps: &[OK] },
        Scene { name: "no card", card: Card::Out, steps: &[OK] },
        Scene { name: "the card is pulled out", card: FILMS, steps: &[OK, OK, Step::PullCard, Step::Wait(4_000)] },
    ];

    const CLOSED: Option<Self> = Some(Self {
        screen: Screen::Home,
        home: 0,
        film: Film::NONE,
        has_film: false,
        volume: LOUDEST,
        saved: LOUDEST,
        is_whole: false,
        is_from_card: false,
        has_no_home: false,
    });

    fn begin(&mut self, file: Option<&str>, with: &mut With<'_>) {
        let volume = KEPT.read(with.files)[0].min(LOUDEST);
        (self.volume, self.saved, self.has_no_home) = (volume, volume, file.is_some());
        if let Some(file) = file {
            self.load(file, with);
        }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let name = self.film().map_or("", |film| name_of(film.file.as_str(), ENDS));
        match (&self.screen, self.film()) {
            (Screen::Home, _) => self.show_home(words, show),
            (Screen::How(scroll), _) => {
                show(&View::new(words.help, Content::Page(Page::new(words.how, scroll))));
            }
            (Screen::Player, Some(film)) => {
                let plays = film.reel.is_playing();
                let player = Player {
                    name,
                    video: &film.reel.video,
                    bits: film.reel.bits(),
                    at: film.reel.at(),
                    mark: if plays { Mark::Playing } else { Mark::Paused },
                    volume: self.volume,
                    shows_place: !plays || film.place_until.is_some(),
                    shows_volume: film.volume_until.is_some(),
                    is_whole: self.is_whole && film.reel.video.is_wide(),
                    hint: words.whole,
                };
                show(&View::new(Name(name), Content::Drawing(&|canvas: &mut Canvas<'_>| player.draw(canvas))));
            }
            (Screen::Player, None) => {}
            (Screen::Over { selected }, _) => {
                let answers = [Action::press(words.again), Action::press(words.other)];
                let question = Question {
                    icon: Icon::Tv,
                    thing: Name(name),
                    words: "",
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                show(&View::new(words.over, Content::Question(question)));
            }
            (Screen::Problem(wrong), _) => {
                let [heading, body] = match wrong {
                    Wrong::Card(trouble) => {
                        return show(&View::new(words.title, Content::Message(trouble.message(language))));
                    }
                    Wrong::NotVideo => words.not_video,
                    Wrong::TooLarge => words.too_large,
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
            Screen::How(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            Screen::Player => self.touch_player(touch, with),
            Screen::Over { selected: 0 } if is_ok => self.again(Some(0), with),
            Screen::Over { .. } if is_ok => self.browse(self.is_from_card, WORDS.of(with.language)),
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
        if let (Screen::Over { .. }, true) = (&self.screen, self.has_film) {
            let film = &mut self.film;
            // The first screen offers it from its start.
            film.reel.go_to(0, film.file.as_str(), with);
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
        let film = self.film()?;
        let looks = film.place_until.is_some() || film.volume_until.is_some();
        (film.reel.is_playing() || looks).then_some(film.wakes)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        let Some(film) = self.has_film.then_some(&mut self.film) else { return Change::Stay };
        film.wakes = with.now.wrapping_add(film.reel.pace());
        let has_cleared = film.clear(with.now);
        if film.reel.is_playing() {
            match film.reel.is_over(with.now) {
                Ok(false) => {}
                Ok(true) => {
                    film.reel.stop(with);
                    self.screen = Screen::Over { selected: 0 };
                    return Change::Opened;
                }
                Err(trouble) => {
                    film.reel.stop(with);
                    self.has_film = false;
                    self.screen = Screen::Problem(Wrong::Card(trouble));
                    return Change::Opened;
                }
            }
        }
        film.reel.read_ahead(film.file.as_str(), with);
        if film.reel.turn(with.now) || has_cleared { Change::Progress } else { Change::Stay }
    }

    fn samples(&mut self, into: &mut [i16], with: &mut With<'_>) -> usize {
        let volume = self.volume;
        self.film_mut().map_or(0, |film| film.reel.give(into, volume, film.file.as_str(), with))
    }

    fn pause(&mut self, with: &mut With<'_>) {
        self.stop(with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        self.stop(with);
    }

    fn keeps_light(&self) -> bool {
        self.film().is_some_and(|film| film.reel.is_playing())
    }
}

const OK: Step = Step::Press(Key::Ok);
/// In portrait. In landscape it has the whole display from the start.
const WHOLE: Step = Step::Hold(Key::Ok);

const FILMS: Card = Card::In(&[("Ball.bnd", example::BALL), ("Trip.bnd", example::BALL)]);
const OTHER: Card = Card::In(&[("Film.bnd", "This is what a text looks like")]);
const LARGE: Card = Card::In(&[("Wall.bnd", "BND!VID\x01\x28\0\0\0\x66\0\0\x04\x60\x78")]);
const EMPTY: Card = Card::In(&[("Cut.bnd", "BND!VID\x01\x28\0\0\0\x66\0\0\x04\x40\x78")]);
