// SPDX-License-Identifier: GPL-3.0-only

//! What the person made theirs, and looks at now and then: the menu in the style that they chose, the pages where the
//! lists and the arrows are put together, the passport of the dolphin, and what an update or a problem left to be read.
//! It comes from the card. The [first screen](crate::Home) leads here, and is under it.

pub mod edit;
pub mod fresh;
mod menu;
mod notes;
pub mod record;
mod words;
mod work;

use oxiflipper_design::{
    Canvas, Content, Cue, Details, Face, Icon, Key, Label, LevelUp, Line, Name, Picture, Portrait, Progress, Scroll,
    Signal, Style, Text, Touch, Turn, View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{List, TABS, label};
use oxiflipper_ui::{
    Area, Around, At, Card, CardTrouble, Change, Dolphin, End, Entry, Language, Mood, Nature, NoOptions, Now, Returned,
    Route, Says, SdCard, Shown, Sight, Spot, Stays, Step, Target, To, Told, say_level, settings::HomeRows,
};

use crate::{
    home::{FROM_LOOK, FROM_MENU, RESTS, keep_rows},
    leads::{Leads, leads, trouble_with},
    memory::{Memory, Shared},
    rows::Source,
};

use edit::{Editor, Page, What};
use fresh::Fresh;
use notes::Note;
use record::Record;
use words::*;

pub use work::{Found, Work, run};

pub const NAME: &str = "mine";
pub const MENU_PAGE: &str = "mine.menu";
/// What the arrows open, for who did not see that yet.
pub const ARROWS_PAGE: &str = "mine.arrows";
pub const PASSPORT_PAGE: &str = "mine.passport";
/// The dolphin goes up, and is the next one.
pub const LEVEL_PAGE: &str = "mine.level";
pub const RECORD_PAGE: &str = "mine.record";
pub const NEWS_PAGE: &str = "mine.news";
/// What the news are about right after the first start.
pub const IS_FIRST: &str = "first";

/// How long the picture of a new level stands, in milliseconds.
const CELEBRATES: u32 = 3_000;
/// How long it can be taken back that something left a list, in milliseconds.
const CAN_UNDO: u32 = 4_000;
const DOLPHIN_PAGE: &str = "settings.dolphin";

/// Where the person puts something in a list that has nothing.
pub const fn adds_to(list: List) -> &'static str {
    match list {
        List::Favorites => "mine.add.favorites",
        List::Menu => "mine.add.menu",
    }
}

/// What can be done about a row whose file is gone.
pub fn is_gone(list: List, target: &Target) -> Route {
    let screen = match list {
        List::Favorites => "mine.gone.favorites",
        List::Menu => "mine.gone.menu",
    };
    Route::Spot(Spot::new(screen).about(Line::of(target.parts().1)))
}

#[derive(Stays)]
pub struct Mine {
    screen: Screen,
    /// Where the [screen](Screen::is_over) that is over others was opened.
    from: Under,
    memory: Memory,
    /// Where the person is on the pages that put the lists together.
    editor: Editor,
    /// What the person opened from here, until it is known whether it opened. On a screen about one thing it is that one,
    /// and nothing opens from there.
    about: Option<Target>,
    /// The selected place of the menu.
    on_menu: usize,
    /// The person went to another place of it, and the settings do not have it yet.
    has_moved: bool,
    /// How the device was held when something was last done here.
    turn: Turn,
    tried: Tried,
}

/// Whether the person only wants to see the menu, because they are choosing its style.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Tried {
    No,
    /// Since when nothing was done in it. Back goes to the list of the styles then.
    Since(u32),
    /// They stayed, so Back goes where it does for everyone.
    Stayed,
}

impl Default for Mine {
    fn default() -> Self {
        Self::on(Screen::Passport)
    }
}

/// Where a screen was opened, and where Back goes.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Under {
    /// To whoever opened this area.
    Out,
    Editor,
    Menu(Style),
}

