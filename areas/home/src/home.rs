// SPDX-License-Identifier: GPL-3.0-only

//! The first screen of the device, which is always there and needs no card: the tabs, the dolphin behind them with its
//! eight arrows, the clock, and the first start. What else the person has here is [`Mine`](crate::Mine).

use oxiflipper_animations::Picture as NextPicture;
use oxiflipper_design::{Icon, Key, Line, Picture, Signal, Text, Touch, system::cross, within};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{Place, find, label};
use oxiflipper_ui::{
    Area, Around, Arrow, At, Backdrop, Beside, Card, Change, End, Ending, Entry, Nature, NoOptions, Now, Returned,
    Route, Says, SdCard, Settings, Shown, Sight, Spot, Stays, Step, Target, To, Told,
    settings::{HomeRows, OpensOn},
};

use crate::{
    dolphin::{self, Stage},
    guests::{ALARM, BATTERY_EMPTY, BATTERY_LOW, BIRTHDAY, CRASH, FIRST, NO_KEYS, OTHER_VERSION},
    leads::{Leads, leads},
    memory::{Memory, Shared},
    mine, notes,
    rows::Source,
    start::{self, Start},
    tabs::{self, Tab},
    words::*,
    work::{Edge, Found, Look, Part, Seen, Waits, Work},
};

/// Without a key for so long, in milliseconds, the row is the one that the person wanted.
pub const RESTS: u32 = 2_000;
/// How long a menu waits for the person who only wanted to see it, in milliseconds.
pub const TRIED_FOR: u32 = 60_000;

const ALARM_PAGE: &str = "settings.alarms";
const CLOCK_PAGE: &str = "settings.clock";
const REPAIR_PAGE: &str = "update.repair";
const MENUS_PAGE: &str = "look.menus";
/// What a [`Spot`] of this area is about when it was opened from there.
pub const FROM_MENU: &str = "menu";
pub const FROM_LOOK: &str = "look";

#[derive(Stays)]
pub struct Home {
    screen: Screen,
    /// Where the clock or a problem was opened, and where Back goes.
    from: Under,
    pub(crate) tab: Tab,
    /// Of each tab, so that each is as the person left it.
    pub(crate) selected: [usize; Tab::ALL.len()],
    /// The person went to another row, and the settings do not have it yet.
    pub(crate) has_moved: bool,
    /// Of the tab that is on.
    pub(crate) memory: Memory,
    /// What was read or heard and is not saved yet.
    pub(crate) waits: Waits,
    /// What the person opened from here, until it is known whether it opened. On the screen of a problem it is what has
    /// it, and nothing opens from there. While the [rows are sought](crate::rows::Rows::seeks) it is the one to go to.
    pub(crate) about: Option<Target>,
    stage: Stage,
    /// The tabs were opened from the menu, and not in the way that they have by themselves.
    pub(crate) is_from_menu: bool,
    /// When the first start ended, and the dolphin leapt from it to here.
    came: Option<u32>,
    untold: Untold,
    /// What came with an update was told, and is still on the card.
    sweeps: bool,
    /// Since when nothing was done in tabs that the person only wants to see. Back goes to the list of the styles then.
    tried: Option<u32>,
}

impl Default for Home {
    fn default() -> Self {
        Self::on(Screen::First)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
pub enum Under {
    Tabs,
    Dolphin,
    Menu,
}

#[derive(Stays)]
enum Screen {
    /// The one that the person chose, which is known once the settings are back.
    First,
    Tabs,
    Dolphin,
    Clock,
    /// What the person wanted did not open.
    Problem {
        is_too_many: bool,
    },
    Start(Start),
}

/// What an update left for the person. It comes over this, and only when there is some.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Untold {
    Nothing,
    Looks {
        is_first: bool,
    },
    /// It is over this screen now.
    IsTold,
}

impl Home {
    fn on(screen: Screen) -> Self {
        Self {
            screen,
            from: Under::Tabs,
            tab: Tab::Favorites,
            selected: [0; Tab::ALL.len()],
            has_moved: false,
            memory: Memory::default(),
            waits: Waits::default(),
            about: None,
            stage: Stage::new(),
            is_from_menu: false,
            came: None,
            untold: Untold::Nothing,
            sweeps: false,
            tried: None,
        }
    }

