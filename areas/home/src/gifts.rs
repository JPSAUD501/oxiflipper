// SPDX-License-Identifier: GPL-3.0-only

//! What the dolphin comes by for of itself, so seldom that it stays a gift: the first thing of each kind that was ever saved,
//! and its birthday, which is the day of the first start.

use oxiflipper_design::Icon;
use oxiflipper_ui::{Arrival, AtHome, Both, Group, Settings, options::Number, settings};

use crate::guests::{BIRTHDAY, FIRST};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum First {
    Card,
    Remote,
    Gate,
}

impl First {
    pub const ALL: [Self; 3] = [Self::Card, Self::Remote, Self::Gate];

    const fn of(group: Group) -> Option<Self> {
        match group {
            Group::Nfc | Group::Rfid | Group::ContactKey => Some(Self::Card),
            Group::Infrared => Some(Self::Remote),
            Group::Radio => Some(Self::Gate),
            Group::Script | Group::Other => None,
        }
    }

    const fn place(self, home: &mut settings::Home) -> &mut bool {
        match self {
            Self::Card => &mut home.had_card,
            Self::Remote => &mut home.had_remote,
            Self::Gate => &mut home.had_gate,
        }
    }

    pub const fn says(self) -> (Icon, Both, Both) {
        const REMOTES: Both = Both("It is under Remotes", "Está em Controles");
        match self {
            Self::Card => (
                Icon::Card,
                Both("Your first card", "Seu primeiro cartão"),
                Both("It is under Cards", "Está em Cartões"),
            ),
            Self::Remote => (Icon::Remote, Both("Your first remote", "Seu primeiro controle"), REMOTES),
            Self::Gate => (Icon::Gate, Both("Your first gate", "Seu primeiro portão"), REMOTES),
        }
    }
}

const DAY: u64 = 86_400;
/// So many days are 400 years, whichever they are.
const ERA: u32 = 146_097;

/// Whoever has the clock asks this now and then, with the seconds since 1970 or 0, and lets what it gives come. It gives
/// each one once, and nothing before the first start is over.
pub fn gift(settings: &mut Settings, home: &mut AtHome, clock: u64) -> Option<Arrival> {
    if settings.home.start != Number::near(i32::MAX) {
        return None;
    }
    if let Some(first) = home.saved.take().and_then(First::of)
        && !core::mem::replace(first.place(&mut settings.home), true)
    {
        return Some(Arrival::new(&FIRST).with(first as u32));
    }
    let today = u32::try_from(clock / DAY).ok().filter(|today| *today > 0)?;
    let born = settings.home.born.get().unsigned_abs();
    if born == 0 {
        settings.home.born = Number::near(today as i32);
        return None;
    }
    let ((year, day), (first, birthday)) = (date(today), date(born));
    let years = i32::try_from(year.checked_sub(first)?).ok()?;
    if day != birthday || years <= settings.home.birthdays.get() {
        return None;
    }
    settings.home.birthdays = Number::near(years);
    Some(Arrival::new(&BIRTHDAY).with(years as u32))
}

/// The year that begins on 1 March, and the day in it. So the 29 February is the last day of its year, and all others have
/// the same number every year.
const fn date(days: u32) -> (u32, u32) {
    // From 1 March of the year 0 on.
    let days = days + 719_468;
    let (era, day) = (days / ERA, days % ERA);
    let year = (day - day / 1_460 + day / 36_524 - day / (ERA - 1)) / 365;
    (era * 400 + year, day - (365 * year + year / 4 - year / 100))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn over() -> Settings {
        let mut settings = Settings::default();
        settings.home.start = Number::near(i32::MAX);
        settings
    }

    #[test]
    fn each_first_thing_comes_once() {
        let (mut settings, mut home) = (over(), AtHome::default());
        let mut save = |group| {
            home.saved = Some(group);
            gift(&mut settings, &mut home, 0).map(|arrival| arrival.number)
        };
        let came = [Group::Rfid, Group::Nfc, Group::Script, Group::Radio, Group::Infrared, Group::Radio].map(&mut save);
        assert_eq!(came, [Some(0), None, None, Some(2), Some(1), None]);
    }

    #[test]
    fn a_birthday_comes_once_a_year_on_its_day() {
        // 28 February 2027, and the days around it in the years after.
        const BORN: u64 = 20_877;
        let (mut settings, mut home) = (over(), AtHome::default());
        let mut at = |day: u64| gift(&mut settings, &mut home, day * DAY + 5).map(|arrival| arrival.number);
        assert_eq!([0, BORN, BORN + 1, BORN + 364].map(&mut at), [None; 4]);
        // 2028 has a 29 February, which comes after that day.
        let years = [BORN + 365, BORN + 365, BORN + 366, BORN + 731, BORN + 732, BORN + 1_461];
        assert_eq!(years.map(&mut at), [Some(1), None, None, Some(2), None, Some(4)]);
    }
}
