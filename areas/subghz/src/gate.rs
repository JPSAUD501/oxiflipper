// SPDX-License-Identifier: GPL-3.0-only

//! What is saved, and the keys that send it.

use oxiflipper_design::{Action, Axis, Content, Icon, Key, Line, Message, Name, Pad, Picture, Progress, Side, View};
use oxiflipper_ports::codes::{self as subghz, Protocol};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Both, Change, Choice as _, Shown, Sight, Step, words::common};

use crate::{About, CounterStep, Kind, Module, Options, Problem, Screen, Sent, Subghz, Why, words};

const WHILE_HELD: Both = Both("It sends while you hold it", "Envia enquanto segura");
const LET_GO: Both = Both("Let go of OK to stop", "Solte OK para parar");
const HOLD_TO_REPEAT: Both = Both("Hold to repeat", "Segure e repete");
const ONCE: Both = Both("It sends it all once", "Envia tudo uma vez");
const FROM_OUTSIDE: Both = Both("From the outside radio", "Pelo rádio externo");
const MOVES: Both = Both("The counter moves", "O contador anda");
/// The others, of a remote that has more than one.
const BUTTONS: Both = Both("Buttons", "Botões");
/// A whole word has no room beside an arrow of a display that lies down.
const BUTTON: Both = Both("Btn", "Botão");

/// The arrows, and the key of the remote that each one is.
const ARROWS: [(Key, subghz::Key); 4] = [
    (Key::Up, subghz::Key::Up),
    (Key::Down, subghz::Key::Down),
    (Key::Left, subghz::Key::Left),
    (Key::Right, subghz::Key::Right),
];

/// The key of the device that stands for this one of the remote.
pub(crate) fn key_of(key: subghz::Key) -> Key {
    ARROWS.iter().find(|(_, other)| *other == key).map_or(Key::Ok, |(key, _)| *key)
}

impl Subghz {
    pub(crate) fn press_gate(&mut self) -> Step {
        self.way.top_mut().sent = Sent::Now(subghz::Key::Ok);
        Change::Moved.into()
    }

    /// The button of the remote that this key sends.
    fn button(&self, key: subghz::Key) -> Option<u8> {
        match &self.facts()?.kind {
            Kind::Code { code, means, .. } if code.protocol().can_be_sent() => means.button(key),
            _ => None,
        }
    }

    /// Whether an arrow has a button of its own.
    pub(crate) fn has_buttons(&self) -> bool {
        ARROWS.iter().any(|(_, key)| self.button(*key).is_some())
    }

    pub(crate) fn hold_button(&mut self, key: Key) -> Step {
        let key = ARROWS.iter().find(|(other, _)| *other == key).map(|(_, key)| *key);
        let Some(key) = key.filter(|key| self.button(*key).is_some()) else { return Change::Stay.into() };
        self.way.top_mut().sent = Sent::Now(key);
        Change::Moved.into()
    }

    /// An arrow in front of a gate. None while it sends.
    pub(crate) fn turn_gate(&mut self, key: Key) -> Option<Step> {
        self.facts().filter(|_| !self.way.top().sent.is_going())?;
        let screen = match key {
            Key::Down => Screen::Details(About::File),
            Key::Right if self.has_buttons() => Screen::Buttons,
            _ => return None,
        };
        Some(self.go(screen))
    }

    pub(crate) fn was_sent(&mut self, failure: Option<ProblemCode>) -> Step {
        let Some(code) = failure else {
            if self.way.top().sent.is_going() {
                self.way.top_mut().sent = Sent::Done;
                self.is_old = true;
            }
            return Change::Moved.into();
        };
        self.way.top_mut().sent = Sent::Nothing;
        if let Some(Why::Barred(_)) = self.why {
            return self.go(Screen::Refused);
        }
        if let Some(step) = self.card_trouble(code) {
            return step;
        }
        self.fail(Problem::sending(self.why.as_ref(), code))
    }

    pub(crate) fn show_gate(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title();
        let name = Name(title.as_str());
        let sent = self.way.top().sent;
        match self.screen() {
            _ if self.facts().is_none() && sent == Sent::Nothing => {
                to.view("opening", &View::new(name, Content::Loading(sight.say(common::OPENING))));
            }
            Screen::Buttons => self.show_buttons(name, sent, to, sight),
            _ => self.show_invite(name, sent, to, sight),
        }
    }

