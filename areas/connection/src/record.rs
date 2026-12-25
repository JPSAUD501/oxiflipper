// SPDX-License-Identifier: GPL-3.0-only

//! What programs did, the last thing first. There can be hundreds, so only those around the selected one are here.

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Label, Line, List, Message, Name, Picture, Row, Scroll, Text, Touch, View,
    leap, within,
};
use oxiflipper_ports::{DeedState, PEER_NAME};
use oxiflipper_ui::{Both, Change, Language, Shown, words::common};

use crate::{
    Did, Found, Next, WINDOW, Work,
    links::{Links, Origin},
    words::{COMPUTER, NONE_YET, OPENING, STOPPED, THEY_DID, name_or},
};

const LISTED_HERE: Both = Both("What a program does is listed here", "O que um programa fizer aparece aqui");
const WHO: Both = Both("Who", "Quem");
const WHEN: Both = Both("When", "Quando");
const WHAT: Both = Both("What", "O quê");
const TIMES: Both = Both("Times", "Vezes");
const RESULT: Both = Both("Result", "Resultado");
const DONE: Both = Both("Done", "Feito");
const GOES_ON: Both = Both("Going on", "Em curso");

pub(crate) struct Record {
    /// Only of this program, or of all when it is empty.
    of: Text<PEER_NAME>,
    /// Where the person came from. There is none when the area opened here.
    from: Option<Origin>,
    count: u16,
    selected: u16,
    /// The first of those that are here. There is none before the first of them came.
    loaded: Option<u16>,
    rows: [Option<Did>; WINDOW as usize],
    /// All about the selected one.
    item: Option<Scroll>,
}

impl Record {
    pub const fn new(of: Text<PEER_NAME>, from: Option<Origin>) -> Self {
        let rows = [const { None }; WINDOW as usize];
        Self { of, from, count: 0, selected: 0, loaded: None, rows, item: None }
    }

    pub fn of(&self) -> Option<&Text<PEER_NAME>> {
        self.item.is_none().then_some(&self.of)
    }

    /// Where the window has to begin, in steps, so that not every key asks for another one. All that a display shows
    /// around the selected row is in it.
    const fn first(&self) -> u16 {
        (self.selected / 3 * 3).saturating_sub(10)
    }

    fn did(&self, at: usize) -> Option<&Did> {
        self.rows[at % self.rows.len()].as_ref().filter(|did| usize::from(did.at) == at)
    }

    pub fn work(&self) -> Option<Work> {
        let first = self.first();
        (self.loaded != Some(first)).then(|| Work::Record { of: self.of.clone(), first })
    }

    pub fn heard(&mut self, found: Found) {
        match found {
            Found::Count(count) => {
                self.count = count;
                self.selected = self.selected.min(count.saturating_sub(1));
            }
            Found::Did(did) => {
                let at = usize::from(did.at) % self.rows.len();
                self.rows[at] = Some(did);
            }
            Found::Stack(_) | Found::Thing(_) => {}
        }
    }

