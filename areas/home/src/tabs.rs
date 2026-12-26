// SPDX-License-Identifier: GPL-3.0-only

//! The five tabs: what can be read, the favorites, the remotes, the cards, and the main menu.

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List as Rows, Message, Name, Picture, Row, Tabs, Text, Touch, Turn, View,
    step, within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{
    Action as Does, AtOnce, Kind, List, Place, TABS, TOOLS, find, first_menu, icon, label, places,
};
use oxiflipper_ui::{
    Around, Both, Change, Favorites, NoOptions, Route, SdCard, Shown, Sight, Spot, Step, Target, Wish,
    words::{self, common},
};

use crate::{
    CARD_PAGE, Home, Screen, TURN_OFF_PAGE, Under,
    edit::{ADD, Page, What},
    rows::{Entry, Source},
    work::{Shelf, Waiting, is_shown},
};

pub const READ: Both = TABS[0].words;
pub const FAVORITES: Both = TABS[1].words;
pub const REMOTES: Both = TABS[2].words;
pub const CARDS: Both = TABS[3].words;
pub const MORE: Both = TABS[4].words;
/// Why a row is there that was not there yesterday.
const NOT_SAVED_YET: Both = Both("Not saved yet", "Falta salvar");
const NO_SD: Both = Both("No card", "Sem SD");
const NOT_READ: Both = Both("Not read", "Não lido");
/// What is not there any more does not open.
const SEE: Both = Both("See", "Ver");
const LIST_FAILED: Both = Both("The list did not open", "A lista não abriu");
const NONE_YET: Both = Both("None yet", "Nenhum ainda");
const MARK_ONE: Both = Both("Mark one in its details", "Marque um nos detalhes dele");
const NO_CARDS: Both = Both("No cards yet", "Nenhum cartão ainda");
const NO_REMOTES: Both = Both("No remotes yet", "Nenhum controle ainda");
const READ_CARD: Both = Both("Read a card", "Ler um cartão");
const READ_REMOTE: Both = Both("Read a remote", "Ler um controle");
pub const EMPTY: Both = Both("Empty", "Vazio");
const FILL_IT: Both = Both("Put in what you use", "Coloque o que você usa");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Read,
    Favorites,
    Remotes,
    Cards,
    More,
}

impl Tab {
    pub const ALL: [Self; 5] = [Self::Read, Self::Favorites, Self::Remotes, Self::Cards, Self::More];
    const ICONS: [Icon; 5] = [TABS[0].icon, TABS[1].icon, TABS[2].icon, TABS[3].icon, TABS[4].icon];

    /// The name of its screen.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Favorites => "favorites",
            Self::Remotes => "remotes",
            Self::Cards => "cards",
            Self::More => "more",
        }
    }

    /// The tab that is this place.
    pub fn find(place: &str) -> Option<Self> {
        TABS.iter().position(|tab| tab.name == place).map(|at| Self::ALL[at])
    }

    pub const fn source(self) -> Option<Source> {
        match self {
            Self::Read => None,
            Self::Favorites => Some(Source::List(List::Favorites)),
            Self::Remotes => Some(Source::Shelf(Shelf::Remotes)),
            Self::Cards => Some(Source::Shelf(Shelf::Cards)),
            Self::More => Some(Source::List(List::Menu)),
        }
    }

    /// Without a card there is nothing in it.
    const fn is_on_card(self) -> bool {
        matches!(self, Self::Favorites | Self::Remotes | Self::Cards)
    }

    /// The row of the first tab that fills this one.
    const fn filled_by(self) -> Option<Reads> {
        match self {
            Self::Remotes => Some(Reads::Remote),
            Self::Cards => Some(Reads::Card),
            _ => None,
        }
    }
}

/// What can be read. Each is a screen of the area that does it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reads {
    Card,
    Gate,
    Remote,
    Contact,
}

impl Reads {
    const ALL: [Self; 4] = [Self::Card, Self::Gate, Self::Remote, Self::Contact];

