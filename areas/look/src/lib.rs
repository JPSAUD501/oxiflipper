// SPDX-License-Identifier: GPL-3.0-only

//! How the device looks: the theme from the card, the menu, the animations, and the color of a light that a person put in
//! the place of the one of the display. All of it is a setting of the device, and a theme is one that is prepared first and
//! that the screens have before the setting says so.

#![no_std]
#![forbid(unsafe_code)]

use core::mem;

use oxiflipper_design::{
    Action, Alphabet, Content, Detail, Details, Dial, Dialing, Fact, Icon, Key, Keyboard, Label, List, Message, Name,
    Picture, Progress, Row, Scroll, Signal, Text, Touch, Turn, Typing, View, leap, step,
};
use oxiflipper_protocol::oxi::{JobFound, LookCheckResultLeft, LookUseResult, Operation, ProblemCode, Request};
use oxiflipper_theme::{Summary, ThemeName};
use oxiflipper_ui::{
    Area, Around, At, Both, Card, CardTrouble, Change, Choice as _, Ending, Entry, Language, Nature, NoOptions,
    Returned, Route, Says, SdCard, Shown, Sight, Spot, Stays, Step, Title, To, Told, Words, Wrong,
    options::{Number, Rgb, Value as _},
    settings,
    settings::{Menu, Rainbow},
    words::common,
};

mod kept;
mod light;
mod prepare;
mod rows;
mod why;
mod words;
mod work;

use kept::{Page as Asked, Parts, Themes};
pub use light::light;
pub use prepare::Bench;
use rows::{Item, Page, Which};
pub use why::Why;
use words::{
    ADD, CARD_IN_USE, CODE, COLOR, COLORS, DAMAGED, DIFFERENT, FROM_TO, GETTING_READY, GONE, GOT_IT, HUNDRED, ICONS,
    IN_FOLDER, IN_USE, IS_IT_THERE, LETTERS, LIGHT, LOOKING, MENU, MORE_LEFT, NO_ROOM, NOT_KEPT, NOT_READ, NOT_USED,
    NOTHING, ORIGINAL, OTHER, PART_MISSING, PUT_IT, READING, STRENGTH, TAKES_PIN, THEME, THEMES_ON_IT, TURN_ON, UNUSED,
};
pub use work::{Found, Tools, Work, work};

#[derive(Stays)]
pub struct Look {
    screen: Screen,
    kept: Kept,
    /// It opened here and not on its first screen, so Back leaves from here.
    is_entry: bool,
    /// What the light shows in the place of what the settings say.
    shines: Option<[Rgb; 3]>,
    /// Scenes come without settings of their own, so this is what theirs would have. The first touch makes it so.
    made_up: Option<MadeUp>,
    /// Why the page of the selected row did not open.
    note: Option<Words>,
}

/// What a scene has other than the settings that every device begins with.
#[derive(Clone, Copy, Stays)]
enum MadeUp {
    Theme,
    ThemeAndMenu,
    Color,
    Rainbow,
}

impl MadeUp {
    fn change(self, look: &mut settings::Look) {
        match self {
            Self::Theme => look.theme = Text::of("Watch Dogs"),
            Self::ThemeAndMenu => (look.theme, look.menu) = (Text::of("Watch Dogs"), Menu::CoverFlow),
            Self::Color => look.has_color = true,
            Self::Rainbow => {
                (look.has_color, look.rainbow) = (true, Rainbow::Wave);
                look.light_2 = Rgb([0x1E, 0x90, 0xFF]);
            }
        }
    }
}

#[allow(clippy::large_enum_variant, reason = "there is no heap to put what is typed in")]
#[derive(Stays)]
enum Screen {
    Rows {
        page: Page,
        selected: usize,
    },
    Themes(Listing),
    Add,
    Working {
        job: Job,
        done: u32,
        /// 0 until it knows.
        total: u32,
    },
    /// The theme is in use without some of its files.
    NotAll,
    Failed {
        job: Job,
        why: ProblemCode,
    },
    /// The hundred favorites are there.
    TooMany(Page),
    /// What is in the theme of the report, and what was left out.
    Parts {
        scroll: Scroll,
        /// The person came from [`Screen::NotAll`].
        is_used: bool,
    },
    Menus {
        selected: usize,
    },
    Ask,
    Colors {
        which: Which,
        selected: usize,
    },
    Code {
        which: Which,
        keyboard: Keyboard,
    },
    Strength {
        dial: Dial,
    },
}

/// What is done with a theme.
#[derive(Clone, Stays)]
struct Job {
    theme: ThemeName,
    /// Otherwise it is only looked at.
    is_use: bool,
}

#[derive(Stays)]
enum Listing {
    /// Where the person is once it was read.
    Reading(Wanted),
    Ready {
        selected: usize,
        /// Without the card only the original is there.
        problem: Option<ProblemCode>,
    },
}

#[derive(Clone, Stays)]
enum Wanted {
    InUse,
    Row(usize),
    Theme(ThemeName),
}

/// What was found and is too long for a screen.
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the names in")]
#[derive(Stays)]
enum Kept {
    Nothing,
    Themes(Themes, Option<Asked>),
    Report(Report),
}

/// What came of a work with a theme.
#[derive(Stays)]
struct Report {
    theme: ThemeName,
    is_use: bool,
    summary: Summary,
    parts: Parts,
    told: [LookCheckResultLeft; Parts::TOLD],
    /// The theme that was in use.
    before: ThemeName,
}

/// "Original" comes before the themes, and "Add" after them.
const ORIGINAL_ROW: usize = 0;
const BEFORE_THEMES: usize = 1;
/// The main menu, in the style of the settings, for whoever wants to see one: Back comes from there to the list of them.
const TRY_MENU: &str = "mine.menu";
const ITS_AREA: &str = "mine";
/// It in no style at all: one of the tabs of the first screen.
const TRY_TAB: &str = "home.more";
/// Where the parts of the firmware that are not on the card come back.
const REPAIR: &str = "update.repair";
/// Two pages of the settings, which say how the device looks and are kept there.
const DOLPHIN_PAGE: &str = "settings.dolphin";
const TOP_BAR_PAGE: &str = "settings.line";
/// Light 1, 2 and 3 have six digits: two for each part of the color.
const DIGITS: &[usize] = &[6];

