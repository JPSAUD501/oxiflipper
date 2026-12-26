// SPDX-License-Identifier: GPL-3.0-only

//! The five tabs: what can be read, the favorites, the remotes, the cards, and the main menu.

use oxiflipper_design::{
    Action, Content, Detail, Icon, Key, Line, List as Rows, Message, Picture, Row, Tabs, Text, Touch, View, step,
    within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{Action as Does, AtOnce, Kind, List, MENU, TABS, icon, label};
use oxiflipper_ui::{
    Around, Both, Change, NoOptions, Route, SdCard, Shown, Sight, Stays, Step, Target, Wish,
    words::{card, common},
};

use crate::{
    Home, Screen, TURN_OFF_PAGE,
    rows::{Entry, Source},
    work::{DRAFT_PAGE, Shelf},
};

pub const READ: Both = TABS[0].words;
pub const FAVORITES: Both = TABS[1].words;
pub const REMOTES: Both = TABS[2].words;
pub const CARDS: Both = TABS[3].words;
pub const MORE: Both = TABS[4].words;
const NONE_YET: Both = Both("None yet", "Nenhum ainda");
const MARK_ONE: Both = Both("Mark one in its details", "Marque um nos detalhes dele");
const READ_ONE: Both = Both("Read one, or use one of ours", "Leia um, ou use um dos nossos");
const READ_CARD: Both = Both("Read a card to keep it", "Leia um cartão para guardar");
const EMPTY: Both = Both("Empty", "Vazio");
const FILL_IT: Both = Both("Fill it in Settings, Home", "Encha em Ajustes, Início");

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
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
    /// Buttons that were learned and not saved. They are only there until somebody saves them.
    Draft,
}

impl Reads {
    const ALL: [Self; 5] = [Self::Card, Self::Gate, Self::Remote, Self::Contact, Self::Draft];

    const fn words(self) -> Both {
        match self {
            Self::Card => Both("Card or tag", "Cartão"),
            Self::Gate => Both("Gate", "Portão"),
            Self::Remote => Both("TV remote", "TV"),
            Self::Contact => Both("Contact key", "Chave"),
            Self::Draft => Both("Unsaved", "Não salvos"),
        }
    }

    const fn icon(self) -> Icon {
        match self {
            Self::Card => Icon::Card,
            Self::Gate => Icon::Gate,
            Self::Remote => Icon::Tv,
            Self::Contact => Icon::Contact,
            Self::Draft => Icon::Remote,
        }
    }

    /// The first one of these that the device has. A device that reads only one kind of card still reads that.
    const fn screens(self) -> &'static [&'static str] {
        match self {
            Self::Card => &["tag.read", "nfc.read", "rfid.read"],
            Self::Gate => &["subghz.listen"],
            Self::Remote => &["infrared.learn"],
            Self::Contact => &["ibutton.read"],
            Self::Draft => &[DRAFT_PAGE],
        }
    }
}

