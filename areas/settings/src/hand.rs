// SPDX-License-Identifier: GPL-3.0-only

//! What the person has at hand at home: the favorites, the main menu, and what each arrow opens. The first two are one
//! screen with two lists.

use oxiflipper_design::{
    Action as Press, Content, Detail, Icon, Key, Line, List as Rows, Message, Picture, Row, Signal, Text, Touch, Turn,
    View, leap, step, within,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{
    Action, Entry, Kind, List, MENU, PAGES, Part, Place, REMOTES, TABS, TECHNICAL, Window, icon, label, row_at,
};
use oxiflipper_ui::{
    Answer, Arrow, Both, Change, Ending, Errand, Favorites, Kinds, NoOptions, Pick, Route, Says, SdCard, Shown, Sight,
    Target, Title,
    words::{card, common},
};

use crate::{
    Around, Found,
    rows::{Note, RESET},
    show::{Asked, Notice},
};

const ADD: Both = Both("Add", "Adicionar");
const MOVE: Both = Both("Move", "Mover");
const REMOVE: Both = Both("Remove", "Tirar");
const REMOVED: Both = Both("Removed", "Tirado");
const UNDO: Both = Both("Undo", "Desfazer");
const DROP: Both = Both("Drop", "Soltar");
const NOTHING: Both = Both("Nothing", "Nada");
pub(crate) const NOT_SAVED: Both = Both("Not saved", "Não salvou");
const NO_ROOM: Both = Both("No room", "Sem lugar");
const SETTINGS_PAGES: Both = Both("Settings pages", "Páginas de Ajustes");
/// The same where the whole of it has no room.
const CARD_SHORT: Both = Both("File", "Arquivo");
const PAGES_SHORT: Both = Both("Pages", "Páginas");
/// Where all of the card begins.
const CARD: &str = "/ext";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Of {
    Favorites,
    Menu,
    Arrows,
}

impl Of {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Favorites => "home.favorites",
            Self::Menu => "home.menu",
            Self::Arrows => "home.arrows",
        }
    }

    /// The same, for whoever opens it from anywhere.
    pub const fn spot(self) -> &'static str {
        match self {
            Self::Favorites => "settings.home.favorites",
            Self::Menu => "settings.home.menu",
            Self::Arrows => "settings.home.arrows",
        }
    }

    pub const fn title(self) -> Both {
        match self {
            Self::Favorites => Both("Favorites", "Favoritos"),
            Self::Menu => Both("Menu", "Menu"),
            Self::Arrows => Both("Arrows", "Setas"),
        }
    }

    pub fn find(entry: &str) -> Option<Self> {
        [Self::Favorites, Self::Menu, Self::Arrows].into_iter().find(|of| of.name() == entry)
    }
}

/// The arrows as a person counts them, and not as their file does.
const ARROWS: [(Arrow, Both); 8] = [
    (Arrow { key: Key::Up, is_held: false }, Both("Up", "Cima")),
    (Arrow { key: Key::Down, is_held: false }, Both("Down", "Baixo")),
    (Arrow { key: Key::Left, is_held: false }, Both("Left", "Esquerda")),
    (Arrow { key: Key::Right, is_held: false }, Both("Right", "Direita")),
    (Arrow { key: Key::Up, is_held: true }, Both("Hold Up", "Segurar cima")),
    (Arrow { key: Key::Down, is_held: true }, Both("Hold Down", "Segurar baixo")),
    (Arrow { key: Key::Left, is_held: true }, Both("Hold Left", "Segurar esquerda")),
    (Arrow { key: Key::Right, is_held: true }, Both("Hold Right", "Segurar direita")),
];

/// What a held arrow is called in a list that is held upright, where only the selected row has room for all of its name.
const fn short_name(arrow: Arrow) -> Option<Both> {
    Some(match arrow {
        Arrow { is_held: false, .. } => return None,
        Arrow { key: Key::Up, .. } => Both("Hold Up", "Seg. cima"),
        Arrow { key: Key::Down, .. } => Both("Hold Down", "Seg. baixo"),
        Arrow { key: Key::Left, .. } => Both("Hold Left", "Seg. esq."),
        Arrow { .. } => Both("Hold Right", "Seg. dir."),
    })
}

