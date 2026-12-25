// SPDX-License-Identifier: GPL-3.0-only

//! The settings. They change on the spot, and are written once as the person leaves them.

use oxiflipper_design::{Action, Content, Detail, Key, Line, List, Row, Touch, View, step};
use oxiflipper_kit::{Change, Language, With};

use crate::config::{Groups, Job, Settings, Zone};
use crate::device::Device;
use crate::typing::Layout;
use crate::words::{WORDS, Words};
use crate::{After, Doubt, Screen, Totp, Way, aside, count_rows, faces, row_at};

/// In minutes.
const ZONES: core::ops::RangeInclusive<i32> = -12 * 60..=14 * 60 + 45;
/// In milliseconds.
const DELAY_STEP: u16 = 500;
const LONGEST_DELAY: u16 = 60_000;

#[derive(Clone, Copy)]
enum Entry {
    Zone,
    ZoneMinutes,
    Face,
    Groups,
    Sound,
    Vibration,
    TypeBy,
    Layout,
    Delay,
    Profile,
    SetPin,
    RemovePin,
}

/// Where the row with the look of the digits is.
pub const FACE: usize = 2;

fn options(settings: &Settings) -> [(Entry, bool); 12] {
    let types = settings.usb || settings.bluetooth;
    [
        (Entry::Zone, true),
        (Entry::ZoneMinutes, true),
        (Entry::Face, true),
        (Entry::Groups, true),
        (Entry::Sound, true),
        (Entry::Vibration, true),
        (Entry::TypeBy, true),
        (Entry::Layout, types),
        (Entry::Delay, types),
        (Entry::Profile, settings.bluetooth),
        (Entry::SetPin, true),
        (Entry::RemovePin, settings.has_pin),
    ]
}

/// The new value of a number, one step to the side, and no further than its ends.
fn along(touch: Touch, is_ok: bool) -> Option<i32> {
    match touch {
        Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => Some(-1),
        Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => Some(1),
        _ if is_ok => Some(1),
        _ => None,
    }
}

impl Settings {
    /// Whether the touch changed the value of this row.
    fn change(&mut self, option: Entry, touch: Touch, is_ok: bool) -> bool {
        let choose = |at, count| aside(at, count, touch, is_ok);
        let turn = |value: &mut bool| choose(0, 2).map(|_| *value = !*value).is_some();
        let along = along(touch, is_ok);
        let shift = |zone: &mut Zone, minutes: i32| {
            let to = |by: i32| Zone::from_minutes((zone.minutes() + by * minutes).clamp(*ZONES.start(), *ZONES.end()));
            along.map(to).map(|new| *zone = new).is_some()
        };
        match option {
            Entry::Zone => shift(&mut self.zone, 60),
            Entry::ZoneMinutes => shift(&mut self.zone, 15),
            Entry::Face if !is_ok => {
                choose(self.face.into(), faces::COUNT.into()).map(|face| self.face = face as u8).is_some()
            }
            Entry::Groups => {
                let at = Groups::ALL.iter().position(|groups| *groups == self.groups).unwrap_or(0);
                choose(at, Groups::ALL.len()).map(|at| self.groups = Groups::ALL[at]).is_some()
            }
            Entry::Sound => turn(&mut self.sound),
            Entry::Vibration => turn(&mut self.vibration),
            Entry::TypeBy => choose(usize::from(self.usb) | usize::from(self.bluetooth) << 1, 4)
                .map(|at| (self.usb, self.bluetooth) = (at & 1 != 0, at & 2 != 0))
                .is_some(),
            Entry::Layout => {
                choose(self.layout as usize, Layout::ALL.len()).map(|at| self.layout = Layout::ALL[at]).is_some()
            }
            Entry::Delay => along
                .map(|by| {
                    let delay = i32::from(self.delay) + by * i32::from(DELAY_STEP);
                    self.delay = delay.clamp(0, LONGEST_DELAY.into()) as u16;
                })
                .is_some(),
            Entry::Profile => along.map(|by| self.profile = self.profile.wrapping_add_signed(by as i8)).is_some(),
            Entry::Face | Entry::SetPin | Entry::RemovePin => false,
        }
    }