#[derive(Stays)]
enum Screen {
    /// In the place of the tabs, for who wants it so.
    Menu {
        style: Style,
    },
    /// What the arrows open there, once.
    Arrows {
        selected: usize,
    },
    Passport,
    /// What makes it go up, and all the points that it has.
    Grows {
        scroll: Scroll,
    },
    Level,
    Gone {
        list: List,
    },
    Edit(Page),
    Removed {
        list: List,
        row: usize,
    },
    /// Something did not open.
    Problem {
        why: Why,
    },
    Fresh(Fresh),
    /// What is known of the problem that made the device start again.
    Record {
        is_read: bool,
        scroll: Scroll,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Why {
    TooMany,
    NotHere,
    /// The list could not be changed.
    NotSaved(ProblemCode, Again),
    /// The list that is being put together.
    Full,
    /// The file has more rows than there is room for, so it is only read.
    TooLong,
}

/// What did not reach a list, to do it once more.
#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Again {
    Removes { list: List },
    PutsBack { list: List, row: usize },
    Takes,
    Drops { from: usize, at: usize },
    Resets,
}

impl Screen {
    /// It was opened over another one, where Back goes.
    const fn is_over(&self) -> bool {
        matches!(
            self,
            Self::Passport
                | Self::Grows { .. }
                | Self::Level
                | Self::Gone { .. }
                | Self::Removed { .. }
                | Self::Problem { .. }
        )
    }
}

impl Mine {
    fn on(screen: Screen) -> Self {
        Self {
            screen,
            from: Under::Out,
            memory: Memory::default(),
            editor: Editor::FIRST,
            about: None,
            on_menu: 0,
            has_moved: false,
            turn: Turn::Landscape,
            tried: Tried::No,
        }
    }

    const fn under(&self) -> Under {
        match self.screen {
            Screen::Edit(_) => Under::Editor,
            Screen::Menu { style } => Under::Menu(style),
            _ if self.screen.is_over() => self.from,
            _ => Under::Out,
        }
    }

    /// The row of the list where the person is.
    fn near(&self) -> usize {
        match &self.screen {
            Screen::Menu { .. } => self.row_near(),
            Screen::Edit(page) => self.edited(page).map_or(0, |(_, row)| row),
            _ => 0,
        }
    }

    fn goes(&mut self, screen: Screen) -> Step {
        self.from = self.under();
        self.screen = screen;
        Change::Opened.into()
    }

    const fn is_about_one(&self) -> bool {
        matches!(self.screen, Screen::Gone { .. } | Screen::Removed { .. } | Screen::Problem { .. })
    }

    fn goes_about(&mut self, target: Target, screen: Screen) -> Step {
        self.about = Some(target);
        self.goes(screen)
    }

    fn returns_to_passport(&mut self) -> Step {
        self.screen = Screen::Passport;
        Change::Returned.into()
    }

    fn goes_back(&mut self) -> Step {
        self.back_to(self.from)
    }

    fn back_to(&mut self, from: Under) -> Step {
        self.about = None;
        self.screen = match from {
            Under::Out => return Step::Leave,
            Under::Editor => Screen::Edit(Page::Rows),
            Under::Menu(style) => Screen::Menu { style },
        };
        Change::Returned.into()
    }

    /// The selected place is kept once the person rests or goes on from here: the flash wears out.
    fn keeps_place(&mut self, around: &mut Around<'_, '_, NoOptions>) {
        self.has_moved = false;
        let mut rows = around.settings().home_rows.get();
        if let Some(on_menu) = rows.last_mut() {
            *on_menu = self.on_menu;
        }
        keep_rows(HomeRows::new(rows), around);
    }

    fn follow_fresh(next: fresh::Next) -> Step {
        match next {
            fresh::Next::Stays(change) => change.into(),
            fresh::Next::Goes(screen) => Step::Go(Route::to(screen)),
            fresh::Next::IsOver => Step::Leave,
            fresh::Next::IsNotRead => Step::NotOpened(ProblemCode::CardUnreadable),
        }
    }

    fn fail(&mut self, target: Target, why: Why) -> Step {
        self.goes_about(target, Screen::Problem { why })
    }