    pub(crate) fn at(tab: Tab, row: usize) -> Self {
        let mut home = Self { tab, ..Self::on(Screen::Tabs) };
        home.selected[tab as usize] = row;
        home
    }

    const fn under(&self) -> Under {
        match self.screen {
            Screen::Dolphin => Under::Dolphin,
            Screen::Clock | Screen::Problem { .. } => self.from,
            Screen::First | Screen::Tabs | Screen::Start(_) => Under::Tabs,
        }
    }

    /// Those of another tab are not known yet.
    pub(crate) fn go_to(&mut self, tab: Tab) {
        if self.tab != tab {
            self.tab = tab;
            self.memory.forget_rows();
        }
        self.screen = Screen::Tabs;
    }

    /// The file that the rows are read for, until it is known where it is.
    fn sought(&self) -> Option<&Target> {
        self.about.as_ref().filter(|_| self.memory.rows.seeks)
    }

    fn goes(&mut self, screen: Screen) -> Step {
        self.from = self.under();
        self.screen = screen;
        Change::Opened.into()
    }

    pub(crate) fn back_to(&mut self, from: Under, around: &Around<'_, '_, NoOptions>) -> Step {
        self.about = None;
        self.screen = if from == Under::Tabs { Screen::Tabs } else { Screen::Dolphin };
        match from {
            Under::Menu if has_menu(around) => Step::Go(Route::to(mine::MENU_PAGE)),
            _ => Change::Returned.into(),
        }
    }

    /// The first time it says what is new there.
    pub(crate) fn end_of_way(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.keeps_rows(around);
        self.screen = Screen::Dolphin;
        if tells_of_arrows(around) { Step::Go(Route::to(mine::ARROWS_PAGE)) } else { Change::Returned.into() }
    }

    /// As far as anyone knows. Until the card says so, there may be some.
    fn has_no_favorite(&self, around: &mut Around<'_, '_, NoOptions>) -> bool {
        if matches!(around.card(), Some(SdCard::Missing | SdCard::Bad(_))) {
            return !tabs::keeps_some(around);
        }
        let favorites = around.favorites();
        let is_empty = self.tab == Tab::Favorites && self.memory.rows.count == Some(0);
        is_empty || favorites.is_there() && favorites.count() == 0
    }

    /// The tab that home opens on, and where Back goes from the others. While there is no favorite, what can be read is
    /// of more use than a list with nothing in it.
    pub(crate) fn first_tab(&self, around: &mut Around<'_, '_, NoOptions>) -> Tab {
        if self.has_no_favorite(around) { Tab::Read } else { Tab::Favorites }
    }

    /// As if the device had just started, on this screen. Only the dolphin goes on where it stood.
    fn begin_on(&mut self, screen: Screen) {
        (self.screen, self.from) = (screen, Under::Tabs);
        (self.tab, self.selected) = (Tab::Favorites, [0; Tab::ALL.len()]);
        self.memory.forget_rows();
        self.waits = Waits::default();
        (self.about, self.is_from_menu, self.came, self.sweeps) = (None, false, None, false);
        (self.untold, self.has_moved) = (Untold::Nothing, false);
        self.stage.try_again();
    }

    /// The rows where the person was before this start.
    fn brings_rows(&mut self, rows: HomeRows) {
        let [read, favorites, remotes, cards, more, _] = rows.get();
        self.selected = [read, favorites, remotes, cards, more];
    }

    /// They are kept once the person rests or goes on from here, and not at each key, because the flash wears out.
    pub(crate) fn keeps_rows(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        self.has_moved = false;
        let [read, favorites, remotes, cards, more] = self.selected;
        let [.., on_menu] = around.settings().home_rows.get();
        keep_rows(HomeRows::new([read, favorites, remotes, cards, more, on_menu]), around);
    }

    /// The first screen, once it is known which one that is, and what goes by the settings on any of them.
    fn begin(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        if matches!(self.screen, Screen::First) {
            self.brings_rows(around.settings().home_rows);
            if begins_with_dolphin(around.settings()) {
                self.screen = Screen::Dolphin;
            } else if self.has_no_favorite(around) {
                self.go_to(Tab::Read);
            } else if around.favorites().is_there() {
                self.screen = Screen::Tabs;
            }
        }
        self.stage.follow(around);
    }

    fn fail(&mut self, target: Target, is_too_many: bool) -> Step {
        self.about = Some(target);
        self.goes(Screen::Problem { is_too_many })
    }