pub(crate) struct Hand {
    of: Of,
    on: On,
    refused: Option<Refused>,
    /// In the list with all of its rows: "Add", what is there, and "Reset". Of the arrows it is the one that is changed.
    selected: usize,
    /// Of the favorites or of the menu.
    window: Window,
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put the paths in")]
enum On {
    List,
    /// A row on its way to another place.
    Carried {
        from: usize,
        to: usize,
        /// It is far from where it was, and still to be shown.
        entry: Option<Entry>,
        /// Somebody else brought the person here for this alone.
        is_visit: bool,
    },
    /// What can be done with one of them.
    Item {
        target: Target,
        row: usize,
    },
    /// It can come back to the row that it had.
    Removed {
        target: Target,
        at: usize,
    },
    Pick {
        shelf: Shelf,
        row: usize,
        /// What they picked in another area and was not taken yet.
        picked: Option<Target>,
    },
    Reset {
        row: usize,
    },
}

impl On {
    const fn pick(shelf: Shelf, row: usize) -> Self {
        Self::Pick { shelf, row, picked: None }
    }
}

/// A change that was not taken. It says so over the screen where the person asked for it, which stays as it was.
struct Refused {
    why: Both,
    /// The same may go well another time.
    can_try: bool,
}

/// What there is to pick from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shelf {
    Sorts,
    Places,
    Pages,
    Actions,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sort {
    /// Only an arrow can have nothing.
    Nothing,
    Place,
    Action,
    Mod,
    /// A file or a folder.
    Card,
}

impl Sort {
    const ALL: [Self; 5] = [Self::Nothing, Self::Place, Self::Action, Self::Mod, Self::Card];

    const fn of(target: Option<&Target>) -> Self {
        match target {
            None => Self::Nothing,
            Some(Target::Place(_)) => Self::Place,
            Some(Target::Action(_)) => Self::Action,
            Some(Target::Mod(_)) => Self::Mod,
            Some(Target::Thing(_) | Target::File(_) | Target::Folder(_)) => Self::Card,
        }
    }

    const fn words(self) -> Both {
        match self {
            Self::Nothing => NOTHING,
            Self::Place => Both("Place", "Lugar"),
            Self::Action => Both("Action", "Ação"),
            Self::Mod => Both("Mod", "Mod"),
            Self::Card => Both("File or folder", "Arquivo ou pasta"),
        }
    }
}

/// The places that this device has, but for the pages of Settings, which are a list of their own.
fn places(has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = &'static Place> {
    TABS.iter().chain(&MENU).chain(&TECHNICAL).chain(&REMOTES).filter(|place| has(place.screen))
}

fn pages(has: &dyn Fn(&str) -> bool) -> impl Iterator<Item = &'static Place> {
    PAGES.iter().filter(|place| has(place.screen))
}

fn place(place: &Place) -> Target {
    Target::Place(Text::of(place.name))
}

fn action(action: Action) -> Target {
    Target::Action(Text::of(action.name()))
}

/// Why a list did not take a change.
pub(crate) const fn reason(code: ProblemCode) -> Both {
    match code {
        ProblemCode::NoCard => card::MISSING,
        ProblemCode::CardUnreadable => card::NOT_READ,
        ProblemCode::Full => NO_ROOM,
        ProblemCode::Protected | ProblemCode::CardLocked => card::LOCKED,
        _ => common::FAILED,
    }
}

/// What came of a touch.
#[allow(clippy::large_enum_variant, reason = "it is read at once, and there is no heap to put the path in")]
pub(crate) enum Next {
    Stays(Change),
    Leaves,
    Goes(Route),
    /// The menu goes back to how it came, which is a work.
    Resets,
}

/// What is there in the place of the rows.
#[derive(Clone, Copy)]
enum Instead {
    NoCard,
    NotRead,
    Failed,
    Loading,
}

impl Hand {
    pub fn new(of: Of) -> Self {
        Self::on(of, 0)
    }

    /// On one of all the rows that the list shows.
    pub fn on(of: Of, selected: usize) -> Self {
        let list = if of == Of::Menu { List::Menu } else { List::Favorites };
        Self { of, on: On::List, refused: None, selected, window: Window::new(list) }
    }

    /// For whoever only wants this one of the favorites, or of the menu, somewhere else.
    pub fn carrying(of: Of, row: usize) -> Self {
        let on = match of {
            Of::Arrows => On::List,
            Of::Favorites | Of::Menu => On::Carried { from: row, to: row, entry: None, is_visit: true },
        };
        Self { on, ..Self::on(of, if of == Of::Arrows { row } else { row + 1 }) }
    }

    pub const fn of(&self) -> Of {
        self.of
    }

    /// Where to begin again, when nothing is lost by that.
    pub const fn row(&self) -> Option<usize> {
        if let On::List = self.on { Some(self.selected) } else { None }
    }

    pub const fn says(&self) -> Says {
        match self.on {
            _ if self.refused.is_some() => Says::Signal(Signal::Failed),
            On::Removed { .. } => Says::Signal(Signal::Done),
            _ => Says::Nothing,
        }
    }

    /// How many the list has, as far as anyone knows.
    fn count(&self) -> usize {
        self.window.count().unwrap_or(0)
    }

