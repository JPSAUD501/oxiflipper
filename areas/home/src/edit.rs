// SPDX-License-Identifier: GPL-3.0-only

//! The pages where the person puts together what is at hand: the favorites, the main menu, and what the arrows open. The
//! two lists look here as they do at home, with "Add" before them. All three lead to the same way to choose something.

use oxiflipper_design::{
    Action, Content, Detail, Drawing, Icon, Key, Line, List as Rows, Message, Name, Picture, Question, Row, Text,
    Touch, View, drawing, leap, step,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{
    Action as Does, Kind, List, MENU, PAGES, Place, REMOTES, TABS, TECHNICAL, TOOLS, first_menu, icon, label, places,
};
use oxiflipper_ui::{
    Answer, Around, Arrow, Both, CardProblem, CardTrouble, Change, Errand, Favorites, Kinds, NoOptions, Pick, Route,
    SdCard, Shown, Sight, Step, Target, Title,
    words::{card, common},
};

use crate::{
    Again, Home, REMOVE, Screen, Under, Why,
    guests::GOT_IT,
    page_of,
    rows::{Entry, Source},
    tabs::{self, Tab},
};

pub const ADD: Both = Both("Add", "Adicionar");
const MENU_ROWS: Both = Both("Menu", "Menu");
const ARROWS: Both = Both("Arrows", "Setas");
const RESET: Both = Both("Reset", "Restaurar");
const RESETS: Both = Both("Reset?", "Restaurar?");
const MOVE: Both = Both("Move", "Mover");
/// Why "Move" does nothing: there is nothing to move it past.
const ONLY_ONE: Both = Both("Only one", "Só há um");
const DROP: Both = Both("Drop", "Soltar");
const NOTHING: Both = Both("Nothing", "Nada");
/// Over the arrows that are held.
const HELD: Both = Both("Held", "Segurando");
/// What is there already is not put there twice.
const SHOW: Both = Both("Show", "Mostrar");
const WHICH_FILE: Both = Both("Which file", "Qual arquivo");
const WHICH_FOLDER: Both = Both("Which folder", "Qual pasta");
const SETTINGS_PAGES: Both = Both("Settings pages", "Páginas de Ajustes");
const CARD: &str = "/ext";

/// Draws the row that is at this place.
type Draws<'a> = dyn Fn(usize, &mut dyn FnMut(Row<'_>)) + 'a;

/// What is put together.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum What {
    List(List),
    Arrows,
}

/// Where the person is in it. The rows of a list are after "Add".
#[derive(Clone, Copy)]
pub struct Editor {
    pub what: What,
    pub row: usize,
}

#[allow(clippy::large_enum_variant, reason = "there is one of it, and no heap to put the path in")]
pub enum Page {
    Rows,
    /// What can be done with one of them.
    Item {
        target: Target,
        selected: usize,
    },
    /// Up and Down take it past the others. Nothing changes before it is dropped.
    Carries {
        target: Target,
        from: usize,
        at: usize,
    },
    /// Which kind of thing to put there.
    Kinds(usize),
    Choices {
        of: Choices,
        selected: usize,
    },
    Resets(usize),
}

/// A list of ours to choose from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Choices {
    /// All but the pages of Settings, which are one row further in.
    Places,
    Pages,
    Actions,
}

/// A kind of thing that can be put there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Offer {
    Nothing,
    Place,
    Action,
    Mod,
    File,
    Folder,
}

impl What {
    pub fn of(entry: &str) -> Option<Self> {
        [Self::List(List::Favorites), Self::List(List::Menu), Self::Arrows]
            .into_iter()
            .find(|what| what.name() == entry)
    }

    const fn name(self) -> &'static str {
        match self {
            Self::List(List::Favorites) => "edit.favorites",
            Self::List(List::Menu) => "edit.menu",
            Self::Arrows => "edit.arrows",
        }
    }

    pub const fn title(self) -> Both {
        match self {
            Self::List(List::Favorites) => tabs::FAVORITES,
            Self::List(List::Menu) => MENU_ROWS,
            Self::Arrows => ARROWS,
        }
    }

    /// The person had nothing of their own before they marked a favorite.
    const fn can_reset(self) -> bool {
        !matches!(self, Self::List(List::Favorites))
    }

    const fn tab(self) -> Option<Tab> {
        match self {
            Self::List(List::Favorites) => Some(Tab::Favorites),
            Self::List(List::Menu) => Some(Tab::More),
            Self::Arrows => None,
        }
    }
}

