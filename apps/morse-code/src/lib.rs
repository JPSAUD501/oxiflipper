// SPDX-License-Identifier: GPL-3.0-only

//! OK is a Morse key: it is heard for as long as it is down, and what it says is written.

#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

mod code;
mod icon;

use oxiflipper_design::{
    Action, Align, Area, Canvas, Content, Detail, Drawing, Ink, Key, LINE, Line, List, Row, Touch, View, Weight,
    drawing, step, wrap,
};
use oxiflipper_kit::{About, App, Both, Card, Change, Group, Language, Note, Origin, Pitch, Scene, Step, With};
use oxiflipper_tones::beside;

use code::{Hand, Said, Signs};

struct Words {
    title: &'static str,
    dot: &'static str,
    how: &'static str,
    no_letter: &'static str,
    go_on: &'static str,
    erase: &'static str,
    clear: &'static str,
    text: &'static str,
}

const WORDS: Both<Words> = Both {
    english: Words {
        title: "Morse Code",
        dot: "Dot",
        how: "Tap OK for a dot, hold it for a dash",
        no_letter: "No such letter",
        go_on: "Go on",
        erase: "Erase letter",
        clear: "Erase all",
        text: "Written",
    },
    portuguese: Words {
        title: "Código Morse",
        dot: "Ponto",
        how: "Toque OK para ponto, segure para traço",
        no_letter: "Não é uma letra",
        go_on: "Continuar",
        erase: "Apagar letra",
        clear: "Apagar tudo",
        text: "Escrito",
    },
};

const PITCH: Pitch = Pitch::key(60);
const VOLUME_STEP: u8 = 25;
/// How long a dot is, in milliseconds.
const DOT_STEP: u32 = 10;
const LEAST_DOT: u32 = 10;
/// Slower than that nobody keys, and one word takes a minute.
const MOST_DOT: u32 = 1000;
/// As much text as Momentum's app keeps. Here the oldest letter gives its place.
const LONGEST: usize = 64;

const SPEAKER: Drawing = drawing!("...#..." "..##..#" "####.#." "####.#." "####.#." "..##..#" "...#...");

pub struct MorseCode {
    screen: Screen,
    hand: Hand,
    dot: u32,
    volume: u8,
    text: Text,
    /// The last signs that were no letter, until there is one.
    unknown: Option<Signs>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Key,
    Menu { selected: usize },
}

#[derive(Clone, Copy)]
enum Entry {
    GoOn,
    Erase,
    Clear,
}

const MENU: [Entry; 3] = [Entry::GoOn, Entry::Erase, Entry::Clear];

/// Capitals, digits and spaces.
#[derive(Clone, Copy)]
struct Text {
    letters: [u8; LONGEST],
    count: usize,
}

impl Text {
    const EMPTY: Self = Self { letters: [b' '; LONGEST], count: 0 };

    fn as_str(&self) -> &str {
        str::from_utf8(&self.letters[..self.count]).unwrap_or_default()
    }

    fn push(&mut self, letter: char) {
        let Ok(letter) = u8::try_from(letter) else { return };
        if letter == b' ' && matches!(self.letters[..self.count].last(), None | Some(b' ')) {
            return;
        }
        if self.count == LONGEST {
            self.letters.copy_within(1.., 0);
            self.count -= 1;
        }
        self.letters[self.count] = letter;
        self.count += 1;
    }

    /// Takes the last letter, and the space that came after it.
    fn pop(&mut self) {
        self.count = self.as_str().trim_end().len().saturating_sub(1);
    }
}

impl MorseCode {
    /// Writes what the pause until now said. Says whether it was anything.
    fn listen(&mut self, now: u32) -> bool {
        let mut has_said = false;
        while let Some(said) = self.hand.listen(now, self.dot) {
            has_said = true;
            self.unknown = None;
            match said {
                Said::Letter(letter) => self.text.push(letter),
                Said::Space => self.text.push(' '),
                Said::Unknown(signs) => self.unknown = Some(signs),
            }
        }
        has_said
    }

