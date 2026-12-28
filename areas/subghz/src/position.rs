// SPDX-License-Identifier: GPL-3.0-only

//! Where a signal was heard, and how to get there from here.

use core::array::from_fn;

use oxiflipper_design::{Action, Content, Details, Fact, Icon, Key, Line, Message, Name, Picture, Signal, Text, View};
use oxiflipper_gps::{Direction, Time};
use oxiflipper_ui::{Both, Change, Language, Shown, Sight, Step, words::common};

use crate::{About, Gps, GpsPins, Options, Screen, Sky, Subghz, Where, facts::Value};

const IT_WAS_AT: Both = Both("It was at", "Foi em");
const YOU_ARE_AT: Both = Both("You are at", "Você está");
const SATELLITES: Both = Both("Satellites", "Satélites");
const TIME: Both = Both("Time (UTC)", "Hora (UTC)");
const NOT_KNOWN: Both = Both("Unknown", "Sem dados");

const FROM_HERE: Both = Both("from here", "daqui");
const GPS_IS_OFF: Both = Both("GPS is off", "GPS desligado");
const TO_SEE_HOW_FAR: Both = Both("Turn it on to see how far", "Ligue para ver a distância");
const TURN_ON: Both = Both("Turn on", "Ligar");
const NO_ANSWER: Both = Both("The GPS does not answer", "O GPS não responde");
const CHECK_13: Both = Both("Check pins 13 and\u{a0}14", "Confira os pinos 13 e\u{a0}14");
const CHECK_15: Both = Both("Check pins 15 and\u{a0}16", "Confira os pinos 15 e\u{a0}16");
const LOOKING: Both = Both("Looking for satellites", "Procurando satélites");
const GO_OUTDOORS: Both = Both("Go outdoors", "Vá para fora");
/// A signal that was heard while the GPS knew nothing.
const NOT_WITH_IT: Both = Both("No place saved", "Sem lugar salvo");
const NO_GPS_THEN: Both = Both("It was heard without GPS", "Foi ouvido sem GPS");

/// As it goes after "1.2 km".
const fn direction(direction: Direction) -> Both {
    match direction {
        Direction::North => Both("north", "a norte"),
        Direction::NorthEast => Both("northeast", "a nordeste"),
        Direction::East => Both("east", "a leste"),
        Direction::SouthEast => Both("southeast", "a sudeste"),
        Direction::South => Both("south", "a sul"),
        Direction::SouthWest => Both("southwest", "a sudoeste"),
        Direction::West => Both("west", "a oeste"),
        Direction::NorthWest => Both("northwest", "a noroeste"),
    }
}

/// "350" and "meters", and from a kilometer on "1.2" and "km".
fn distance(centimeters: u32, language: Language) -> (Text<12>, &'static str) {
    let meters = centimeters / 100;
    if meters < 1_000 {
        return (Text::from_format(format_args!("{meters}")), Both("meters", "metros").of(language));
    }
    let point = if language == Language::Portuguese { ',' } else { '.' };
    (Text::from_format(format_args!("{}{point}{}", meters / 1_000, meters % 1_000 / 100)), "km")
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

    pub(crate) fn show_position(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Position(about) => self.show_way_there(about, to, sight),
            Screen::Places(about) => self.show_places(about, to, sight),
            _ => {}
        }
    }

    /// How far it is and which way, or what to do to know it. What was written down is one key from there.
    fn show_way_there(&self, about: About, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title_of(about, sight);
        let (here, there) = (self.here(), self.facts().and_then(|opened| opened.place));
        let more = Some(sight.say(common::DETAILS));
        let mut show = |picture: Picture<'_>, heading: &str, body: &str, action: Option<Action<'_>>| {
            let message = Message { picture, heading, body, progress: None };
            let view = View::new(Name(title.as_str()), Content::Message(message));
            to.view("position", &View { more, action, ..view });
        };
        let Some(there) = there else {
            return show(Picture::Icon(Icon::Globe), sight.say(NOT_WITH_IT), sight.say(NO_GPS_THEN), None);
        };
        match (&self.sky, here) {
            (_, Some(here)) => {
                let way = here.way_to(there);
                let (number, unit) = distance(way.centimeters, sight.language());
                let toward = way.direction.map_or(FROM_HERE, direction);
                let heading = Line::from_format(format_args!("{unit} {}", sight.say(toward)));
                show(Picture::Number(number.as_str()), heading.as_str(), "", None);
            }
            _ if self.radio.gps == Gps::Off => {
                let turn_on = Action::press(sight.say(TURN_ON));
                show(Picture::Icon(Icon::Globe), sight.say(GPS_IS_OFF), sight.say(TO_SEE_HOW_FAR), Some(turn_on));
            }
            (Some(Sky::NoAnswer), _) => {
                let pins = match sight.options.gps_pins {
                    GpsPins::Thirteen => CHECK_13,
                    GpsPins::Fifteen => CHECK_15,
                };
                show(Picture::Icon(Icon::Warning), sight.say(NO_ANSWER), sight.say(pins), None);
            }
            _ => show(Picture::Receiving(Icon::Globe), sight.say(LOOKING), sight.say(GO_OUTDOORS), None),
        }
    }

    pub(crate) fn turn_position(&mut self, about: About, key: Key) -> Step {
        match key {
            Key::Down => self.go(Screen::Places(about)),
            _ => Change::Stay.into(),
        }
    }

    /// The GPS is turned on where its place is missing.
    pub(crate) fn press_position(&mut self, options: &mut Options) -> Step {
        if self.radio.gps != Gps::Off {
            return Change::Stay.into();
        }
        options.gps = Gps::Automatic;
        self.sky = None;
        Change::Moved.into()
    }

    /// All that is written down of both places.
    fn show_places(&self, about: About, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title_of(about, sight);
        let there = self.facts().and_then(|opened| opened.place);
        let mut all: [(&'static str, Value); 4] = from_fn(|_| ("", Value::default()));
        let mut count = 0;
        let mut tell = |words: Both, value: Value| {
            if let Some(place) = all.get_mut(count) {
                *place = (sight.say(words), value);
                count += 1;
            }
        };
        let not_known = || Value::of(sight.say(NOT_KNOWN));
        tell(IT_WAS_AT, there.map_or_else(not_known, coordinates));
        tell(YOU_ARE_AT, self.here().map_or_else(not_known, coordinates));
        if let Some(Sky::Speaks { satellites, time, .. }) = &self.sky {
            if let Some(satellites) = satellites {
                tell(SATELLITES, Value::from_format(format_args!("{satellites}")));
            }
            if let Some(Time { hour, minute, second }) = time {
                tell(TIME, Value::from_format(format_args!("{hour:02}:{minute:02}:{second:02}")));
            }
        }
        let shown: [Fact<'_>; 4] = from_fn(|at| Fact::new(all[at].0, all[at].1.as_str()));
        let details = Details { facts: &shown[..count], scroll: &self.scroll };
        to.view("position.places", &View::new(Name(title.as_str()), Content::Details(details)));
    }
}
