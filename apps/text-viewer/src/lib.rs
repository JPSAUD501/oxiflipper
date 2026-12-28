// SPDX-License-Identifier: GPL-3.0-only

//! Reads a text file of any size, and looks at every kind of file as if it was one.

#![no_std]
#![forbid(unsafe_code)]

mod icon;
pub mod lines;

use oxiflipper_design::{Action, Canvas, Icon, Key, Row, Touch, Turn};
use oxiflipper_kit::{About, Answer, Both, Card, Change, Group, Language, License, Origin, Scene, Step, Trouble, With};
use oxiflipper_viewer::{Document, Next, Pager, Problem, Viewer, Viewing, ask_percent, part_of};

use lines::Lines;

pub type TextViewer = Viewing<Text>;

pub struct Text {
    pager: Pager,
}

#[derive(Clone, Copy)]
pub enum Choice {
    GoTo,
}

const GO_TO: Both<&str> = Both { english: "Go to %", portuguese: "Ir para %" };

const fn lines(turn: Turn) -> Lines {
    Lines::new(matches!(turn, Turn::Portrait))
}

impl Text {
    fn go_to(&mut self, at: u32, document: &mut Document, with: &mut With<'_>) -> Result<(), Trouble> {
        self.pager.go_to(at, &lines(with.turn), document, with.files)
    }
}

impl Viewer for Text {
    const ABOUT: About = About {
        id: "text_viewer",
        name: Both { english: "Text Viewer", portuguese: "Leitor de texto" },
        purpose: Both { english: "Reads a text file of any size", portuguese: "Lê um texto de qualquer tamanho" },
        group: Group::Tools,
        folder: "text_viewer",
        old_folder: None,
        origin: Origin::Follows {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/text_viewer",
            authors: "kowalski7cc, kyhwana, Willy-JL",
            license: License::Gpl3,
            notice: include_str!("../NOTICE"),
        },
    };
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;

    const OPENS: &'static [&'static str] = &[".txt"];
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
        Lines::new(canvas.is_portrait()).draw(document, self.pager.top(), canvas);
    }

    fn touch(&mut self, touch: Touch, document: &mut Document, with: &mut With<'_>) -> Result<Option<Change>, Problem> {
        let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Ok(None) };
        if key == Key::Ok {
            return Ok(None);
        }
        self.pager.touch(touch, &lines(with.turn), document, with.files)?;
        Ok(Some(Change::Stay))
    }

    fn choices(&self) -> &'static [Choice] {
        &[Choice::GoTo]
    }

    fn row(&self, choice: Choice, language: Language) -> Row<'static> {
        match choice {
            Choice::GoTo => Row::of(Action::press(GO_TO.of(language))).icon(Icon::Move),
        }
    }

    fn choose(&mut self, choice: Choice, document: &mut Document, with: &mut With<'_>) -> Result<Next, Problem> {
        match choice {
            Choice::GoTo => Ok(Next::Ask(ask_percent(self.pager.top(), document.size(), with.language))),
        }
    }

    fn answered(&mut self, answer: Answer<'_>, document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        if let Answer::Number(percent) = answer {
            self.go_to(part_of(document.size(), percent), document, with)?;
        }
        Ok(())
    }
}

const OPEN: Step = Step::Press(Key::Ok);

const STORY: &str = "\u{1b}#\u{1b}cThe lighthouse\n\nNobody had climbed the stairs since the winter. The lamp still \
turned, slow and patient, over a sea with no ships on it.\n\nIn March a letter came. It said only: keep it lit.\n\n\
\u{1b}rM. A.\n\u{1b}*tide 04:12 1.8 m\n\u{1b}*tide 10:40 0.3 m\n\nSo he bought oil, and he waited for the evening.\n";

const CARD: Card = Card::In(&[("/ext/Story.txt", STORY)]);

const SCENES: &[Scene] = &[
    Scene { name: "as it opens", card: CARD, steps: &[] },
    Scene { name: "a text", card: CARD, steps: &[OPEN] },
    Scene { name: "a page further", card: CARD, steps: &[OPEN, Step::Press(Key::Right)] },
    Scene { name: "its end", card: CARD, steps: &[OPEN, OPEN, OPEN, Step::Type("100"), Step::Press(Key::Down)] },
    Scene { name: "the menu", card: CARD, steps: &[OPEN, OPEN] },
    Scene { name: "about the file", card: CARD, steps: &[OPEN, OPEN, Step::Press(Key::Up), OPEN] },
    Scene {
        name: "no spaces to break at",
        card: Card::In(&[(
            "/ext/long.txt",
            "\tkey=0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ\r\nend\r\n",
        )]),
        steps: &[OPEN],
    },
    Scene { name: "nothing in it", card: Card::In(&[("/ext/empty.txt", "")]), steps: &[OPEN] },
    Scene { name: "no file open", card: CARD, steps: &[Step::Press(Key::Back)] },
    Scene { name: "no files", card: Card::In(&[]), steps: &[] },
    Scene { name: "the card pulled out", card: CARD, steps: &[Step::PullCard, OPEN] },
];
