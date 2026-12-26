// SPDX-License-Identifier: GPL-3.0-only

//! Changes the bytes of a file of any size, in their place. It adds none and takes none away.

#![no_std]
#![forbid(unsafe_code)]

mod icon;
mod page;
mod words;

use oxiflipper_design::{Action, Canvas, Detail, Icon, Key, Line, Row, Touch, Turn};
use oxiflipper_kit::{
    About, Answer, Ask, Both, Bytes, Card, Change, Group, Language, Origin, Right, Rights, Scene, Step, Trouble, With,
};
use oxiflipper_viewer::{
    Document, Flow as _, Next, Pager, Problem, Viewer, Viewing, ask_address, ask_percent, part_of, place_of, row_of,
};

use page::{Page, Pointer};
use words::{TOO_LONG, WORDS};

pub type HexEditor = Viewing<Editor>;

/// As many letters as a person types at once, and the most bytes that they take.
const LETTERS: usize = 64;
const MOST: usize = 4 * LETTERS;

pub struct Editor {
    pager: Pager,
    /// The byte that is selected. There is always one, because an empty file does not open.
    at: u32,
    /// What it is to become, while the person changes it. Nothing is written until they say so.
    draft: Option<u8>,
    is_text: bool,
    last: Option<Changed>,
    /// What the question on the screen is for.
    asked: Asked,
}

/// What was there before the last change.
struct Changed {
    at: u32,
    bytes: [u8; MOST],
    count: usize,
}

#[derive(Clone, Copy)]
enum Asked {
    Bytes,
    Place,
}

#[derive(Clone, Copy)]
pub enum Choice {
    TypeBytes,
    TypeText,
    Undo,
    AsText,
    GoToPart,
    GoToAddress,
}

/// Whether nothing says that a file is something else than text.
fn is_text(document: &Document) -> bool {
    document.bytes(0, 512).iter().all(|byte| matches!(byte, b'\t' | b'\n' | b'\r' | 0x1b | b' '..=b'~' | 0x80..))
}

impl Editor {
    fn page(&self, turn: Turn) -> Page {
        Page::held(self.is_text, turn)
    }

    fn go_to(&mut self, at: u32, document: &mut Document, with: &mut With<'_>) -> Result<(), Trouble> {
        self.at = at.min(document.size() - 1);
        self.pager.go_to(self.at, &self.page(with.turn), document, with.files)
    }

    fn move_pointer(&mut self, key: Key, document: &mut Document, with: &mut With<'_>) -> Result<(), Trouble> {
        let (page, last) = (self.page(with.turn), document.size() - 1);
        self.at = match key {
            Key::Left => self.at.saturating_sub(1),
            Key::Right => (self.at + 1).min(last),
            Key::Up | Key::Down => {
                let row = row_of(self.at, &page, document, with.files)?;
                let other = if key == Key::Down {
                    page.end(document, row)
                } else {
                    row.checked_sub(1).map_or(Ok(0), |before| row_of(before, &page, document, with.files))?
                };
                if other > last {
                    return Ok(());
                }
                document.look(other, with.files)?;
                // A shorter row is entered at its end.
                (other + (self.at - row)).min(page.end(document, other).saturating_sub(1)).min(last)
            }
            Key::Ok | Key::Back => return Ok(()),
        };
        self.pager.show(self.at, &page, document, with.files)
    }

    /// Writes this from a place on. What was there can be put back, also when the card did only a part of it.
    fn write(&mut self, at: u32, new: &[u8], document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        document.look(at, with.files)?;
        let old = document.bytes(at, at.saturating_add(new.len() as u32));
        if old.len() < new.len() || new.len() > MOST {
            return Err(Problem::Said(TOO_LONG));
        }
        if old != new {
            let mut before = Changed { at, bytes: [0; MOST], count: new.len() };
            before.bytes[..new.len()].copy_from_slice(old);
            self.last = Some(before);
            document.write(at, new, with.files)?;
        }
        document.look(self.pager.top(), with.files)?;
        Ok(())
    }

    /// The pointer goes to what comes after it, for whoever goes on.
    fn type_over(&mut self, new: &[u8], document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        self.write(self.at, new, document, with)?;
        self.at = self.at.saturating_add(new.len() as u32).min(document.size() - 1);
        Ok(self.pager.show(self.at, &self.page(with.turn), document, with.files)?)
    }

