// SPDX-License-Identifier: GPL-3.0-only

//! Where a signal was heard, and how to get there from here.

use core::array::from_fn;

use oxiflipper_design::{Content, Details, Fact, Name, Signal, Text, View};
use oxiflipper_gps::{Direction, Time};
use oxiflipper_ui::{Both, Change, Language, Shown, Sight, Step};

use crate::{About, Gps, Options, Sky, Subghz, Where, facts::Value, words};

const DISTANCE: Both = Both("Distance", "Distância");
const DIRECTION: Both = Both("Direction", "Direção");
const IT_WAS_AT: Both = Both("It was at", "Foi em");
const YOU_ARE_AT: Both = Both("You are at", "Você está");
const SATELLITES: Both = Both("Satellites", "Satélites");
const TIME: Both = Both("Time (UTC)", "Hora (UTC)");
const TURN_IT_ON: Both = Both("Turn on the GPS in Sub-GHz", "Ligue o GPS em Sub-GHz");
const NOT_KNOWN: Both = Both("Unknown", "Sem dados");
const NO_ANSWER: Both = Both("The GPS does not answer", "O GPS não responde");

const fn direction(direction: Direction) -> Both {
    match direction {
        Direction::North => Both("North", "Norte"),
        // The whole words are wider than portrait is.
        Direction::NorthEast => Both("NE", "Nordeste"),
        Direction::East => Both("East", "Leste"),
        Direction::SouthEast => Both("SE", "Sudeste"),
        Direction::South => Both("South", "Sul"),
        Direction::SouthWest => Both("SW", "Sudoeste"),
        Direction::West => Both("West", "Oeste"),
        Direction::NorthWest => Both("NW", "Noroeste"),
    }
}

/// "350 m", and from a kilometer on "1.2 km".
fn distance(centimeters: u32, language: Language) -> Value {
    let meters = centimeters / 100;
    if meters < 1_000 {
        return Value::from_format(format_args!("{meters} m"));
    }
    let point = if language == Language::Portuguese { ',' } else { '.' };
    Value::from_format(format_args!("{}{point}{} km", meters / 1_000, meters % 1_000 / 100))
}

/// "-23.55052, -46.63331", to a meter.
pub(crate) fn coordinates(place: Where) -> Value {
    let [latitude, longitude] = [place.latitude, place.longitude].map(|millionths| {
        let sign = if millionths < 0 { "-" } else { "" };
        let number = millionths.unsigned_abs();
        Text::<16>::from_format(format_args!("{sign}{}.{:05}", number / 1_000_000, number % 1_000_000 / 10))
    });
    Value::from_format(format_args!("{}, {}", latitude.as_str(), longitude.as_str()))
}

impl Subghz {
    /// Where the device is now.
    pub(crate) fn here(&self) -> Option<Where> {
        self.sky.as_ref().and_then(Sky::place)
    }

    /// The GPS said something. A place that comes or goes is told once.
    pub(crate) fn look_up(&mut self, sky: Sky) -> Step {
        let had = self.here().is_some();
        let has = sky.place().is_some();
        let is_new = self.sky.as_ref() != Some(&sky);
        self.sky = Some(sky);
        match (had, has) {
            (false, true) => Change::Heard(Signal::Done).into(),
            (true, false) => Change::Heard(Signal::Failed).into(),
            _ if is_new => Change::Progress.into(),
            _ => Change::Stay.into(),
        }
    }

    /// "12 satellites", or how it goes until there are any. None while it is off.
    pub(crate) fn gps_now(&self, sight: &Sight<'_, Options>) -> Option<Value> {
        let say = |words: Both| Value::of(sight.say(words));
        if self.radio.gps == Gps::Off {
            return None;
        }
        Some(match &self.sky {
            None | Some(Sky::Looking) => say(Both("Looking", "Procurando")),
            Some(Sky::NoAnswer) => say(Both("No answer", "Não responde")),
            Some(Sky::Speaks { place: None, .. }) => say(Both("No signal", "Sem sinal")),
            Some(Sky::Speaks { satellites: None, .. }) => say(Both("Found", "Achou")),
            Some(Sky::Speaks { satellites: Some(count), .. }) => {
                let satellites = sight.say(Both("satellites", "satélites"));
                Value::from_format(format_args!("{count} {satellites}"))
            }
        })
    }

    pub(crate) fn show_position(&self, about: About, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title_of(about, sight);
        let unknown = || Value::of(sight.say(NOT_KNOWN));
        let (here, there) = (self.here(), self.facts().and_then(|opened| opened.place));
        let way = here.zip(there).map(|(here, there)| here.way_to(there));

        let mut all: [(&'static str, Value); 6] = from_fn(|_| ("", Value::default()));
        let mut count = 0;
        let mut tell = |words: Both, value: Value| {
            if let Some(place) = all.get_mut(count) {
                *place = (sight.say(words), value);
                count += 1;
            }
        };
        tell(DISTANCE, way.map_or_else(unknown, |way| distance(way.centimeters, sight.language())));
        let toward = way.and_then(|way| way.direction).map(|to| Value::of(sight.say(direction(to))));
        tell(DIRECTION, toward.unwrap_or_else(unknown));
        tell(IT_WAS_AT, there.map_or_else(unknown, coordinates));
        tell(
            YOU_ARE_AT,
            match (&self.sky, here) {
                (_, Some(here)) => coordinates(here),
                _ if self.radio.gps == Gps::Off => Value::of(sight.say(TURN_IT_ON)),
                (Some(Sky::NoAnswer), _) => Value::of(sight.say(NO_ANSWER)),
                _ => Value::of(sight.say(words::NO_PLACE)),
            },
        );
        if let Some(Sky::Speaks { satellites, time, .. }) = &self.sky {
            if let Some(satellites) = satellites {
                tell(SATELLITES, Value::from_format(format_args!("{satellites}")));
            }
            if let Some(Time { hour, minute, second }) = time {
                tell(TIME, Value::from_format(format_args!("{hour:02}:{minute:02}:{second:02}")));
            }
        }
        let shown: [Fact<'_>; 6] = from_fn(|at| Fact::new(all[at].0, all[at].1.as_str()));
        let details = Details { facts: &shown[..count], scroll: &self.scroll };
        to.view("position", &View::new(Name(title.as_str()), Content::Details(details)));
    }
}
