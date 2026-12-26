// SPDX-License-Identifier: GPL-3.0-only

//! Shows the bytes of a file of any size: where each is, what it is, and the letter it would be.

#![no_std]
#![forbid(unsafe_code)]

mod icon;

use oxiflipper_design::{Action, Area, Canvas, Icon, Key, Row, Touch, Turn};
use oxiflipper_kit::{About, Answer, Both, Card, Change, Group, Language, License, Origin, Scene, Step, Trouble, With};
use oxiflipper_viewer::{
    BAR, Document, Next, Pager, Problem, Rows, Viewer, Viewing, ask_address, ask_percent, draw_bar, draw_bytes,
    place_of,
};

pub type HexViewer = Viewing<Hex>;

pub struct Hex {
    pager: Pager,
}

#[derive(Clone, Copy)]
pub enum Choice {
    GoToPart,
    GoToAddress,
}

struct Words {
    go_to_part: &'static str,
    go_to_address: &'static str,
}

const WORDS: &Both<Words> = &Both {
    english: Words { go_to_part: "Go to %", go_to_address: "Address" },
    portuguese: Words { go_to_part: "Ir para %", go_to_address: "Endereço" },
};

fn rows(is_portrait: bool) -> Rows {
    Rows::within(if is_portrait { 128 } else { 64 }, is_portrait)
}

/// The first of the bytes in sight this far into the file, when this many rows are. As in Momentum's app 100 is the
/// last page, and not what comes after it.
pub fn part_at(percent: i32, size: u32, shown: u32) -> u32 {
    let hidden = size.div_ceil(4).saturating_sub(shown);
    (percent.clamp(0, 100) as u64 * u64::from(hidden) / 100) as u32 * 4
}

impl Hex {
    fn go_to(&mut self, at: u32, document: &mut Document, with: &mut With<'_>) -> Result<(), Trouble> {
        self.pager.go_to(at, &rows(with.turn == Turn::Portrait), document, with.files)
    }
}

impl Viewer for Hex {
    const ABOUT: About = About {
        id: "hex_viewer",
        name: Both { english: "Hex Viewer", portuguese: "Leitor hex" },
        purpose: Both { english: "Shows the bytes of any file", portuguese: "Mostra os bytes de qualquer arquivo" },
        group: Group::Tools,
        folder: "hex_viewer",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/hex_viewer",
            authors: "Roman Shchekin (QtRoS)",
            license: License::Mit,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    const SCENES: &'static [Scene] = SCENES;
    const INVITE: Both<&'static str> =
        Both { english: "Choose any file on the SD card", portuguese: "Escolha um no cartão SD" };
    type Choice = Choice;

    fn new(_options: u32) -> Self {
        Self { pager: Pager::default() }
    }

    fn open(&mut self, place: u32, document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        Ok(self.go_to(place, document, with)?)
    }

    fn place(&self) -> u32 {
        self.pager.top()
    }

    fn draw(&self, document: &Document, _language: Language, canvas: &mut Canvas<'_>) {
        let (rows, top) = (rows(canvas.is_portrait()), self.pager.top());
        let height = rows.height() * rows.count as i32;
        let place = Area::new(1, (canvas.height() - height) / 2, canvas.width() - BAR - 1, height);
        draw_bytes(&mut canvas.part(place), document, rows, top, None);
        draw_bar(canvas, top, self.pager.sees_until(&rows, document), document.size());
    }

    fn touch(&mut self, touch: Touch, document: &mut Document, with: &mut With<'_>) -> Result<Option<Change>, Problem> {
        if !matches!(touch, Touch::Press(Key::Up | Key::Down | Key::Left | Key::Right) | Touch::Repeat(_)) {
            return Ok(None);
        }
        self.pager.touch(touch, &rows(with.turn == Turn::Portrait), document, with.files)?;
        Ok(Some(Change::Stay))
    }

    fn choices(&self) -> &'static [Choice] {
        &[Choice::GoToPart, Choice::GoToAddress]
    }

    fn row(&self, choice: Choice, language: Language) -> Row<'static> {
        let words = WORDS.of(language);
        let name = match choice {
            Choice::GoToPart => words.go_to_part,
            Choice::GoToAddress => words.go_to_address,
        };
        Row::of(Action::press(name)).icon(Icon::Move)
    }

    fn choose(&mut self, choice: Choice, document: &mut Document, with: &mut With<'_>) -> Result<Next, Problem> {
        let (top, size) = (self.pager.top(), document.size());
        Ok(Next::Ask(match choice {
            Choice::GoToPart => {
                let shown = rows(with.turn == Turn::Portrait).count * 4;
                ask_percent(top, size.saturating_sub(shown), with.language)
            }
            Choice::GoToAddress => ask_address(top, size, with.language),
        }))
    }

    fn answered(&mut self, answer: Answer<'_>, document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        let place = match answer {
            Answer::Number(percent) => part_at(percent, document.size(), rows(with.turn == Turn::Portrait).count),
            Answer::Hex(address) => place_of(address),
            _ => return Ok(()),
        };
        Ok(self.go_to(place, document, with)?)
    }
}

const OPEN: Step = Step::Press(Key::Ok);

const TAG: &str = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: NTAG/Ultralight\nUID: 04 5A 1C B2 7F 61 80\n\
ATQA: 00 44\nSAK: 00\n";
const CARD: Card = Card::In(&[("/ext/Badge.nfc", TAG)]);

const SCENES: &[Scene] = &[
    Scene { name: "as it opens", card: CARD, steps: &[] },
    Scene { name: "a file", card: CARD, steps: &[OPEN] },
    Scene { name: "a page further", card: CARD, steps: &[OPEN, Step::Press(Key::Right)] },
    Scene { name: "the menu", card: CARD, steps: &[OPEN, OPEN] },
    Scene { name: "how far to go", card: CARD, steps: &[OPEN, OPEN, OPEN] },
    Scene { name: "its end", card: CARD, steps: &[OPEN, OPEN, OPEN, Step::Type("100")] },
    Scene { name: "an address to go to", card: CARD, steps: &[OPEN, OPEN, Step::Press(Key::Down), OPEN] },
    Scene { name: "about the file", card: CARD, steps: &[OPEN, OPEN, Step::Press(Key::Up), OPEN] },
    Scene {
        name: "a small file",
        card: Card::In(&[("/ext/small.bin", "\u{0}\u{1}@W\u{7f}\u{e9}M%m")]),
        steps: &[OPEN],
    },
    Scene { name: "nothing in it", card: Card::In(&[("/ext/empty.bin", "")]), steps: &[OPEN] },
    Scene { name: "no file open", card: CARD, steps: &[Step::Press(Key::Back)] },
    Scene { name: "the card pulled out", card: CARD, steps: &[Step::PullCard, OPEN] },
];