impl Editor {
    pub const FIRST: Self = Self { what: What::List(List::Favorites), row: 0 };

    /// The arrow that is being changed.
    fn arrow(self) -> Option<Arrow> {
        arrow_at(self.row).filter(|_| self.what == What::Arrows)
    }

    /// The selected row, among those of the list.
    fn index(self) -> usize {
        self.row.saturating_sub(1)
    }
}

/// The row that only says that those after it are held. Nobody stops on it.
const HELD_ROW: usize = Arrow::ALL.len() / 2;
/// The eight, and what parts them.
const ARROW_ROWS: usize = Arrow::ALL.len() + 1;

fn arrow_at(row: usize) -> Option<Arrow> {
    let at = if row > HELD_ROW { row - 1 } else { row };
    Arrow::ALL.get(at).copied().filter(|_| row != HELD_ROW)
}

/// Past the row between them, the way that the person was going.
const fn past_held(had: usize, selected: usize) -> usize {
    if selected != HELD_ROW {
        selected
    } else if had < selected {
        selected + 1
    } else {
        selected - 1
    }
}

/// An arrow with what it opens, or what parts the two kinds.
fn show_arrow(row: usize, does: Both, sight: &Sight<'_, NoOptions>, show: &mut dyn FnMut(Row<'_>)) {
    let Some(arrow) = arrow_at(row) else { return show(Row::fact(sight.say(HELD), "")) };
    let target = sight.home().arrows.get(arrow);
    let opens = target.map_or(sight.say(NOTHING).into(), |target| label(target, sight.language()));
    show(Row::new(opens, Action::press(sight.say(does))).picture(&arrow_picture(arrow)));
}

/// The row after the arrows, the first time that somebody sees them. It opens the page where they are changed.
pub const CHANGES: usize = ARROW_ROWS;

/// The first time: the same rows as on that page, so that the person knows it when they get there.
pub fn show_arrows(selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match at {
        CHANGES => show(Row::of(Action::press(sight.say(common::CHANGE))).icon(Icon::Settings)),
        _ => show_arrow(at, GOT_IT, sight, show),
    };
    let list = Rows { count: CHANGES + 1, selected, row: &row, empty: None };
    to.view("arrows", &View::new(sight.say(ARROWS), Content::List(list)));
}

pub fn step_arrows(had: usize, touch: Touch) -> usize {
    past_held(had, step(had, CHANGES + 1, touch))
}

const fn arrow_words(arrow: Arrow) -> Both {
    match (arrow.key, arrow.is_held) {
        (Key::Up, false) => Both("Up", "Cima"),
        (Key::Down, false) => Both("Down", "Baixo"),
        (Key::Right, false) => Both("Right", "Direita"),
        (_, false) => Both("Left", "Esquerda"),
        (Key::Up, true) => Both("Hold Up", "Segurar cima"),
        (Key::Down, true) => Both("Hold Down", "Segurar baixo"),
        (Key::Right, true) => Both("Hold Right", "Segurar direita"),
        (_, true) => Both("Hold Left", "Segurar esquerda"),
    }
}