    fn undo(&mut self, document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        let Some(last) = self.last.take() else { return Ok(()) };
        let (at, done) = (last.at, self.write(last.at, &last.bytes[..last.count], document, with));
        // What was put back is not another change, and what was not can be tried again.
        self.last = done.is_err().then_some(last);
        done?;
        Ok(self.go_to(at, document, with)?)
    }
}

impl Viewer for Editor {
    const ABOUT: About = About {
        id: "hex_editor",
        name: Both { english: "Hex Editor", portuguese: "Editor hex" },
        purpose: Both { english: "Changes the bytes of any file", portuguese: "Muda os bytes de qualquer arquivo" },
        group: Group::Tools,
        folder: "hex_editor",
        old_folder: None,
        origin: Origin::Behavior {
            source: "https://github.com/Next-Flip/Momentum-Apps/tree/dev/hex_editor",
            authors: "dunaevai135",
        },
    };
    const RIGHTS: Rights = Rights::NONE.with(Right::Write);
    const ICON: oxiflipper_design::Drawing<'static> = icon::ICON;
    const SCENES: &'static [Scene] = SCENES;
    const INVITE: Both<&'static str> =
        Both { english: "Choose any file on the SD card", portuguese: "Escolha um no cartão SD" };
    type Choice = Choice;

    fn new(_options: u32) -> Self {
        Self { pager: Pager::default(), at: 0, draft: None, is_text: false, last: None, asked: Asked::Bytes }
    }

    fn open(&mut self, place: u32, document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        (self.draft, self.last, self.is_text) = (None, None, is_text(document));
        Ok(self.go_to(place, document, with)?)
    }

    fn place(&self) -> u32 {
        self.at
    }

    fn draw(&self, document: &Document, language: Language, canvas: &mut Canvas<'_>) {
        let pointer = Pointer { at: self.at, draft: self.draft };
        Page::new(self.is_text, canvas.is_portrait()).draw(document, self.pager, pointer, WORDS.of(language), canvas);
    }

    fn touch(&mut self, touch: Touch, document: &mut Document, with: &mut With<'_>) -> Result<Option<Change>, Problem> {
        match (touch, self.draft) {
            (Touch::Press(Key::Ok), Some(draft)) => {
                self.draft = None;
                self.write(self.at, &[draft], document, with)?;
                // It may be the end of a line now, or not one any more.
                self.pager.show(self.at, &self.page(with.turn), document, with.files)?;
                Ok(Some(Change::Keys))
            }
            (Touch::Press(Key::Ok), None) => {
                self.draft = document.byte(self.at);
                Ok(Some(Change::Keys))
            }
            // Over what is half changed there is no menu.
            (Touch::Hold(Key::Ok), Some(_)) => Ok(Some(Change::Stay)),
            (Touch::Press(key) | Touch::Repeat(key), Some(draft)) => {
                // As in Momentum's app one press is one, and a key that stays down goes by 4. Up and Down are the first
                // digit, so no byte is far away.
                let by = if matches!(touch, Touch::Repeat(_)) { 4 } else { 1 };
                self.draft = Some(match key {
                    Key::Right => draft.wrapping_add(by),
                    Key::Left => draft.wrapping_sub(by),
                    Key::Up => draft.wrapping_add(16),
                    Key::Down => draft.wrapping_sub(16),
                    Key::Ok | Key::Back => draft,
                });
                Ok(Some(Change::Moved))
            }
            (Touch::Press(key) | Touch::Repeat(key), None) => {
                self.move_pointer(key, document, with)?;
                Ok(Some(Change::Moved))
            }
            _ => Ok(None),
        }
    }

    fn back(&mut self) -> bool {
        self.draft.take().is_some()
    }