    fn show(&self, option: Entry, language: Language, words: &Words, show: &mut dyn FnMut(Row<'_>)) {
        let change = Action::press(words.change);
        let mut choice = |name, value: &str| show(Row::new(name, change).detail(Detail::Choice(value.into())));
        match option {
            Entry::Zone => {
                let minutes = self.zone.minutes();
                let sign = if minutes < 0 { '−' } else { '+' };
                let (hours, rest) = (minutes.abs() / 60, minutes.abs() % 60);
                let zone = match rest {
                    0 => Line::from_format(format_args!("{sign}{hours} h")),
                    _ => Line::from_format(format_args!("{sign}{hours}:{rest:02} h")),
                };
                choice(words.zone, zone.as_str());
            }
            Entry::ZoneMinutes => {
                let minutes = Line::from_format(format_args!("{} min", self.zone.minutes().abs() % 60));
                choice(words.zone_minutes, minutes.as_str());
            }
            Entry::Face => {
                let face = Line::from_format(format_args!("{}/{}", self.face % faces::COUNT + 1, faces::COUNT));
                show(Row::new(words.face, Action::press(words.show)).detail(Detail::Choice(face.as_str().into())));
            }
            Entry::Groups => choice(
                words.parts,
                match self.groups {
                    Groups::One => words.one,
                    Groups::Two => words.two,
                    Groups::Three => words.three,
                },
            ),
            Entry::Sound => show(Row::new(words.sound, change).detail(Detail::Switch(self.sound))),
            Entry::Vibration => show(Row::new(words.vibration, change).detail(Detail::Switch(self.vibration))),
            Entry::TypeBy => choice(
                words.type_by,
                match (self.usb, self.bluetooth) {
                    (false, false) => words.nothing,
                    (true, false) => words.cable,
                    (false, true) => "Bluetooth",
                    (true, true) => words.both,
                },
            ),
            Entry::Layout => choice(words.keyboard, words.layouts[self.layout as usize]),
            Entry::Delay => {
                let mark = if language == Language::Portuguese { ',' } else { '.' };
                let (whole, tenth) = (self.delay / 1000, self.delay % 1000 / 100);
                choice(words.wait, Line::from_format(format_args!("{whole}{mark}{tenth} s")).as_str());
            }
            Entry::Profile => choice(words.profile, Line::from_format(format_args!("{}", self.profile)).as_str()),
            Entry::SetPin => {
                show(Row::of(Action::press(if self.has_pin { words.change_pin } else { words.set_pin })));
            }
            Entry::RemovePin => show(Row::of(Action::press(words.remove_pin))),
        }
    }
}

impl<D: Device> Totp<D> {
    pub(crate) fn touch_settings(&mut self, selected: usize, touch: Touch, is_ok: bool) -> Change {
        let options = options(&self.settings);
        match row_at(&options, selected) {
            Some(option) if self.settings.change(option, touch, is_ok) => Change::Moved,
            Some(Entry::Face) if is_ok => self.go(Screen::Face),
            Some(Entry::SetPin) if is_ok => self.ask_new_pin(),
            Some(Entry::RemovePin) if is_ok => self.go(Screen::Sure(Doubt::RemovePin, 0)),
            _ => {
                self.screen = Screen::Settings(step(selected, count_rows(&options), touch));
                Change::Moved
            }
        }
    }

    pub(crate) fn save_settings(&mut self, with: &mut With<'_>) -> Change {
        match &self.book {
            Some(book) if book.settings != self.settings => {
                let job = Job::set(book, self.settings.clone());
                self.run(job, After::Show(self.index), Way::Settings)
            }
            _ => self.go_home(with),
        }
    }

    pub(crate) fn show_settings(&self, selected: usize, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let words = WORDS.of(language);
        let options = options(&self.settings);
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if let Some(option) = row_at(&options, at) {
                self.settings.show(option, language, words, show);
            }
        };
        let list = List { count: count_rows(&options), selected, row: &row, empty: None };
        show(&View::new(words.settings, Content::List(list)));
    }
}