    pub(crate) fn show_invite(&self, name: Name<'_>, sent: Sent, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let is_recording = self.is_sending_recording()
            || self.facts().is_some_and(|opened| matches!(opened.kind, Kind::Recording { .. }));
        let icon = if is_recording { Icon::Sound } else { Icon::Gate };
        let is_sending = sent.is_going();
        let moves = self.how_it_moves(sight.options.counter_step, sight);
        let (picture, heading, body) = match sent {
            _ if is_sending && is_recording => (Picture::Emitting(icon), words::SENDING, sight.say(HOLD_TO_REPEAT)),
            Sent::Now(_) | Sent::ToItsEnd => (Picture::Emitting(icon), words::SENDING, sight.say(LET_GO)),
            Sent::Done => (Picture::Icon(Icon::Check), words::SENT, ""),
            Sent::Nothing => {
                let body = match &moves {
                    Some(moves) => moves.as_str(),
                    None if self.radio.module == Module::Outside => sight.say(FROM_OUTSIDE),
                    None if is_recording => sight.say(ONCE),
                    None => sight.say(WHILE_HELD),
                };
                (Picture::Icon(icon), words::PRESS_OK, body)
            }
        };
        let progress = (is_sending && is_recording).then_some(Progress::Known(self.samples.percent));
        let message = Message { picture, heading: sight.say(heading), body, progress };
        let action = Action::at_once(sight.say(common::SEND)).sends();
        let rests = !is_sending && self.facts().is_some();
        let view = View {
            action: Some(action),
            more: rests.then(|| sight.say(words::MORE)),
            right: (rests && self.has_buttons()).then(|| Action::press(sight.say(BUTTONS))),
            back: (is_sending && is_recording).then(|| sight.say(common::STOP)),
            ..View::new(name, Content::Invite(message))
        };
        to.view(if is_recording { "recording" } else { "gate" }, &view);
    }

    /// Said before it sends, because a receiver may lose a remote whose counter goes too far.
    fn how_it_moves(&self, step: CounterStep, sight: &Sight<'_, Options>) -> Option<Line> {
        self.counter().filter(|_| step != CounterStep::One)?;
        let (moves, step) = (sight.say(MOVES), sight.say(step.words()));
        Some(Line::from_format(format_args!("{moves} {step}")))
    }

    fn show_buttons(&self, name: Name<'_>, sent: Sent, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let words = |key| Some(self.button_words(self.button(key)?, sight));
        let [up, down, left, right] = ARROWS.map(|(_, key)| words(key));
        fn side(words: &Option<Line>) -> Option<Side<'_>> {
            words.as_ref().map(|words| Side::held(words.as_str()))
        }
        let center = words(subghz::Key::Ok).unwrap_or_else(|| Line::of(sight.say(common::SEND)));
        let pad = Pad {
            vertical: Axis::Pair(side(&up), side(&down)),
            horizontal: Axis::Pair(side(&left), side(&right)),
            center: Action::at_once(center.as_str()).sends(),
            pressed: if let Sent::Now(key) = sent { Some(key_of(key)) } else { None },
        };
        to.view("buttons", &View::new(name, Content::Pad(pad)));
    }

    /// What it does, where the maker is known to say so (Read, in upstream's screens of the same remotes), and its number
    /// where not.
    fn button_words(&self, button: u8, sight: &Sight<'_, Options>) -> Line {
        const UP: Both = Both("Up", "Subir");
        const DOWN: Both = Both("Down", "Descer");
        const ARM: Both = Both("Arm", "Armar");
        const DISARM: Both = Both("Disarm", "Desarmar");
        const RING: Both = Both("Ring", "Tocar");
        const ALARM: Both = Both("Alarm", "Alarme");
        let code = match self.facts().map(|opened| &opened.kind) {
            Some(Kind::Code { code, .. }) => Some(code),
            _ => None,
        };
        let maker = code.and_then(|code| code.maker().name);
        let maker = maker.as_ref().map_or("", |name| name.as_str());
        let known = code.and_then(|code| match (code.protocol(), button) {
            (Protocol::SomfyTelis, 0x1) | (Protocol::Princeton, 0xF3) => Some(common::STOP),
            (Protocol::SomfyTelis, 0x2) | (Protocol::Princeton, 0x30) => Some(UP),
            (Protocol::SomfyTelis, 0x4) | (Protocol::Princeton, 0xFC) => Some(DOWN),
            (Protocol::SomfyTelis, 0x8) | (Protocol::FaacSlh, 0x10) => Some(words::TEACH),
            (Protocol::KeeLoq, 0xF) if matches!(maker, "Aprimatic" | "BFT" | "Dea_Mio") => Some(words::TEACH),
            (Protocol::GangQi, 0xD) | (Protocol::Hollarm, 0x2) => Some(ARM),
            (Protocol::GangQi, 0xE) | (Protocol::Hollarm, 0x1) => Some(DISARM),
            (Protocol::GangQi, 0x7) | (Protocol::Hollarm, 0x8) => Some(RING),
            (Protocol::GangQi, 0xB) | (Protocol::Hollarm, 0x4) => Some(ALARM),
            (Protocol::Hay21, 0x5A) => Some(Both("On/Off", "Ligar")),
            (Protocol::Hay21, 0xC3) => Some(Both("Mode", "Modo")),
            (Protocol::Hay21, 0x88) => Some(Both("Hold", "Manter")),
            _ => None,
        });
        match known {
            Some(words) => Line::of(sight.say(words)),
            None => Line::from_format(format_args!("{} {button:X}", sight.say(BUTTON))),
        }
    }
}