/// The arrow, over a line when it is held. The rows have no room for its words beside what it opens.
const fn arrow_picture(arrow: Arrow) -> Drawing<'static> {
    match (arrow.key, arrow.is_held) {
        (Key::Up, false) => drawing!("...#..." "..###.." ".#####." "#######" "...#..." "...#..." "...#..."),
        (Key::Down, false) => drawing!("...#..." "...#..." "...#..." "#######" ".#####." "..###.." "...#..."),
        (Key::Right, false) => drawing!("...#..." "...##.." "...###." "#######" "...###." "...##.." "...#..."),
        (_, false) => drawing!("...#..." "..##..." ".###..." "#######" ".###..." "..##..." "...#..."),
        (Key::Up, true) => {
            drawing!("...#..." "..###.." ".#####." "#######" "...#..." "...#..." "......." "#######" "#######")
        }
        (Key::Down, true) => {
            drawing!("...#..." "...#..." "#######" ".#####." "..###.." "...#..." "......." "#######" "#######")
        }
        (Key::Right, true) => {
            drawing!("...#..." "...##.." "######." "#######" "######." "...##.." "...#..." "......." "#######")
        }
        (_, true) => {
            drawing!("...#..." "..##..." ".######" "#######" ".######" "..##..." "...#..." "......." "#######")
        }
    }
}

impl Offer {
    const ALL: [Self; 6] = [Self::Nothing, Self::Place, Self::Action, Self::Mod, Self::File, Self::Folder];

    const fn words(self) -> Both {
        match self {
            Self::Nothing => NOTHING,
            Self::Place => Both("Place", "Lugar"),
            Self::Action => Both("Action", "Ação"),
            Self::Mod => Both("Mod", "Mod"),
            Self::File => Both("File", "Arquivo"),
            Self::Folder => Both("Folder", "Pasta"),
        }
    }

    const fn icon(self) -> Icon {
        match self {
            Self::Nothing => Icon::Cross,
            Self::Place => Icon::House,
            Self::Action => Icon::Tools,
            Self::Mod => Icon::Mod,
            Self::File => Icon::File,
            Self::Folder => Icon::Folder,
        }
    }

    fn of(target: Option<&Target>) -> Self {
        match target {
            None => Self::Nothing,
            Some(Target::Place(_)) => Self::Place,
            Some(Target::Action(_)) => Self::Action,
            Some(Target::Mod(_)) => Self::Mod,
            Some(Target::Thing(_) | Target::File(_)) => Self::File,
            Some(Target::Folder(_)) => Self::Folder,
        }
    }

    fn all(is_arrow: bool, has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = Self> {
        Self::ALL.into_iter().filter(move |offer| match offer {
            Self::Nothing => is_arrow,
            Self::Place | Self::Action => true,
            Self::Mod => has("mods"),
            Self::File | Self::Folder => has("files"),
        })
    }
}

/// A row to choose from.
#[derive(Clone, Copy)]
enum Choice {
    Place(&'static Place),
    Action(Does),
    Pages,
}

impl Choice {
    fn target(self) -> Option<Target> {
        match self {
            Self::Place(place) => Some(place.target()),
            Self::Action(does) => Some(does.target()),
            Self::Pages => None,
        }
    }
}

impl Choices {
    const fn title(self) -> Both {
        match self {
            Self::Places => Offer::Place.words(),
            Self::Pages => SETTINGS_PAGES,
            Self::Actions => Offer::Action.words(),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Places => "edit.place",
            Self::Pages => "edit.page",
            Self::Actions => "edit.action",
        }
    }

    /// Those that lead somewhere on this device.
    fn all(self, has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = Choice> {
        let of = |is_wanted: bool| move |_: &&Place| is_wanted;
        let places = TABS.iter().chain(&MENU).chain(&TECHNICAL).chain(&TOOLS).chain(&REMOTES);
        let places = places.filter(of(self == Self::Places)).chain(PAGES.iter().filter(of(self == Self::Pages)));
        let places = places.filter(move |place| has(place.screen)).map(Choice::Place);
        let actions = Does::ALL.into_iter().filter(move |_| self == Self::Actions);
        let actions = actions.filter(move |does| page_of(*does).is_none_or(has)).map(Choice::Action);
        places.chain(actions).chain((self == Self::Places).then_some(Choice::Pages))
    }
}

/// The row that is at this place while one is carried from there to here.
const fn under(place: usize, from: usize, at: usize) -> usize {
    if from <= place && place < at {
        place + 1
    } else if at < place && place <= from {
        place - 1
    } else {
        place
    }
}

impl Home {
    pub(crate) fn list_of<'a>(list: List, around: &'a mut Around<'_, '_, NoOptions>) -> &'a mut Favorites {
        match list {
            List::Favorites => around.favorites(),
            List::Menu => &mut around.home().menu,
        }
    }