    /// Opens what a favorite, a row of the menu or an arrow leads to.
    pub(crate) fn lead(&mut self, target: &Target, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.keeps_rows(around);
        let route = match leads(target, around) {
            Leads::Tab(tab) => {
                self.is_from_menu &= self.under() != Under::Dolphin;
                self.go_to(tab);
                return Change::Opened.into();
            }
            Leads::Clock => return self.goes(Screen::Clock),
            Leads::Passport => Route::to(mine::PASSPORT_PAGE),
            Leads::Out(route) => route,
            Leads::Done(step) => return step,
            Leads::Nowhere => return self.fail(target.clone(), false),
        };
        self.about = Some(target.clone());
        Step::Go(route)
    }

    fn touch_dolphin(&mut self, touch: Touch, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let (key, is_held) = match touch {
            Touch::Press(Key::Ok) if self.stage.lacks_files(around.condition()) && around.has(REPAIR_PAGE) => {
                self.stage.press(Key::Ok, around.now);
                return Step::Go(Route::to(REPAIR_PAGE));
            }
            Touch::Press(Key::Ok) if has_menu(around) => return Step::Go(Route::to(mine::MENU_PAGE)),
            Touch::Press(Key::Ok) => {
                (self.screen, self.is_from_menu) = (Screen::Tabs, false);
                return Change::Opened.into();
            }
            Touch::Hold(Key::Ok) => {
                self.stage.wants_another(around.now);
                return Change::Stay.into();
            }
            Touch::Press(key) => (key, false),
            Touch::Hold(key) => (key, true),
            _ => return Change::Stay.into(),
        };
        self.stage.press(key, around.now);
        // The dolphin says so on the screen.
        if (key, is_held) == (Key::Right, false) {
            if around.home().dolphin.is_ready() && around.has(mine::NAME) {
                return Step::Go(Route::to(mine::LEVEL_PAGE));
            }
            if let Some(page) = self.stage.leads().filter(|page| around.has(page)) {
                self.about = find(page).map(Place::target);
                return Step::Go(Route::to(page));
            }
        }
        match around.home().arrows.get(Arrow { key, is_held }).cloned() {
            Some(target) => self.lead(&target, around),
            None => Change::Stay.into(),
        }
    }

