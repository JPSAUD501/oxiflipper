// SPDX-License-Identifier: GPL-3.0-only

//! Sends again what it hears, for a remote that is too far from its gate. It is the one thing here that sends without a
//! key for each signal, so it only begins with one, and is over with its screen.

use oxiflipper_design::{Action, Content, Detail, Icon, Key, Line, List, Message, Name, Picture, Row, View};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, Change, Choice as _, Shown, Sight, Step, words::common};

use crate::{For, Of, Options, Problem, STAY, Screen, Subghz, Why, listen::long, pages::next, words};

const ALL_IT_HEARS: Both = Both("Repeat all it hears", "Repetir o que ouvir");
const BY_ITSELF: Both = Both("It sends by itself", "Ele envia sozinho");
const START: Both = Both("Start", "Começar");
const IS_ON: Both = Both("Repeater is on", "Repetidor ligado");
const SENT_SO_FAR: Both = Both("sent so far", "enviados");
const REPEATED: Both = Both("Repeated", "Repetidos");
const NOTHING_HEARD: Both = Both("Nothing was heard", "Não ouviu nada");
const SEVERAL: Both = Both("Several", "Várias");

/// How many rows its options have.
pub(crate) const OPTIONS: usize = 4;

impl Subghz {
    pub(crate) fn press_repeater(&mut self, options: &mut Options) -> Step {
        match self.screen() {
            Screen::Repeater { is_on: false } => {
                self.way.top_mut().screen = Screen::Repeater { is_on: true };
                Change::Moved.into()
            }
            Screen::Repeater { .. } => STAY,
            _ if self.row() == 1 => self.go(Screen::Frequency(For::Listening)),
            _ => self.change_repeater(Key::Right, options).unwrap_or(STAY),
        }
    }

    pub(crate) fn change_repeater(&mut self, key: Key, options: &mut Options) -> Option<Step> {
        let is_next = key == Key::Right;
        match self.row() {
            0 => options.repeat_each = next(options.repeat_each, is_next),
            1 => return None,
            2 => options.modulation = self.next_modulation(options.modulation, is_next),
            _ => options.hop = next(options.hop, is_next),
        }
        Some(Change::Moved.into())
    }

    pub(crate) fn end_repeater(&mut self) -> Step {
        self.way.replace(Screen::Repeated);
        Change::Opened.into()
    }

    /// It is over without the person.
    pub(crate) fn repeated(&mut self, failure: Option<ProblemCode>) -> Step {
        if self.screen() != (Screen::Repeater { is_on: true }) {
            return STAY;
        }
        if failure.is_none() {
            return self.end_repeater();
        }
        let has_heard = self.rows.count(Of::Repeated) > 0;
        self.way.replace(if has_heard { Screen::Repeated } else { Screen::Repeater { is_on: false } });
        if let Some(Why::Barred(_)) = self.why {
            return self.go(Screen::Refused);
        }
        self.fail(Problem::radio(self.why.as_ref()))
    }

    /// "433.920 MHz, AM650".
    fn where_it_sends(&self, sight: &Sight<'_, Options>) -> Line {
        let setting = self.radio.listening.setting;
        let modulation = setting.modulation.as_str();
        match self.radio.listening.hop {
            Some(_) => Line::from_format(format_args!("{}, {modulation}", sight.say(SEVERAL))),
            None => Line::from_format(format_args!("{} MHz, {modulation}", long(setting.frequency).as_str())),
        }
    }

    pub(crate) fn show_repeater(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match self.screen() {
            Screen::Repeater { is_on: true } => self.show_repeating(to, sight),
            Screen::Repeater { .. } => {
                let title = self.where_it_sends(sight);
                let message = Message {
                    picture: Picture::Icon(Icon::Turn),
                    heading: sight.say(ALL_IT_HEARS),
                    body: sight.say(BY_ITSELF),
                    progress: None,
                };
                let action = Some(Action::press(sight.say(START)).sends());
                let more = Some(sight.say(words::OPTIONS));
                let view = View::new(Name(title.as_str()), Content::Invite(message));
                to.view("repeater", &View { action, more, ..view });
            }
            _ => {
                let options = sight.options;
                let frequency = long(options.frequency.get());
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let change = Action::press(sight.say(common::CHANGE));
                    let choice = |name: Both, value: Both| {
                        Row::new(sight.say(name), change).detail(Detail::Choice(sight.say(value).into()))
                    };
                    show(match at {
                        0 => choice(words::EACH_FOR, options.repeat_each.words()),
                        1 => {
                            let is_hopping = options.hop.strength().is_some();
                            let value = if is_hopping { sight.say(SEVERAL) } else { frequency.as_str() };
                            Row::new(sight.say(words::FREQUENCY), change).detail(Detail::Text(value.into()))
                        }
                        2 => Row::new(sight.say(words::MODULATION), change)
                            .detail(Detail::Choice(options.modulation.as_str().into())),
                        _ => choice(words::HOP, options.hop.words()),
                    });
                };
                let list = List { count: OPTIONS, selected: self.row(), row: &row, empty: None };
                to.view("repeater.options", &View::new(sight.say(words::OPTIONS), Content::Menu(list)));
            }
        }
    }

    /// It is on, for a person or for a program.
    pub(crate) fn show_repeating(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.where_it_sends(sight);
        let sent = Line::from_format(format_args!("{} {}", self.sent, sight.say(SENT_SO_FAR)));
        let (picture, heading) = if self.repeats_now {
            (Picture::Emitting(Icon::Turn), words::SENDING)
        } else {
            (Picture::Receiving(Icon::Turn), IS_ON)
        };
        let message = Message { picture, heading: sight.say(heading), body: sent.as_str(), progress: None };
        let back = Some(sight.say(common::STOP));
        to.view("repeating", &View { back, ..View::new(Name(title.as_str()), Content::Message(message)) });
    }

    pub(crate) fn show_repeated(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let Some(row) = self.rows.get(Of::Repeated, at) else { return };
            let times = Line::from_format(format_args!("{}x", row.times));
            let name = self.rows.name(row, sight.language());
            let open = Action::press(sight.say(common::OPEN));
            show(Row::new(Name(name.as_str()), open).detail(Detail::Text(times.as_str().into())));
        };
        let empty =
            Message { picture: Picture::Icon(Icon::Turn), heading: sight.say(NOTHING_HEARD), body: "", progress: None };
        let list = List { count: self.rows.count(Of::Repeated), selected: self.row(), row: &row, empty: Some(empty) };
        to.view("repeated", &View::new(sight.say(REPEATED), Content::List(list)));
    }
}
