// SPDX-License-Identifier: GPL-3.0-only

//! The five tabs: what can be read, the favorites, the remotes, the cards, and the main menu.

use core::ops::Range;

use oxiflipper_design::{
    Act, Action, Content, Detail, Icon, Key, Line, List as Rows, Row, Tabs, Text, Touch, Turn, View, step, within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{
    Action as Does, AtOnce, CARD_TOOL, Kind, List, Ours, Place, REMOTE_TOOL, Waiting, find, tab, tabs,
};
use oxiflipper_ui::{
    Around, Change, Favorites, NoOptions, Remark, Route, SdCard, Shown, Sight, Sign, Spot, Stays, Step, Target,
};

use crate::{
    CARD_PAGE,
    home::{Home, Under},
    leads::{TURN_OFF_PAGE, held_wish},
    mine,
    rows::{Entry, Source},
    words::*,
    work::{CARD, Shelf, is_shown},
};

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
    const ICONS: [Icon; 5] = [tab(0).icon, tab(1).icon, tab(2).icon, tab(3).icon, tab(4).icon];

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

    pub const fn words(self) -> Word {
        match self {
            Self::Read => READ,
            Self::Favorites => FAVORITES,
            Self::Remotes => REMOTES,
            Self::Cards => CARDS,
            Self::More => MORE,
        }
    }

    /// The tab that is this place.
    pub fn find(place: &str) -> Option<Self> {
        tabs().position(|tab| tab.name == place).map(|at| Self::ALL[at])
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
}

/// A row that is of the firmware, and not of the person. All of them are in [`FIXED`].
struct Fixed {
    words: Word,
    /// For the display held upright.
    short: Word,
    /// While the row is selected it says more, and the rest of the time it leaves the room to the others.
    more: Option<Word>,
    does: Word,
    icon: Icon,
    /// It leads to the first of these that the device has. One that reads only one kind of card still reads that.
    screens: &'static [&'static str],
}

/// What can be read, in this order. Each is a screen of the area that does it.
const READS: Range<usize> = 0..4;
const CARD_ROW: usize = READS.start;
/// What was read or heard and is not saved yet, in the order of [`Waiting::ALL`]. An area gets the path of its file, and
/// knows by that what is wanted.
const WAITS: Range<usize> = READS.end..READS.end + Waiting::ALL.len();
/// The first row of a shelf that has nothing of the person: why that is, and what to do about it. What comes after it may
/// need neither a card nor a thing that is saved. These two go away with the first one that is saved.
const FILLS_REMOTES: usize = WAITS.end;
const FILLS_CARDS: usize = FILLS_REMOTES + 1;
/// From this one on they are about the card, and there also where no screen is.
const NO_CARD: usize = FILLS_CARDS + 1;
const NOT_READ_CARD: usize = NO_CARD + 1;

static FIXED: [Fixed; NOT_READ_CARD + 1] = {
    const CARDS: &[&str] = &["tag.read", "nfc.read", "rfid.read"];
    const REMOTE_PAGE: &[&str] = &["infrared.learn"];
    const fn reads(words: Word, short: Word, icon: Icon, screens: &'static [&'static str]) -> Fixed {
        Fixed { words, short, more: None, does: READ, icon, screens }
    }
    const fn waits(words: Word, icon: Icon, screens: &'static [&'static str]) -> Fixed {
        Fixed { words, short: words, more: Some(NOT_SAVED_YET), does: OPEN, icon, screens }
    }
    const fn instead(
        does: Word,
        [words, short, more]: [Word; 3],
        icon: Icon,
        screens: &'static [&'static str],
    ) -> Fixed {
        Fixed { words, short, more: Some(more), does, icon, screens }
    }
    [
        reads(CARD_OR_TAG, CARD_SHORT, Icon::Card, CARDS),
        reads(GATE, GATE, Icon::Gate, &["subghz.listen"]),
        reads(REMOTE, REMOTE, Icon::Remote, REMOTE_PAGE),
        reads(CONTACT_KEY, CONTACT_SHORT, Icon::Contact, &["ibutton.read"]),
        waits(BUTTONS, Icon::Remote, &["infrared.learned"]),
        waits(HEARD, Icon::Radio, &["subghz"]),
        waits(RECORDING, Icon::Radio, &["subghz"]),
        waits(CARD_READ, Icon::Card, &["nfc"]),
        waits(BADGE_READ, Icon::Badge, &["rfid"]),
        waits(KEY_READ, Icon::Contact, &["ibutton"]),
        instead(READ, [READ_REMOTE, READ, NO_REMOTES], Icon::Remote, REMOTE_PAGE),
        instead(READ, [READ_CARD, READ, NO_CARDS], Icon::Card, CARDS),
        instead(SEE, [CARD_MISSING, NO_SD, CARD_PUT_ONE_IN], Icon::SdCard, &[CARD_PAGE]),
        instead(SEE, [CARD_NOT_READ, NOT_READ, CARD_TRY_ANOTHER], Icon::SdCard, &[CARD_PAGE]),
    ]
};