    fn show_clock(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let condition = sight.condition().filter(|condition| !condition.time.as_str().is_empty());
        let (note, page) = if condition.is_some() { (notes::CLOCK, ALARM_PAGE) } else { (notes::NOT_SET, CLOCK_PAGE) };
        let note = if sight.has(page) { note } else { note.without_ok() };
        let date = condition.and_then(|condition| condition.date).map(|date| date.say(sight.language()));
        let now = match condition {
            Some(condition) => Now {
                picture: Some(Picture::Number(condition.time.as_str())),
                heading: date.as_ref().map(|date| date.as_str()),
                body: Some(condition.half()),
                ..Now::default()
            },
            None => Now::default(),
        };
        note.show(&now, to, sight.language());
    }
}

impl Area for Home {
    const CARD: Card = Card {
        name: "home",
        title: HOME.both(),
        icon: Icon::House,
        is_in_menu: false,
        entries: &[
            Entry { name: "read", words: READ.both() },
            Entry { name: "favorites", words: FAVORITES.both() },
            Entry { name: "remotes", words: REMOTES.both() },
            Entry { name: "cards", words: CARDS.both() },
            Entry { name: "more", words: MORE.both() },
            Entry { name: "dolphin", words: DOLPHIN.both() },
            Entry { name: "clock", words: CLOCK.both() },
            Entry { name: "start.greeting", words: INTRO.both() },
        ],
        files: &[],
        operations: &[],
        guests: &[&BATTERY_LOW, &BATTERY_EMPTY, &CRASH, &ALARM, &OTHER_VERSION, &NO_KEYS, &FIRST, &BIRTHDAY],
    };
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, about, row }) = to else { return None };
        let mut tab = Tab::Favorites;
        let screen = match entry {
            // What an update brought comes over this one.
            "" | "news" => Screen::First,
            "dolphin" => Screen::Dolphin,
            "clock" => Screen::Clock,
            "start" => Screen::Start(Start::go_on(around)),
            "start.greeting" => Screen::Start(Start::again(around)),
            name => {
                tab = Tab::ALL.into_iter().find(|one| one.name() == name)?;
                Screen::Tabs
            }
        };
        let (is_from_menu, is_tried) = (about == FROM_MENU, about == FROM_LOOK);
        self.begin_on(screen);
        self.tab = tab;
        self.brings_rows(around.settings().home_rows);
        self.tried = is_tried.then_some(around.now);
        if entry == "news" {
            self.untold = Untold::Looks { is_first: false };
        }
        match self.screen {
            Screen::Tabs => {
                self.is_from_menu = is_from_menu;
                self.selected[tab as usize] = row.unwrap_or(self.selected[tab as usize]);
                // Whoever saved something leads here to it.
                if !about.is_empty() && !is_tried && !is_from_menu {
                    self.about = Line::whole(about).map(Target::Thing);
                    self.memory.rows.seeks = self.about.is_some();
                }
            }
            Screen::Clock if is_from_menu => self.from = Under::Menu,
            _ => {}
        }
        self.begin(around);
        Some(())
    }

    fn nature(&self) -> Nature {
        match &self.screen {
            Screen::Clock => Nature { is_awaited: true, ..Nature::STILL },
            Screen::Dolphin if self.stage.is_news() => {
                Nature { end: Some(End::Mark(dolphin::SAYS_FOR)), ..Nature::STILL }
            }
            Screen::First | Screen::Tabs if self.has_moved => Nature { end: Some(End::Mark(RESTS)), ..Nature::STILL },
            Screen::Problem { .. } => Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL },
            Screen::Start(start) => start.nature(),
            _ => Nature::STILL,
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match &self.screen {
            Screen::First if begins_with_dolphin(sight.settings) => self.stage.show(to, sight),
            Screen::First | Screen::Tabs => self.show_tabs(to, sight),
            Screen::Dolphin => self.stage.show(to, sight),
            Screen::Clock => self.show_clock(to, sight),
            Screen::Problem { is_too_many } => {
                let note = if *is_too_many { &notes::TOO_MANY_OPEN } else { &notes::NOT_HERE };
                let title = self.about.as_ref().map(|target| label(target, sight.language()));
                note.show(&Now { title, ..Now::default() }, to, sight.language());
            }
            Screen::Start(start) => start.show(to, sight),
        }
        if let Some(since) = self.came {
            to.over(&|canvas| cross(canvas, canvas.moment().now.wrapping_sub(since), false));
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        // The person did not wait, and hears of it the next time.
        self.untold = Untold::Nothing;
        self.begin(around);
        // A key is for what the person sees, so it stays that.
        if matches!(self.screen, Screen::First) {
            self.screen = Screen::Tabs;
        }
        self.came = None;
        let is_back = touch == Touch::Press(Key::Back);
        // Who opened something from there, or left it for a while, is not choosing any more.
        let is_trying = self.tried.take().is_some_and(|since| around.now.wrapping_sub(since) < TRIED_FOR);
        if is_trying && is_back && around.has(MENUS_PAGE) {
            return Step::Go(Route::Spot(Spot::new(MENUS_PAGE).about(Line::of(FROM_LOOK))));
        }
        self.tried = (is_trying && !is_ok).then_some(around.now);
        match &mut self.screen {
            Screen::First | Screen::Tabs => self.touch_tabs(touch, is_ok, around),
            Screen::Dolphin => self.touch_dolphin(touch, around),
            Screen::Clock if is_ok => {
                let is_set = around.condition().is_some_and(|condition| !condition.time.as_str().is_empty());
                Step::Go(Route::to(if is_set { ALARM_PAGE } else { CLOCK_PAGE }))
            }
            Screen::Clock | Screen::Problem { .. } if is_back => self.back_to(self.from, around),
            Screen::Clock | Screen::Problem { .. } => Change::Stay.into(),
            Screen::Start(start) => match start.touch(touch, is_ok, around) {
                start::Next::Stays(change) => change.into(),
                start::Next::Goes(screen) => Step::Go(Route::to(screen)),
                start::Next::IsOver { reads } => {
                    let is_again = start.is_again();
                    self.begin_on(if is_again && reads { Screen::Tabs } else { Screen::First });
                    if !is_again {
                        self.untold = Untold::Looks { is_first: true };
                    }
                    self.came = Some(around.now);
                    if reads {
                        self.tab = Tab::Read;
                        self.selected[Tab::Read as usize] = tabs::row_of_cards(around);
                        // The first screen begins on the rows that are kept.
                        self.keeps_rows(around);
                    }
                    self.begin(around);
                    Change::Opened.into()
                }
            },
        }
    }

    fn end(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
        match &mut self.screen {
            Screen::Start(start) => {
                start.goes_by_itself(around);
                return Change::Opened.into();
            }
            Screen::Dolphin => {
                self.stage.end_news(around.now);
                return Change::Keys.into();
            }
            Screen::First | Screen::Tabs => self.keeps_rows(around),
            Screen::Clock | Screen::Problem { .. } => {}
        }
        Change::Stay.into()
    }

    fn sd_card(&mut self, card: SdCard, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.stage.hear_of_card(card, around);
        self.memory.rows.read_again();
        self.waits.looks_again();
        if let Screen::Start(start) = &mut self.screen {
            start.looks_again();
        }
        self.begin(around);
        Change::Moved.into()
    }

    fn lists_changed(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.memory.rows.read_again();
        Change::Moved.into()
    }

    /// The work ended and nothing else says why, so it is tried again later.
    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        (self.sweeps, self.untold) = (false, Untold::Nothing);
        match &mut self.screen {
            Screen::Start(start) => start.knows_nothing(true),
            Screen::First | Screen::Tabs if self.tab == Tab::Read => self.waits.is_read = true,
            Screen::Dolphin => self.stage.is_over(),
            _ => self.memory.rows.is_over(Some(ProblemCode::Failed)),
        }
        Change::Moved.into()
    }

    fn work(&self) -> Option<Work> {
        if self.sweeps {
            return Some(Work::Sweep);
        }
        if let Untold::Looks { is_first } = self.untold {
            return Some(Work::Untold { is_first });
        }
        match &self.screen {
            Screen::First | Screen::Tabs => match self.tab.source() {
                Some(Source::Shelf(shelf)) if let Some(path) = self.sought() => {
                    Some(Work::Rows(Look::Files(Part { shelf, from: 0, edge: Edge::From(path.clone()) })))
                }
                Some(source) => self.memory.rows.work(self.memory.window(), source, self.selected()).map(Work::Rows),
                None => (!self.waits.is_read).then_some(Work::Waits),
            },
            Screen::Dolphin => self.stage.work().map(Work::Play),
            Screen::Start(start) if start.wants_things() => Some(Work::Things),
            _ => None,
        }
    }

    fn beside(&self, beside: Beside) -> Option<Work> {
        self.stage.plays().filter(|_| beside == Beside::Lock).map(Work::Play)
    }

    fn backdrop(&self) -> Option<&dyn Backdrop> {
        self.stage.has_picture().then_some(&self.stage as &dyn Backdrop)
    }

    fn begins(&mut self, work: &Work) {
        match work {
            Work::Rows(look) => self.memory.begins(look),
            Work::Play(_) => self.memory = Memory::of(Shared::Next(NextPicture::new())),
            Work::Things | Work::Waits | Work::Untold { .. } | Work::Sweep => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
        let found = match told {
            Told::Found(found) => found,
            Told::Over(ending) => return self.hears_end(work, ending).into(),
            _ => return Change::Stay.into(),
        };
        match found {
            Found::Row(seen) => {
                if let Seen::Row { index, target, .. } = &seen
                    && self.sought() == Some(target)
                {
                    self.selected[self.tab as usize] = *index;
                }
                let near = self.selected();
                let on = within(near, self.memory.rows.count.unwrap_or(usize::MAX));
                let change = self.memory.hears(seen, near, Some(on));
                self.begin(around);
                change.into()
            }
            Found::Piece(piece) => {
                if let Shared::Next(next) = &mut self.memory.shared {
                    self.stage.hear(piece, next);
                }
                Change::Stay.into()
            }
            Found::Things(has_some) => {
                if let Screen::Start(start) = &mut self.screen {
                    start.knows(has_some, around);
                }
                Change::Moved.into()
            }
            Found::Waits(waits) => if self.waits.are(waits) { Change::Moved } else { Change::Stay }.into(),
            Found::Untold(has_some) => self.comes_by_itself(has_some, around),
        }
    }

    fn returned(&mut self, with: Returned<'_>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.begin(around);
        self.stage.try_again();
        self.memory.rows.read_again();
        self.waits.looks_again();
        if self.untold == Untold::IsTold {
            // What could not be read is for another time.
            (self.untold, self.sweeps) = (Untold::Nothing, !matches!(with, Returned::NotOpened(_)));
            return Change::Returned.into();
        }
        let is_problem = matches!(self.screen, Screen::Problem { .. });
        let target = if is_problem { None } else { self.about.take() };
        match with {
            Returned::NotOpened(code) => {
                let target = target.unwrap_or_else(|| Target::Place(Text::of("files")));
                self.fail(target, code == ProblemCode::TooManyOpen)
            }
            Returned::Left | Returned::Answer(_) => {
                if let Screen::Start(start) = &mut self.screen {
                    start.goes_on(around);
                }
                Change::Returned.into()
            }
        }
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        tabs::scenes(give);
        Stage::scenes(&mut |words, stage| give(words, Self { stage, ..Self::on(Screen::Dolphin) }));
        give("", Self::on(Screen::Clock));
        let gone = || Some(Target::Thing(Line::of("/ext/subghz/Garagem.sub")));
        for (words, is_too_many) in [("too-many", true), ("not-here", false)] {
            give(words, Self { about: gone(), ..Self::on(Screen::Problem { is_too_many }) });
        }
        Start::scenes(&mut |start| give("", Self::on(Screen::Start(start))));
    }
}