    const fn words(self) -> Both {
        match self {
            Self::Card => Both("Card or tag", "Cartão ou tag"),
            Self::Gate => Both("Gate", "Portão"),
            Self::Remote => Both("Remote", "Controle"),
            Self::Contact => Both("Contact key", "Chave de contato"),
        }
    }

    const fn short(self) -> Both {
        match self {
            Self::Card => Both("Card", "Cartão"),
            Self::Contact => Both("Contact", "Contato"),
            Self::Gate | Self::Remote => self.words(),
        }
    }

    const fn icon(self) -> Icon {
        match self {
            Self::Card => Icon::Card,
            Self::Gate => Icon::Gate,
            Self::Remote => Icon::Remote,
            Self::Contact => Icon::Contact,
        }
    }

    /// The first one of these that the device has. A device that reads only one kind of card still reads that.
    const fn screens(self) -> &'static [&'static str] {
        match self {
            Self::Card => &["tag.read", "nfc.read", "rfid.read"],
            Self::Gate => &["subghz.listen"],
            Self::Remote => &["infrared.learn"],
            Self::Contact => &["ibutton.read"],
        }
    }

    /// Those that lead somewhere, in their order.
    fn there(has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = (Self, &'static str)> {
        Self::ALL.into_iter().filter_map(|one| {
            let screen = one.screens().iter().copied().find(|screen| has(screen))?;
            Some((one, screen))
        })
    }
}