/// Where one of them leads on this device.
fn screen_of(fixed: usize, has: &dyn Fn(&str) -> bool) -> Option<&'static str> {
    FIXED[fixed].screens.iter().copied().find(|screen| has(screen))
}

/// Those of the favorites that need no card, in their order: our own places and actions. Only the numbers of the favorites
/// are known without their file, and these are the ones that can be told by them.
struct Kept {
    /// The row of each, and its number in [`Ours`].
    rows: [(u8, u8); Ours::COUNT],
    count: usize,
}

impl Kept {
    fn of(favorites: &Favorites) -> Self {
        const { assert!(Favorites::MOST <= u8::MAX as usize, "a row has no room") };
        const { assert!(Ours::COUNT <= u8::MAX as usize, "a number has no room") };
        let mut kept = Self { rows: [(0, 0); Ours::COUNT], count: 0 };
        for (number, ours) in Ours::of(0..Ours::COUNT).enumerate() {
            if let Some(row) = favorites.row(&ours.target()) {
                kept.add((row as u8, number as u8));
            }
        }
        kept
    }

    /// Each goes up past those that are on a later row.
    fn add(&mut self, new: (u8, u8)) {
        let mut at = self.count;
        while at > 0 && self.rows[at - 1] > new {
            self.rows[at] = self.rows[at - 1];
            at -= 1;
        }
        self.rows[at] = new;
        self.count += 1;
    }

    fn all(&self, has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = Target> {
        let ours = self.rows[..self.count].iter().filter_map(|(_, number)| Ours::at(usize::from(*number)));
        ours.map(Ours::target).filter(|target| is_shown(target, has))
    }
}

/// Whether there is a favorite that needs no card.
pub fn keeps_some(around: &mut Around<'_, '_, NoOptions>) -> bool {
    let kept = Kept::of(around.favorites());
    kept.all(&|screen| around.has(screen)).next().is_some()
}

/// Where the first tab says how to read a card.
pub fn row_of_cards(around: &Around<'_, '_, NoOptions>) -> usize {
    READS
        .take_while(|row| *row != CARD_ROW)
        .filter(|row| screen_of(*row, &|screen| around.has(screen)).is_some())
        .count()
}

/// What a row of a tab leads to.
#[allow(clippy::large_enum_variant, reason = "there is one of it at a time, and no heap to put the path in")]
enum Leads {
    /// One of the [`FIXED`] ones, and its screen, if this device has one.
    Fixed(usize, Option<&'static str>),
    To(Entry),
}

/// Which rows the tab that is on has now. It is made once for each key and for each picture.
struct Plan {
    /// Why nothing of the person is there, as the first row.
    opener: Option<usize>,
    /// How many are of the person, as far as anyone knows.
    own: usize,
    /// It ends the tab, and needs no card.
    tool: Option<Place>,
    /// What is on the tab without the card, when the card is in the way of the rest.
    kept: Option<Kept>,
    instead: Instead,
}

impl Plan {
    fn count(&self) -> usize {
        usize::from(self.opener.is_some()) + self.own + usize::from(self.tool.is_some())
    }
}

/// What each tab says when it has no row.
static NOTHING: [Remark<Word>; Tab::ALL.len()] = {
    const fn of(heading: Word, body: Word) -> Remark<Word> {
        Remark { sign: Sign::Dolphin, heading, body }
    }
    [
        of(EMPTY, NOTHING_MORE),
        of(NONE_YET, MARK_ONE),
        of(NO_REMOTES, NOTHING_MORE),
        of(NO_CARDS, NOTHING_MORE),
        of(EMPTY, FILL_IT),
    ]
};
static NO_CARD_IN: Remark<Word> = Remark { sign: Sign::Act(Act::Misses), heading: CARD_MISSING, body: CARD_PUT_ONE_IN };
static UNREADABLE: Remark<Word> =
    Remark { sign: Sign::Icon(Icon::SdCard), heading: CARD_NOT_READ, body: CARD_TRY_ANOTHER };
static FAILED: Remark<Word> = Remark { sign: Sign::Icon(Icon::Warning), heading: LIST_FAILED, body: NOTHING_MORE };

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

