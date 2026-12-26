// SPDX-License-Identifier: GPL-3.0-only

//! What programs did, the last thing first.

use oxiflipper_design::{
    Action, Content, Detail, Details, Fact, Label, Line, List, Message, Name, Picture, Row, Scroll, Text, Touch, View,
    leap, within,
};
use oxiflipper_ports::{DeedState, PEER_NAME};
use oxiflipper_ui::{Both, Change, Language, Shown, Window, words::common};

use crate::{
    Did, Found, Next, Work,
    deeds::{icon, name_of, verb},
    links::{Links, Origin},
    words::{COMPUTER, HISTORY, NONE_YET, OPENING, STOPPED, name_or},
};

const LISTED_HERE: Both = Both("What a program does is listed here", "O que um programa fizer aparece aqui");
const WHO: Both = Both("Who", "Quem");
const WHEN: Both = Both("When", "Quando");
const WHAT: Both = Both("What", "O quê");
const COMMAND: Both = Both("Command", "Comando");
const PLACE: Both = Both("Place", "Local");
const TIMES: Both = Both("Times", "Vezes");
const RESULT: Both = Both("Result", "Resultado");
const DONE: Both = Both("Done", "Feito");
const GOES_ON: Both = Both("Going on", "Em curso");

/// Those that are at hand.
pub(crate) type Rows = Window<Did, 24>;

pub(crate) struct Record {
    /// Only of this program, or of all when it is empty.
    of: Text<PEER_NAME>,
    /// Where the person came from. There is none when the area opened here.
    from: Option<Origin>,
    selected: u16,
    rows: Rows,
    /// All about the selected one.
    item: Option<Scroll>,
}

impl Record {
    pub const fn new(of: Text<PEER_NAME>, from: Option<Origin>) -> Self {
        Self { of, from, selected: 0, rows: Rows::new(), item: None }
    }

    pub fn of(&self) -> Option<&Text<PEER_NAME>> {
        self.item.is_none().then_some(&self.of)
    }

    fn count(&self) -> usize {
        self.rows.count().unwrap_or_default().into()
    }

    pub fn work(&self) -> Option<Work> {
        self.rows.wants(self.selected.into()).map(|first| Work::Record { of: self.of.clone(), first })
    }

    pub fn begins(&mut self, first: u16) {
        self.rows.begins(first);
    }

    pub fn heard(&mut self, found: Found) -> Change {
        match found {
            Found::Count(count) => {
                let is_first = self.rows.count().is_none();
                self.rows.ends(count);
                self.selected = self.selected.min(count.saturating_sub(1));
                if is_first { Change::Opened } else { Change::Moved }
            }
            Found::Did(did) => {
                self.rows.put(did.at, did);
                Change::Stay
            }
            Found::Stack(_) | Found::Thing { .. } | Found::Things(_) => Change::Stay,
        }
    }