impl Default for Look {
    fn default() -> Self {
        Self::new(Self::page(Page::First, 0))
    }
}

impl Look {
    const fn new(screen: Screen) -> Self {
        Self { screen, kept: Kept::Nothing, is_entry: false, shines: None, made_up: None, note: None }
    }

    const fn page(page: Page, selected: usize) -> Screen {
        Screen::Rows { page, selected }
    }

    fn menus(look: &settings::Look) -> Screen {
        Screen::Menus { selected: Menu::ALL.iter().position(|menu| *menu == look.menu).unwrap_or(0) }
    }

    const fn themes(wanted: Wanted) -> Screen {
        Screen::Themes(Listing::Reading(wanted))
    }

    const fn begin(job: Job) -> Screen {
        Screen::Working { job, done: 0, total: 0 }
    }

    /// The names that were found, when that is what is kept.
    const fn names(&self) -> Option<&Themes> {
        match &self.kept {
            Kept::Themes(themes, _) => Some(themes),
            Kept::Nothing | Kept::Report(_) => None,
        }
    }

    /// How many themes there are, and how many rows the list has.
    fn counts(&self) -> (usize, usize) {
        let themes = self.names().map_or(0, Themes::count);
        (themes, BEFORE_THEMES + themes + usize::from(self.last_row().is_some()) + 1)
    }

    fn add_row(&self) -> usize {
        self.counts().1 - 1
    }

    /// Why there can be more themes than those that it shows.
    fn last_row(&self) -> Option<Both> {
        match &self.screen {
            Screen::Themes(Listing::Ready { problem: Some(ProblemCode::Busy), .. }) => Some(CARD_IN_USE),
            _ => self.names().is_some_and(Themes::is_cut).then_some(common::NOT_ALL),
        }
    }

    fn row_of(&self, theme: &str) -> usize {
        self.names().and_then(|themes| themes.find(theme)).map_or(ORIGINAL_ROW, |at| BEFORE_THEMES + at)
    }

    /// The settings as this screen has them.
    fn sees(&self, look: &settings::Look) -> settings::Look {
        let mut look = look.clone();
        if let Some(make_up) = self.made_up {
            make_up.change(&mut look);
        }
        look
    }

    /// What the light shows for the color or the strength that the person is on.
    fn glow(&self, look: &settings::Look) -> Option<[Rgb; 3]> {
        match &self.screen {
            Screen::Colors { which, selected } => {
                Some(COLORS.get(*selected).map_or(look.lights(), |(color, _)| which.with(look.lights(), *color)))
            }
            Screen::Code { which, keyboard } => {
                Some(typed(keyboard).map_or(look.lights(), |color| which.with(look.lights(), color)))
            }
            Screen::Strength { dial } => {
                let strength = strength(dial).unwrap_or(look.strength).get().clamp(1, 255) as u8;
                Some(light::at_strength(strength))
            }
            _ => None,
        }
    }

    /// One step back.
    fn back(&mut self, look: &settings::Look) -> Step {
        let light = |item| Self::page(Page::Light, Page::Light.row(item, look));
        let first = |item| Self::page(Page::First, Page::First.row(item, look));
        self.screen = match &self.screen {
            Screen::Rows { page: Page::First, .. } => return Step::Leave,
            Screen::Rows { .. } | Screen::Themes(_) | Screen::Menus { .. } | Screen::Parts { is_used: false, .. }
                if self.is_entry =>
            {
                return Step::Leave;
            }
            Screen::Rows { page: Page::Animations, .. } => first(Item::Animations),
            Screen::Rows { page: Page::Light, .. } => first(Item::Light),
            Screen::Themes(_) | Screen::Parts { is_used: false, .. } => first(Item::Theme),
            Screen::Menus { .. } => first(Item::Menu),
            Screen::Add => Screen::Themes(Listing::Ready { selected: self.add_row(), problem: None }),
            Screen::Working { job, .. } | Screen::Failed { job, .. } => Self::themes(Wanted::Theme(job.theme.clone())),
            Screen::NotAll => Self::themes(Wanted::InUse),
            Screen::TooMany(page) => Self::page(*page, page.row(Item::Favorite, look)),
            Screen::Parts { is_used: true, .. } => Screen::NotAll,
            Screen::Ask => light(Item::Installed),
            Screen::Colors { which, .. } => light(Item::Color(*which)),
            Screen::Code { which, .. } => Screen::Colors { which: *which, selected: COLORS.len() },
            Screen::Strength { .. } => light(Item::Strength),
        };
        Change::Returned.into()
    }

    /// OK on a row of settings, or a switch that goes to its other side.
    fn choose(&mut self, page: Page, item: Item, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let look = &mut around.change_device().look;
        self.screen = match item {
            Item::Theme => Self::themes(Wanted::InUse),
            Item::Menu => Self::menus(look),
            Item::Animations => Self::page(Page::Animations, 0),
            Item::Light => Self::page(Page::Light, 0),
            Item::Dolphin => return Step::Go(Route::to(DOLPHIN_PAGE)),
            Item::TopBar => return Step::Go(Route::to(TOP_BAR_PAGE)),
            Item::ShowAll => {
                look.show_all = !look.show_all;
                return Change::Moved.into();
            }
            Item::Reversed => {
                look.reversed = !look.reversed;
                return Change::Moved.into();
            }
            Item::Installed if look.has_color => {
                look.has_color = false;
                return Change::Moved.into();
            }
            Item::Installed => Screen::Ask,
            Item::Color(which) => Screen::Colors { which, selected: which.row(look) },
            Item::Strength => {
                let now = Text::<3>::from_format(format_args!("{:03}", look.strength.get()));
                Screen::Strength { dial: Dial::new(now.as_str()) }
            }
            Item::Favorite => return self.mark(page, around),
            Item::Speed | Item::Next | Item::Rainbow | Item::Step | Item::Every => {
                item.turn(look, Key::Right, true);
                return Change::Moved.into();
            }
        };
        Change::Opened.into()
    }