/// The rows of the menu while nobody read the list of the person.
fn first_menu(has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = Target> {
    MENU.iter().filter(|place| has(place.screen)).map(|place| Target::Place(Text::of(place.name)))
}

/// What a tab has to say in the place of its rows.
enum Instead {
    Nothing,
    NoCard,
    NotRead,
    Failed,
    Loading,
}

impl Home {
    /// Those that lead somewhere, in their order.
    fn reads(&self, has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = (Reads, &'static str)> {
        let has_draft = self.draft > 0;
        Reads::ALL.into_iter().filter(move |one| *one != Reads::Draft || has_draft).filter_map(|one| {
            let screen = one.screens().iter().copied().find(|screen| has(screen))?;
            Some((one, screen))
        })
    }

    /// The last row comes and goes.
    pub(crate) fn has_draft(&mut self, buttons: u32, has: &dyn Fn(&str) -> bool) -> Step {
        if core::mem::replace(&mut self.draft, buttons) == buttons || self.tab != Tab::Read {
            return Change::Stay.into();
        }
        self.select(within(self.selected(), self.count(has)));
        Change::Moved.into()
    }

    pub(crate) fn selected(&self) -> usize {
        self.selected[self.tab as usize]
    }

    fn select(&mut self, row: usize) {
        self.selected[self.tab as usize] = row;
    }

    /// How many rows there are, as far as anyone knows.
    fn count(&self, has: &dyn Fn(&str) -> bool) -> usize {
        match self.tab {
            Tab::Read => self.reads(has).count(),
            Tab::More => self.rows.count.unwrap_or_else(|| first_menu(has).count()),
            _ => self.rows.count.unwrap_or(0),
        }
    }

    /// The thing of a row, and whether its file is there.
    fn target(&self, index: usize, has: &dyn Fn(&str) -> bool) -> Option<(Target, bool)> {
        match self.tab {
            Tab::More if self.rows.count.is_none() => first_menu(has).nth(index).map(|target| (target, true)),
            _ => self.rows.get(index).map(|entry| (entry.target.clone(), entry.is_there)),
        }
    }

    /// The tabs stay, because the menu and what can be read need no card. So it is said here, and not over them.
    fn instead(&self, card: Option<SdCard>) -> Instead {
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

    pub(crate) fn show_tabs(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let has = |screen: &str| sight.has(screen);
        let press = |words| Some(Action::press(sight.say(words)));
        let message = |picture, heading, body| {
            let (heading, body) = (sight.say(heading), sight.say(body));
            Message { picture, heading, body, progress: None }
        };
        let count = self.count(&has);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if self.tab == Tab::Read {
                let row = |one: Reads, verb| {
                    Row::new(sight.say(one.words()), Action::press(sight.say(verb))).icon(one.icon())
                };
                match self.reads(&has).nth(at) {
                    Some((one @ Reads::Draft, _)) => {
                        let count = Text::<4>::from_format(format_args!("{}", self.draft));
                        show(row(one, common::OPEN).detail(Detail::Text(count.as_str().into())));
                    }
                    Some((one, _)) => show(row(one, READ)),
                    None => {}
                }
                return;
            }
            match self.target(at, &has) {
                Some((target, is_there)) => self.show_row(&target, is_there, sight, show),
                None => show(Row::fact("…", "")),
            }
        };
        let nothing = match self.tab {
            Tab::Read => message(Picture::Dolphin, EMPTY, Both("", "")),
            Tab::Favorites => message(Picture::Dolphin, NONE_YET, MARK_ONE),
            Tab::Remotes => message(Picture::Dolphin, NONE_YET, READ_ONE),
            Tab::Cards => message(Picture::Dolphin, NONE_YET, READ_CARD),
            Tab::More => message(Picture::Dolphin, EMPTY, FILL_IT),
        };
        let fills = self.filled_from(&has).is_some();
        let (content, action) = match self.instead(sight.card()) {
            Instead::Nothing => {
                let list = Rows { count, selected: self.selected(), row: &row, empty: Some(nothing) };
                (Content::List(list), if fills && count == 0 { press(READ) } else { None })
            }
            Instead::NoCard => {
                (Content::Message(message(Picture::Icon(Icon::SdCard), card::MISSING, card::PUT_ONE_IN)), None)
            }
            Instead::NotRead => {
                let message = message(Picture::Icon(Icon::SdCard), card::NOT_READ, card::TRY_ANOTHER);
                (Content::Message(message), None)
            }
            Instead::Failed => {
                let failed = message(Picture::Icon(Icon::Warning), common::FAILED, Both("", ""));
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
            return show(Row::new(name, open).icon(Icon::Warning));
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

    /// The row of the first tab that fills this one, if this device has it.
    fn filled_from(&self, has: &dyn Fn(&str) -> bool) -> Option<usize> {
        let by = self.tab.filled_by()?;
        self.reads(has).position(|(one, _)| one == by)
    }

    pub(crate) fn touch_tabs(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        if is_ok {
            return self.use_row(touch, around);
        }
        let step_to =
            |tab: Tab, by: isize| Tab::ALL.get((tab as usize).saturating_add_signed(by)).copied().unwrap_or(tab);
        let next = match touch {
            Touch::Press(Key::Back) => {
                if self.tab == Tab::Favorites {
                    self.end_of_way(around);
                } else {
                    self.go_to(Tab::Favorites);
                }
                return Change::Returned.into();
            }
            Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => step_to(self.tab, -1),
            Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => step_to(self.tab, 1),
            _ => {
                let had = self.selected();
                let selected = step(had, self.count(&|screen| around.has(screen)), touch);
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
        match self.instead(around.card()) {
            Instead::Nothing => {}
            Instead::Failed => {
                self.rows = Default::default();
                return Change::Moved.into();
            }
            Instead::NoCard | Instead::NotRead | Instead::Loading => return Change::Stay.into(),
        }
        let has = |screen: &str| around.has(screen);
        let count = self.count(&has);
        if count == 0 {
            let Some(row) = self.filled_from(&has) else { return Change::Stay.into() };
            self.go_to(Tab::Read);
            self.select(row);
            return Change::Moved.into();
        }
        let selected = within(self.selected(), count);
        if self.tab == Tab::Read {
            let Some((_, screen)) = self.reads(&has).nth(selected) else { return Change::Stay.into() };
            self.led = Some(Target::Place(Text::of(TABS[0].name)));
            return Step::Go(Route::to(screen));
        }
        let Some((target, is_there)) = self.target(selected, &has) else { return Change::Stay.into() };
        let is_held = touch == Touch::Hold(Key::Ok);
        match (&target, self.tab.source()) {
            (_, Some(Source::List(list))) if !is_there => return self.goes(Screen::Gone { list, target }),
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
fn held_wish(does: Does, has_page: bool) -> Option<Wish> {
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
    give("draft", Home { draft: 3, ..Home::at(Tab::Read, 4) });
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
    give("card-not-read", with(Tab::Favorites, ProblemCode::CardUnreadable));
    give("failed", with(Tab::Favorites, ProblemCode::Failed));
    give("opening", Home::at(Tab::Favorites, 0));
}
