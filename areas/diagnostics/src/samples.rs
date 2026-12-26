// SPDX-License-Identifier: GPL-3.0-only

//! The ways a text can be shown, to look at a font or at a new language on the real display.

use oxiflipper_ui::Stays;
use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, List, Name, Page as Reader, Reading, Row, Scroll, Text, Touch, View,
};
use oxiflipper_ui::{Around, Both, Change, End, Nature, Shown, Sight};

use crate::{
    Give, Options, Place, Screen,
    lines::Lines,
    page::{Page, STAY, Then, around, icon},
    start::LinkList,
};

pub(crate) const SAMPLES: Both = Both("Samples", "Amostras");
pub(crate) const TEXTS: Both = Both("Texts", "Textos");
pub(crate) const PAGES: Both = Both("Pages", "Páginas");
const NEXT: Both = Both("Next", "Próximo");

pub(crate) const LINKS: LinkList =
    LinkList { name: "samples", title: SAMPLES, rows: &[(TEXTS, Place::Texts), (PAGES, Place::Pages)] };

const SHORT: Both = Both("The quick brown fox", "Pão, avó, ação, você");
const LONGER: Both = Both("jumps over the lazy dog, 12 times", "Um pequeno jabuti xereta viu dez cegonhas");
/// 60 letters.
const LONG_NAME: &str = "Portão da garagem do condomínio, entrada de trás, lado norte";

/// The ways of a short text.
#[derive(Stays)]
pub(crate) struct Texts {
    at: usize,
}

impl Texts {
    const COUNT: usize = 4;

    pub fn new() -> Self {
        Self { at: 0 }
    }
}

impl Page for Texts {
    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let (short, longer) = (sight.say(SHORT), sight.say(LONGER));
        let next = Action::press(sight.say(NEXT));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            show(match at {
                0 => Row::new(Name(LONG_NAME), next).icon(Icon::Gate),
                _ => Row::fact(sight.say(Both("Short name", "Nome curto")), "").detail(Detail::None),
            });
        };
        let list = List { count: 2, selected: 0, row: &row, empty: None };
        let (title, content) = match self.at {
            0 => (Both("Centered", "No centro"), Content::Message(icon(Icon::Info, "", longer))),
            1 => (Both("Bold", "Negrito"), Content::Message(icon(Icon::Info, short, ""))),
            2 => (Both("Both", "Os dois"), Content::Message(icon(Icon::Info, short, longer))),
            _ => (Both("Long name", "Nome longo"), Content::List(list)),
        };
        to.view("samples.box", &View { action: Some(next), ..View::new(sight.say(title), content) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        let by = match touch {
            Touch::Press(Key::Right) => 1,
            Touch::Press(Key::Left) => -1,
            _ if is_ok => 1,
            _ => return STAY,
        };
        self.at = around(self.at, Self::COUNT, by);
        Then::Here(Change::Opened)
    }
}

const PARAGRAPH: Both = Both(
    "This text is long enough to need more than one line, and it has everything that a text here can have: commas, \
     points; dashes - and even (brackets), numbers such as 1,024 and 433.92, and words of every length, from a to \
     responsibilities, one after the other.",
    "Este texto é longo o bastante para precisar de mais de uma linha, e tem tudo o que um texto daqui pode ter: \
     vírgulas, pontos; traços - e até (parênteses), números como 1.024 e 433,92, e palavras de todo tamanho, de é a \
     responsabilidades, uma depois da outra.",
);
const EDGES: &str = "WWWWWWWWWWWWWWWWWWWWWWWWWWWWWW\niiiiiiiiiiiiiiiiiiiiiiiiiiiiii\n0123456789012345678901234567890\n\
                     ________________________________\n||||||||||||||||||||||||||||||||";
const EMPTY: Both = Both("One\n\n\nTwo\n\nThree\n\n\n\nThe last", "Um\n\n\nDois\n\nTrês\n\n\n\nO último");

/// The ways of a long one.
#[derive(Stays)]
pub(crate) struct Pages {
    at: usize,
    scroll: Scroll,
    /// Of the one that grows.
    lines: Lines<256>,
    count: u32,
}

