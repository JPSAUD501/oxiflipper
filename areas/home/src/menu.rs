// SPDX-License-Identifier: GPL-3.0-only

//! The main menu in the style that the person chose, for who does not want the tabs. Its rows are those of the tab More,
//! with the other tabs after the first one, because there are none around it.

use core::ops::Range;

use oxiflipper_design::{About, Icon, Key, Launch, Launcher, Name, Style, Text, Touch, Turn, within};
use oxiflipper_ports::mods::{Dots, picture};
use oxiflipper_shortcuts::{Action as Does, List, TABS, icon, label};
use oxiflipper_ui::{Around, Beside, Change, Language, NoOptions, Shown, Sight, Step, Target, settings::Menu};

use crate::{
    Home, Screen, TURN_OFF_PAGE, Under,
    rows::{Entry, Its},
    say_level,
    tabs::{Tab, held_wish},
    words::*,
};

/// Four of its stones, for the pictures of the documentation.
const TETRIS: Dots = [0xE0, 0, 0xA0, 0, 0xFC, 0x01, 0x24, 0x01, 0xFC, 0x01, 0, 0, 0xFF, 0x01, 0x49, 0x01, 0xFF, 0x01];

/// The tabs that are in it: More is the menu itself.
const PLACES: [Tab; 4] = [Tab::Favorites, Tab::Read, Tab::Remotes, Tab::Cards];

/// There is none for who has the tabs.
pub const fn style(menu: Menu) -> Option<Style> {
    Some(match menu {
        Menu::Tabs => return None,
        Menu::Dsi => Style::Dsi,
        Menu::List => Style::List,
        Menu::Wii => Style::Wii,
        Menu::Ps4 => Style::Ps4,
        Menu::Vertical => Style::Vertical,
        Menu::C64 => Style::C64,
        Menu::Compact => Style::Compact,
        Menu::Mntm => Style::Mntm,
        Menu::CoverFlow => Style::CoverFlow,
    })
}

#[derive(Clone, Copy)]
enum Place {
    Tab(Tab),
    /// This row of the list of the person.
    Row(usize),
}

/// What is in this place, when the list has so many rows.
fn place(at: usize, rows: usize) -> Place {
    let before = rows.min(1);
    match at.checked_sub(before) {
        None => Place::Row(at),
        Some(after) if after >= PLACES.len() => Place::Row(at - PLACES.len()),
        Some(after) => Place::Tab(PLACES[after]),
    }
}

/// The rows of the list that this style may show around the selected place. It is never more than there is memory for.
pub fn seen(style: Style, selected: usize, turn: Turn) -> Range<usize> {
    // Only this one shows a page that is larger than what is around.
    let page = match (style, turn) {
        (Style::Compact, Turn::Portrait) => Some(11),
        (Style::Compact, _) => Some(18),
        _ => None,
    };
    let places = match page {
        Some(page) => selected / page * page..(selected / page + 1) * page,
        None => selected.saturating_sub(8)..selected + 9,
    };
    let row = |at: usize| at.saturating_sub(PLACES.len());
    let first = if places.start == 0 { 0 } else { row(places.start) };
    first..row(places.end)
}

/// What a style without room says in the place of the whole name.
fn short(target: &Target, language: Language) -> Option<&'static str> {
    let Target::Place(name) = target else { return None };
    let words = match name.as_str() {
        "rfid" => RFID,
        "infrared" => INFRARED_SHORT,
        "files" => FILES_SHORT,
        "login" => LOGIN,
        "computer" => COMPUTER_SHORT,
        _ => return None,
    };
    Some(words.of(language))
}

/// The same for a tab.
const fn short_of(tab: Tab) -> Option<Word> {
    match tab {
        Tab::Remotes => Some(REMOTES_SHORT),
        Tab::Favorites => Some(FAVORITES_SHORT),
        _ => None,
    }
}

impl Home {
    /// Opens the menu on the place where the person left it.
    pub(crate) fn open_menu(&mut self, style: Style) {
        self.hold_rows(Tab::More);
        self.screen = Screen::Menu { style };
    }

    /// The row of the list that is selected in the menu. A tab is none.
    pub(crate) fn row_on_menu(&self, has: &dyn Fn(&str) -> bool) -> Option<usize> {
        match place(within(self.on_menu, self.menu_count(has)), self.count_menu(has)) {
            Place::Tab(_) => None,
            Place::Row(row) => Some(row),
        }
    }

    /// The row of the list where the person is, or the nearest one to a tab.
    pub(crate) fn row_near(&self) -> usize {
        self.on_menu.saturating_sub(PLACES.len())
    }

    fn menu_count(&self, has: &dyn Fn(&str) -> bool) -> usize {
        self.count_menu(has) + PLACES.len()
    }