    fn rows(&self) -> &'static [Entry] {
        if self.text.count == 0 { &MENU[..1] } else { &MENU }
    }

    /// The hand leaves the key, and what it said until now is written.
    fn rest(&mut self, with: &mut With<'_>) {
        with.sound.stop();
        self.hand.release(with.now, self.dot);
        self.listen(with.now.wrapping_add(2 * self.dot));
        self.hand.forget();
        self.screen = Screen::Menu { selected: 0 };
    }

    fn draw(&self, words: &Words, canvas: &mut Canvas<'_>) {
        let mut area = canvas.area();
        let dot = Line::from_format(format_args!("{} ms", self.dot));
        let volume = Line::from_format(format_args!("{}%", self.volume));
        if canvas.is_portrait() {
            let middle = area.width / 2;
            canvas.write(words.dot, middle, 2, Align::Center, Weight::Regular);
            beside(canvas, [Key::Left, Key::Right], dot.as_str(), middle, 12, Weight::Bold);
            canvas.draw(&SPEAKER, 2, 25);
            beside(canvas, [Key::Down, Key::Up], volume.as_str(), 37, 25, Weight::Regular);
            let rule = area.take_top(36);
            canvas.rule(rule.height - 1);
        } else {
            canvas.write(words.dot, 2, 2, Align::Left, Weight::Regular);
            let after = 2 + Weight::Regular.width(words.dot);
            beside(canvas, [Key::Left, Key::Right], dot.as_str(), after + 29, 2, Weight::Bold);
            canvas.draw(&SPEAKER, 84, 2);
            beside(canvas, [Key::Down, Key::Up], volume.as_str(), 111, 2, Weight::Regular);
            let rule = area.take_top(13);
            canvas.rule(rule.height - 1);
        }

        let signs = area.take_top(13);
        let is_new = self.text.count == 0 && self.unknown.is_none() && self.hand.signs.is_empty();
        let text = area.inset(2, 1);
        if is_new && !self.hand.is_down() {
            canvas.write_lines(words.how, text, Align::Center, Weight::Regular);
            return;
        }
        let shown = if self.hand.signs.is_empty() { self.unknown } else { Some(self.hand.signs) };
        if let Some(shown) = shown {
            let bottom = draw_signs(canvas, shown, signs);
            if self.hand.signs.is_empty() {
                let mut place = text;
                place.y = bottom + 3;
                place.height = canvas.height() - place.y;
                canvas.write_lines(words.no_letter, place, Align::Center, Weight::Regular);
                return;
            }
        }
        // The last lines of it.
        let lines = wrap(self.text.as_str(), text.width, Weight::Bold);
        let most = (text.height / LINE) as usize;
        let skipped = lines.clone().count().saturating_sub(most);
        for (line, y) in lines.skip(skipped).zip((text.y..).step_by(LINE as usize)) {
            canvas.write(line.trim(), canvas.width() / 2, y, Align::Center, Weight::Bold);
        }
    }
}

/// Draws them in the middle of this place, and says where they end.
fn draw_signs(canvas: &mut Canvas<'_>, signs: Signs, place: Area) -> i32 {
    const TALL: i32 = 5;
    // Eight dashes are as wide as the display held upright.
    let part = if canvas.is_portrait() { 2 } else { 4 };
    let wide = |is_dash: bool| if is_dash { 3 * part } else { part };
    let whole: i32 = signs.iter().map(|is_dash| wide(is_dash) + 2).sum::<i32>() - 2;
    let mut left = place.x + (place.width - whole) / 2;
    let top = place.y + 4;
    for is_dash in signs.iter() {
        canvas.fill(Area::new(left, top, wide(is_dash), TALL), Ink::Dark);
        left += wide(is_dash) + 2;
    }
    top + TALL
}