    /// The list could not be changed.
    fn not_saved(
        &mut self,
        target: Target,
        code: ProblemCode,
        again: Again,
        around: &Around<'_, '_, NoOptions>,
    ) -> Step {
        match CardTrouble::of(code) {
            Some(trouble) => trouble_with(&target, trouble, around.settings().language),
            None if code == ProblemCode::TooLong => self.fail(target, Why::TooLong),
            None => self.fail(target, Why::NotSaved(code, again)),
        }
    }

    fn does_again(&mut self, again: Again, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match again {
            Again::Removes { list } => self.remove(list, around),
            Again::PutsBack { list, row } => self.put_back(list, row, around),
            Again::Takes => {
                let target = self.about.clone();
                self.takes(target, around)
            }
            Again::Drops { from, at } => {
                let Some(target) = self.about.clone() else { return self.goes_back() };
                self.drops(&target, from, at, around)
            }
            Again::Resets => self.resets(around),
        }
    }

    /// Opens what a row of the menu leads to.
    fn lead(&mut self, target: &Target, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.keeps_place(around);
        let route = match leads(target, around) {
            Leads::Tab(tab) => from_menu(TABS[tab as usize].screen),
            Leads::Clock => from_menu("home.clock"),
            Leads::Passport => return self.goes(Screen::Passport),
            Leads::Out(route) => route,
            Leads::Done(step) => return step,
            Leads::Nowhere => return self.fail(target.clone(), Why::NotHere),
        };
        self.about = Some(target.clone());
        Step::Go(route)
    }

    fn remove(&mut self, list: List, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some(target) = self.about.clone() else { return self.back_to(self.under()) };
        let removed = Self::list_of(list, around).remove(&target);
        self.memory.rows.read_again();
        match removed {
            Ok(Some(row)) => self.goes_about(target, Screen::Removed { list, row }),
            Ok(None) => self.back_to(self.under()),
            Err(code) => self.not_saved(target, code, Again::Removes { list }, around),
        }
    }

    fn put_back(&mut self, list: List, row: usize, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let Some(target) = self.about.clone() else { return self.goes_back() };
        let added = Self::list_of(list, around).add(target.clone(), Some(row));
        self.memory.rows.read_again();
        match added {
            Ok(_) => self.goes_back(),
            Err(code) => self.not_saved(target, code, Again::PutsBack { list, row }, around),
        }
    }

    fn show_passport(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let dolphin = &sight.home().dolphin;
        let language = sight.language();
        let level = say_level(language, dolphin.level());
        let (body, percent) = match dolphin.progress() {
            None => (None, None),
            Some((now, all)) => {
                (Some(say_points(language, dolphin.mood(), now, all)), Some((now * 100 / all.max(1)) as u8))
            }
        };
        let is_out = sight.card() == Some(SdCard::Missing);
        let name = sight.condition().map(|condition| condition.name.as_str()).filter(|name| !name.is_empty());
        let mut note = if dolphin.is_ready() { notes::GOES_UP } else { notes::PASSPORT };
        if !sight.has(DOLPHIN_PAGE) {
            note.more = None;
        }
        let now = Now {
            title: Some(Name(name.unwrap_or("Oxiflipper")).into()),
            picture: Some(Picture::Portrait(portrait(dolphin))),
            heading: (!dolphin.is_ready()).then_some(level.as_str()),
            body: if is_out { Some(sight.say(CARD_MISSING)) } else { body.as_ref().map(|body| body.as_str()) },
            progress: percent.filter(|_| !is_out).map(Progress::Paused),
        };
        note.show(&now, to, language);
    }

    /// The name of what the screen is about. It is ours for a place.
    fn name_of(&self, language: Language) -> Label<'_> {
        self.about.as_ref().map_or(Name("").into(), |target| label(target, language))
    }