    fn choices(&self) -> &'static [Choice] {
        const ALL: &[Choice] =
            &[Choice::Undo, Choice::TypeBytes, Choice::TypeText, Choice::AsText, Choice::GoToPart, Choice::GoToAddress];
        if self.last.is_some() { ALL } else { &ALL[1..] }
    }

    fn row(&self, choice: Choice, language: Language) -> Row<'static> {
        let words = WORDS.of(language);
        let row = |name, icon| Row::of(Action::press(name)).icon(icon);
        match choice {
            Choice::TypeBytes => row(words.type_bytes, Icon::Pencil),
            Choice::TypeText => row(words.type_text, Icon::Keyboard),
            Choice::Undo => row(words.undo, Icon::Turn),
            Choice::AsText => Row::new(words.as_text, Action::press(words.change))
                .icon(Icon::Eye)
                .detail(Detail::Switch(self.is_text)),
            Choice::GoToPart => row(words.go_to_part, Icon::Move),
            Choice::GoToAddress => row(words.go_to_address, Icon::Move),
        }
    }

    fn choose(&mut self, choice: Choice, document: &mut Document, with: &mut With<'_>) -> Result<Next, Problem> {
        let words = WORDS.of(with.language);
        let left = (document.size() - self.at) as usize;
        Ok(Next::Ask(match choice {
            Choice::TypeBytes => {
                self.asked = Asked::Bytes;
                let bytes = document.byte(self.at).and_then(|byte| Bytes::new(&[byte])).unwrap_or_default();
                Ask::Hex { title: words.bytes_title, least: 1, most: left.min(Bytes::MOST), bytes }
            }
            Choice::TypeText => {
                Ask::Text { title: words.text_title, longest: left.min(LETTERS), text: Line::default() }
            }
            Choice::Undo => {
                self.undo(document, with)?;
                return Ok(Next::File);
            }
            Choice::AsText => {
                self.is_text = !self.is_text;
                self.go_to(self.at, document, with)?;
                return Ok(Next::Menu);
            }
            Choice::GoToPart => ask_percent(self.at, document.size(), with.language),
            Choice::GoToAddress => {
                self.asked = Asked::Place;
                ask_address(self.at, document.size(), with.language)
            }
        }))
    }

    fn answered(&mut self, answer: Answer<'_>, document: &mut Document, with: &mut With<'_>) -> Result<(), Problem> {
        match (answer, self.asked) {
            (Answer::Hex(address), Asked::Place) => Ok(self.go_to(place_of(address), document, with)?),
            (Answer::Hex(bytes), Asked::Bytes) => self.type_over(bytes, document, with),
            (Answer::Text(text), _) => self.type_over(text.as_bytes(), document, with),
            (Answer::Number(percent), _) => Ok(self.go_to(part_of(document.size(), percent), document, with)?),
            _ => Ok(()),
        }
    }
}

const OPEN: Step = Step::Press(Key::Ok);
const MENU: Step = Step::Hold(Key::Ok);

const TAG: &str = "Filetype: Flipper NFC device\nVersion: 4\nDevice type: NTAG/Ultralight\nUID: 04 5A 1C B2 7F 61 80\n\
ATQA: 00 44\nSAK: 00\n";
const CARD: Card = Card::In(&[("/ext/Badge.nfc", TAG)]);
const SMALL: Card = Card::In(&[("/ext/small.bin", "\u{0}\u{1}@W\u{7f}\u{e9}M%m\u{2}\r\n   3")]);

const SCENES: &[Scene] = &[
    Scene { name: "as it opens", card: CARD, steps: &[] },
    Scene { name: "a text", card: CARD, steps: &[OPEN, Step::Press(Key::Down), Step::Press(Key::Right)] },
    Scene {
        name: "a byte that changes",
        card: CARD,
        steps: &[OPEN, Step::Press(Key::Right), OPEN, Step::Press(Key::Up), Step::Press(Key::Right)],
    },
    Scene { name: "a file that is no text", card: SMALL, steps: &[OPEN, Step::Press(Key::Down)] },
    Scene {
        name: "a byte of it that changes",
        card: SMALL,
        steps: &[OPEN, Step::Press(Key::Right), OPEN, Step::Press(Key::Right)],
    },
    Scene { name: "the menu", card: CARD, steps: &[OPEN, MENU] },
    Scene { name: "the menu after a change", card: CARD, steps: &[OPEN, OPEN, Step::Press(Key::Right), OPEN, MENU] },
    Scene { name: "bytes to type", card: CARD, steps: &[OPEN, MENU, OPEN] },
    Scene {
        name: "text that was typed",
        card: CARD,
        steps: &[OPEN, MENU, Step::Press(Key::Down), OPEN, Step::Type("Filename")],
    },
    Scene {
        name: "more than there is room for",
        card: Card::In(&[("/ext/short.txt", "abc")]),
        steps: &[OPEN, MENU, Step::Press(Key::Down), OPEN, Step::Type("não")],
    },
    Scene { name: "nothing in it", card: Card::In(&[("/ext/empty.txt", "")]), steps: &[OPEN] },
    Scene { name: "no file open", card: CARD, steps: &[Step::Press(Key::Back)] },
    Scene {
        name: "the card pulled out",
        card: CARD,
        steps: &[OPEN, OPEN, Step::Press(Key::Right), Step::PullCard, OPEN],
    },
];