impl App for MorseCode {
    const ABOUT: About = About {
        id: "morse_code",
        name: Both { english: "Morse Code", portuguese: "Código Morse" },
        purpose: Both { english: "Key Morse code and read it", portuguese: "Bata código Morse e leia o que diz" },
        group: Group::Media,
        folder: "morse_code",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/morse_code",
            authors: "wh00hw, xMasterX",
        },
    };
    const ICON: Option<oxiflipper_design::Drawing<'static>> = Some(icon::ICON);

    const SCENES: &'static [Scene] = &[
        Scene { name: "as it opens", card: Card::Out, steps: &[] },
        Scene { name: "text", card: Card::Out, steps: SOS },
        Scene { name: "more text than fits", card: Card::Out, steps: LONG },
        Scene { name: "signs that are no letter", card: Card::Out, steps: &[DOT, DOT, DASH, DASH, Step::Wait(500)] },
        Scene {
            name: "the menu",
            card: Card::Out,
            steps: &[DASH, Step::Wait(500), DOT, Step::Wait(1000), Step::Press(Key::Back)],
        },
        Scene { name: "the menu with nothing written", card: Card::Out, steps: &[Step::Press(Key::Back)] },
    ];

    fn open(_file: Option<&str>, _with: &mut With<'_>) -> Self {
        Self { screen: Screen::Key, hand: Hand::default(), dot: 150, volume: 75, text: Text::EMPTY, unknown: None }
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let Screen::Menu { selected } = self.screen else {
            let text = Line::from_format(format_args!("{}: {}", words.title, self.text.as_str()));
            return show(&View::new(text.as_str(), Content::Drawing(&|canvas| self.draw(words, canvas))));
        };
        let rows = self.rows();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match rows.get(at) {
                Some(Entry::GoOn) => Row::of(Action::press(words.go_on)),
                Some(Entry::Erase) => Row::of(Action::press(words.erase)),
                Some(Entry::Clear) => Row::of(Action::press(words.clear)),
                None => Row::fact(words.text, "").detail(Detail::Text(self.text.as_str().trim_end().into())),
            });
        };
        let count = rows.len() + usize::from(self.text.count > 0);
        let list = List { count, selected, row: &row, empty: None };
        show(&View::new(words.title, Content::List(list)));
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        if let Screen::Menu { selected } = &mut self.screen {
            if !is_ok {
                *selected = step(*selected, if self.text.count == 0 { 1 } else { MENU.len() + 1 }, touch);
                return Change::Moved;
            }
            match MENU.get(*selected) {
                Some(Entry::GoOn) => {
                    self.screen = Screen::Key;
                    return Change::Opened;
                }
                Some(Entry::Erase) => self.text.pop(),
                Some(Entry::Clear) => self.text = Text::EMPTY,
                None => return Change::Stay,
            }
            if self.text.count == 0 {
                self.screen = Screen::Menu { selected: 0 };
            }
            return Change::Moved;
        }
        match touch {
            Touch::Press(Key::Ok) => {
                self.listen(with.now);
                self.hand.press(with.now);
                self.unknown = None;
                with.sound.play(&[Note::held(PITCH).at(self.volume)]);
            }
            Touch::Release(Key::Ok) => {
                with.sound.stop();
                self.hand.release(with.now, self.dot);
            }
            Touch::Press(Key::Up) => self.volume = (self.volume + VOLUME_STEP).min(100),
            Touch::Press(Key::Down) => self.volume = self.volume.saturating_sub(VOLUME_STEP),
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => self.dot = (self.dot + DOT_STEP).min(MOST_DOT),
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => self.dot = (self.dot - DOT_STEP).max(LEAST_DOT),
            _ => return Change::Stay,
        }
        Change::Progress
    }

    /// The tone lasts as long as the finger is on OK, and that is what tells a dot from a dash.
    fn is_playing(&self) -> bool {
        self.screen == Screen::Key
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        (self.screen == Screen::Key).then(|| {
            self.rest(with);
            Change::Opened
        })
    }

    fn wakes(&self) -> Option<u32> {
        self.hand.wakes(self.dot)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        if self.listen(with.now) { Change::Progress } else { Change::Stay }
    }

    fn pause(&mut self, with: &mut With<'_>) {
        if self.screen == Screen::Key {
            self.rest(with);
        }
    }
}

const DOT: Step = Step::Press(Key::Ok);
const DASH: Step = Step::Hold(Key::Ok);
const SOS: &[Step] = &[DASH, Step::Wait(500), DASH, DASH, DASH];
/// Each press is a letter of its own, because the person looks at it before the next one.
const LONG: &[Step] = &[
    DOT, DASH, DOT, DOT, DASH, DOT, DASH, DASH, DOT, DOT, DOT, DASH, DOT, DASH, DOT, DOT, DASH, DOT, DASH, DASH, DOT,
    DOT, DOT, DASH, DOT, DASH, DOT, DOT, DASH, DOT, DASH, DASH, DOT, DOT, DOT, DASH, DOT, DASH, DOT, DOT, DASH, DOT,
];

#[cfg(test)]
mod tests;