    pub(crate) fn show_menu(&self, style: Style, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let language = sight.language();
        let has = |screen: &str| sight.has(screen);
        let rows = self.count_menu(&has);
        let launch = |at: usize, show: &mut dyn FnMut(Launch<'_>)| match place(at, rows) {
            Place::Tab(tab) => {
                let known = TABS[tab as usize];
                let launch = Launch::new(sight.say(known.words), known.icon);
                show(match short_of(tab) {
                    Some(words) => launch.short(sight.say(words)),
                    None => launch,
                });
            }
            Place::Row(row) => match self.of_menu(row, &has) {
                Some(Entry { target, is_there, its }) => {
                    let icon = if is_there { icon(&target) } else { Icon::Warning };
                    let its = its.as_ref();
                    let name = its.map_or_else(|| label(&target, language), |its| Name(its.name.as_str()).into());
                    let launch = Launch::new(name, icon);
                    let launch = short(&target, language).map_or(launch, |short| launch.short(short));
                    match picture(its.and_then(|its| its.icon.as_ref())) {
                        Some(picture) => show(launch.picture(&picture)),
                        None => show(launch),
                    }
                }
                None => show(Launch::new("…", Icon::All).unknown()),
            },
        };
        let marks = sight.marks();
        let status = sight.status(&marks);
        let condition = sight.condition();
        let name = condition.map(|condition| condition.name.as_str()).filter(|name| !name.is_empty());
        let level = say_level(language, sight.home().dolphin.level());
        let time: Text<16> = condition.map_or_else(Text::default, |condition| match condition.half() {
            "" => Text::of(condition.time.as_str()),
            half => Text::from_format(format_args!("{} {half}", condition.time.as_str())),
        });
        let free = condition.and_then(|condition| condition.free_memory);
        let memory: Text<32> = free.map_or_else(Text::default, |bytes| match language {
            Language::English => Text::from_format(format_args!("{bytes} bytes free")),
            Language::Portuguese => Text::from_format(format_args!("{bytes} bytes livres")),
        });
        let launcher = Launcher {
            style,
            count: self.menu_count(&has),
            selected: self.on_menu,
            launch: &launch,
            open: sight.say(OPEN),
            empty: sight.say(EMPTY),
            about: About {
                name: name.unwrap_or("Oxiflipper"),
                level: level.as_str(),
                time: time.as_str(),
                battery: status.map(|status| status.battery).unwrap_or_default(),
                power: sight.say(if sight.is_on(Beside::FiveVolts) { ON } else { OFF }),
                memory: memory.as_str(),
            },
        };
        to.launcher("menu", sight.say(MENU), &launcher, sight.settings.turn);
    }

    pub(crate) fn touch_menu(
        &mut self,
        style: Style,
        touch: Touch,
        is_ok: bool,
        around: &mut Around<'_, '_, NoOptions>,
    ) -> Step {
        if touch == Touch::Press(Key::Back) {
            return self.back_to(Under::Dolphin);
        }
        let count = self.menu_count(&|screen| around.has(screen));
        if is_ok {
            return self.use_place(within(self.on_menu, count), around);
        }
        let launcher = Launcher {
            style,
            count,
            selected: self.on_menu,
            launch: &|_, _| {},
            open: "",
            empty: "",
            about: About::default(),
        };
        let selected = launcher.step(touch, around.settings().turn);
        let had = core::mem::replace(&mut self.on_menu, selected);
        self.has_moved |= had != selected;
        if selected == had { Change::Stay.into() } else { Change::Moved.into() }
    }

    fn use_place(&mut self, at: usize, around: &mut Around<'_, '_, NoOptions>) -> Step {
        let has = |screen: &str| around.has(screen);
        let row = match place(at, self.count_menu(&has)) {
            Place::Tab(tab) => {
                self.tabs_from = Some(self.under());
                self.go_to(tab);
                return Change::Opened.into();
            }
            Place::Row(row) => row,
        };
        let Some(Entry { target, is_there, .. }) = self.of_menu(row, &has) else { return Change::Stay.into() };
        if !is_there {
            return self.goes_about(target, Screen::Gone { from: self.under(), list: List::Menu });
        }
        let takes_a_hold = matches!(&target, Target::Action(name)
            if Does::find(name.as_str()).is_some_and(|does| held_wish(does, around.has(TURN_OFF_PAGE)).is_some()));
        if takes_a_hold {
            // Here OK only opens. In the list it says what a held key does.
            self.tabs_from = Some(self.under());
            self.selected[Tab::More as usize] = row;
            self.go_to(Tab::More);
            return Change::Opened.into();
        }
        self.lead(&target, around)
    }

    /// Each style, on the first place and further on.
    pub(crate) fn menu_scenes(give: &mut dyn FnMut(&'static str, Self)) {
        const NAMES: [&str; 9] = ["list", "wii", "dsi", "ps4", "vertical", "c64", "compact", "mntm", "coverflow"];
        for (words, style) in NAMES.into_iter().zip(Style::ALL) {
            let mut home = Self::at(Tab::More, 0);
            home.open_menu(style);
            home.on_menu = 3;
            give(words, home);
        }
        // The first one brought a picture, and the second one did not.
        for (words, style) in [("mods-in-list", Style::List), ("mods-in-dsi", Style::Dsi), ("mods-in-ps4", Style::Ps4)]
        {
            let mut home = Self::at(Tab::More, 0);
            home.open_menu(style);
            let mods = [("tetris", "Tetris"), ("counter", "Counter")].into_iter().zip([Some(TETRIS), None]);
            home.put_row(0, &Target::Place(Text::of("files")), true);
            for (index, ((id, name), icon)) in (1..).zip(mods) {
                home.put_row(index, &Target::Mod(Text::of(id)), true);
                if let Some(rows) = home.shared.rows_mut() {
                    rows.put_its(index, &Its { name: Text::of(name), icon });
                }
            }
            home.put_row(3, &Target::Place(Text::of("mods")), true);
            home.has_rows(4);
            home.on_menu = PLACES.len() + 1;
            give(words, home);
        }
    }
}