    /// Of the list with all of its rows.
    fn rows(&self) -> usize {
        match self.of {
            Of::Favorites => self.count() + 1,
            Of::Menu => self.count() + 2,
            Of::Arrows => ARROWS.len() + 1,
        }
    }

    pub fn wants(&self) -> Option<Part> {
        let row = match (self.of, &self.on) {
            (Of::Arrows, _) | (_, On::Pick { .. }) => return None,
            (_, On::Carried { to, .. }) => *to,
            _ => self.selected.saturating_sub(1),
        };
        self.window.wants(row)
    }

    pub fn begins(&mut self, part: Part) {
        self.window.begins(part);
    }

    pub fn read_again(&mut self) {
        self.window.read_again();
    }

    pub fn find(&mut self, found: Found) -> Change {
        match found {
            Found::Row(entry) => {
                if let On::Carried { from, entry: carried @ None, .. } = &mut self.on
                    && *from == entry.index
                {
                    *carried = Some(entry.clone());
                }
                let is_same = self.window.get(entry.index).is_some_and(|old| old.target == entry.target);
                self.window.put(entry);
                if is_same { Change::Stay } else { Change::Keys }
            }
            Found::Count(count) => {
                let before = self.window.count();
                self.window.is_read(count);
                // Whoever wanted it carried meant a list that is shorter by now.
                if let On::Carried { from, .. } = self.on
                    && from >= count
                {
                    self.on = On::List;
                }
                if before == Some(count) { Change::Stay } else { Change::Keys }
            }
            _ => Change::Stay,
        }
    }

    pub fn is_over(&mut self, ending: Ending) -> Change {
        let problem = match ending {
            Ending::Failed(code) => Some(code),
            Ending::Done | Ending::Stopped => None,
        };
        self.window.is_over(problem);
        if problem.is_some() { Change::Keys } else { Change::Stay }
    }

    /// Both lists are on the card. What was read of them stays on the display when it goes, and the arrows are known
    /// without it.
    fn instead(&self, card: Option<SdCard>) -> Option<Instead> {
        let is_known = self.of == Of::Arrows || self.window.count().is_some();
        if is_known || !matches!(self.on, On::List | On::Carried { .. }) {
            return None;
        }
        match (card, self.window.problem()) {
            (Some(SdCard::Missing), _) | (_, Some(ProblemCode::NoCard)) => Some(Instead::NoCard),
            (Some(SdCard::Bad(_)), _) | (_, Some(ProblemCode::CardUnreadable)) => Some(Instead::NotRead),
            (Some(SdCard::Reading), _) => Some(Instead::Loading),
            (_, Some(_)) => Some(Instead::Failed),
            (_, None) => Some(Instead::Loading),
        }
    }