    /// Back to where the person came from.
    pub fn leave(&mut self) -> Next {
        match self.from.take() {
            Some(origin) => Next::Returns(Links::at(origin).into()),
            None => Next::Leaves,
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
            None if is_back => self.leave(),
            None if is_ok => {
                self.item = Some(Scroll::down(0));
                Next::Here(Change::Opened)
            }
            None => {
                self.selected = leap(self.selected.into(), self.count(), touch) as u16;
                Next::Here(Change::Moved)
            }
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, language: Language) {
        let say = |words: Both| words.of(language);
        let title: Label<'_> = match self.of.as_str() {
            "" => say(HISTORY).into(),
            name => Name(name).into(),
        };
        if self.rows.count().is_none() {
            return to.view("record", &View::new(title, Content::Loading(say(OPENING))));
        }
        let selected = within(self.selected.into(), self.count());
        if let (Some(scroll), Some(did)) = (&self.item, self.rows.get(selected)) {
            return show_item(did, scroll, to, language);
        }
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            // It is there in a moment.
            let Some(did) = self.rows.get(at) else { return show(Row::fact("", "")) };
            let (operation, thing) = (did.operation.as_str(), name_of(did.thing.as_str()));
            let (verb, when) = (verb(operation, language), did.when.short(language));
            // What was done is the name of what was done to nothing in particular.
            let (name, what) = if thing.is_empty() { (verb, None) } else { (thing, Some(verb)) };
            let what = match did.state {
                DeedState::Done | DeedState::GoesOn => what,
                DeedState::Stopped => Some(say(STOPPED)),
                DeedState::Failed => Some(say(common::FAILED)),
            };
            let value = match what {
                Some(what) => Line::from_format(format_args!("{what}, {}", when.as_str())),
                None => Line::of(when.as_str()),
            };
            let row = Row::new(Name(name), Action::press(say(common::OPEN))).icon(icon(operation));
            show(row.detail(Detail::Text(value.as_str().into())));
        };
        let (heading, body) = (say(NONE_YET), say(LISTED_HERE));
        let empty = Some(Message { picture: Picture::Dolphin, heading, body, progress: None });
        let list = List { count: self.count(), selected, row: &row, empty };
        to.view("record", &View::new(title, Content::List(list)));
    }

    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        const DEEDS: [(&str, &str, u32, DeedState); 6] = [
            ("signal.send", "Portão", 1, DeedState::GoesOn),
            ("signal.send", "TV da sala", 3, DeedState::Done),
            ("card.format", "", 1, DeedState::Failed),
            ("storage.write", "/ext/subghz/Garagem.sub", 2, DeedState::Stopped),
            ("screen.press", "OK", 12, DeedState::Done),
            ("notes.sync", "Mercado", 1, DeedState::Done),
        ];
        let did = |at: u16| {
            let (operation, thing, times, state) = DEEDS[usize::from(at) % DEEDS.len()];
            let (who, operation, thing) = (Text::of("claude-pc"), Text::of(operation), Text::of(thing));
            Did { at, who, operation, thing, times, when: crate::scene_time(at), state }
        };
        let with = |of, count: u16, selected| {
            let mut record = Self { selected, ..Self::new(Text::of(of), None) };
            let first = record.rows.wants(selected.into()).unwrap_or_default();
            record.begins(first);
            (first..count.min(first + Rows::ROOM)).for_each(|at| record.rows.put(at, did(at)));
            record.rows.ends(count);
            record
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
        give("file", item("", 3));
    }
}

fn show_item(did: &Did, scroll: &Scroll, to: &mut Shown<'_>, language: Language) {
    let say = |words: Both| words.of(language);
    let who = name_or(did.who.as_str(), COMPUTER, language);
    let (thing, name) = (did.thing.as_str(), name_of(did.thing.as_str()));
    let title = if thing.is_empty() { who } else { name };
    let result = match did.state {
        DeedState::Done => DONE,
        DeedState::GoesOn => GOES_ON,
        DeedState::Stopped => STOPPED,
        DeedState::Failed => common::FAILED,
    };
    let (when, times) = (did.when.long(language), Text::<12>::from_format(format_args!("{}", did.times)));
    let mut facts = [
        Fact::new(say(WHO), who),
        Fact::new(say(WHEN), when.as_str()),
        Fact::new(say(WHAT), verb(did.operation.as_str(), language)),
        Fact::new(say(RESULT), say(result)),
        Fact::new("", ""),
        Fact::new("", ""),
        Fact::new("", ""),
    ];
    // Once is what anybody thinks, and a name says no more than the title.
    let more = [
        (did.times > 1).then(|| Fact::new(say(TIMES), times.as_str())),
        (name != thing).then(|| Fact::new(say(PLACE), thing)),
        // For who looks it up, and not for who reads what happened.
        Some(Fact::new(say(COMMAND), did.operation.as_str())),
    ];
    let mut count = 4;
    for fact in more.into_iter().flatten() {
        facts[count] = fact;
        count += 1;
    }
    to.view("record.item", &View::new(Name(title), Content::Details(Details { facts: &facts[..count], scroll })));
}