    pub(crate) fn edits(&mut self, what: What, page: Page) {
        if what.tab().is_some_and(|tab| tab.source() != self.tab.source()) {
            self.rows = Default::default();
        }
        if let Some(tab) = what.tab() {
            self.tab = tab;
        }
        (self.editor, self.screen) = (Editor { what, row: 0 }, Screen::Edit(page));
    }

    /// To where what was put together is used.
    fn leaves_editor(&mut self) -> Step {
        self.screen = if self.editor.what == What::Arrows { Screen::Dolphin } else { Screen::Tabs };
        Change::Returned.into()
    }

    /// Which rows are to be read, and the one that the person is on.
    pub(crate) fn edited(&self, page: &Page) -> Option<(Source, usize)> {
        let What::List(list) = self.editor.what else { return None };
        match page {
            Page::Rows | Page::Item { .. } => Some((Source::List(list), self.editor.index())),
            Page::Carries { at, .. } => Some((Source::List(list), *at)),
            Page::Kinds(_) | Page::Choices { .. } | Page::Resets(_) => None,
        }
    }

    fn count_edited(&self) -> usize {
        let rows = match self.editor.what {
            What::List(_) => 1 + self.rows.count.unwrap_or(0),
            What::Arrows => ARROW_ROWS,
        };
        rows + usize::from(self.editor.what.can_reset())
    }

    /// What is there now: for an arrow this one alone, and for a list whether it has it.
    fn has_already(&self, target: &Target, favorites: &Favorites, menu: &Favorites, now: Option<&Target>) -> bool {
        match self.editor.what {
            What::List(List::Favorites) => favorites.row(target).is_some(),
            What::List(List::Menu) => menu.row(target).is_some(),
            What::Arrows => now == Some(target),
        }
    }

