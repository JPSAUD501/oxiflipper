// SPDX-License-Identifier: GPL-3.0-only

//! The main menu in the style that the person chose, for who does not want the tabs. Its rows are those of the tab More,
//! with the other tabs after the first one, because there are none around it.

use core::ops::Range;

use oxiflipper_design::{About, Icon, Key, Launch, Launcher, Line, Style, Text, Touch, Turn, within};
use oxiflipper_ports::mods::{Dots, picture};
use oxiflipper_shortcuts::{Action as Does, List, icon, tab as tab_at};
use oxiflipper_ui::{Around, Change, Language, MenuFacts, NoOptions, Route, Shown, Sight, Spot, Step, Target};

use crate::{
    home::{FROM_MENU, TRIED_FOR},
    leads::{TURN_OFF_PAGE, held_wish},
    rows::{Entry, Its},
    tabs::Tab,
};

use super::{Mine, Screen, Tried, from_menu, words::*};

/// Four of its stones, for the pictures of the documentation.
const TETRIS: Dots = [0xE0, 0, 0xA0, 0, 0xFC, 0x01, 0x24, 0x01, 0xFC, 0x01, 0, 0, 0xFF, 0x01, 0x49, 0x01, 0xFF, 0x01];

/// The tabs that are in it: More is the menu itself.
const PLACES: [Tab; 4] = [Tab::Favorites, Tab::Read, Tab::Remotes, Tab::Cards];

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

impl Mine {
    /// The row of the list that is selected in the menu. A tab is none.
    pub(super) fn row_on_menu(&self, has: &dyn Fn(&str) -> bool) -> Option<usize> {
        match place(within(self.on_menu, self.menu_count(has)), self.memory.count_menu(has)) {
            Place::Tab(_) => None,
            Place::Row(row) => Some(row),
        }
    }

    /// The row of the list where the person is, or the nearest one to a tab.
    pub(super) fn row_near(&self) -> usize {
        self.on_menu.saturating_sub(PLACES.len())
    }

    fn menu_count(&self, has: &dyn Fn(&str) -> bool) -> usize {
        self.memory.count_menu(has) + PLACES.len()
    }

    pub(super) fn show_menu(&self, style: Style, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let language = sight.language();
        let has = |screen: &str| sight.has(screen);
        let rows = self.memory.count_menu(&has);
        let launch = |at: usize, show: &mut dyn FnMut(Launch<'_>)| match place(at, rows) {
            Place::Tab(tab) => {
                let known = tab_at(tab as usize);
                let launch = Launch::new(sight.say(known.words), known.icon);
                show(match short_of(tab) {
                    Some(words) => launch.short(sight.say(words)),
                    None => launch,
                });
            }
            Place::Row(row) => match self.memory.of_menu(row, &has) {
                Some(entry) => {
                    let icon = if entry.is_there { icon(&entry.target) } else { Icon::Warning };
                    let launch = Launch::new(entry.name(language), icon);
                    let launch = short(&entry.target, language).map_or(launch, |short| launch.short(short));
                    match picture(entry.its.as_ref().and_then(|its| its.icon.as_ref())) {
                        Some(picture) => show(launch.picture(&picture)),
                        None => show(launch),
                    }
                }
                None => show(Launch::new("…", Icon::All).unknown()),
            },
        };
        let facts = MenuFacts::of(sight);
        let launcher = Launcher {
            style,
            count: self.menu_count(&has),
            selected: self.on_menu,
            launch: &launch,
            open: sight.say(OPEN),
            empty: sight.say(EMPTY),
            about: facts.about(sight),
        };
        to.launcher("menu", sight.say(MENU), &launcher, sight.settings.turn);
    }

    pub(super) fn touch_menu(
        &mut self,
        style: Style,
        touch: Touch,
        is_ok: bool,
        around: &mut Around<'_, '_, NoOptions>,
    ) -> Step {
        let is_trying = matches!(self.tried, Tried::Since(since) if around.now.wrapping_sub(since) < TRIED_FOR);
        if self.tried != Tried::No {
            // Who opened something from it, or left it for a while, is not choosing any more.
            self.tried = if is_trying && !is_ok { Tried::Since(around.now) } else { Tried::Stayed };
        }
        if touch == Touch::Press(Key::Back) {
            self.keeps_place(around);
            return if self.tried == Tried::Stayed { Step::Go(Route::to("home.dolphin")) } else { Step::Leave };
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
        let row = match place(at, self.memory.count_menu(&has)) {
            Place::Tab(tab) => {
                self.keeps_place(around);
                return Step::Go(from_menu(tab_at(tab as usize).screen));
            }
            Place::Row(row) => row,
        };
        let Some(Entry { target, is_there, .. }) = self.memory.of_menu(row, &has) else { return Change::Stay.into() };
        if !is_there {
            self.keeps_place(around);
            return self.goes_about(target, Screen::Gone { list: List::Menu });
        }
        let takes_a_hold = matches!(&target, Target::Action(name)
            if Does::find(name.as_str()).is_some_and(|does| held_wish(does, around.has(TURN_OFF_PAGE)).is_some()));
        if takes_a_hold {
            // Here OK only opens. In the list it says what a held key does.
            self.keeps_place(around);
            let more = tab_at(Tab::More as usize).screen;
            return Step::Go(Route::Spot(Spot::new(more).about(Line::of(FROM_MENU)).on_row(row)));
        }
        self.lead(&target, around)
    }

    /// Each style, on the first place and further on.
    pub(super) fn menu_scenes(give: &mut dyn FnMut(&'static str, Self)) {
        const NAMES: [&str; 9] = ["list", "wii", "dsi", "ps4", "vertical", "c64", "compact", "mntm", "coverflow"];
        let on = |style, on_menu| Self { on_menu, ..Self::on(Screen::Menu { style }) };
        for (words, style) in NAMES.into_iter().zip(Style::ALL) {
            give(words, on(style, 3));
        }
        // The first one brought a picture, and the second one did not.
        for (words, style) in [("mods-in-list", Style::List), ("mods-in-dsi", Style::Dsi), ("mods-in-ps4", Style::Ps4)]
        {
            let mut menu = on(style, PLACES.len() + 1);
            let memory = &mut menu.memory;
            let mods = [("tetris", "Tetris"), ("counter", "Counter")].into_iter().zip([Some(TETRIS), None]);
            memory.put(0, &Target::Place(Text::of("files")), true, 0);
            for (index, ((id, name), icon)) in (1..).zip(mods) {
                memory.put(index, &Target::Mod(Text::of(id)), true, 0);
                if let Some(rows) = memory.window_mut() {
                    rows.put_its(index, &Its { name: Text::of(name), icon });
                }
            }
            memory.put(3, &Target::Place(Text::of("mods")), true, 0);
            memory.has_rows(4);
            give(words, menu);
        }
    }
}