    fn mark(&mut self, page: Page, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let (target, favorites) = (page.target(), around.favorites());
        let marked = match favorites.row(&target) {
            Some(_) => favorites.remove(&target).map(|_| ()),
            None => favorites.add(target, None).map(|_| ()),
        };
        match marked {
            Ok(()) => Change::Moved.into(),
            Err(ProblemCode::Full) => {
                self.screen = Screen::TooMany(page);
                Change::Opened.into()
            }
            // Without a card in its way, the one before is still being written.
            Err(code) => CardTrouble::of(code)
                .map_or(Change::Stay.into(), |trouble| Step::Card(trouble.titled(Title::Ours(page.title().into())))),
        }
    }

    fn fail(&mut self, job: Job, why: ProblemCode) -> Step {
        if let Some(trouble) = about_themes(why) {
            return Step::Card(trouble);
        }
        self.screen = Screen::Failed { job, why };
        Change::Opened.into()
    }

    /// The themes were read, or cannot be.
    fn listed(&mut self, wanted: &Wanted, problem: Option<ProblemCode>, in_use: &str) -> Step {
        if problem.is_some() {
            self.kept = Kept::Nothing;
        }
        if let Kept::Themes(themes, Some(asked)) = &mut self.kept {
            asked.fill(themes, in_use);
        }
        let selected = match wanted {
            Wanted::InUse => self.row_of(in_use),
            Wanted::Row(row) => (*row).min(self.counts().1 - 1),
            Wanted::Theme(theme) => self.row_of(theme.as_str()),
        };
        self.screen = Screen::Themes(Listing::Ready { selected, problem });
        Change::Opened.into()
    }

    /// The work with a theme came to its end.
    fn finish(&mut self, is_use: bool, look: &settings::Look) -> Step {
        let Kept::Report(report) = &mut self.kept else { return self.back(look) };
        report.told = report.parts.told();
        // One that was prepared before is there at once, and its files were told then.
        let is_new = report.parts.count() > 0;
        self.screen = match is_use {
            true if is_new => Screen::NotAll,
            true => Self::themes(Wanted::InUse),
            false => Screen::Parts { scroll: Scroll::default(), is_used: false },
        };
        Change::Opened.into()
    }

