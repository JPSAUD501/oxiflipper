// SPDX-License-Identifier: GPL-3.0-only

//! What the person made theirs, and looks at now and then: the menu in the style that they chose, the pages where the
//! lists and the arrows are put together, the passport of the dolphin, and what is told [once].
//! It comes from the card. The [first screen](crate::Home) leads here, and is under it.

mod changes;
pub mod edit;
pub mod fresh;
mod keypad;
mod menu;
mod notes;
mod once;
pub mod record;
mod start;
mod words;
mod work;

use oxiflipper_design::{
    Canvas, Content, Cue, Face, Icon, Key, Label, LevelUp, Line, Name, Picture, Portrait, Progress, Scroll, Signal,
    Style, Text, Touch, Turn, View,
};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_shortcuts::{List, label, tab as tab_at};
use oxiflipper_ui::{
    Area, Around, At, Card, Change, Dolphin, Door, End, Entry, Language, Lead, Mood, Nature, NoOptions, Now, Returned,
    Route, Says, SdCard, Shown, Sight, Spot, Stays, Step, Target, To, Told, Whole, say_level, settings::HomeRows,
};

use crate::{
    home::{FROM_LOOK, FROM_MENU, RESTS, keep_rows},
    leads::{Leads, leads},
    memory::Memory,
    rows::Source,
};

use changes::Changes;
use edit::{Editor, Page, What};
use once::{Once, Tells};
use words::*;

pub use work::{Found, Work, run, run_once, run_rows};

pub const NAME: &str = "mine";
pub const MENU_PAGE: &str = "mine.menu";
/// What the arrows open, for who did not see that yet.
pub const ARROWS_PAGE: &str = "mine.arrows";
pub const PASSPORT_PAGE: &str = "mine.passport";
/// The dolphin goes up, and is the next one.
pub const LEVEL_PAGE: &str = "mine.level";
/// What comes the first time that the device is on.
pub const START_PAGE: &str = "mine.start.greeting";
pub const RECORD_PAGE: &str = "mine.record";
pub const NEWS_PAGE: &str = "mine.news.opening";
/// What a page is about at the first start: that start itself, and the news right after it.
pub const IS_FIRST: &str = "first";