    pub(crate) fn show_editor(&self, page: &Page, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let press = |words| Action::press(sight.say(words));
        let what = self.editor.what;
        let language = sight.language();
        let has = |screen: &str| sight.has(screen);
        let now = self.editor.arrow().and_then(|arrow| sight.home().arrows.get(arrow));
        let show_list = |to: &mut Shown<'_>, name, title: Both, count, selected, row: &Draws<'_>| {
            let list = Rows { count, selected, row, empty: None };
            to.view(name, &View::new(sight.say(title), Content::List(list)));
        };
        match page {
            Page::Rows => match self.nothing_to_edit(sight.card()) {
                Some(content) => {
                    let content = content.map_or(Content::Loading(sight.say(common::OPENING)), |(heading, body)| {
                        let (heading, body) = (sight.say(heading), sight.say(body));
                        let picture = Picture::Icon(Icon::SdCard);
                        Content::Message(Message { picture, heading, body, progress: None })
                    });
                    to.view(what.name(), &View::new(sight.say(what.title()), content));
                }
                None => {
                    let count = self.count_edited();
                    let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                        if what.can_reset() && at + 1 == count {
                            return show(Row::of(press(RESET)).icon(Icon::Turn));
                        }
                        if what == What::Arrows {
                            return show_arrow(at, common::CHANGE, sight, show);
                        }
                        match at.checked_sub(1) {
                            None => show(Row::of(press(ADD)).icon(Icon::Plus)),
                            Some(at) => self.show_edited(at, Some(press(common::CHANGE)), sight, show),
                        }
                    };
                    show_list(to, what.name(), what.title(), count, self.editor.row, &row);
                }
            },
            Page::Item { target, selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    show(match at {
                        0 if self.can_move() => Row::of(press(MOVE)).icon(Icon::Move),
                        0 => Row::fact(sight.say(MOVE), sight.say(ONLY_ONE)).icon(Icon::Move),
                        _ => Row::of(press(REMOVE)).icon(Icon::Cross),
                    });
                };
                let list = Rows { count: 2, selected: *selected, row: &row, empty: None };
                to.view("edit.item", &View::new(label(target, language), Content::Menu(list)));
            }
            Page::Carries { target, from, at } => {
                let row = |place: usize, show: &mut dyn FnMut(Row<'_>)| {
                    if place == *at {
                        let row = Row::new(label(target, language), press(DROP)).icon(icon(target));
                        return show(row.detail(Detail::Carried));
                    }
                    self.show_edited(under(place, *from, *at), None, sight, show);
                };
                show_list(to, "edit.move", MOVE, self.rows.count.unwrap_or(0), *at, &row);
            }
            Page::Kinds(selected) => {
                let arrow = self.editor.arrow();
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(offer) = Offer::all(arrow.is_some(), &has).nth(at) else { return };
                    let (does, detail) = match offer {
                        Offer::Nothing => (common::USE, Detail::Chosen(now.is_none())),
                        _ => (common::OPEN, Detail::More),
                    };
                    show(Row::new(sight.say(offer.words()), press(does)).icon(offer.icon()).detail(detail));
                };
                let title = arrow.map_or(ADD, arrow_words);
                show_list(to, "edit.add", title, Offer::all(arrow.is_some(), &has).count(), *selected, &row);
            }
            Page::Choices { of, selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(choice) = of.all(&has).nth(at) else { return };
                    let Some(target) = choice.target() else {
                        let row = Row::new(Name(sight.say(SETTINGS_PAGES)), press(common::OPEN));
                        return show(row.icon(Icon::Settings).detail(Detail::More));
                    };
                    let is_there = self.has_already(&target, sight.favorites, &sight.home().menu, now);
                    let does = match (what, is_there) {
                        (What::Arrows, _) => common::USE,
                        (What::List(_), true) => SHOW,
                        (What::List(_), false) => ADD,
                    };
                    let row = Row::new(label(&target, language), press(does)).detail(Detail::Chosen(is_there));
                    // All the pages have the same one, and their names need the room.
                    show(if *of == Choices::Pages { row } else { row.icon(icon(&target)) });
                };
                show_list(to, of.name(), of.title(), of.all(&has).count(), *selected, &row);
            }
            Page::Resets(selected) => {
                let answers = [press(common::KEEP), press(RESET).commits()];
                let thing = Name(sight.say(what.title()));
                let question =
                    Question { icon: Icon::Turn, thing, words: "", by: "", answers: &answers, selected: *selected };
                to.view("edit.reset", &View::new(sight.say(RESETS), Content::Question(question)));
            }
        }
    }

    /// A row as it is at home, but for what OK does. Beside the one that is carried there is nothing to do with it.
    fn show_edited(
        &self,
        at: usize,
        action: Option<Action<'_>>,
        sight: &Sight<'_, NoOptions>,
        show: &mut dyn FnMut(Row<'_>),
    ) {
        let Some(Entry { target, is_there, .. }) = self.rows.get(at) else { return show(Row::fact("…", "")) };
        let name = label(target, sight.language());
        show(match action {
            Some(action) => Row::new(name, action).icon(if *is_there { icon(target) } else { Icon::Warning }),
            None => Row::fact(name, "").icon(icon(target)),
        });
    }

    /// Why there are no rows. Nothing in it is that they are on their way.
    fn nothing_to_edit(&self, sd: Option<SdCard>) -> Option<Option<(Both, Both)>> {
        if self.editor.what == What::Arrows || self.rows.count.is_some() && self.rows.problem.is_none() {
            return None;
        }
        match (sd, self.rows.problem) {
            (Some(SdCard::Missing), Some(_)) | (_, Some(ProblemCode::NoCard)) => {
                Some(Some((card::MISSING, card::PUT_ONE_IN)))
            }
            (_, Some(_)) => Some(Some((card::NOT_READ, card::TRY_ANOTHER))),
            (_, None) => Some(None),
        }
    }

    /// One that is alone has nowhere to go.
    fn can_move(&self) -> bool {
        self.rows.count.unwrap_or(0) > 1
    }

    pub(crate) fn touch_editor(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Screen::Edit(page) = &mut self.screen else { return Change::Stay.into() };
        let is_back = touch == Touch::Press(Key::Back);
        let (count, selected) = match page {
            Page::Rows => {
                if self.nothing_to_edit(around.card()).is_some() {
                    return if is_back { self.leaves_editor() } else { Change::Stay.into() };
                }
                let count = self.count_edited();
                match (is_back, is_ok) {
                    (true, _) => return self.leaves_editor(),
                    (_, true) => return self.opens_row(count, around),
                    _ => (count, &mut self.editor.row),
                }
            }
            _ if is_back => {
                self.screen = Screen::Edit(match page {
                    Page::Choices { of: Choices::Pages, .. } => {
                        let has = |screen: &str| around.has(screen);
                        let of = Choices::Places;
                        Page::Choices { of, selected: of.all(&has).count().saturating_sub(1) }
                    }
                    Page::Choices { of, .. } => {
                        let offer = if *of == Choices::Actions { Offer::Action } else { Offer::Place };
                        Page::Kinds(self.row_of(offer, around))
                    }
                    _ => Page::Rows,
                });
                return Change::Returned.into();
            }
            Page::Item { target, selected } => {
                let can_move = self.rows.count.unwrap_or(0) > 1;
                if is_ok {
                    let target = target.clone();
                    if *selected == 0 {
                        if !can_move {
                            return Change::Stay.into();
                        }
                        let from = self.editor.index();
                        self.screen = Screen::Edit(Page::Carries { target, from, at: from });
                        return Change::Opened.into();
                    }
                    let What::List(list) = self.editor.what else { return Change::Stay.into() };
                    return self.remove(Under::Editor, list, target, around);
                }
                (2, selected)
            }
            Page::Carries { target, from, at } => {
                if is_ok {
                    let (target, from, at) = (target.clone(), *from, *at);
                    return self.drops(&target, from, at, around);
                }
                (self.rows.count.unwrap_or(0), at)
            }
            Page::Kinds(selected) => {
                let is_arrow = self.editor.what == What::Arrows;
                let has = |screen: &str| around.has(screen);
                if is_ok {
                    let Some(offer) = Offer::all(is_arrow, &has).nth(*selected) else { return Change::Stay.into() };
                    return self.offers(offer, around);
                }
                (Offer::all(is_arrow, &has).count(), selected)
            }
            Page::Choices { of, selected } => {
                let has = |screen: &str| around.has(screen);
                if is_ok {
                    let choice = of.all(&has).nth(*selected);
                    return match choice.map(Choice::target) {
                        None => Change::Stay.into(),
                        Some(Some(target)) => self.takes(Some(target), around),
                        Some(None) => self.chooses(Choices::Pages, around),
                    };
                }
                (of.all(&has).count(), selected)
            }
            Page::Resets(selected) => {
                if is_ok {
                    return if *selected == 0 {
                        self.screen = Screen::Edit(Page::Rows);
                        Change::Returned.into()
                    } else {
                        self.resets(around)
                    };
                }
                (2, selected)
            }
        };
        let had = *selected;
        *selected = if count > 2 { leap(had, count, touch) } else { step(had, count, touch) };
        let is_same = *selected == had;
        if self.editor.what == What::Arrows && matches!(self.screen, Screen::Edit(Page::Rows)) {
            self.editor.row = past_held(had, self.editor.row);
        }
        if is_same { Change::Stay.into() } else { Change::Moved.into() }
    }

    fn opens_row(&mut self, count: usize, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let row = self.editor.row.min(count - 1);
        self.editor.row = row;
        let page = if self.editor.what.can_reset() && row + 1 == count {
            Page::Resets(0)
        } else if let Some(arrow) = self.editor.arrow() {
            let offer = Offer::of(around.home().arrows.get(arrow));
            Page::Kinds(self.row_of(offer, around))
        } else if row == 0 {
            Page::Kinds(0)
        } else {
            let Some(entry) = self.rows.get(row - 1) else { return Change::Stay.into() };
            Page::Item { target: entry.target.clone(), selected: 0 }
        };
        self.goes(Screen::Edit(page))
    }

    fn row_of(&self, offer: Offer, around: &Around<'_, '_, NoOptions>) -> usize {
        let is_arrow = self.editor.what == What::Arrows;
        Offer::all(is_arrow, &|screen| around.has(screen)).position(|other| other == offer).unwrap_or(0)
    }

    /// Goes on to the things of this kind.
    fn offers(&mut self, offer: Offer, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let pick = |title, files, takes_folder| {
            Errand::Pick(Pick { title: Title::Ours(title), files, takes_folder, folder: Line::of(CARD) })
        };
        let errand = match offer {
            Offer::Nothing => return self.takes(None, around),
            Offer::Place => return self.chooses(Choices::Places, around),
            Offer::Action => return self.chooses(Choices::Actions, around),
            Offer::Mod => Errand::PickMod,
            Offer::File => pick(WHICH_FILE, Kinds::new(&[Kinds::ANY]).unwrap_or_default(), false),
            Offer::Folder => pick(WHICH_FOLDER, Kinds::none(), true),
        };
        if around.card() == Some(SdCard::Missing) {
            return Step::Card(CardProblem::Unusable.into());
        }
        Step::Go(Route::Errand(errand))
    }

    /// On the row of what an arrow opens now.
    fn chooses(&mut self, of: Choices, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let now = self.editor.arrow().and_then(|arrow| around.home().arrows.get(arrow).cloned());
        let has = |screen: &str| around.has(screen);
        let is_now = |choice: Choice| now.is_some() && choice.target() == now;
        let is_in_pages = of == Choices::Places && Choices::Pages.all(&has).any(is_now);
        let of = if is_in_pages { Choices::Pages } else { of };
        let selected = of.all(&has).position(is_now).unwrap_or(0);
        self.goes(Screen::Edit(Page::Choices { of, selected }))
    }

    /// What the person picked in the lists of files or of mods.
    pub(crate) fn picked(&mut self, answer: &Answer, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Screen::Edit(Page::Kinds(selected)) = self.screen else { return Change::Returned.into() };
        let is_arrow = self.editor.what == What::Arrows;
        let offer = Offer::all(is_arrow, &|screen| around.has(screen)).nth(selected);
        let target = match answer {
            Answer::Picked(target) => target.clone(),
            Answer::Path(path) if offer == Some(Offer::Folder) => Target::Folder(path.clone()),
            Answer::Path(path) if Kind::of(path.as_str()).is_some() => Target::Thing(path.clone()),
            Answer::Path(path) => Target::File(path.clone()),
            _ => return Change::Returned.into(),
        };
        self.takes(Some(target), around)
    }

    /// Puts it where it was wanted, and goes to its row.
    pub(crate) fn takes(&mut self, target: Option<Target>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let (What::List(list), Some(target)) = (self.editor.what, &target) else {
            if let Some(arrow) = self.editor.arrow() {
                around.home().arrows.set(arrow, target);
            }
            self.screen = Screen::Edit(Page::Rows);
            return Change::Returned.into();
        };
        let rows = Self::list_of(list, around);
        let had = rows.count();
        let added = rows.add(target.clone(), None);
        let is_new = rows.count() > had;
        match added {
            Err(ProblemCode::Full) => self.fail(target.clone(), Why::Full),
            Err(code) => self.not_saved(target.clone(), code, Again::Takes, around),
            Ok(row) => {
                let index = Self::shown_row(list, row, around);
                self.editor.row = index + 1;
                if is_new {
                    self.rows.add(Entry { index, target: target.clone(), is_there: true });
                }
                self.screen = Screen::Edit(Page::Rows);
                Change::Returned.into()
            }
        }
    }

    /// The row of the file among those that are shown, which have none that leads nowhere on this device.
    fn shown_row(list: List, row: usize, around: &mut Around<'_, '_, NoOptions>) -> usize {
        let is_hidden_before = |place: &&Place| {
            !around.has(place.screen)
                && Self::list_of(list, around).row(&place.target()).is_some_and(|other| other < row)
        };
        row - places().filter(is_hidden_before).count()
    }

    /// The person put it down here. What is not shown on this device keeps its place beside its neighbor.
    pub(crate) fn drops(
        &mut self,
        target: &Target,
        from: usize,
        at: usize,
        around: &mut Around<'_, '_, NoOptions>,
    ) -> Step {
        let What::List(list) = self.editor.what else { return Change::Stay.into() };
        let Some(there) = self.rows.get(at).map(|entry| entry.target.clone()) else { return Change::Stay.into() };
        let rows = Self::list_of(list, around);
        let moved = match (rows.row(target), rows.row(&there)) {
            (Some(from), Some(to)) => rows.shift(from, to),
            _ => Err(ProblemCode::NotFound),
        };
        if let Err(code) = moved {
            return self.not_saved(target.clone(), code, Again::Drops { from, at }, around);
        }
        self.rows.shift(from, at);
        self.editor.row = at + 1;
        self.screen = Screen::Edit(Page::Rows);
        Change::Returned.into()
    }

    pub(crate) fn resets(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match self.editor.what {
            What::Arrows => around.home().arrows.reset(),
            What::List(list) => {
                if let Err(code) = Self::list_of(list, around).reset(first_menu()) {
                    let title = Line::of(self.editor.what.title().of(around.settings().language));
                    return match CardTrouble::of(code) {
                        Some(trouble) => Step::Card(trouble.titled(Title::Theirs(title))),
                        None => self.fail(Target::Place(Text::of(TABS[4].name)), Why::NotSaved(code, Again::Resets)),
                    };
                }
                self.rows = Default::default();
            }
        }
        self.editor.row = 0;
        self.screen = Screen::Edit(Page::Rows);
        Change::Returned.into()
    }
}