impl Home {
    fn hears_end(&mut self, work: &Work, ending: Ending) -> Change {
        match work {
            Work::Rows(_) => return self.memory.is_over(ending),
            Work::Sweep => self.sweeps = false,
            // It is there the next time, if there was any.
            Work::Untold { .. } => {
                if let Untold::Looks { .. } = self.untold {
                    self.untold = Untold::Nothing;
                }
            }
            // Without an answer the rows are those of before.
            Work::Waits => self.waits.is_read = true,
            Work::Play(_) => {
                self.stage.is_over();
                return Change::Moved;
            }
            Work::Things => {
                if let Screen::Start(start) = &mut self.screen
                    && ending != Ending::Done
                {
                    start.knows_nothing(ending != Ending::Failed(ProblemCode::NoCard));
                }
                return Change::Moved;
            }
        }
        Change::Stay
    }

    /// Once at each start: what an update left to tell, or else what the arrows open, when nobody said that yet.
    fn comes_by_itself(&mut self, has_untold: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Untold::Looks { is_first } = self.untold else { return Change::Stay.into() };
        if has_untold && around.has(mine::NAME) {
            self.untold = Untold::IsTold;
            let spot = Spot::new(mine::NEWS_PAGE);
            return Step::Led(Route::Spot(if is_first { spot.about(Line::of(mine::IS_FIRST)) } else { spot }));
        }
        (self.untold, self.sweeps) = (Untold::Nothing, is_first);
        if matches!(self.screen, Screen::Dolphin) && tells_of_arrows(around) {
            return Step::Led(Route::to(mine::ARROWS_PAGE));
        }
        Change::Stay.into()
    }
}

/// Whether the screens that come from the card can come. Where nobody knows, they are tried.
fn has_parts(around: &Around<'_, '_, NoOptions>) -> bool {
    let has_files = around.condition().and_then(|condition| condition.has_our_files);
    around.has(mine::NAME)
        && has_files != Some(false)
        && !matches!(around.card(), Some(SdCard::Missing | SdCard::Bad(_)))
}

/// Whether the person has the menu in the place of the tabs. Without a card they have the tabs.
fn has_menu(around: &Around<'_, '_, NoOptions>) -> bool {
    around.settings().look.menu.style().is_some() && has_parts(around)
}

fn tells_of_arrows(around: &Around<'_, '_, NoOptions>) -> bool {
    !around.settings().home.knows_arrows && has_parts(around)
}

pub fn keep_rows(rows: HomeRows, around: &mut Around<'_, '_, NoOptions>) {
    if around.settings().home_rows != rows {
        around.change_device().home_rows = rows;
    }
}

/// The menus of the other styles have the dolphin before them, as the tabs do for who chose that.
fn begins_with_dolphin(settings: &Settings) -> bool {
    settings.home.opens_on == OpensOn::Dolphin || settings.look.menu.style().is_some()
}