impl Pages {
    const COUNT: usize = 7;
    const GROWING: usize = 1;
    const VERY_LONG: usize = 4;
    const AT_END: usize = 5;
    /// The very long one is this many paragraphs, of which a few are made at a time.
    const PARAGRAPHS: usize = 16;

    pub fn new() -> Self {
        Self::at(0)
    }

    fn at(at: usize) -> Self {
        let scroll = match at {
            Self::GROWING => Scroll::end(),
            // Near the end, where every key still works.
            Self::AT_END => Scroll::at(usize::MAX / 2),
            _ => Scroll::default(),
        };
        let mut page = Self { at, scroll, lines: Lines::default(), count: 0 };
        (0..3).for_each(|_| page.grow());
        page
    }

    fn grow(&mut self) {
        self.count = self.count.wrapping_add(1);
        self.lines.push(Text::<24>::from_format(format_args!("{}", self.count)).as_str());
    }
}

impl Page for Pages {
    fn nature(&self) -> Nature {
        let end = (self.at == Self::GROWING).then_some(End::Screen(1000));
        Nature { end, ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let paragraph = sight.say(PARAGRAPH);
        let letter = |at: usize| paragraph.as_bytes().get(at).copied();
        let mut window = Text::<1600>::default();
        let page = |reading| Reader::of(reading, &self.scroll);
        let (title, page) = match self.at {
            0 => (Both("At the start", "No início"), page(Reading::Words(paragraph))),
            Self::GROWING => {
                let lines = self.lines.as_str().trim_end_matches('\n');
                let page = page(Reading::Columns(lines));
                (Both("Growing", "Crescendo"), Reader { before: self.lines.gone(), ..page })
            }
            2 => (Both("To the edges", "Até as bordas"), page(Reading::Columns(EDGES))),
            3 => (Both("Empty lines", "Linhas vazias"), page(Reading::Columns(sight.say(EMPTY)))),
            Self::VERY_LONG | Self::AT_END => {
                // Four of them are around the one in sight, so the whole of it takes no memory.
                let each = paragraph.len() + 1;
                let first = (self.scroll.place() / each).saturating_sub(1).min(Self::PARAGRAPHS - 4);
                for at in 0..4 {
                    let end = if first + at + 1 == Self::PARAGRAPHS { "" } else { "\n" };
                    paragraph.chars().chain(end.chars()).for_each(|letter| {
                        window.push(letter);
                    });
                }
                let before = first * each;
                let after = (Self::PARAGRAPHS * each - 1).saturating_sub(before + window.as_str().len());
                let page = Reader { before, after, ..page(Reading::Words(window.as_str())) };
                let title = if self.at == Self::AT_END {
                    Both("At the end", "No fim")
                } else {
                    Both("Very long", "Muito longo")
                };
                (title, page)
            }
            _ => {
                let bytes = oxiflipper_design::Bytes { count: paragraph.len(), byte: &letter, name: None };
                (Both("In hex", "Em hex"), page(Reading::Bytes(bytes)))
            }
        };
        let action = Some(Action::press(sight.say(NEXT)));
        to.view("samples.page", &View { action, ..View::new(sight.say(title), Content::Page(page)) });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Then {
        if is_ok {
            *self = Self::at(around(self.at, Self::COUNT, 1));
            return Then::Here(Change::Opened);
        }
        self.scroll.touch(touch);
        STAY
    }

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Then {
        self.grow();
        Then::Here(Change::Progress)
    }
}

pub(crate) fn scenes(give: &mut Give<'_>) {
    const WAYS: [&str; Texts::COUNT] = ["", "bold", "both", "long-name"];
    for (at, words) in WAYS.into_iter().enumerate() {
        give(words, Place::Texts, Screen::Texts(Texts { at }));
    }
    const PAGES: [&str; Pages::COUNT] =
        ["", "growing", "to-the-edges", "empty-lines", "very-long", "at-the-end", "in-hex"];
    for (at, words) in PAGES.into_iter().enumerate() {
        give(words, Place::Pages, Screen::Pages(Pages::at(at)));
    }
}