pub fn scenes(give: &mut dyn FnMut(&'static str, Home)) {
    let thing = |path| Target::Thing(Line::of(path));
    let menu = || TABS[1..2].iter().chain(&MENU).map(Place::target);
    let filled = |what, row, page, targets: &mut dyn Iterator<Item = Target>| {
        let mut home = Home::default();
        home.edits(what, page);
        home.editor.row = row;
        let mut count = 0;
        for target in targets {
            home.rows.put(Entry { index: count, target, is_there: true });
            count += 1;
        }
        home.rows.is_read(count);
        home
    };
    let favorites = || [thing("/ext/subghz/Garagem.sub"), thing("/ext/nfc/Crachá do escritório.nfc")].into_iter();
    let (list, more) = (What::List(List::Favorites), What::List(List::Menu));
    let kinds = || Page::Kinds(0);
    give("", filled(list, 1, Page::Rows, &mut favorites()));
    give("empty", filled(list, 0, Page::Rows, &mut core::iter::empty()));
    give("", filled(more, 3, Page::Rows, &mut menu()));
    give("last", filled(more, 11, Page::Rows, &mut menu()));
    give("", filled(What::Arrows, 0, Page::Rows, &mut core::iter::empty()));
    give("held", filled(What::Arrows, 8, Page::Rows, &mut core::iter::empty()));
    let badge = || thing("/ext/nfc/Crachá do escritório.nfc");
    give("", filled(list, 2, Page::Item { target: badge(), selected: 0 }, &mut favorites()));
    give("alone", filled(list, 1, Page::Item { target: badge(), selected: 0 }, &mut core::iter::once(badge())));
    give("", filled(list, 2, Page::Carries { target: badge(), from: 1, at: 0 }, &mut favorites()));
    give("", filled(more, 0, kinds(), &mut menu()));
    give("an-arrow", filled(What::Arrows, 8, Page::Kinds(2), &mut core::iter::empty()));
    let chosen = |of, selected| Page::Choices { of, selected };
    give("", filled(more, 0, chosen(Choices::Places, 0), &mut menu()));
    give("", filled(more, 0, chosen(Choices::Pages, 0), &mut menu()));
    give("", filled(more, 0, chosen(Choices::Actions, 2), &mut menu()));
    give("", filled(What::Arrows, 0, Page::Resets(0), &mut core::iter::empty()));
    let mut without_card = filled(list, 0, Page::Rows, &mut core::iter::empty());
    without_card.rows.is_over(Some(ProblemCode::NoCard));
    give("no-card", without_card);
}