    pub fn over(&mut self, first: u16) -> Change {
        match self.loaded.replace(first) {
            None => Change::Opened,
            Some(_) => Change::Moved,
        }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, is_back: bool) -> Next {
        match &self.item {
            Some(_) if is_back => {
                self.item = None;
                Next::Here(Change::Returned)
            }
            Some(scroll) => {
                scroll.touch(touch);
                Next::Here(Change::Stay)
            }
            None if is_back => match self.from.take() {
                Some(origin) => Next::Returns(Links::at(origin).into()),
                None => Next::Leaves,
            },
            None if is_ok => {
                self.item = Some(Scroll::down(0));
                Next::Here(Change::Opened)
            }
            None => {
                self.selected = leap(self.selected.into(), self.count.into(), touch) as u16;
                Next::Here(Change::Moved)
            }
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, language: Language) {
        let say = |words: Both| words.of(language);
        let title: Label<'_> = match self.of.as_str() {
            "" => say(THEY_DID).into(),
            name => Name(name).into(),
        };
        if self.loaded.is_none() {
            return to.view("record", &View::new(title, Content::Loading(say(OPENING))));
        }
        let selected = within(self.selected.into(), self.count.into());
        if let (Some(scroll), Some(did)) = (&self.item, self.did(selected)) {
            return show_item(did, scroll, to, language);
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            // It is there in a moment.
            let Some(did) = self.did(at) else { return show(Row::fact("", "")) };
            let (sentence, when) = (sentence(did, language), did.when.short(language));
            let value = match did.state {
                DeedState::Done | DeedState::GoesOn => when.as_str(),
                DeedState::Stopped => say(STOPPED),
                DeedState::Failed => say(common::FAILED),
            };
            let row = Row::new(Name(sentence.as_str()), Action::press(say(common::OPEN)));
            show(row.detail(Detail::Text(value.into())));
        };
        let (heading, body) = (say(NONE_YET), say(LISTED_HERE));
        let empty = Some(Message { picture: Picture::Dolphin, heading, body, progress: None });
        let list = List { count: self.count.into(), selected, row: &row, empty };
        to.view("record", &View::new(title, Content::List(list)));
    }

    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        const DEEDS: [(&str, &str, u32, DeedState); 6] = [
            ("signal.send", "Portão", 1, DeedState::GoesOn),
            ("signal.send", "TV da sala", 3, DeedState::Done),
            ("card.format", "", 1, DeedState::Failed),
            ("signal.send", "Garagem", 1, DeedState::Stopped),
            ("screen.press", "OK", 12, DeedState::Done),
            ("notes.sync", "Mercado", 1, DeedState::Done),
        ];
        let did = |at: u16| {
            let (operation, thing, times, state) = DEEDS[usize::from(at) % DEEDS.len()];
            let (who, operation, thing) = (Text::of("claude-pc"), Text::of(operation), Text::of(thing));
            Did { at, who, operation, thing, times, when: crate::scene_time(at), state }
        };
        let with = |of, count: u16, selected| {
            let mut record = Self { count, selected, ..Self::new(Text::of(of), None) };
            let first = record.first();
            (first..count.min(first + WINDOW)).for_each(|at| record.heard(Found::Did(did(at))));
            Self { loaded: Some(first), ..record }
        };
        let item = |of, selected| Self { item: Some(Scroll::down(0)), ..with(of, 6, selected) };
        give("", with("", 6, 0));
        give("wrong", with("", 6, 3));
        give("one", with("claude-pc", 6, 5));
        give("empty", with("", 0, 0));
        give("too-many", with("", 300, 150));
        give("opening", Self::new(Text::default(), None));
        give("", item("", 1));
        give("nameless", item("", 2));
    }
}

/// What was done, and to what: "Sent Gate".
fn sentence(did: &Did, language: Language) -> Line {
    let what = match did.operation.as_str() {
        "signal.send" => Both("Sent", "Enviou"),
        "tag.read" => Both("Read a tag", "Leu uma tag"),
        "card.format" => Both("Erased the SD card", "Apagou o cartão SD"),
        "screen.choose" => Both("Chose", "Escolheu"),
        "screen.press" => Both("Pressed", "Apertou"),
        "connection.forget" => Both("Forgot", "Esqueceu"),
        "connection.leave" => Both("Left", "Saiu"),
        // What has no words of ours is there by its name.
        other => return joined(other, did.thing.as_str()),
    };
    joined(what.of(language), did.thing.as_str())
}

fn joined(what: &str, thing: &str) -> Line {
    let space = if thing.is_empty() { "" } else { " " };
    Line::from_format(format_args!("{what}{space}{thing}"))
}

fn show_item(did: &Did, scroll: &Scroll, to: &mut Shown<'_>, language: Language) {
    let say = |words: Both| words.of(language);
    let who = name_or(did.who.as_str(), COMPUTER, language);
    let title = if did.thing.as_str().is_empty() { who } else { did.thing.as_str() };
    let result = match did.state {
        DeedState::Done => DONE,
        DeedState::GoesOn => GOES_ON,
        DeedState::Stopped => STOPPED,
        DeedState::Failed => common::FAILED,
    };
    let (when, times) = (did.when.long(language), Text::<12>::from_format(format_args!("{}", did.times)));
    let facts = [
        Fact::new(say(WHO), who),
        Fact::new(say(WHEN), when.as_str()),
        Fact::new(say(WHAT), did.operation.as_str()),
        Fact::new(say(RESULT), say(result)),
        Fact::new(say(TIMES), times.as_str()),
    ];
    // Once is what anybody thinks.
    let facts = if did.times > 1 { &facts[..] } else { &facts[..4] };
    to.view("record.item", &View::new(Name(title), Content::Details(Details { facts, scroll })));
}