    fn favorites<'a>(&self, around: &'a mut Around<'_, '_>) -> &'a mut Favorites {
        match self.window.list() {
            List::Favorites => around.favorites(),
            List::Menu => &mut around.home().menu,
        }
    }

    /// The arrow that is changed, when it is one.
    fn arrow(&self) -> Option<(Arrow, Both)> {
        if self.of == Of::Arrows { ARROWS.get(self.selected).copied() } else { None }
    }

    /// What to pick for.
    fn picks_for(&self) -> Both {
        self.arrow().map_or(ADD, |(_, words)| words)
    }

    fn sorts(&self) -> &'static [Sort] {
        if self.of == Of::Arrows { &Sort::ALL } else { &Sort::ALL[1..] }
    }

    fn goes(&mut self, on: On) -> Next {
        self.on = on;
        Next::Stays(Change::Opened)
    }

    fn back_to(&mut self, on: On) -> Next {
        self.on = on;
        Next::Stays(Change::Returned)
    }

    fn back_on(&mut self, index: usize) -> Next {
        self.selected = index + 1;
        self.back_to(On::List)
    }

    fn not_saved(&mut self, code: ProblemCode) -> Next {
        if code == ProblemCode::NotFound {
            // The list is another one by now.
            self.window.read_again();
        }
        let can_try = !matches!(code, ProblemCode::Full | ProblemCode::NotFound);
        self.refused = Some(Refused { why: reason(code), can_try });
        Next::Stays(Change::Opened)
    }

    /// Nothing is changed that no card can keep.
    fn can_keep(around: &Around<'_, '_>) -> Result<(), ProblemCode> {
        match around.card() {
            Some(SdCard::Missing) => Err(ProblemCode::NoCard),
            Some(SdCard::Bad(_)) => Err(ProblemCode::CardUnreadable),
            Some(SdCard::Reading) => Err(ProblemCode::Busy),
            Some(SdCard::Ready { .. }) | None => Ok(()),
        }
    }

    fn touch_refused(&mut self, is_back: bool, is_ok: bool, around: &mut Around<'_, '_>) -> Next {
        let again = is_ok && self.refused.as_ref().is_some_and(|refused| refused.can_try);
        if !is_back && !again {
            return Next::Stays(Change::Stay);
        }
        self.refused = None;
        let picked = if let On::Pick { picked, .. } = &mut self.on { picked.take() } else { None };
        match picked {
            _ if is_back => Next::Stays(Change::Returned),
            Some(target) => self.choose_picked(target, around),
            None => self.touch(Touch::Press(Key::Ok), true, around),
        }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Next {
        let is_back = touch == Touch::Press(Key::Back);
        if self.refused.is_some() {
            return self.touch_refused(is_back, is_ok, around);
        }
        if let Some(instead) = self.instead(around.card()) {
            return match instead {
                _ if is_back => Next::Leaves,
                Instead::Failed if is_ok => {
                    self.window.read_again();
                    Next::Stays(Change::Moved)
                }
                _ => Next::Stays(Change::Stay),
            };
        }
        let moved = |is_other| Next::Stays(if is_other { Change::Moved } else { Change::Stay });
        match &mut self.on {
            On::List if is_back => Next::Leaves,
            On::List if is_ok => self.use_row(around),
            On::List => {
                let next = leap(self.selected, self.rows(), touch);
                let is_other = next != self.selected;
                self.selected = next;
                moved(is_other)
            }
            On::Carried { is_visit: true, .. } if is_back => Next::Leaves,
            On::Carried { from, .. } if is_back => {
                let from = *from;
                self.back_on(from)
            }
            On::Carried { .. } if is_ok => self.drop_it(around),
            On::Carried { to, .. } => {
                let next = match touch {
                    Touch::Press(Key::Up) | Touch::Repeat(Key::Up) => to.saturating_sub(1),
                    Touch::Press(Key::Down) | Touch::Repeat(Key::Down) => *to + 1,
                    _ => *to,
                };
                let next = within(next, self.window.count().unwrap_or(0));
                let is_other = next != *to;
                *to = next;
                moved(is_other)
            }
            On::Item { .. } if is_back => self.back_to(On::List),
            On::Item { target, row } if is_ok => {
                let (target, is_last) = (target.clone(), *row + 1 == doings(self.window.count()).len());
                if is_last { self.remove(target, around) } else { self.carry(&target, around) }
            }
            On::Item { row, .. } => {
                let next = step(*row, doings(self.window.count()).len(), touch);
                let is_other = next != *row;
                *row = next;
                moved(is_other)
            }
            On::Removed { target, at } if is_ok => {
                let (target, at) = (target.clone(), *at);
                self.add(target, Some(at), around)
            }
            // The row that took its place, or the last one.
            On::Removed { at, .. } if is_back => {
                self.selected = (*at + 1).min(self.count());
                self.back_to(On::List)
            }
            On::Removed { .. } => Next::Stays(Change::Stay),
            On::Reset { row } if is_back || is_ok && *row == 0 => self.back_to(On::List),
            On::Reset { .. } if is_ok => match Self::can_keep(around) {
                Err(code) => self.not_saved(code),
                Ok(()) if self.of == Of::Menu => Next::Resets,
                Ok(()) => {
                    around.home().arrows.reset();
                    self.selected = 0;
                    self.back_to(On::List)
                }
            },
            On::Reset { row } => {
                *row = step(*row, 2, touch);
                moved(true)
            }
            On::Pick { shelf, row, .. } => {
                let (shelf, row) = (*shelf, *row);
                self.touch_pick(shelf, row, touch, is_ok, around)
            }
        }
    }

    fn use_row(&mut self, around: &mut Around<'_, '_>) -> Next {
        let selected = within(self.selected, self.rows());
        self.selected = selected;
        if let Some((arrow, _)) = self.arrow() {
            let row = Sort::of(around.home().arrows.get(arrow)) as usize;
            return self.goes(On::pick(Shelf::Sorts, row));
        }
        if self.of != Of::Arrows && selected == 0 {
            return self.goes(On::pick(Shelf::Sorts, 0));
        }
        if self.of == Of::Arrows || selected > self.count() {
            return self.goes(On::Reset { row: 0 });
        }
        match self.window.get(selected - 1) {
            Some(entry) => {
                let target = entry.target.clone();
                self.goes(On::Item { target, row: 0 })
            }
            None => Next::Stays(Change::Stay),
        }
    }

    fn carry(&mut self, target: &Target, around: &mut Around<'_, '_>) -> Next {
        let Some(from) = self.favorites(around).row(target) else {
            return self.not_saved(self.why_not_there(around));
        };
        let entry = self.window.get(from).cloned();
        self.goes(On::Carried { from, to: from, entry, is_visit: false })
    }

    /// The list on the display has a row that the one of the device does not have.
    fn why_not_there(&self, around: &mut Around<'_, '_>) -> ProblemCode {
        if self.favorites(around).is_there() { ProblemCode::NotFound } else { ProblemCode::NoCard }
    }

    fn drop_it(&mut self, around: &mut Around<'_, '_>) -> Next {
        let On::Carried { from, to, is_visit, .. } = self.on else { return Next::Stays(Change::Stay) };
        if from != to
            && let Err(code) = Self::can_keep(around).and_then(|()| self.favorites(around).shift(from, to))
        {
            return self.not_saved(code);
        }
        if is_visit {
            return Next::Leaves;
        }
        let entry = if let On::Carried { entry, .. } = &mut self.on { entry.take() } else { None };
        if from != to {
            self.window.shifted(from, to);
            if let Some(entry) = entry {
                self.window.put(Entry { index: to, ..entry });
            }
        }
        self.back_on(to)
    }

    fn remove(&mut self, target: Target, around: &mut Around<'_, '_>) -> Next {
        match Self::can_keep(around).and_then(|()| self.favorites(around).remove(&target)) {
            Ok(Some(at)) => {
                self.window.removed(at);
                self.goes(On::Removed { target, at })
            }
            Ok(None) => self.not_saved(self.why_not_there(around)),
            Err(code) => self.not_saved(code),
        }
    }

    /// One that is there already stays where it is, and the person is on it.
    fn add(&mut self, target: Target, at: Option<usize>, around: &mut Around<'_, '_>) -> Next {
        let can_keep = Self::can_keep(around);
        let favorites = self.favorites(around);
        let was_there = favorites.row(&target).is_some();
        match can_keep.and_then(|()| favorites.add(target.clone(), at)) {
            Ok(index) => {
                if !was_there {
                    self.window.added(Entry { index, target, is_there: true });
                }
                self.back_on(index)
            }
            Err(code) => self.not_saved(code),
        }
    }

    fn choose(&mut self, target: Option<Target>, around: &mut Around<'_, '_>) -> Next {
        match (self.arrow(), target) {
            (Some((arrow, _)), target) => match Self::can_keep(around) {
                Ok(()) => {
                    around.home().arrows.set(arrow, target);
                    self.back_to(On::List)
                }
                Err(code) => self.not_saved(code),
            },
            (None, Some(target)) => self.add(target, None, around),
            (None, None) => self.back_to(On::List),
        }
    }

    /// What another area let the person pick.
    pub fn picked(&mut self, answer: &Answer, around: &mut Around<'_, '_>) {
        let On::Pick { shelf: Shelf::Sorts, .. } = self.on else { return };
        let target = match answer {
            Answer::Picked(target) => target.clone(),
            Answer::Folder(path) => Target::Folder(path.clone()),
            Answer::Path(path) if Kind::of(path.as_str()).is_some() => Target::Thing(path.clone()),
            Answer::Path(path) => Target::File(path.clone()),
            _ => return,
        };
        self.choose_picked(target, around);
    }

    fn choose_picked(&mut self, target: Target, around: &mut Around<'_, '_>) -> Next {
        let next = self.choose(Some(target.clone()), around);
        if let (Some(_), On::Pick { picked, .. }) = (&self.refused, &mut self.on) {
            *picked = Some(target);
        }
        next
    }

    /// Whether the menu is as it came.
    pub fn was_reset(&mut self, ending: Ending, around: &mut Around<'_, '_>) -> Change {
        match ending {
            Ending::Done => {
                around.home().menu.fill(MENU.iter().map(place));
                self.window = Window::new(List::Menu);
                self.selected = 0;
            }
            Ending::Stopped => {}
            Ending::Failed(code) => {
                let why = if code == ProblemCode::Full { card::FULL } else { reason(code) };
                self.refused = Some(Refused { why, can_try: true });
                return Change::Opened;
            }
        }
        self.on = On::List;
        Change::Returned
    }

    fn touch_pick(&mut self, shelf: Shelf, row: usize, touch: Touch, is_ok: bool, around: &mut Around<'_, '_>) -> Next {
        let sort = |sort: Sort| self.sorts().iter().position(|one| *one == sort).unwrap_or(0);
        if touch == Touch::Press(Key::Back) {
            let on = match shelf {
                Shelf::Sorts => On::List,
                Shelf::Places => On::pick(Shelf::Sorts, sort(Sort::Place)),
                Shelf::Actions => On::pick(Shelf::Sorts, sort(Sort::Action)),
                Shelf::Pages => {
                    let row = places(&|screen| around.has(screen)).count();
                    On::pick(Shelf::Places, row)
                }
            };
            return self.back_to(on);
        }
        let has = |screen: &str| around.has(screen);
        let count = match shelf {
            Shelf::Sorts => self.sorts().len(),
            Shelf::Places => places(&has).count() + 1,
            Shelf::Pages => pages(&has).count(),
            Shelf::Actions => Action::ALL.len(),
        };
        if !is_ok {
            let next = leap(row, count, touch);
            self.on = On::pick(shelf, next);
            return Next::Stays(if next == row { Change::Stay } else { Change::Moved });
        }
        let picked = match shelf {
            Shelf::Sorts => {
                let sort = self.sorts().get(row).copied();
                return sort.map_or(Next::Stays(Change::Stay), |sort| self.use_sort(sort, around));
            }
            Shelf::Places => places(&has).nth(row).map(place),
            Shelf::Pages => pages(&has).nth(row).map(place),
            Shelf::Actions => Action::ALL.get(row).copied().map(action),
        };
        match picked {
            Some(target) => self.choose(Some(target), around),
            None => {
                let now = self.now(around);
                let row = pages(&|screen| around.has(screen)).position(|one| Some(place(one)) == now);
                self.goes(On::pick(Shelf::Pages, row.unwrap_or(0)))
            }
        }
    }

    /// What the arrow opens now.
    fn now(&self, around: &mut Around<'_, '_>) -> Option<Target> {
        around.home().arrows.get(self.arrow()?.0).cloned()
    }

    fn use_sort(&mut self, sort: Sort, around: &mut Around<'_, '_>) -> Next {
        match sort {
            Sort::Nothing => self.choose(None, around),
            Sort::Mod => Next::Goes(Route::Errand(Errand::PickMod)),
            Sort::Card => {
                let files = Kinds::new(&[Kinds::ANY]).unwrap_or_default();
                let title = Title::Ours(self.picks_for());
                let pick = Pick { title, files, takes_folder: true, folder: Line::of(CARD) };
                Next::Goes(Route::Errand(Errand::Pick(pick)))
            }
            Sort::Action => {
                let now = self.now(around);
                let row = Action::ALL.into_iter().position(|one| Some(action(one)) == now);
                self.goes(On::pick(Shelf::Actions, row.unwrap_or(0)))
            }
            Sort::Place => {
                let now = self.now(around);
                let has = |screen: &str| around.has(screen);
                // The pages are behind the last row.
                let is_page = pages(&has).any(|one| Some(place(one)) == now);
                let row = match places(&has).position(|one| Some(place(one)) == now) {
                    None if is_page => places(&has).count(),
                    row => row.unwrap_or(0),
                };
                self.goes(On::pick(Shelf::Places, row))
            }
        }
    }
}