    fn show_page(&self, page: Page, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let look = self.sees(&sight.settings.look);
        let items = page.items(&look);
        let is_favorite = sight.favorites.row(&page.target()).is_some();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(item) = items.get(at) else { return };
            let [open, change] = [common::OPEN, common::CHANGE].map(|words| Action::press(sight.say(words)));
            let is_short = at != selected && sight.settings.turn == Turn::Portrait;
            let name = sight.say(if is_short { item.short() } else { item.words() });
            let choice = |value| Row::new(name, change).detail(Detail::Choice(Label::from(value)));
            let text: Text<24>;
            if let Some(note) = self.note.as_ref().filter(|_| at == selected) {
                return show(Row::new(name, open).detail(Detail::Text(note.of(sight.language()).into())));
            }
            show(match item {
                Item::Theme => Row::new(name, open).detail(Detail::Text(match look.theme.as_str() {
                    "" => sight.say(ORIGINAL).into(),
                    theme => Name(theme).into(),
                })),
                Item::Menu => Row::new(name, open).detail(Detail::Text(sight.say(look.menu.words()).into())),
                Item::Animations | Item::Dolphin | Item::TopBar | Item::Light => {
                    Row::new(name, open).detail(Detail::More)
                }
                Item::Speed => {
                    text = Text::from_format(format_args!("{}%", look.speed.get()));
                    choice(text.as_str())
                }
                Item::Next => choice(sight.say(look.next.words())),
                Item::ShowAll => Row::new(name, change).detail(Detail::Switch(look.show_all)),
                Item::Installed => Row::new(name, change).detail(Detail::Switch(look.has_color)),
                Item::Color(which) => {
                    let value = match which.color(&look) {
                        None => sight.say(DIFFERENT),
                        Some(color) => match COLORS.iter().find(|(other, _)| *other == color) {
                            Some((_, words)) => sight.say(*words),
                            None => {
                                text = code(color);
                                text.as_str()
                            }
                        },
                    };
                    Row::new(name, change).detail(Detail::Text(value.into()))
                }
                Item::Rainbow => choice(sight.say(look.rainbow.words())),
                Item::Step => {
                    let step = look.step.get();
                    text = match sight.language() {
                        Language::English => Text::from_format(format_args!("{step} of 25")),
                        Language::Portuguese => Text::from_format(format_args!("{step} de 25")),
                    };
                    choice(text.as_str())
                }
                Item::Reversed => Row::new(name, change).detail(Detail::Switch(look.reversed)),
                Item::Every => choice(sight.say(look.every.words())),
                Item::Strength => {
                    text = Text::from_format(format_args!("{}", look.strength.get()));
                    Row::new(name, change).detail(Detail::Text(text.as_str().into()))
                }
                Item::Favorite => Row::new(name, change).detail(Detail::Switch(is_favorite)),
            });
        };
        let list = List { count: items.len(), selected, row: &row, empty: None };
        to.view(page.name(), &View::new(sight.say(page.title()), Content::List(list)));
    }

    fn show_themes(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let look = self.sees(&sight.settings.look);
        // The first time it writes on the card.
        let uses = Action::press(sight.say(common::USE)).commits();
        let (count, add_row) = (self.counts().1, self.add_row());
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let theme = at.checked_sub(BEFORE_THEMES).and_then(|at| self.names()?.get(at));
            show(match (at, theme) {
                (at, _) if at == add_row => {
                    Row::new(sight.say(ADD), Action::press(sight.say(common::OPEN))).icon(Icon::Plus)
                }
                (ORIGINAL_ROW, _) => {
                    Row::new(sight.say(ORIGINAL), uses).detail(Detail::Chosen(look.theme.as_str().is_empty()))
                }
                (_, Some(theme)) => {
                    let is_in_use = theme == look.theme.as_str();
                    Row::new(Name(theme), uses).detail(Detail::Chosen(is_in_use))
                }
                (_, None) => Row::fact(self.last_row().map_or("", |words| sight.say(words)), ""),
            });
        };
        let list = List { count, selected, row: &row, empty: None };
        to.view("themes", &View::new(sight.say(THEME), Content::List(list)));
    }

    /// The theme by its name. The original has ours.
    fn title<'a>(theme: &'a ThemeName, sight: &Sight<'a, NoOptions>) -> Label<'a> {
        match theme.as_str() {
            "" => sight.say(ORIGINAL).into(),
            name => Name(name).into(),
        }
    }

    fn show_working(job: &Job, done: u32, total: u32, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let heading = sight.say(if job.is_use { GETTING_READY } else { LOOKING });
        let body = match sight.language() {
            Language::English => Text::<32>::from_format(format_args!("{done} of {total}")),
            Language::Portuguese => Text::from_format(format_args!("{done} de {total}")),
        };
        let content = match total {
            0 => Content::Loading(heading),
            _ => Content::Message(Message {
                picture: Picture::Icon(Icon::Folder),
                heading,
                body: body.as_str(),
                progress: Some(Progress::Known((u64::from(done.min(total)) * 100 / u64::from(total)) as u8)),
            }),
        };
        let back = Some(sight.say(common::STOP));
        to.view("theme.using", &View { back, ..View::new(Self::title(&job.theme, sight), content) });
    }

    fn show_not_all(report: &Report, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let body = match (report.summary.left_out, sight.language()) {
            (1, language) => Text::<48>::of(Both("1 file was left out", "1 arquivo ficou de fora").of(language)),
            (count, Language::English) => Text::from_format(format_args!("{count} files were left out")),
            (count, Language::Portuguese) => Text::from_format(format_args!("{count} arquivos ficaram de fora")),
        };
        let (picture, heading) = (Picture::Icon(Icon::Check), sight.say(IN_USE));
        let message = Message { picture, heading, body: body.as_str(), progress: None };
        let (action, more) = (Some(Action::press(sight.say(common::DONE))), Some(sight.say(common::DETAILS)));
        let title = Self::title(&report.theme, sight);
        to.view("theme.used", &View { action, more, ..View::new(title, Content::Message(message)) });
    }

    fn show_failed(job: &Job, why: ProblemCode, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let body = match why {
            ProblemCode::Invalid => sight.say(NOTHING),
            ProblemCode::NotFound => sight.say(GONE),
            ProblemCode::Damaged => sight.say(DAMAGED),
            ProblemCode::Failed => sight.say(NOT_KEPT),
            ProblemCode::Busy => sight.say(CARD_IN_USE),
            ProblemCode::PartMissing => sight.say(PART_MISSING),
            ProblemCode::TooManyOpen => sight.say(common::TOO_MANY),
            _ => "",
        };
        let action = match why {
            ProblemCode::PartMissing if sight.has(REPAIR) => common::PUT_BACK,
            _ if is_for_good(why) => GOT_IT,
            _ => common::TRY_AGAIN,
        };
        let action = Action::press(sight.say(action));
        let action = if job.is_use && !is_for_good(why) { action.commits() } else { action };
        let heading = if job.is_use { NOT_USED } else { NOT_READ };
        let message =
            Message { picture: Picture::Icon(Icon::Warning), heading: sight.say(heading), body, progress: None };
        let view = View::new(Self::title(&job.theme, sight), Content::Message(message));
        to.view("theme.failed", &View { action: Some(action), ..view });
    }

    fn show_parts(report: &Report, scroll: &Scroll, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let Summary { letters, icons, animations, left_out, unused } = report.summary;
        let unused_words = match (unused, sight.language()) {
            (1, language) => Text::<16>::of(Both("1 icon", "1 ícone").of(language)),
            (count, Language::English) => Text::from_format(format_args!("{count} icons")),
            (count, Language::Portuguese) => Text::from_format(format_args!("{count} ícones")),
        };
        let number = |number: u16| Text::<8>::from_format(format_args!("{number}"));
        let more = left_out.saturating_sub(report.parts.count() as u16);
        let [more_words, letters, icons, animations] =
            [more, letters.into(), icons.into(), animations.into()].map(number);
        let left = report.parts.all().map(|(file, why)| Fact::new(sight.say(why.words()), file));
        let after = [
            (more > 0).then(|| Fact::new(sight.say(MORE_LEFT), more_words.as_str())),
            (unused > 0).then(|| Fact::new(sight.say(UNUSED), unused_words.as_str())),
            Some(Fact::new(sight.say(LETTERS), letters.as_str())),
            Some(Fact::new(sight.say(ICONS), icons.as_str())),
            Some(Fact::new(sight.say(words::ANIMATIONS), animations.as_str())),
        ];
        let mut facts = [Fact::new("", ""); Parts::MOST + 5];
        let mut count = 0;
        for (place, fact) in facts.iter_mut().zip(left.chain(after.into_iter().flatten())) {
            *place = fact;
            count += 1;
        }
        let details = Details { facts: &facts[..count], scroll };
        to.view("theme.parts", &View::new(Self::title(&report.theme, sight), Content::Details(details)));
    }

    fn show_menus(&self, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let now = self.sees(&sight.settings.look).menu;
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(menu) = Menu::ALL.get(at) else { return };
            let is_in_use = *menu == now;
            let does = if is_in_use { common::OPEN } else { common::USE };
            let row = Row::new(sight.say(menu.words()), Action::press(sight.say(does)));
            show(row.detail(Detail::Chosen(is_in_use)));
        };
        let list = List { count: Menu::ALL.len(), selected, row: &row, empty: None };
        to.view("menus", &View::new(sight.say(MENU), Content::List(list)));
    }

    fn show_colors(&self, which: Which, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let look = self.sees(&sight.settings.look);
        let now = which.color(&look).map(|_| which.row(&look));
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let (words, does) = COLORS.get(at).map_or((OTHER, common::OPEN), |(_, words)| (*words, common::USE));
            let row = Row::new(sight.say(words), Action::press(sight.say(does)));
            show(row.detail(Detail::Chosen(now == Some(at))));
        };
        let list = List { count: COLORS.len() + 1, selected, row: &row, empty: None };
        to.view("light.color", &View::new(sight.say(COLOR), Content::List(list)));
    }

    /// One picture, some words, and what OK does.
    fn show_message(
        (name, title): (&'static str, Both),
        icon: Icon,
        [heading, body, action]: [Both; 3],
        to: &mut Shown<'_>,
        sight: &Sight<'_, NoOptions>,
    ) {
        let (heading, body) = (sight.say(heading), sight.say(body));
        let message = Message { picture: Picture::Icon(icon), heading, body, progress: None };
        let action = Some(Action::press(sight.say(action)));
        to.view(name, &View { action, ..View::new(sight.say(title), Content::Message(message)) });
    }
}