    /// What the screen says of the thing that it is about.
    fn note(&self, sight: &Sight<'_, NoOptions>) -> Option<&'static Note> {
        Some(match &self.screen {
            Screen::Gone { .. } if sight.has("files") && folder_of(self.about.as_ref()).is_some() => &notes::MOVED_AWAY,
            Screen::Gone { .. } => &notes::GONE,
            Screen::Removed { .. } => &notes::IS_REMOVED,
            Screen::Problem { why } => match why {
                Why::TooMany => &notes::TOO_MANY_OPEN,
                Why::NotHere => &notes::NOT_HERE,
                Why::NotSaved(ProblemCode::Busy, _) => &notes::IS_BUSY,
                Why::NotSaved(..) => &notes::HAS_CHANGED,
                Why::Full if self.editor.what == What::List(List::Menu) => &notes::MENU_IS_FULL,
                Why::Full => &notes::FAVORITES_ARE_FULL,
                Why::TooLong => &notes::IS_TOO_LONG,
            },
            _ => return None,
        })
    }

    /// On a screen about one thing.
    fn touch_one(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match &self.screen {
            Screen::Gone { list } if is_ok => self.remove(*list, around),
            Screen::Gone { .. } if touch == Touch::Press(Key::Right) && around.has("files") => {
                match folder_of(self.about.as_ref()) {
                    Some(folder) => Step::Go(Route::Spot(Spot::new("files").about(folder))),
                    None => Change::Stay.into(),
                }
            }
            Screen::Problem { why: Why::NotSaved(_, again) } if is_ok => self.does_again(*again, around),
            Screen::Problem { why: Why::Full } if is_ok => {
                self.about = None;
                self.goes(Screen::Edit(Page::Rows))
            }
            Screen::Removed { list, row } if is_ok => self.put_back(*list, *row, around),
            _ if touch == Touch::Press(Key::Back) => self.goes_back(),
            _ => Change::Stay.into(),
        }
    }
}

/// The way to a screen of home, whose Back comes here again.
fn from_menu(screen: &str) -> Route {
    Route::Spot(Spot::new(screen).about(Line::of(FROM_MENU)))
}

/// The row of this list whose file was here. The list knows what it was.
fn gone_from(list: List, path: &str, around: &mut Around<'_, '_, NoOptions>) -> Option<Target> {
    let path = Line::whole(path)?;
    let list = Mine::list_of(list, around);
    let mut kinds = [Target::File, Target::Folder].map(|kind| kind(path.clone())).into_iter();
    Some(kinds.find(|target| list.row(target).is_some()).unwrap_or(Target::Thing(path)))
}

/// Where a file or a folder was. Most of the time it was moved, and is not far.
fn folder_of(target: Option<&Target>) -> Option<Line> {
    let (Target::Thing(path) | Target::File(path) | Target::Folder(path)) = target? else { return None };
    path.as_str().rsplit_once('/').map(|(folder, _)| Line::of(folder))
}

fn say_all(language: Language, points: u32) -> Line {
    match language {
        Language::English => Line::from_format(format_args!("{points} points in all")),
        Language::Portuguese => Line::from_format(format_args!("{points} pontos ao todo")),
    }
}

/// Each level has its own, and the face is its mood.
fn portrait(dolphin: &Dolphin) -> Portrait {
    let face = match dolphin.mood() {
        Mood::Happy => Face::Happy,
        Mood::Calm => Face::Calm,
        Mood::Angry => Face::Angry,
    };
    Portrait { level: dolphin.level(), face }
}

fn say_points(language: Language, mood: Mood, now: u32, all: u32) -> Line {
    match (language, mood) {
        (Language::English, Mood::Happy) => Line::from_format(format_args!("Happy. {now} of {all} points")),
        (Language::English, Mood::Calm) => Line::from_format(format_args!("Calm. {now} of {all} points")),
        (Language::English, Mood::Angry) => Line::from_format(format_args!("Angry. {now} of {all} points")),
        (Language::Portuguese, Mood::Happy) => Line::from_format(format_args!("Feliz. {now} de {all} pontos")),
        (Language::Portuguese, Mood::Calm) => Line::from_format(format_args!("Tranquilo. {now} de {all} pontos")),
        (Language::Portuguese, Mood::Angry) => Line::from_format(format_args!("Bravo. {now} de {all} pontos")),
    }
}

impl Area for Mine {
    const CARD: Card = Card {
        name: NAME,
        title: HOME.both(),
        icon: Icon::House,
        is_in_menu: false,
        entries: &[
            Entry { name: "passport", words: DOLPHIN.both() },
            Entry { name: "edit.favorites", words: What::List(List::Favorites).title().both() },
            Entry { name: "edit.menu", words: What::List(List::Menu).title().both() },
            Entry { name: "edit.arrows", words: What::Arrows.title().both() },
        ],
        files: &[],
        operations: &[],
        guests: &[],
    };
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, about, row }) = to else { return None };
        self.turn = around.settings().turn;
        let (group, rest) = entry.split_once('.').unwrap_or((entry, ""));
        self.screen = match group {
            "menu" => {
                let [.., on_menu] = around.settings().home_rows.get();
                self.on_menu = on_menu;
                if about == FROM_LOOK {
                    self.tried = Tried::Since(around.now);
                }
                Screen::Menu { style: around.settings().look.menu.style()? }
            }
            "arrows" => Screen::Arrows { selected: 0 },
            "passport" => Screen::Passport,
            "level" if around.home().dolphin.go_up() => Screen::Level,
            "level" => Screen::Passport,
            "record" => Screen::Record { is_read: false, scroll: Scroll::default() },
            "news" => Screen::Fresh(Fresh::new(around.settings().language, about == IS_FIRST)),
            "add" => {
                self.editor.what = What::of(rest)?;
                Screen::Edit(Page::Kinds(0))
            }
            "edit" => {
                self.editor.what = What::of(rest)?;
                self.editor.row = self.row_to_edit(row, around);
                Screen::Edit(Page::Rows)
            }
            "gone" => {
                let What::List(list) = What::of(rest)? else { return None };
                self.about = Some(gone_from(list, about, around)?);
                Screen::Gone { list }
            }
            _ => return None,
        };
        Some(())
    }

    fn nature(&self) -> Nature {
        match &self.screen {
            Screen::Level => Nature {
                says: Says::Signal(Signal::Done),
                end: Some(End::Screen(CELEBRATES)),
                cue: Some(Cue::LevelUp),
                ..Nature::STILL
            },
            Screen::Removed { .. } => {
                Nature { says: Says::Signal(Signal::Done), end: Some(End::Screen(CAN_UNDO)), ..Nature::STILL }
            }
            Screen::Menu { .. } if self.has_moved => Nature { end: Some(End::Mark(RESTS)), ..Nature::STILL },
            Screen::Problem { .. } => Nature { says: Says::Signal(Signal::Failed), ..Nature::STILL },
            Screen::Fresh(fresh) => fresh.nature(),
            _ => Nature::STILL,
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match &self.screen {
            Screen::Menu { style } => self.show_menu(*style, to, sight),
            Screen::Arrows { selected } => edit::show_arrows(*selected, to, sight),
            Screen::Passport => self.show_passport(to, sight),
            Screen::Grows { scroll } => {
                let notes = say_all(sight.language(), sight.home().dolphin.points());
                let page = oxiflipper_design::Page::new(sight.say(GROWS), scroll);
                let page = oxiflipper_design::Page { notes: notes.as_str(), ..page };
                to.view("passport.grows", &View::new(sight.say(HOW_IT_GROWS), Content::Page(page)));
            }
            Screen::Level => show_level(to, sight),
            Screen::Gone { .. } | Screen::Removed { .. } | Screen::Problem { .. } => {
                let title = Some(self.name_of(sight.language()));
                if let Some(note) = self.note(sight) {
                    note.show(&Now { title, ..Now::default() }, to, sight.language());
                }
            }
            Screen::Edit(page) => self.show_editor(page, to, sight),
            Screen::Fresh(fresh) => {
                let read = if let Shared::Fresh(read) = &self.memory.shared { Some(read) } else { None };
                fresh.show(read, to, sight);
            }
            Screen::Record { is_read, scroll } => {
                let record = if let Shared::Record(record) = &self.memory.shared { Some(record) } else { None };
                let read = record.map(|record| record.facts(sight.language()));
                let content = match (is_read, &read) {
                    (false, _) => Content::Loading(sight.say(OPENING)),
                    (true, Some((facts, count))) if *count > 0 => {
                        Content::Details(Details { facts: &facts[..*count], scroll })
                    }
                    (true, _) => Content::Message(notes::NO_RECORD.message(sight.language())),
                };
                to.view("record", &View::new(sight.say(DETAILS), content));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.turn = around.settings().turn;
        let is_back = touch == Touch::Press(Key::Back);
        match &mut self.screen {
            Screen::Menu { style } => {
                let style = *style;
                self.touch_menu(style, touch, is_ok, around)
            }
            Screen::Arrows { selected } if is_ok || is_back => {
                around.change_device().home.knows_arrows = true;
                if is_ok && *selected == edit::CHANGES {
                    self.editor = Editor { what: What::Arrows, row: 0 };
                    self.screen = Screen::Edit(Page::Rows);
                    return Change::Opened.into();
                }
                Step::Leave
            }
            Screen::Arrows { selected } => {
                let had = *selected;
                *selected = edit::step_arrows(had, touch);
                if *selected == had { Change::Stay.into() } else { Change::Moved.into() }
            }
            // Its portrait moves for as long as OK is held. When it can go up, a slow press does that as any other.
            Screen::Passport if touch == Touch::Hold(Key::Ok) && !around.home().dolphin.is_ready() => {
                Change::Stay.into()
            }
            Screen::Passport if is_ok => {
                let is_up = around.home().dolphin.go_up();
                self.goes(if is_up { Screen::Level } else { Screen::Grows { scroll: Scroll::default() } })
            }
            Screen::Passport if touch == Touch::Press(Key::Down) && around.has(DOLPHIN_PAGE) => {
                Step::Go(Route::to(DOLPHIN_PAGE))
            }
            Screen::Passport if is_back => self.goes_back(),
            Screen::Grows { .. } if is_back => self.returns_to_passport(),
            // Any key ends it.
            Screen::Level if matches!(touch, Touch::Press(_)) => self.returns_to_passport(),
            Screen::Passport | Screen::Level => Change::Stay.into(),
            Screen::Gone { .. } | Screen::Removed { .. } | Screen::Problem { .. } => {
                self.touch_one(touch, is_ok, around)
            }
            Screen::Edit(_) => self.touch_editor(touch, is_ok, around),
            Screen::Fresh(fresh) => Self::follow_fresh(fresh.touch(touch, is_ok, around)),
            Screen::Record { .. } if is_back => Step::Leave,
            Screen::Grows { scroll } | Screen::Record { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay.into()
            }
        }
    }

    fn end(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match &mut self.screen {
            Screen::Fresh(fresh) => fresh.end(),
            Screen::Removed { .. } => return self.goes_back(),
            Screen::Level => return self.returns_to_passport(),
            Screen::Menu { .. } => self.keeps_place(around),
            _ => {}
        }
        Change::Stay.into()
    }

    fn sd_card(&mut self, _: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.memory.rows.read_again();
        Change::Moved.into()
    }

    /// What the person was about to do with a row could be for another one by now.
    fn lists_changed(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.memory.rows.read_again();
        if matches!(self.screen, Screen::Edit(Page::Item { .. } | Page::Carries { .. })) {
            return self.back_to(Under::Editor);
        }
        Change::Moved.into()
    }

    /// The work ended and nothing else says why, so it is tried again later.
    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match &mut self.screen {
            Screen::Fresh(_) => return Self::follow_fresh(fresh::Next::IsNotRead),
            Screen::Record { is_read, .. } => *is_read = true,
            _ => self.memory.rows.is_over(Some(ProblemCode::Failed)),
        }
        Change::Moved.into()
    }

    fn work(&self) -> Option<Work> {
        let window = self.memory.window();
        let look = match &self.screen {
            Screen::Fresh(fresh) => return fresh.work(),
            Screen::Record { is_read, .. } => return (!is_read).then_some(Work::Record),
            Screen::Edit(page) => {
                let (list, row) = self.edited(page)?;
                self.memory.rows.work(window, Source::List(list), row)
            }
            Screen::Menu { style } => {
                let seen = menu::seen(*style, self.on_menu, self.turn);
                self.memory.rows.work_to_see(window, Source::List(List::Menu), seen, self.row_near())
            }
            _ => None,
        };
        look.map(Work::Rows)
    }

    fn begins(&mut self, work: &Work) {
        match work {
            Work::Rows(look) => self.memory.begins(look),
            Work::Record => self.memory = Memory::of(Shared::Record(Record::default())),
            Work::Fresh(_) | Work::Slide(_) => {
                if !matches!(self.memory.shared, Shared::Fresh(_)) {
                    self.memory = Memory::of(Shared::Fresh(fresh::Read::default()));
                }
            }
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match (told, &mut self.screen, &mut self.memory.shared) {
            (Told::Found(Found::Row(seen)), ..) => {
                let selected = match &self.screen {
                    Screen::Edit(page) => self.edited(page).map(|(_, row)| row),
                    _ => self.row_on_menu(&|screen| around.has(screen)),
                };
                self.memory.hears(seen, self.near(), selected).into()
            }
            (Told::Found(Found::Fact(fact, value)), _, Shared::Record(record)) => {
                record.put(fact, value);
                Change::Stay.into()
            }
            (Told::Found(found), Screen::Fresh(fresh), Shared::Fresh(read)) => fresh.finds(&found, read).into(),
            (Told::Over(ending), Screen::Fresh(fresh), _) => Self::follow_fresh(fresh.is_over(work, ending)),
            (Told::Over(_), Screen::Record { is_read, .. }, _) => {
                *is_read = true;
                Change::Moved.into()
            }
            (Told::Over(ending), ..) => self.memory.is_over(ending).into(),
            _ => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.memory.rows.read_again();
        let target = if self.is_about_one() { None } else { self.about.take() };
        match with {
            Returned::Answer(answer) => self.picked(answer, around),
            Returned::NotOpened(code) => {
                let why = if code == ProblemCode::TooManyOpen { Why::TooMany } else { Why::NotHere };
                self.fail(target.unwrap_or_else(|| Target::Place(Text::of("files"))), why)
            }
            Returned::Left => Change::Returned.into(),
        }
    }

    fn is_unsaved(&self) -> bool {
        false
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let gone = Target::Thing(Line::of("/ext/subghz/Garagem.sub"));
        let about = |screen| Self { about: Some(gone.clone()), ..Self::on(screen) };
        Self::menu_scenes(give);
        give("", Self::on(Screen::Arrows { selected: 0 }));
        give("", Self::on(Screen::Passport));
        give("", Self::on(Screen::Grows { scroll: Scroll::default() }));
        give("", Self::on(Screen::Level));
        give("", about(Screen::Gone { list: List::Favorites }));
        give("", about(Screen::Removed { list: List::Favorites, row: 0 }));
        edit::scenes(give);
        let whys = [
            ("not-saved", Why::NotSaved(ProblemCode::Busy, Again::Takes)),
            ("full", Why::Full),
            ("too-long", Why::TooLong),
        ];
        for (words, why) in whys {
            give(words, about(Screen::Problem { why }));
        }
        Fresh::scenes(&mut |fresh, read| {
            give("", Self { memory: Memory::of(Shared::Fresh(read)), ..Self::on(Screen::Fresh(fresh)) });
        });
        let read = || Screen::Record { is_read: true, scroll: Scroll::default() };
        give("", Self { memory: Memory::of(Shared::Record(Record::made_up())), ..Self::on(read()) });
        give("nothing-kept", Self::on(read()));
    }
}

/// The level is the one that it has by now.
fn show_level(to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
    let level = sight.home().dolphin.level();
    let words = say_level(sight.language(), level);
    let more = sight.say(match level {
        11 => GREW_UP,
        21 => OLD_AND_WISE,
        _ => IT_GREW,
    });
    let draw = |canvas: &mut Canvas<'_>| LevelUp { level, words: words.as_str(), more }.draw(canvas);
    to.view("level", &View::new(words.as_str(), Content::Drawing(&draw)));
}