/// What can be done with one of so many. One that is alone has nowhere to go.
fn doings(count: Option<usize>) -> &'static [Both] {
    if count.unwrap_or(0) > 1 { &[MOVE, REMOVE] } else { &[REMOVE] }
}

impl Hand {
    pub fn show(&self, note: Note, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words| sight.say(words), sight.language());
        let press = |words| Press::press(say(words));
        if let Some(Refused { why, can_try }) = &self.refused {
            let notice = Notice::new("home.not-saved", self.of.title(), NOT_SAVED, *why);
            let notice = if *can_try { notice.ok(common::TRY_AGAIN, true) } else { notice };
            return notice.show(Icon::Warning, None, to, language);
        }
        if let Some(instead) = self.instead(sight.card()) {
            return self.show_instead(instead, to, sight);
        }
        match &self.on {
            On::List if self.of == Of::Arrows => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match ARROWS.get(at) {
                    Some((arrow, words)) => {
                        let target = sight.home().arrows.get(*arrow);
                        let opens = target.map_or(say(NOTHING).into(), |target| label(target, language));
                        let is_short = at != self.selected && sight.settings.turn == Turn::Portrait;
                        let words = short_name(*arrow).filter(|_| is_short).unwrap_or(*words);
                        show(Row::new(say(words), press(common::CHANGE)).detail(Detail::Text(opens)));
                    }
                    None => show(Row::of(press(RESET))),
                };
                self.show_rows(&row, to, sight);
            }
            On::List => {
                let count = self.count();
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match at {
                    0 => show(Row::of(press(ADD))),
                    at if at > count => show(Row::of(press(RESET))),
                    at => show_entry(self.window.get(at - 1), common::OPEN, sight, show),
                };
                self.show_rows(&row, to, sight);
            }
            On::Carried { from, to: place, entry, .. } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    if at == *place {
                        show_entry(entry.as_ref(), DROP, sight, &mut |row| show(row.detail(Detail::Carried)));
                    } else {
                        // OK is not for this one.
                        show_entry(self.window.get(row_at(*from, *place, at)), DROP, sight, &mut |mut row| {
                            row.action = None;
                            show(row);
                        });
                    }
                };
                let rows = Rows { count: self.count(), selected: *place, row: &row, empty: None };
                to.view("home.move", &View::new(say(MOVE), Content::List(rows)));
            }
            On::Item { target, row: selected } => {
                let all = doings(self.window.count());
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    if let Some(words) = all.get(at) {
                        show(Row::of(press(*words)));
                    }
                };
                let rows = Rows { count: all.len(), selected: *selected, row: &row, empty: None };
                to.view("home.item", &View::new(label(target, language), Content::Menu(rows)));
            }
            On::Removed { target, .. } => {
                let picture = Picture::Icon(Icon::Check);
                let message = Message { picture, heading: say(REMOVED), body: "", progress: None };
                let view = View::new(label(target, language), Content::Message(message));
                to.view("home.removed", &View { action: Some(press(UNDO)), ..view });
            }
            On::Reset { row } => {
                let question = Asked {
                    title: Both("Reset?", "Restaurar?"),
                    icon: Icon::Warning,
                    thing: say(self.of.title()),
                    words: "",
                    by: "",
                    no: common::KEEP,
                    yes: RESET,
                };
                let name = if self.of == Of::Arrows { "home.arrows.reset" } else { "home.menu.reset" };
                question.show(name, *row, to, language);
            }
            On::Pick { shelf, row, .. } => self.show_pick(*shelf, *row, note, to, sight),
        }
    }

    fn show_rows(&self, row: &oxiflipper_design::Rows<'_>, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let rows = Rows { count: self.rows(), selected: self.selected, row, empty: None };
        to.view(self.of.name(), &View::new(sight.say(self.of.title()), Content::List(rows)));
    }

    fn show_instead(&self, instead: Instead, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let nothing = Both("", "");
        let (icon, heading, body) = match instead {
            Instead::NoCard => (Icon::SdCard, card::MISSING, card::PUT_ONE_IN),
            Instead::NotRead => (Icon::SdCard, card::NOT_READ, card::TRY_ANOTHER),
            Instead::Failed => (Icon::Warning, common::FAILED, nothing),
            Instead::Loading => {
                let content = Content::Loading(sight.say(common::OPENING));
                return to.view(self.of.name(), &View::new(sight.say(self.of.title()), content));
            }
        };
        let notice = Notice::new(self.of.name(), self.of.title(), heading, body);
        let notice = if let Instead::Failed = instead { notice.ok(common::TRY_AGAIN, false) } else { notice };
        notice.show(icon, None, to, sight.language());
    }

    /// Whether it is there already, or what the arrow opens.
    fn is_now(&self, target: &Target, sight: &Sight<'_, NoOptions>) -> bool {
        match (self.arrow(), self.of) {
            (Some((arrow, _)), _) => sight.home().arrows.get(arrow) == Some(target),
            (None, Of::Menu) => sight.home().menu.row(target).is_some(),
            (None, _) => sight.favorites.row(target).is_some(),
        }
    }

    fn show_pick(&self, shelf: Shelf, selected: usize, note: Note, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words| sight.say(words), sight.language());
        let has = |screen: &str| sight.has(screen);
        let press = |words| Press::press(say(words));
        let one = |target: Target, show: &mut dyn FnMut(Row<'_>)| {
            let is_now = Detail::Chosen(self.is_now(&target, sight));
            show(Row::new(label(&target, language), press(common::USE)).icon(icon(&target)).detail(is_now));
        };
        // Upright, only the selected row has room for all of it.
        let is_short = |at: usize| at != selected && sight.settings.turn == Turn::Portrait;
        let sort = |at: usize, sort: Sort, show: &mut dyn FnMut(Row<'_>)| {
            let row = match sort {
                Sort::Nothing => {
                    let is_now = self.arrow().is_some_and(|(arrow, _)| sight.home().arrows.get(arrow).is_none());
                    Row::new(say(NOTHING), press(common::USE)).detail(Detail::Chosen(is_now))
                }
                Sort::Card if is_short(at) => Row::new(say(CARD_SHORT), press(common::OPEN)).detail(Detail::More),
                sort => Row::new(say(sort.words()), press(common::OPEN)).detail(Detail::More),
            };
            show(row);
        };
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| match shelf {
            Shelf::Sorts => {
                if let Some(one) = self.sorts().get(at) {
                    sort(at, *one, &mut |row| match note.filter(|_| at == selected) {
                        Some(note) => show(row.detail(Detail::Text(say(note).into()))),
                        None => show(row),
                    });
                }
            }
            Shelf::Places => match places(&has).nth(at) {
                Some(found) => one(place(found), show),
                None => {
                    let words = if is_short(at) { PAGES_SHORT } else { SETTINGS_PAGES };
                    show(Row::new(say(words), press(common::OPEN)).detail(Detail::More));
                }
            },
            Shelf::Pages => {
                if let Some(found) = pages(&has).nth(at) {
                    one(place(found), show);
                }
            }
            Shelf::Actions => {
                if let Some(found) = Action::ALL.get(at) {
                    one(action(*found), show);
                }
            }
        };
        let (name, title, count) = match shelf {
            Shelf::Sorts => ("home.pick", self.picks_for(), self.sorts().len()),
            Shelf::Places => ("home.pick.place", Sort::Place.words(), places(&has).count() + 1),
            Shelf::Pages => ("home.pick.page", SETTINGS_PAGES, pages(&has).count()),
            Shelf::Actions => ("home.pick.action", Sort::Action.words(), Action::ALL.len()),
        };
        to.view(name, &View::new(say(title), Content::List(Rows { count, selected, row: &row, empty: None })));
    }
}