/// The rows of the menu while nobody read the list of the person.
fn menu_as_it_came(has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = Target> {
    first_menu().filter(|target| is_shown(target, has))
}

/// Those of the favorites that need no card, in their order: our own places and actions. Only the numbers of the favorites
/// are known without their file, and these are the ones that can be told by them.
struct Kept([Option<Own>; Favorites::MOST]);

#[derive(Clone, Copy)]
enum Own {
    Place(&'static Place),
    Action(Does),
}

impl Kept {
    fn of(favorites: &Favorites) -> Self {
        let mut kept = [None; Favorites::MOST];
        let own = places().map(Own::Place).chain(Does::ALL.into_iter().map(Own::Action));
        for own in own {
            if let Some(row) = favorites.row(&own.target()) {
                kept[row] = Some(own);
            }
        }
        Self(kept)
    }

    fn all(&self, has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = Target> {
        self.0.iter().flatten().map(|own| own.target()).filter(|target| is_shown(target, has))
    }
}

impl Own {
    fn target(self) -> Target {
        match self {
            Self::Place(place) => place.target(),
            Self::Action(does) => does.target(),
        }
    }
}

/// The first row of a shelf that has nothing of the person: why that is, and what to do about it. What comes after it may
/// need neither a card nor a thing that is saved.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Opener {
    /// Nothing was read yet. It goes away with the first one that is saved.
    Fills(Reads, &'static str),
    NoCard,
    NotRead,
}

/// Whether there is a favorite that needs no card.
pub fn keeps_some(around: &mut Around<'_, '_, NoOptions>) -> bool {
    let kept = Kept::of(around.favorites());
    kept.all(&|screen| around.has(screen)).next().is_some()
}

/// Where the first tab says how to read a card.
pub fn row_of_cards(around: &Around<'_, '_, NoOptions>) -> usize {
    Reads::there(&|screen| around.has(screen)).position(|(one, _)| one == Reads::Card).unwrap_or(0)
}

/// What a row of a tab leads to.
#[allow(clippy::large_enum_variant, reason = "there is one of it at a time, and no heap to put the path in")]
enum Leads {
    Reads(Reads, &'static str),
    Waits(Waiting),
    Opener(Opener),
    /// And whether its file is there.
    To(Target, bool),
}

/// What a tab has to say in the place of its rows.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Instead {
    Nothing,
    NoCard,
    NotRead,
    Failed,
    Loading,
}

impl Instead {
    const fn is_of_card(self) -> bool {
        matches!(self, Self::NoCard | Self::NotRead)
    }
}

impl Home {
    pub(crate) fn selected(&self) -> usize {
        self.selected[self.tab as usize]
    }

    fn select(&mut self, row: usize) {
        self.selected[self.tab as usize] = row;
    }

    /// What is on the tab without the card, when the card is in the way of the rest.
    fn kept(&self, card: Option<SdCard>, favorites: &Favorites) -> Option<Kept> {
        let is_kept = self.tab == Tab::Favorites && self.trouble(card).is_of_card();
        is_kept.then(|| Kept::of(favorites))
    }

    fn opener(&self, card: Option<SdCard>, has: &dyn Fn(&str) -> bool) -> Option<Opener> {
        let by = self.tab.filled_by()?;
        match self.trouble(card) {
            Instead::NoCard => Some(Opener::NoCard),
            Instead::NotRead => Some(Opener::NotRead),
            Instead::Nothing if self.rows.count == Some(0) => {
                Reads::there(has).find(|(one, _)| *one == by).map(|(one, screen)| Opener::Fills(one, screen))
            }
            Instead::Nothing | Instead::Failed | Instead::Loading => None,
        }
    }

    /// What ends the tab, and needs no card.
    fn tool(&self, card: Option<SdCard>, has: &dyn Fn(&str) -> bool) -> Option<&'static Place> {
        let tool = match self.tab {
            Tab::Remotes => &TOOLS[0],
            Tab::Cards => &TOOLS[1],
            Tab::Read | Tab::Favorites | Tab::More => return None,
        };
        let is_known = !matches!(self.trouble(card), Instead::Loading | Instead::Failed);
        Some(tool).filter(|tool| is_known && has(tool.screen))
    }

    fn reads(&self, has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = Leads> {
        let waits = self.waits.there().filter(move |one| has(one.screen())).map(Leads::Waits);
        Reads::there(has).map(|(one, screen)| Leads::Reads(one, screen)).chain(waits)
    }

    /// How many rows are of the person, as far as anyone knows.
    fn count_own(&self, card: Option<SdCard>, kept: Option<&Kept>, has: &dyn Fn(&str) -> bool) -> usize {
        match (self.tab, kept) {
            (Tab::Read, _) => self.reads(has).count(),
            (Tab::More, _) => self.count_menu(has),
            (_, Some(kept)) => kept.all(has).count(),
            (_, None) if self.trouble(card).is_of_card() => 0,
            (_, None) => self.rows.count.unwrap_or(0),
        }
    }

    fn count(&self, card: Option<SdCard>, kept: Option<&Kept>, has: &dyn Fn(&str) -> bool) -> usize {
        let around = [self.opener(card, has).is_some(), self.tool(card, has).is_some()];
        self.count_own(card, kept, has) + around.map(usize::from).iter().sum::<usize>()
    }

    fn leads(
        &self,
        index: usize,
        card: Option<SdCard>,
        kept: Option<&Kept>,
        has: &dyn Fn(&str) -> bool,
    ) -> Option<Leads> {
        let index = match (index, self.opener(card, has)) {
            (0, Some(opener)) => return Some(Leads::Opener(opener)),
            (index, Some(_)) => index - 1,
            (index, None) => index,
        };
        if index >= self.count_own(card, kept, has) {
            return self.tool(card, has).map(|tool| Leads::To(tool.target(), true));
        }
        match (self.tab, kept) {
            (Tab::Read, _) => self.reads(has).nth(index),
            (Tab::More, _) => self.of_menu(index, has).map(|(target, is_there)| Leads::To(target, is_there)),
            (_, Some(kept)) => kept.all(has).nth(index).map(|target| Leads::To(target, true)),
            (_, None) => self.rows.get(index).map(|entry| Leads::To(entry.target.clone(), entry.is_there)),
        }
    }

    /// How many rows the main menu has, as far as anyone knows.
    pub(crate) fn count_menu(&self, has: &dyn Fn(&str) -> bool) -> usize {
        self.rows.count.unwrap_or_else(|| menu_as_it_came(has).count())
    }

    /// The thing of a row of the main menu, and whether its file is there.
    pub(crate) fn of_menu(&self, index: usize, has: &dyn Fn(&str) -> bool) -> Option<(Target, bool)> {
        match self.rows.count {
            None => menu_as_it_came(has).nth(index).map(|target| (target, true)),
            Some(_) => self.rows.get(index).map(|entry| (entry.target.clone(), entry.is_there)),
        }
    }

    /// The tabs stay, because the menu and what can be read need no card. So it is said here, and not over them, and only
    /// where no row is left.
    fn trouble(&self, card: Option<SdCard>) -> Instead {
        if !self.tab.is_on_card() {
            return Instead::Nothing;
        }
        match (card, self.rows.problem, self.rows.count) {
            (Some(SdCard::Missing), ..) | (_, Some(ProblemCode::NoCard), _) => Instead::NoCard,
            (Some(SdCard::Bad(_)), ..) | (_, Some(ProblemCode::CardUnreadable), _) => Instead::NotRead,
            (Some(SdCard::Reading), ..) | (_, None, None) => Instead::Loading,
            (_, Some(_), None) => Instead::Failed,
            (_, _, Some(_)) => Instead::Nothing,
        }
    }

    fn instead(&self, card: Option<SdCard>, count: usize) -> Instead {
        let trouble = self.trouble(card);
        if trouble.is_of_card() && count > 0 { Instead::Nothing } else { trouble }
    }

    pub(crate) fn show_tabs(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let has = |screen: &str| sight.has(screen);
        let press = |words| Some(Action::press(sight.say(words)));
        let message = |picture, heading, body| {
            let (heading, body) = (sight.say(heading), sight.say(body));
            Message { picture, heading, body, progress: None }
        };
        let card = sight.card();
        let kept = self.kept(card, sight.favorites);
        let count = self.count(card, kept.as_ref(), &has);
        let is_selected = |at: usize| at == within(self.selected(), count);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match self.leads(at, card, kept.as_ref(), &has) {
            Some(Leads::Reads(one, _)) => {
                let words = whole_or_short(one.words(), one.short(), is_selected(at), sight);
                show(Row::new(words, Action::press(sight.say(READ))).icon(one.icon()));
            }
            Some(Leads::Waits(one)) => {
                let (words, icon) = waiting(one);
                let row = Row::new(Name(sight.say(words)), Action::press(sight.say(common::OPEN))).icon(icon);
                show(if is_selected(at) { row.detail(Detail::Text(sight.say(NOT_SAVED_YET).into())) } else { row });
            }
            Some(Leads::Opener(opener)) => show_opener(opener, is_selected(at), sight, show),
            Some(Leads::To(target, is_there)) => self.show_row(&target, is_there, sight, show),
            None => show(Row::fact("…", "")),
        };
        let nothing = match self.tab {
            Tab::Read => message(Picture::Dolphin, EMPTY, Both("", "")),
            Tab::Favorites => message(Picture::Dolphin, NONE_YET, MARK_ONE),
            Tab::Remotes => message(Picture::Dolphin, NO_REMOTES, Both("", "")),
            Tab::Cards => message(Picture::Dolphin, NO_CARDS, Both("", "")),
            Tab::More => message(Picture::Dolphin, EMPTY, FILL_IT),
        };
        let fill = match self.tab {
            Tab::Favorites | Tab::More => Some(ADD),
            Tab::Read | Tab::Remotes | Tab::Cards => None,
        };
        let (content, action) = match self.instead(card, count) {
            Instead::Nothing => {
                let list = Rows { count, selected: self.selected(), row: &row, empty: Some(nothing) };
                (Content::List(list), fill.filter(|_| count == 0).and_then(press))
            }
            Instead::NoCard => {
                let message = message(Picture::Icon(Icon::SdCard), words::card::MISSING, words::card::PUT_ONE_IN);
                (Content::Message(message), None)
            }
            Instead::NotRead => {
                let message = message(Picture::Icon(Icon::SdCard), words::card::NOT_READ, words::card::TRY_ANOTHER);
                (Content::Message(message), None)
            }
            Instead::Failed => {
                let failed = message(Picture::Icon(Icon::Warning), LIST_FAILED, Both("", ""));
                (Content::Message(failed), press(common::TRY_AGAIN))
            }
            Instead::Loading => (Content::Loading(sight.say(common::OPENING)), None),
        };
        let marks = sight.marks();
        let status = sight.status(&marks);
        let tabs = Some(Tabs { icons: &Tab::ICONS, selected: self.tab as usize });
        let title = sight.say(TABS[self.tab as usize].words);
        to.view(self.tab.name(), &View { tabs, status, action, ..View::new(title, content) });
    }

    fn show_row(&self, target: &Target, is_there: bool, sight: &Sight<'_, NoOptions>, show: &mut dyn FnMut(Row<'_>)) {
        let name = label(target, sight.language());
        let open = Action::press(sight.say(common::OPEN));
        if !is_there {
            return show(Row::new(name, Action::press(sight.say(SEE))).icon(Icon::Warning));
        }
        let row = match target {
            Target::Action(action) => match Does::find(action.as_str()) {
                Some(does) => {
                    let words = sight.say(verb(does));
                    let is_held = held_wish(does, sight.has(TURN_OFF_PAGE)).is_some();
                    Row::new(name, if is_held { Action::hold(words) } else { Action::press(words) })
                }
                None => Row::new(name, open),
            },
            Target::Place(_) if self.tab == Tab::More => Row::new(name, open).detail(Detail::More),
            Target::Thing(path) => match Kind::of(path.as_str()).and_then(|kind| kind.at_once) {
                Some(at_once) => {
                    let words = sight.say(match at_once {
                        AtOnce::Send => common::SEND,
                        AtOnce::Use => common::USE,
                    });
                    Row::new(name, open).held(Action::hold(words).harmless().sends())
                }
                None => Row::new(name, open),
            },
            _ => Row::new(name, open),
        };
        show(row.icon(icon(target)));
    }

    pub(crate) fn touch_tabs(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        if is_ok {
            return self.use_row(touch, around);
        }
        // As in a list, a press goes round and a key that stays down stops at the end.
        let next_to = |by: isize| Tab::ALL.get((self.tab as usize).wrapping_add_signed(by)).copied();
        let next = match touch {
            Touch::Press(Key::Back) => {
                if let Some(from) = self.tabs_from.take() {
                    return self.back_to(from);
                }
                let first = self.first_tab(around);
                if self.tab == first || self.tab == Tab::Favorites {
                    self.end_of_way(around);
                } else {
                    self.go_to(first);
                }
                return Change::Returned.into();
            }
            Touch::Press(Key::Left) => next_to(-1).unwrap_or(Tab::More),
            Touch::Press(Key::Right) => next_to(1).unwrap_or(Tab::Read),
            Touch::Repeat(Key::Left) => next_to(-1).unwrap_or(self.tab),
            Touch::Repeat(Key::Right) => next_to(1).unwrap_or(self.tab),
            _ => {
                let had = self.selected();
                let (card, kept) = (around.card(), self.kept(around.card(), around.favorites()));
                let selected = step(had, self.count(card, kept.as_ref(), &|screen| around.has(screen)), touch);
                self.select(selected);
                return if selected == had { Change::Stay.into() } else { Change::Moved.into() };
            }
        };
        if next == self.tab {
            return Change::Stay.into();
        }
        self.go_to(next);
        Change::Moved.into()
    }

    fn use_row(&mut self, touch: Touch, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let (card, kept) = (around.card(), self.kept(around.card(), around.favorites()));
        let has = |screen: &str| around.has(screen);
        let count = self.count(card, kept.as_ref(), &has);
        match self.instead(card, count) {
            Instead::Nothing => {}
            Instead::Failed => {
                self.rows = Default::default();
                return Change::Moved.into();
            }
            Instead::NoCard | Instead::NotRead | Instead::Loading => return Change::Stay.into(),
        }
        if count == 0 {
            if let Some(Source::List(list)) = self.tab.source() {
                self.edits(What::List(list), Page::Kinds(0));
                return Change::Opened.into();
            }
            return Change::Stay.into();
        }
        let selected = within(self.selected(), count);
        let (target, is_there) = match self.leads(selected, card, kept.as_ref(), &has) {
            None => return Change::Stay.into(),
            Some(Leads::To(target, is_there)) => (target, is_there),
            Some(leads) => {
                let is_of_card = matches!(leads, Leads::Opener(Opener::NoCard | Opener::NotRead));
                self.led = find(if is_of_card { CARD_PAGE } else { TABS[0].name }).map(Place::target);
                return Step::Go(match leads {
                    Leads::Waits(one) if one.screen() == "subghz" => {
                        let path = Line::from_format(format_args!("/ext/{}", one.path()));
                        Route::Spot(Spot::new(one.screen()).about(path))
                    }
                    Leads::Waits(one) => Route::to(one.screen()),
                    Leads::Reads(_, screen) | Leads::Opener(Opener::Fills(_, screen)) => Route::to(screen),
                    Leads::Opener(Opener::NoCard | Opener::NotRead) if !around.has(CARD_PAGE) => {
                        return Change::Stay.into();
                    }
                    Leads::Opener(Opener::NoCard | Opener::NotRead) => Route::to(CARD_PAGE),
                    Leads::To(..) => return Change::Stay.into(),
                });
            }
        };
        let is_held = touch == Touch::Hold(Key::Ok);
        match (&target, self.tab.source()) {
            (_, Some(Source::List(list))) if !is_there => {
                return self.goes(Screen::Gone { from: Under::Tabs, list, target });
            }
            (Target::Thing(path), _)
                if is_held && Kind::of(path.as_str()).is_some_and(|kind| kind.at_once.is_some()) =>
            {
                let route = Route::Use(path.clone());
                self.led = Some(target);
                return Step::Go(route);
            }
            (Target::Action(name), _) => {
                let wish = Does::find(name.as_str()).and_then(|does| held_wish(does, around.has(TURN_OFF_PAGE)));
                if let Some(wish) = wish {
                    around.asks(wish);
                    return Change::Stay.into();
                }
            }
            _ => {}
        }
        self.lead(&target, around)
    }
}

/// Upright only the selected row has two lines, and a word that fits says more than a sentence that is cut.
fn whole_or_short(whole: Both, short: Both, is_selected: bool, sight: &Sight<'_, NoOptions>) -> &'static str {
    sight.say(if is_selected || sight.settings.turn != Turn::Portrait { whole } else { short })
}

/// While it is selected it says more, and the rest of the time it leaves the room to the others.
fn show_opener(opener: Opener, is_selected: bool, sight: &Sight<'_, NoOptions>, show: &mut dyn FnMut(Row<'_>)) {
    let (words, short, more, does, icon) = match opener {
        Opener::Fills(Reads::Remote, _) => (READ_REMOTE, READ, NO_REMOTES, READ, Reads::Remote.icon()),
        Opener::Fills(one, _) => (READ_CARD, READ, NO_CARDS, READ, one.icon()),
        Opener::NoCard => (words::card::MISSING, NO_SD, words::card::PUT_ONE_IN, SEE, Icon::SdCard),
        Opener::NotRead => (words::card::NOT_READ, NOT_READ, words::card::TRY_ANOTHER, SEE, Icon::SdCard),
    };
    let words = whole_or_short(words, short, is_selected, sight);
    let is_there = matches!(opener, Opener::Fills(..)) || sight.has(CARD_PAGE);
    let row = if is_there { Row::new(words, Action::press(sight.say(does))) } else { Row::fact(words, "") };
    let row = row.icon(icon);
    show(if is_selected { row.detail(Detail::Text(sight.say(more).into())) } else { row });
}

const fn waiting(one: Waiting) -> (Both, Icon) {
    match one {
        Waiting::Buttons => (Both("New remote", "Controle novo"), Icon::Remote),
        Waiting::Heard => (Both("Signals heard", "Sinais ouvidos"), Icon::Radio),
        Waiting::Recording => (Both("Recorded signal", "Sinal gravado"), Icon::Radio),
    }
}

/// What OK does, beside the name of an action that has no room twice.
const fn verb(does: Does) -> Both {
    match does {
        Does::Lock | Does::LockKeys => Does::Lock.words(),
        Does::TurnOff | Does::LockAndTurnOff => Does::TurnOff.words(),
        Does::DarkDisplay => common::CHANGE,
        Does::Shortcuts | Does::Clock | Does::Dolphin | Does::ThisFlipper | Does::DeleteAll => common::OPEN,
    }
}

/// What a held key does at once, because nothing asks after it.
pub fn held_wish(does: Does, has_page: bool) -> Option<Wish> {
    match does {
        Does::LockAndTurnOff => Some(Wish::LockAndTurnOff),
        Does::TurnOff if !has_page => Some(Wish::TurnOff),
        _ => None,
    }
}

/// Each tab with things in it, and each way that it has none.
pub fn scenes(give: &mut dyn FnMut(&'static str, Home)) {
    let thing = |path| Target::Thing(Line::of(path));
    let action = |does: Does| Target::Action(Text::of(does.name()));
    let filled = |tab, row, targets: &mut dyn Iterator<Item = Target>| {
        let mut home = Home::at(tab, row);
        let mut count = 0;
        for target in targets {
            let is_there = !matches!(&target, Target::Thing(path) if path.as_str().ends_with("Praia.sub"));
            home.rows.put(Entry { index: count, target, is_there });
            count += 1;
        }
        home.rows.is_read(count);
        home
    };
    let favorites = || {
        [
            thing("/ext/subghz/Garagem.sub"),
            thing("/ext/nfc/Crachá do escritório.nfc"),
            action(Does::LockKeys),
            thing("/ext/subghz/Casa da Praia.sub"),
            action(Does::LockAndTurnOff),
            thing("/ext/infrared/TV da sala.ir"),
            Target::Place(Text::of("settings")),
            Target::Folder(Line::of("/ext/subghz/Condomínio")),
        ]
        .into_iter()
    };
    let remotes = ["Ar do quarto", "Projetor", "TV da sala"];
    let cards = ["lfrfid/Academia.rfid", "nfc/Crachá do escritório.nfc", "ibutton/Portaria.ibtn"];
    let path = |folder: &str, name: &str, end: &str| {
        Target::Thing(Line::from_format(format_args!("/ext/{folder}{name}{end}")))
    };
    give("", Home::at(Tab::Read, 0));
    let mut waits = Home::at(Tab::Read, 3);
    waits.waits.all = [true; Waiting::ALL.len()];
    give("not-saved-yet", waits);
    give("", filled(Tab::Favorites, 0, &mut favorites()));
    give("a-card", filled(Tab::Favorites, 1, &mut favorites()));
    give("an-action", filled(Tab::Favorites, 2, &mut favorites()));
    give("a-file-is-gone", filled(Tab::Favorites, 3, &mut favorites()));
    give("held", filled(Tab::Favorites, 4, &mut favorites()));
    give("", filled(Tab::Remotes, 2, &mut remotes.iter().map(|name| path("infrared/", name, ".ir"))));
    give("", filled(Tab::Cards, 1, &mut cards.iter().map(|name| path("", name, ""))));
    give("", Home::at(Tab::More, 0));
    for tab in [Tab::Favorites, Tab::Remotes, Tab::Cards, Tab::More] {
        give("empty", filled(tab, 0, &mut core::iter::empty()));
    }
    let with = |tab, code| {
        let mut home = Home::at(tab, 0);
        home.rows.is_over(Some(code));
        home
    };
    for tab in [Tab::Favorites, Tab::Remotes, Tab::Cards] {
        give("no-card", with(tab, ProblemCode::NoCard));
    }
    for tab in [Tab::Favorites, Tab::Remotes, Tab::Cards] {
        give("card-not-read", with(tab, ProblemCode::CardUnreadable));
    }
    give("failed", with(Tab::Favorites, ProblemCode::Failed));
    give("opening", Home::at(Tab::Favorites, 0));
}