/// How long the picture of a new level stands, in milliseconds.
const CELEBRATES: u32 = 3_000;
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
    /// What is told once, in the [other part](once).
    Once(Once),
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

    /// Its rows could be others by now.
    fn reads_again(&mut self) -> Step {
        self.memory.rows.read_again();
        Change::Moved.into()
    }

    /// The work ended and nothing else says why, so it is tried again later.
    fn has_stopped(&mut self) -> Step {
        self.memory.rows.is_over(Some(ProblemCode::Failed));
        Change::Moved.into()
    }

    fn begins_rows(&mut self, work: &Work) {
        if let Work::Rows(look) = work {
            self.memory.begins(look);
        }
    }

    /// `near` is the row of the list where the person is, and `selected` the one that OK acts on.
    fn hears_rows(&mut self, told: Told<Found>, near: usize, selected: Option<usize>) -> Step {
        match told {
            Told::Found(Found::Row(seen)) => self.memory.hears(seen, near, selected).into(),
            Told::Over(ending) => self.memory.is_over(ending).into(),
            _ => Change::Stay.into(),
        }
    }

    fn goes(&mut self, screen: Screen) -> Step {
        self.from = self.under();
        self.screen = screen;
        Change::Opened.into()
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

    fn fail(&mut self, target: Target, why: Why) -> Step {
        self.goes_about(target, Screen::Problem { why })
    }

    fn did_not_open(&mut self, target: Option<Target>, code: ProblemCode) -> Step {
        let why = if code == ProblemCode::TooManyOpen { Why::TooMany } else { Why::NotHere };
        self.fail(target.unwrap_or_else(|| Target::Place(Text::of("files"))), why)
    }

    /// Opens what a row of the menu leads to.
    fn lead(&mut self, target: &Target, around: &mut Around<'_, '_, NoOptions>) -> Step {
        self.keeps_place(around);
        let route = match leads(target, around) {
            Leads::Tab(tab) => from_menu(tab_at(tab as usize).screen),
            Leads::Clock => from_menu("home.clock"),
            Leads::Passport => return self.goes(Screen::Passport),
            Leads::Out(route) => route,
            Leads::Done(step) => return step,
            Leads::Nowhere => return self.fail(target.clone(), Why::NotHere),
        };
        self.about = Some(target.clone());
        Step::Go(route)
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
            Entry { name: "start.greeting", words: INTRO.both() },
            Entry { name: "news.opening", words: WHAT_IS_NEW.both() },
            Entry { name: "record", words: DETAILS.both() },
        ],
        files: &[],
        operations: &[],
        guests: &[],
    };
    const PARTS: u8 = 3;
    const LEADS: &'static [(Lead, u8)] = &[
        (Lead::Entry("start.greeting"), once::PART),
        (Lead::Entry("news.opening"), once::PART),
        (Lead::Entry("record"), once::PART),
        (Lead::Entry("edit.favorites"), changes::PART),
        (Lead::Entry("edit.menu"), changes::PART),
        (Lead::Entry("edit.arrows"), changes::PART),
    ];
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn part(&self) -> u8 {
        match self.screen {
            Screen::Menu { .. } | Screen::Passport | Screen::Grows { .. } | Screen::Level => 0,
            Screen::Once(_) => once::PART,
            _ => changes::PART,
        }
    }

    fn code(part: u8) -> &'static dyn Door<Self> {
        match part {
            once::PART => &Tells,
            changes::PART => &Changes,
            _ => &Whole,
        }
    }

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, about, .. }) = to else { return None };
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
            "add" => {
                self.editor.what = What::of(rest)?;
                Screen::Edit(Page::Kinds(0))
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
            Screen::Menu { .. } if self.has_moved => Nature { end: Some(End::Mark(RESTS)), ..Nature::STILL },
            _ => Nature::STILL,
        }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match &self.screen {
            Screen::Menu { style } => self.show_menu(*style, to, sight),
            Screen::Passport => self.show_passport(to, sight),
            Screen::Grows { scroll } => {
                let notes = say_all(sight.language(), sight.home().dolphin.points());
                let page = oxiflipper_design::Page::new(sight.say(GROWS), scroll);
                let page = oxiflipper_design::Page { notes: notes.as_str(), ..page };
                to.view("passport.grows", &View::new(sight.say(HOW_IT_GROWS), Content::Page(page)));
            }
            Screen::Level => show_level(to, sight),
            _ => {}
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
            Screen::Grows { scroll } => {
                scroll.touch(touch);
                Change::Stay.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn end(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match &mut self.screen {
            Screen::Level => return self.returns_to_passport(),
            Screen::Menu { .. } => self.keeps_place(around),
            _ => {}
        }
        Change::Stay.into()
    }

    fn sd_card(&mut self, _: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.reads_again()
    }

    fn lists_changed(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.reads_again()
    }

    fn stop(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.has_stopped()
    }

    fn work(&self) -> Option<Work> {
        let Screen::Menu { style } = self.screen else { return None };
        let seen = menu::seen(style, self.on_menu, self.turn);
        let list = Source::List(List::Menu);
        self.memory.rows.work_to_see(self.memory.window(), list, seen, self.row_near()).map(Work::Rows)
    }

    fn begins(&mut self, work: &Work) {
        self.begins_rows(work);
    }

    fn heard(&mut self, _: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let selected = self.row_on_menu(&|screen| around.has(screen));
        self.hears_rows(told, self.row_near(), selected)
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.memory.rows.read_again();
        let target = self.about.take();
        match with {
            Returned::NotOpened(code) => self.did_not_open(target, code),
            _ => Change::Returned.into(),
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
        Once::scenes(&mut |words, once, memory| give(words, Self { memory, ..Self::on(Screen::Once(once)) }));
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