/// "#1E90FF".
fn code(Rgb([red, green, blue]): Rgb) -> Text<24> {
    Text::from_format(format_args!("#{red:02X}{green:02X}{blue:02X}"))
}

/// There is none until all of its digits are there.
fn typed(keyboard: &Keyboard) -> Option<Rgb> {
    Rgb::read(Text::<32>::from_format(format_args!("#{}", keyboard.text())).as_str())
}

fn strength(dial: &Dial) -> Option<Number<1, 255>> {
    let number = dial.text().parse::<i32>().ok()?;
    (1..=255).contains(&number).then(|| Number::near(number))
}

/// Another try would end the same way.
const fn is_for_good(why: ProblemCode) -> bool {
    matches!(why, ProblemCode::Invalid | ProblemCode::NotFound | ProblemCode::PartMissing)
}

/// The themes are on the card, and it is in their way.
fn about_themes(why: ProblemCode) -> Option<CardTrouble> {
    Some(CardTrouble::of(why)?.titled(Title::Ours(THEME.into())).saying(THEMES_ON_IT))
}

impl Area for Look {
    const CARD: Card = Card {
        name: "look",
        title: words::LOOK,
        icon: Icon::Eye,
        is_in_menu: false,
        entries: &[
            Entry { name: "themes", words: THEME },
            Entry { name: "menus", words: MENU },
            Entry { name: "animations", words: words::ANIMATIONS },
            Entry { name: "light", words: LIGHT },
        ],
        files: &[],
        operations: &[Operation::LookThemes, Operation::LookCheck, Operation::LookUse],
        guests: &[],
    };
    /// They are those of the device: [`settings::Look`].
    type Options = NoOptions;
    type Work = Work;
    type Found = Found;
    type Held = ();

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, NoOptions>) -> Option<()> {
        let To::Screen(At { entry, about, row }) = to else { return None };
        let look = &around.settings().look;
        let selected = row.unwrap_or(0);
        self.screen = match entry {
            "" => Self::page(Page::First, selected),
            "themes" => Self::themes(row.map_or(Wanted::InUse, Wanted::Row)),
            "menus" => Self::menus(look),
            "animations" => Self::page(Page::Animations, selected),
            "light" => Self::page(Page::Light, selected),
            _ => return None,
        };
        // See `fold`.
        self.is_entry = !entry.is_empty() && about.is_empty();
        Some(())
    }

    fn nature(&self) -> Nature {
        let says = match self.screen {
            Screen::Working { .. } => Says::Signal(Signal::Working),
            Screen::NotAll => Says::Signal(Signal::Done),
            Screen::Failed { .. } | Screen::TooMany(_) => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        Nature { says, is_awaited: matches!(self.screen, Screen::Working { .. }), ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        match (&self.screen, &self.kept) {
            (Screen::Rows { page, selected }, _) => self.show_page(*page, *selected, to, sight),
            (Screen::Themes(Listing::Reading(_)), _) => {
                to.view("themes", &View::new(sight.say(THEME), Content::Loading(sight.say(READING))));
            }
            (Screen::Themes(Listing::Ready { selected, .. }), _) => self.show_themes(*selected, to, sight),
            (Screen::Add, _) => {
                Self::show_message(("themes.add", ADD), Icon::SdCard, [PUT_IT, IN_FOLDER, GOT_IT], to, sight);
            }
            (Screen::Working { job, done, total }, _) => Self::show_working(job, *done, *total, to, sight),
            (Screen::NotAll, Kept::Report(report)) => Self::show_not_all(report, to, sight),
            (Screen::Parts { scroll, .. }, Kept::Report(report)) => Self::show_parts(report, scroll, to, sight),
            // They only open with a report.
            (Screen::NotAll | Screen::Parts { .. }, Kept::Nothing | Kept::Themes(..)) => {}
            (Screen::Failed { job, why }, _) => Self::show_failed(job, *why, to, sight),
            (Screen::TooMany(page), _) => {
                Self::show_message(("too-many", page.title()), Icon::Star, [NO_ROOM, HUNDRED, GOT_IT], to, sight);
            }
            (Screen::Menus { selected }, _) => self.show_menus(*selected, to, sight),
            (Screen::Ask, _) => {
                let message = Message {
                    picture: Picture::Icon(Icon::Warning),
                    heading: sight.say(IS_IT_THERE),
                    body: sight.say(TAKES_PIN),
                    progress: None,
                };
                // The board and the motor cannot both have the pin, so a key from before does not answer.
                let action = Some(Action::press(sight.say(TURN_ON)).commits());
                to.view("light.ask", &View { action, ..View::new(sight.say(LIGHT), Content::Message(message)) });
            }
            (Screen::Colors { which, selected }, _) => self.show_colors(*which, *selected, to, sight),
            (Screen::Code { keyboard, .. }, _) => {
                let content = Content::Keyboard { keyboard, words: words::commands(sight.language()) };
                to.view("light.code", &View::new(sight.say(CODE), content));
            }
            (Screen::Strength { dial }, _) => {
                let action = strength(dial).map(|_| Action::press(sight.say(common::USE)));
                let dialing = Dialing { dial, unit: "", note: sight.say(FROM_TO) };
                let view = View::new(sight.say(STRENGTH), Content::Dial(dialing));
                to.view("light.strength", &View { action, ..view });
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        if let Some(make_up) = self.made_up.take() {
            let look = &mut around.change_device().look;
            // No key changes the theme: that takes a work.
            let theme = look.theme.clone();
            make_up.change(look);
            look.theme = theme;
        }
        self.note = None;
        let step = self.follow(touch, is_ok, around);
        if !matches!(step, Step::Here(Change::Stay)) {
            self.shines = self.glow(&around.settings().look);
        }
        step
    }

    fn stop(&mut self, around: &mut Around<'_, '_, NoOptions>) -> Step {
        match self.screen {
            Screen::Working { .. } | Screen::Themes(Listing::Reading(_)) => self.back(&around.settings().look),
            _ => {
                self.shines = None;
                Change::Stay.into()
            }
        }
    }

    fn work(&self) -> Option<Work> {
        match &self.screen {
            Screen::Themes(Listing::Reading(_)) => Some(Work::List),
            Screen::Working { job: Job { theme, is_use: true }, .. } => Some(Work::Use { theme: theme.clone() }),
            Screen::Working { job: Job { theme, .. }, .. } => Some(Work::Check { theme: theme.clone() }),
            _ => self.shines.map(|lights| Work::Shine { lights }),
        }
    }

    fn begins(&mut self, work: &Work) {
        let (theme, is_use) = match work {
            Work::List => {
                let asked = match mem::replace(&mut self.kept, Kept::Nothing) {
                    Kept::Themes(_, asked) => asked.map(Asked::again),
                    Kept::Nothing | Kept::Report(_) => None,
                };
                self.kept = Kept::Themes(Themes::new(), asked);
                return;
            }
            Work::Check { theme } => (theme.clone(), false),
            Work::Use { theme } => (theme.clone(), true),
            Work::Shine { .. } => return,
        };
        self.kept = Kept::Report(Report::new(theme, is_use));
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let ending = match told {
            Told::Progress { done: now, total: all } => {
                let Screen::Working { done, total, .. } = &mut self.screen else { return Change::Stay.into() };
                (*done, *total) = (now, all);
                return Change::Progress.into();
            }
            Told::Found(found) => {
                match (&mut self.kept, found) {
                    (Kept::Themes(themes, _), Found::Theme { name, prepared }) => themes.push(name.as_str(), prepared),
                    (Kept::Report(report), Found::LeftOut { file, why }) => report.parts.push(file.as_str(), why),
                    (Kept::Report(report), Found::Ready(summary)) => report.summary = summary,
                    (Kept::Report(report), Found::Worn) => {
                        report.before = mem::replace(&mut around.change_device().look.theme, report.theme.clone());
                    }
                    _ => {}
                }
                return Change::Stay.into();
            }
            Told::Over(ending) => ending,
        };
        let (theme, is_use) = match work {
            Work::Shine { .. } => {
                self.shines = None;
                return Change::Stay.into();
            }
            // Nobody wants it, and the person did not say so.
            _ if ending == Ending::Stopped => {
                self.screen = Self::page(Page::First, 0);
                return Change::Returned.into();
            }
            Work::List => {
                let Screen::Themes(Listing::Reading(wanted)) = &self.screen else { return Change::Stay.into() };
                let (wanted, in_use) = (wanted.clone(), &around.settings().look.theme);
                let problem = if let Ending::Failed(code) = ending { Some(code) } else { None };
                return self.listed(&wanted, problem, in_use.as_str());
            }
            Work::Check { theme } => (theme, false),
            Work::Use { theme } => (theme, true),
        };
        match ending {
            Ending::Failed(why) => self.fail(Job { theme: theme.clone(), is_use }, why),
            Ending::Done | Ending::Stopped => self.finish(is_use, &around.settings().look),
        }
    }

    fn again(&mut self, _: &mut Around<'_, '_, NoOptions>) -> Step {
        if let Screen::Working { done, total, .. } = &mut self.screen {
            (*done, *total) = (0, 0);
        }
        Change::Opened.into()
    }

    /// The themes are those of this card.
    fn sd_card(&mut self, card: SdCard, _: &mut Around<'_, '_, NoOptions>) -> Step {
        match (&self.screen, card) {
            (Screen::Themes(Listing::Ready { selected, problem }), SdCard::Ready { .. }) => {
                // What could not be read had no row to stay on.
                self.screen = Self::themes(if problem.is_some() { Wanted::InUse } else { Wanted::Row(*selected) });
                Change::Opened.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, NoOptions>) -> Step {
        self.note = match with {
            Returned::NotOpened(ProblemCode::TooManyOpen) => Some(common::TOO_MANY.into()),
            Returned::NotOpened(_) => Some(common::FAILED.into()),
            Returned::Left | Returned::Answer(_) => None,
        };
        Change::Returned.into()
    }

    fn is_unsaved(&self) -> bool {
        matches!(self.screen, Screen::Code { .. } | Screen::Strength { .. })
    }

    fn fold(&self) -> Option<Spot> {
        let (screen, row) = match &self.screen {
            Screen::Rows { page: Page::First, selected } => return Some(Spot::new("look").on_row(*selected)),
            Screen::Rows { page: Page::Animations, selected } => ("look.animations", Some(*selected)),
            Screen::Rows { page: Page::Light, selected } => ("look.light", Some(*selected)),
            Screen::Themes(Listing::Ready { selected, .. }) => ("look.themes", Some(*selected)),
            Screen::Themes(Listing::Reading(_)) => ("look.themes", None),
            Screen::Menus { .. } => ("look.menus", None),
            _ => return None,
        };
        // Whether Back leads to the first screen goes along.
        let spot = Spot { row, ..Spot::new(screen) };
        Some(if self.is_entry { spot } else { spot.about(oxiflipper_design::Line::of("look")) })
    }

    fn ask(&mut self, request: &Request<'_>, around: &mut Around<'_, '_, NoOptions>) -> Result<(), ProblemCode> {
        let theme = |name: &str| ThemeName::whole(name).ok_or(ProblemCode::NotFound);
        let is_there = |name: &str| oxiflipper_packs::is_name(name) && !name.contains(['/', '\\']);
        self.screen = match request {
            Request::LookThemes(request) => {
                let after = ThemeName::whole(request.after).ok_or_else(|| around.refuses(Wrong::value("after")))?;
                self.kept = Kept::Themes(Themes::new(), Some(Asked::new(after)));
                Self::themes(Wanted::InUse)
            }
            Request::LookCheck(request) if is_there(request.name) => {
                Self::begin(Job { theme: theme(request.name)?, is_use: false })
            }
            Request::LookUse(request) if request.name.is_empty() || is_there(request.name) => {
                Self::begin(Job { theme: theme(request.name)?, is_use: true })
            }
            Request::LookCheck(_) | Request::LookUse(_) => return Err(ProblemCode::NotFound),
            _ => return Err(ProblemCode::Unsupported),
        };
        self.is_entry = true;
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        match &self.kept {
            Kept::Themes(_, Some(asked)) => JobFound::LookThemes(asked.as_message()),
            Kept::Report(report) => {
                let parts = report.parts.as_message(report.summary, &report.told);
                match report.is_use {
                    true => JobFound::LookUse(LookUseResult { parts: Some(parts), before: report.before.as_str() }),
                    false => JobFound::LookCheck(parts),
                }
            }
            Kept::Nothing | Kept::Themes(_, None) => JobFound::Unknown,
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        const THEMES: [&str; 5] = ["Watch Dogs", "momentum", "Rick and Morty", "Cyberpunk 2077", "PokéFlipper"];
        let named = |name: &str| ThemeName::of(name);
        let ready = |selected, problem| Screen::Themes(Listing::Ready { selected, problem });
        let listed = |names: &mut dyn Iterator<Item = &'static str>, selected| {
            let mut themes = Themes::new();
            names.for_each(|name| themes.push(name, None));
            Self { kept: Kept::Themes(themes, None), ..Self::new(ready(selected, None)) }
        };
        let job = |is_use| Job { theme: named("Watch Dogs"), is_use };

        give("", Self::new(Self::page(Page::First, 0)));
        give("chosen", Self { made_up: Some(MadeUp::ThemeAndMenu), ..Self::new(Self::page(Page::First, 1)) });
        give("too-many-favorites", Self::new(Screen::TooMany(Page::First)));

        give("", Self { made_up: Some(MadeUp::Theme), ..listed(&mut THEMES.into_iter(), 5) });
        give("last", listed(&mut THEMES.into_iter(), 6));
        give("none", listed(&mut [].into_iter(), ORIGINAL_ROW));
        give("reading", Self::new(Self::themes(Wanted::InUse)));
        // The one in use is not on this card.
        give(
            "gone",
            Self { made_up: Some(MadeUp::Theme), ..Self::new(ready(ORIGINAL_ROW, Some(ProblemCode::NoCard))) },
        );
        give("card-in-use", Self::new(ready(ORIGINAL_ROW, Some(ProblemCode::Busy))));
        give("too-many", listed(&mut core::iter::repeat_n("A theme", 101), 102));
        give("", Self::new(Screen::Add));

        let working = |is_use, done, total| Self::new(Screen::Working { job: job(is_use), done, total });
        give("", working(true, 87, 324));
        give("begins", working(true, 0, 0));
        give("check", working(false, 12, 324));
        let report = |is_use, left: &[(&str, Why)], left_out, unused| {
            let mut report = Report::new(named("Watch Dogs"), is_use);
            left.iter().for_each(|(file, why)| report.parts.push(file, *why));
            report.summary = Summary { letters: 3, icons: 9, animations: 14, left_out, unused };
            Kept::Report(report)
        };
        const LEFT: [(&str, Why); 6] = [
            ("Icons/NFC/x.bmx", Why::CutShort),
            ("Fonts/Primary.u8f", Why::TooBig),
            ("Anims/Rain_128x64/frame_12.bm", Why::WrongSize),
            ("Anims/Boat_128x64", Why::Missing),
            ("Fonts/Keyboard.u8f", Why::NotAFont),
            ("Anims/Sea_128x64/meta.txt", Why::Damaged),
        ];
        let parts = |kept| Self { kept, ..Self::new(Screen::Parts { scroll: Scroll::default(), is_used: false }) };
        give("", Self { kept: report(true, &LEFT[..3], 3, 34), ..Self::new(Screen::NotAll) });
        give("one", Self { kept: report(true, &LEFT[..1], 1, 0), ..Self::new(Screen::NotAll) });
        let failed = |is_use, why| Self::new(Screen::Failed { job: job(is_use), why });
        give("", failed(true, ProblemCode::Invalid));
        give("gone", failed(true, ProblemCode::NotFound));
        give("damaged", failed(true, ProblemCode::Damaged));
        give("not-kept", failed(true, ProblemCode::Failed));
        give("card-in-use", failed(true, ProblemCode::Busy));
        give("part-missing", failed(true, ProblemCode::PartMissing));
        give("too-much-open", failed(true, ProblemCode::TooManyOpen));
        give("check", failed(false, ProblemCode::NotFound));
        give("again", failed(true, ProblemCode::Refused));
        give("", parts(report(false, &LEFT, 6, 34)));
        give("too-many", parts(report(false, &[LEFT[2]; Parts::MOST + 1], 300, 1)));
        give("nothing-wrong", parts(report(false, &[], 0, 0)));
        give("", Self::new(Screen::Menus { selected: 0 }));
        give("", Self::new(Self::page(Page::Animations, 0)));
        give("next", Self::new(Self::page(Page::Animations, 1)));

        give("", Self::new(Self::page(Page::Light, 0)));
        give("installed", Self { made_up: Some(MadeUp::Color), ..Self::new(Self::page(Page::Light, 1)) });
        for (words, selected) in [("different", 1), ("code", 3), ("rainbow", 5), ("strength", 9)] {
            give(words, Self { made_up: Some(MadeUp::Rainbow), ..Self::new(Self::page(Page::Light, selected)) });
        }
        give("", Self::new(Screen::Ask));
        let glows = |screen| Self { shines: Some([Rgb([255, 69, 0]); 3]), ..Self::new(screen) };
        let which = Which::All;
        give("", glows(Screen::Colors { which, selected: 1 }));
        give("other", Self::new(Screen::Colors { which: Which::One(0), selected: COLORS.len() }));
        for (words, digits) in [("", "FF4500"), ("short", "FF4")] {
            let keyboard = Keyboard::new(Alphabet::Hex, DIGITS[0]).with_lengths(DIGITS);
            if let Some(keyboard) = keyboard.with_text(digits) {
                give(words, Self::new(Screen::Code { which, keyboard }));
            }
        }
        give("", glows(Screen::Strength { dial: Dial::new("255") }));
        give("wrong", Self::new(Screen::Strength { dial: Dial::new("355") }));
    }
}

impl Look {
    fn follow(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let (rows, add_row) = (self.counts().1, self.add_row());
        let goes = matches!(touch, Touch::Press(_) | Touch::Repeat(_));
        // The keyboard has its own.
        let is_back = touch == Touch::Press(Key::Back) && !matches!(self.screen, Screen::Code { .. });
        if is_back {
            return self.back(&around.settings().look);
        }
        match &mut self.screen {
            Screen::Rows { page, selected } => {
                let (page, look) = (*page, &mut around.change_device().look);
                let items = page.items(look);
                let at = (*selected).min(items.len() - 1);
                *selected = at;
                let item = items[at];
                let key = match touch {
                    _ if is_ok => return self.choose(page, item, around),
                    Touch::Press(key @ (Key::Left | Key::Right)) | Touch::Repeat(key @ (Key::Left | Key::Right)) => key,
                    _ if !goes => return Change::Stay.into(),
                    _ => {
                        *selected = step(at, items.len(), touch);
                        return Change::Moved.into();
                    }
                };
                let is_new = matches!(touch, Touch::Press(_));
                if item.turn(look, key, is_new) {
                    return Change::Moved.into();
                }
                // Once for each press, or it would go on and off.
                let is_switch = matches!(item, Item::ShowAll | Item::Installed | Item::Reversed | Item::Favorite);
                if is_switch && is_new { self.choose(page, item, around) } else { Change::Stay.into() }
            }
            Screen::Themes(Listing::Ready { selected, problem }) if is_ok => {
                let (selected, problem) = (*selected, *problem);
                let theme = selected.checked_sub(BEFORE_THEMES).and_then(|at| self.names()?.get(at)).map(Text::of);
                self.screen = match (selected, theme) {
                    (at, _) if at == add_row => match problem.and_then(about_themes) {
                        None => Screen::Add,
                        Some(trouble) => return Step::Card(trouble),
                    },
                    // It needs no card, and is a work like the others, because only a work changes the theme.
                    (ORIGINAL_ROW, _) => Self::begin(Job { theme: ThemeName::default(), is_use: true }),
                    (_, Some(theme)) => Self::begin(Job { theme, is_use: true }),
                    (_, None) => return Change::Stay.into(),
                };
                Change::Opened.into()
            }
            Screen::Themes(Listing::Ready { selected, .. }) if goes => {
                *selected = leap(*selected, rows, touch);
                Change::Moved.into()
            }
            Screen::Add if is_ok => self.back(&around.settings().look),
            Screen::TooMany(_) if is_ok => self.back(&around.settings().look),
            Screen::NotAll if is_ok => self.back(&around.settings().look),
            Screen::NotAll if touch == Touch::Press(Key::Down) => {
                self.screen = Screen::Parts { scroll: Scroll::default(), is_used: true };
                Change::Opened.into()
            }
            Screen::Failed { why: ProblemCode::PartMissing, .. } if is_ok && around.has(REPAIR) => {
                Step::Go(Route::to(REPAIR))
            }
            // The list is read again, without what is not there any more.
            Screen::Failed { why, .. } if is_ok && is_for_good(*why) => self.back(&around.settings().look),
            Screen::Failed { job, .. } if is_ok => {
                self.screen = Self::begin(job.clone());
                Change::Opened.into()
            }
            Screen::Parts { scroll, .. } => {
                scroll.touch(touch);
                Change::Stay.into()
            }
            Screen::Menus { selected } if is_ok => {
                if let Some(menu) = Menu::ALL.get(*selected) {
                    around.change_device().look.menu = *menu;
                }
                let has_style = around.settings().look.menu.style().is_some();
                let tries = if has_style && around.has(ITS_AREA) { TRY_MENU } else { TRY_TAB };
                // Its name says little to who never had one of these, so it is seen at once.
                if tries == TRY_MENU || around.has(TRY_TAB) {
                    Step::Go(Route::Spot(Spot::new(tries).about(oxiflipper_design::Line::of("look"))))
                } else {
                    Change::Moved.into()
                }
            }
            Screen::Menus { selected } if goes => {
                *selected = leap(*selected, Menu::ALL.len(), touch);
                Change::Moved.into()
            }
            Screen::Ask if is_ok => {
                around.change_device().look.has_color = true;
                self.screen = Self::page(Page::Light, 0);
                Change::Returned.into()
            }
            Screen::Colors { which, selected } if is_ok => {
                let (which, look) = (*which, &mut around.change_device().look);
                if let Some((color, _)) = COLORS.get(*selected) {
                    // The one in use was chosen already.
                    if which.color(look) == Some(*color) {
                        let look = look.clone();
                        return self.back(&look);
                    }
                    look.set_lights(which.with(look.lights(), *color));
                    return Change::Moved.into();
                }
                let now = code(which.color(look).unwrap_or(look.light_1));
                let keyboard = Keyboard::new(Alphabet::Hex, DIGITS[0]).with_lengths(DIGITS);
                let digits = now.as_str().trim_start_matches('#');
                let Some(keyboard) = keyboard.with_text(digits) else { return Change::Stay.into() };
                self.screen = Screen::Code { which, keyboard };
                Change::Opened.into()
            }
            Screen::Colors { selected, .. } if goes => {
                *selected = leap(*selected, COLORS.len() + 1, touch);
                Change::Moved.into()
            }
            Screen::Code { which, keyboard } => {
                let turn = around.settings().turn;
                match keyboard.touch(touch, is_ok, turn, around.now) {
                    Typing::Going => Change::Moved.into(),
                    Typing::Left => self.back(&around.settings().look),
                    Typing::Saved => {
                        let look = &mut around.change_device().look;
                        if let Some(color) = typed(keyboard) {
                            look.set_lights(which.with(look.lights(), color));
                        }
                        self.screen = Screen::Colors { which: *which, selected: which.row(look) };
                        Change::Returned.into()
                    }
                }
            }
            Screen::Strength { dial } if is_ok => {
                let look = &mut around.change_device().look;
                look.strength = strength(dial).unwrap_or(look.strength);
                self.back(&around.settings().look)
            }
            Screen::Strength { dial } => {
                let (Touch::Press(key) | Touch::Repeat(key)) = touch else { return Change::Stay.into() };
                dial.press(key);
                Change::Moved.into()
            }
            Screen::Themes(_)
            | Screen::Add
            | Screen::Working { .. }
            | Screen::NotAll
            | Screen::Failed { .. }
            | Screen::TooMany(_)
            | Screen::Menus { .. }
            | Screen::Ask
            | Screen::Colors { .. } => Change::Stay.into(),
        }
    }
}

impl Report {
    fn new(theme: ThemeName, is_use: bool) -> Self {
        let (parts, told) = (Parts::new(), [LookCheckResultLeft::default(); Parts::TOLD]);
        Self { theme, is_use, summary: Summary::default(), parts, told, before: ThemeName::default() }
    }
}