    const fn says(self) -> Option<&'static Remark<Word>> {
        match self {
            Self::NoCard => Some(&NO_CARD_IN),
            Self::NotRead => Some(&UNREADABLE),
            Self::Failed => Some(&FAILED),
            Self::Nothing | Self::Loading => None,
        }
    }
}

impl Home {
    pub(crate) fn selected(&self) -> usize {
        self.selected[self.tab as usize]
    }

    fn select(&mut self, row: usize) {
        let had = core::mem::replace(&mut self.selected[self.tab as usize], row);
        self.has_moved |= had != row;
    }

    /// What can be read, and what waits: the number of each in [`FIXED`], and its screen.
    fn reads(&self, has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = (usize, &'static str)> {
        let is_there = |row: usize| READS.contains(&row) || self.waits.all[row - WAITS.start];
        (READS.start..WAITS.end).filter(move |row| is_there(*row)).filter_map(|row| Some((row, screen_of(row, has)?)))
    }

    fn kept(&self, card: Option<SdCard>, favorites: &Favorites) -> Option<Kept> {
        (self.tab == Tab::Favorites && self.trouble(card).is_of_card()).then(|| Kept::of(favorites))
    }

    fn plan(&self, card: Option<SdCard>, kept: Option<Kept>, has: &dyn Fn(&str) -> bool) -> Plan {
        let trouble = self.trouble(card);
        let (fills, tool) = match self.tab {
            Tab::Remotes => (Some(FILLS_REMOTES), find(REMOTE_TOOL)),
            Tab::Cards => (Some(FILLS_CARDS), find(CARD_TOOL)),
            Tab::Read | Tab::Favorites | Tab::More => (None, None),
        };
        let is_known = !matches!(trouble, Instead::Loading | Instead::Failed);
        let opener = fills.and_then(|fills| match trouble {
            Instead::NoCard => Some(NO_CARD),
            Instead::NotRead => Some(NOT_READ_CARD),
            Instead::Nothing if self.memory.rows.count == Some(0) => screen_of(fills, has).map(|_| fills),
            Instead::Nothing | Instead::Failed | Instead::Loading => None,
        });
        let own = match (self.tab, &kept) {
            (Tab::Read, _) => self.reads(has).count(),
            (Tab::More, _) => self.memory.count_menu(has),
            (_, Some(kept)) => kept.all(has).count(),
            (_, None) if trouble.is_of_card() => 0,
            (_, None) => self.memory.rows.count.unwrap_or(0),
        };
        let tool = tool.filter(|tool| is_known && has(tool.screen));
        let mut plan = Plan { opener, own, tool, kept, instead: trouble };
        if trouble.is_of_card() && plan.count() > 0 {
            plan.instead = Instead::Nothing;
        }
        plan
    }

    fn leads(&self, plan: &Plan, index: usize, has: &dyn Fn(&str) -> bool) -> Option<Leads> {
        let index = match (index, plan.opener) {
            (0, Some(opener)) => return Some(Leads::Fixed(opener, screen_of(opener, has))),
            (index, opener) => index - usize::from(opener.is_some()),
        };
        if index >= plan.own {
            return plan.tool.map(|tool| Leads::To(Entry::ours(tool.target())));
        }
        match (self.tab, &plan.kept) {
            (Tab::Read, _) => self.reads(has).nth(index).map(|(row, screen)| Leads::Fixed(row, Some(screen))),
            (Tab::More, _) => self.memory.of_menu(index, has).map(Leads::To),
            (_, Some(kept)) => kept.all(has).nth(index).map(|target| Leads::To(Entry::ours(target))),
            (_, None) => self.memory.entry(index).map(Leads::To),
        }
    }

    /// The tabs stay, because the menu and what can be read need no card. So it is said here, and not over them, and only
    /// where no row is left.
    fn trouble(&self, card: Option<SdCard>) -> Instead {
        if !self.tab.is_on_card() {
            return Instead::Nothing;
        }
        match (card, self.memory.rows.problem, self.memory.rows.count) {
            (Some(SdCard::Missing), ..) | (_, Some(ProblemCode::NoCard), _) => Instead::NoCard,
            (Some(SdCard::Bad(_)), ..) | (_, Some(ProblemCode::CardUnreadable), _) => Instead::NotRead,
            (Some(SdCard::Reading), ..) | (_, None, None) => Instead::Loading,
            (_, Some(_), None) => Instead::Failed,
            (_, _, Some(_)) => Instead::Nothing,
        }
    }

    pub(crate) fn show_tabs(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let has = |screen: &str| sight.has(screen);
        let plan = self.plan(sight.card(), self.kept(sight.card(), sight.favorites), &has);
        let (instead, count) = (plan.instead, plan.count());
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            sight.lend(|sight| match self.leads(&plan, at, &has) {
                Some(Leads::Fixed(fixed, screen)) => {
                    FIXED[fixed].show(screen.is_some(), at == within(self.selected(), count), sight, show);
                }
                Some(Leads::To(entry)) => self.show_row(&entry, sight, show),
                None => show(Row::coming()),
            });
        };
        let does = match instead {
            Instead::Nothing if count == 0 && matches!(self.tab, Tab::Favorites | Tab::More) => Some(ADD),
            Instead::Failed => Some(TRY_AGAIN),
            _ => None,
        };
        let content = match instead.says() {
            Some(remark) => Content::Message(remark.message(sight.voice())),
            None if instead == Instead::Loading => Content::Loading(sight.say(OPENING)),
            None => {
                let empty = Some(NOTHING[self.tab as usize].message(sight.voice()));
                Content::List(Rows { count, selected: self.selected(), row: &row, empty })
            }
        };
        let marks = sight.marks();
        let status = sight.status(&marks);
        let tabs = Some(Tabs { icons: &Tab::ICONS, selected: self.tab as usize });
        let title = sight.say(self.tab.words());
        let action = does.map(|words| Action::press(sight.say(words)));
        to.view(self.tab.name(), &View { tabs, status, action, ..View::new(title, content) });
    }