/// As it looks at home.
fn show_entry(entry: Option<&Entry>, ok: Both, sight: &Sight<'_, NoOptions>, show: &mut dyn FnMut(Row<'_>)) {
    let Some(entry) = entry else { return show(Row::fact("…", "")) };
    let icon = if entry.is_there { icon(&entry.target) } else { Icon::Warning };
    show(Row::new(label(&entry.target, sight.language()), Press::press(sight.say(ok))).icon(icon));
}

/// Each of these screens, with made-up things in it.
pub(crate) fn scenes(give: &mut dyn FnMut(&'static str, Hand)) {
    let thing = |path| Target::Thing(Line::of(path));
    let favorites = || {
        [
            thing("/ext/subghz/Garagem.sub"),
            thing("/ext/nfc/Crachá do escritório.nfc"),
            action(Action::LockKeys),
            thing("/ext/subghz/Casa da Praia.sub"),
            thing("/ext/infrared/TV da sala.ir"),
            Target::Folder(Line::of("/ext/subghz/Condomínio")),
        ]
        .into_iter()
    };
    let filled = |of, selected, targets: &mut dyn Iterator<Item = Target>| {
        let mut hand = Hand::on(of, selected);
        let mut count = 0;
        for target in targets {
            let is_there = target != thing("/ext/subghz/Casa da Praia.sub");
            hand.window.put(Entry { index: count, target, is_there });
            count += 1;
        }
        hand.window.is_read(count);
        hand
    };
    let some = |selected| filled(Of::Favorites, selected, &mut favorites());
    let on = |of, selected, on: On| Hand { on, ..filled(of, selected, &mut favorites()) };
    let badge = || thing("/ext/nfc/Crachá do escritório.nfc");

    give("", some(0));
    give("a-card", some(2));
    give("a-file-is-gone", some(4));
    give("empty", filled(Of::Favorites, 0, &mut core::iter::empty()));
    give("reading", Hand::new(Of::Favorites));
    let failed = |code| {
        let mut hand = Hand::new(Of::Favorites);
        hand.window.is_over(Some(code));
        hand
    };
    give("no-card", failed(ProblemCode::NoCard));
    give("not-read", failed(ProblemCode::CardUnreadable));
    give("failed", failed(ProblemCode::Failed));
    let entry = Some(Entry { index: 1, target: badge(), is_there: true });
    give("", on(Of::Favorites, 2, On::Carried { from: 1, to: 3, entry, is_visit: false }));
    give("", on(Of::Favorites, 2, On::Item { target: badge(), row: 0 }));
    give("", on(Of::Favorites, 2, On::Removed { target: badge(), at: 1 }));
    for (words, why, can_try) in [("", card::MISSING, true), ("no-room", NO_ROOM, false)] {
        give(words, Hand { refused: Some(Refused { why, can_try }), ..some(2) });
    }
    let menu = |selected| filled(Of::Menu, selected, &mut MENU.iter().map(place));
    give("", menu(1));
    give("last", menu(10));
    give("", Hand { on: On::Reset { row: 0 }, ..menu(10) });
    give("", Hand::new(Of::Arrows));
    give("held", Hand::on(Of::Arrows, 6));
    give("last", Hand::on(Of::Arrows, 8));
    give("", Hand { on: On::Reset { row: 0 }, ..Hand::on(Of::Arrows, 8) });
    let pick = |of, selected, shelf, row| on(of, selected, On::pick(shelf, row));
    give("", pick(Of::Favorites, 0, Shelf::Sorts, 0));
    give("for-an-arrow", pick(Of::Arrows, 6, Shelf::Sorts, 0));
    give("", pick(Of::Arrows, 1, Shelf::Places, 7));
    give("", pick(Of::Arrows, 1, Shelf::Pages, 0));
    give("", pick(Of::Arrows, 0, Shelf::Actions, 0));
}