    fn show_row(&self, entry: &Entry, sight: &Sight<'_, NoOptions>, show: &mut dyn FnMut(Row<'_>)) {
        let name = entry.name(sight.language());
        let target = &entry.target;
        let open = Action::press(sight.say(OPEN));
        if !entry.is_there {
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
                        AtOnce::Send => SEND,
                        AtOnce::Use => USE,
                    });
                    Row::new(name, open).held(Action::hold(words).harmless().sends())
                }
                None => Row::new(name, open),
            },
            _ => Row::new(name, open),
        };
        entry.show(row, show);
    }

    fn plan_of(&self, around: &mut Around<'_, '_, NoOptions>) -> Plan {
        let card = around.card();
        let kept = self.kept(card, around.favorites());
        self.plan(card, kept, &|screen| around.has(screen))
    }

    pub(crate) fn touch_tabs(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        if is_ok {
            return self.use_row(touch, around);
        }
        // As in a list, a press goes round and a key that stays down stops at the end.
        let tab = self.tab;
        let next_to = |by: isize| Tab::ALL.get((tab as usize).wrapping_add_signed(by)).copied();
        let next = match touch {
            Touch::Press(Key::Back) => {
                if core::mem::take(&mut self.is_from_menu) {
                    return self.back_to(Under::Menu, around);
                }
                let first = self.first_tab(around);
                if tab == first || tab == Tab::Favorites {
                    return self.end_of_way(around);
                }
                self.go_to(first);
                return Change::Returned.into();
            }
            Touch::Press(Key::Left) => next_to(-1).unwrap_or(Tab::More),
            Touch::Press(Key::Right) => next_to(1).unwrap_or(Tab::Read),
            Touch::Repeat(Key::Left) => next_to(-1).unwrap_or(tab),
            Touch::Repeat(Key::Right) => next_to(1).unwrap_or(tab),
            _ => {
                let had = self.selected();
                let count = self.plan_of(around).count();
                // Its row is one of those that are still to be read.
                if had >= count
                    && self.tab != Tab::Read
                    && self.memory.rows.count.is_none()
                    && self.memory.rows.problem.is_none()
                {
                    return Change::Stay.into();
                }
                let selected = step(had, count, touch);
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
        self.keeps_rows(around);
        let plan = self.plan_of(around);
        match plan.instead {
            Instead::Nothing => {}
            Instead::Failed => {
                self.memory.forget_rows();
                return Change::Moved.into();
            }
            Instead::NoCard | Instead::NotRead | Instead::Loading => return Change::Stay.into(),
        }
        let count = plan.count();
        if count == 0 {
            return match self.tab.source() {
                Some(Source::List(list)) => Step::Go(Route::to(mine::adds_to(list))),
                _ => Change::Stay.into(),
            };
        }
        let selected = within(self.selected(), count);
        let (target, is_there) = match self.leads(&plan, selected, &|screen| around.has(screen)) {
            None | Some(Leads::Fixed(_, None)) => return Change::Stay.into(),
            Some(Leads::To(Entry { target, is_there, .. })) => (target, is_there),
            Some(Leads::Fixed(fixed, Some(screen))) => {
                self.about = find(if fixed >= NO_CARD { CARD_PAGE } else { tab(0).name }).map(Place::target);
                let spot = Spot::new(screen);
                return Step::Go(Route::Spot(
                    match fixed.checked_sub(WAITS.start).and_then(|one| Waiting::ALL.get(one)) {
                        Some(waits) => spot.about(Line::from_format(format_args!("{CARD}{}", waits.path()))),
                        None => spot,
                    },
                ));
            }
        };
        let is_held = touch == Touch::Hold(Key::Ok);
        match (&target, self.tab.source()) {
            (_, Some(Source::List(list))) if !is_there => {
                return Step::Go(mine::is_gone(list, &target));
            }
            (Target::Thing(path), _)
                if is_held && Kind::of(path.as_str()).is_some_and(|kind| kind.at_once.is_some()) =>
            {
                let route = Route::Use(path.clone());
                self.about = Some(target);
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

impl Fixed {
    fn show(&self, is_there: bool, is_selected: bool, sight: &Sight<'_, NoOptions>, show: &mut dyn FnMut(Row<'_>)) {
        // Upright only the selected row has two lines, and a word that fits says more than a sentence that is cut.
        let is_whole = is_selected || sight.settings.turn != Turn::Portrait;
        let words = sight.say(if is_whole { self.words } else { self.short });
        let row = if is_there { Row::new(words, Action::press(sight.say(self.does))) } else { Row::fact(words, "") };
        let row = row.icon(self.icon);
        show(match self.more {
            Some(more) if is_selected => row.detail(Detail::Text(sight.say(more).into())),
            _ => row,
        });
    }
}

/// What OK does, beside the name of an action that has no room twice.
fn verb(does: Does) -> oxiflipper_ui::Both {
    match does {
        Does::Lock | Does::LockKeys => Does::Lock.words(),
        Does::TurnOff | Does::LockAndTurnOff => Does::TurnOff.words(),
        Does::DarkDisplay => const { CHANGE.both() },
        Does::Shortcuts | Does::Clock | Does::Dolphin | Does::ThisFlipper | Does::DeleteAll => const { OPEN.both() },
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
            home.memory.put(count, &target, is_there, row);
            count += 1;
        }
        home.memory.has_rows(count);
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
    let scripts = ["/ext/apps/Scripts/Medidor.js", "/ext/badusb/Abrir site.txt"].map(thing);
    give("a-script", filled(Tab::Favorites, 3, &mut favorites().skip(5).chain(scripts)));
    give("", filled(Tab::Remotes, 2, &mut remotes.iter().map(|name| path("infrared/", name, ".ir"))));
    give("", filled(Tab::Cards, 1, &mut cards.iter().map(|name| path("", name, ""))));
    give("", Home::at(Tab::More, 0));
    for tab in [Tab::Favorites, Tab::Remotes, Tab::Cards, Tab::More] {
        give("empty", filled(tab, 0, &mut core::iter::empty()));
    }
    let with = |tab, code| {
        let mut home = Home::at(tab, 0);
        home.memory.rows.is_over(Some(code));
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
