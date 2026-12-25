// SPDX-License-Identifier: GPL-3.0-only

//! What is saved, and the keys that send it.

use oxiflipper_design::{Action, Axis, Content, Icon, Key, Line, Message, Name, Pad, Picture, Progress, Side, View};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_subghz as subghz;
use oxiflipper_ui::{Both, Change, Choice as _, Shown, Sight, Step, words::common};

use crate::{About, CounterStep, Kind, Module, Options, Problem, Screen, Sent, Subghz, Why, words};

const WHILE_HELD: Both = Both("It sends while you hold it", "Envia enquanto segura");
const LET_GO: Both = Both("Let go of OK to stop", "Solte OK para parar");
const ONCE: Both = Both("It sends it all once", "Envia tudo uma vez");
const FROM_OUTSIDE: Both = Both("From the outside radio", "Pelo rádio externo");
const MOVES: Both = Both("The counter moves", "O contador anda");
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
            Kind::Code { code, secret, .. } if code.protocol().can_be_sent() => code.button(key, secret),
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

    pub(crate) fn open_details(&mut self) -> Option<Step> {
        self.facts()?;
        let screen = if self.has_buttons() { Screen::Edit(About::File) } else { Screen::Details(About::File) };
        Some(self.go(screen))
    }

    pub(crate) fn was_sent(&mut self, failure: Option<ProblemCode>) -> Step {
        let is_asked = matches!(self.screen(), Screen::Asked { .. });
        if failure.is_none() {
            if is_asked {
                self.way.replace(Screen::Done);
                return Change::Opened.into();
            }
            if let Sent::Now(_) = self.way.top().sent {
                self.way.top_mut().sent = Sent::Done;
                self.is_old = true;
            }
            return Change::Moved.into();
        }
        let code = failure.unwrap_or(ProblemCode::Failed);
        if !is_asked {
            self.way.top_mut().sent = Sent::Nothing;
        }
        if let Some(Why::Barred(_)) = self.why {
            if is_asked {
                self.way.replace(Screen::Refused);
                return Change::Opened.into();
            }
            return self.go(Screen::Refused);
        }
        let problem = Problem::sending(self.why.as_ref(), code);
        if is_asked { self.fail_instead(problem) } else { self.fail(problem) }
    }

    pub(crate) fn show_gate(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let title = self.title();
        let name = Name(title.as_str());
        let sent = self.way.top().sent;
        match self.screen() {
            Screen::Asked { .. } => {
                let message = Message {
                    picture: Picture::Emitting(Icon::Radio),
                    heading: sight.say(words::SENDING),
                    body: "",
                    progress: None,
                };
                let back = Some(sight.say(common::STOP));
                to.view("sending", &View { back, ..View::new(name, Content::Message(message)) });
            }
            Screen::Done => {
                let message = Message {
                    picture: Picture::Icon(Icon::Check),
                    heading: sight.say(words::SENT),
                    body: "",
                    progress: None,
                };
                to.view("sent", &View::new(name, Content::Message(message)));
            }
            _ if self.facts().is_none() && sent == Sent::Nothing => {
                to.view("opening", &View::new(name, Content::Loading(sight.say(words::OPENING))));
            }
            Screen::Buttons => self.show_buttons(name, sent, to, sight),
            _ => self.show_invite(name, sent, to, sight),
        }
    }

    fn show_invite(&self, name: Name<'_>, sent: Sent, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let is_recording = self.facts().is_some_and(|opened| matches!(opened.kind, Kind::Recording { .. }));
        let icon = if is_recording { Icon::Sound } else { Icon::Gate };
        let is_sending = matches!(sent, Sent::Now(_));
        let moves = self.how_it_moves(sight.options.counter_step, sight);
        let (picture, heading, body) = match sent {
            Sent::Now(_) if is_recording => (Picture::Emitting(icon), words::SENDING, ""),
            Sent::Now(_) => (Picture::Emitting(icon), words::SENDING, sight.say(LET_GO)),
            Sent::Done => (Picture::Icon(Icon::Check), words::SENT, ""),
            Sent::Nothing => {
                let body = match &moves {
                    Some(moves) => moves.as_str(),
                    None if sight.options.module == Module::Outside => sight.say(FROM_OUTSIDE),
                    None if is_recording => sight.say(ONCE),
                    None => sight.say(WHILE_HELD),
                };
                (Picture::Icon(icon), words::PRESS_OK, body)
            }
        };
        let progress = (is_sending && is_recording).then_some(Progress::Known(self.samples.percent));
        let message = Message { picture, heading: sight.say(heading), body, progress };
        let send = sight.say(common::SEND);
        let action = if is_recording { Action::press(send) } else { Action::at_once(send) }.sends();
        let more = if self.has_buttons() { words::MORE } else { words::DETAILS };
        let view = View {
            action: Some(action),
            more: (!is_sending && self.facts().is_some()).then(|| sight.say(more)),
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
        const TEACH: Both = Both("Teach", "Cadastrar");
        let protocol = match self.facts().map(|opened| &opened.kind) {
            Some(Kind::Code { code, .. }) => Some(code.protocol()),
            _ => None,
        };
        let known = match (protocol, button) {
            (Some(subghz::Protocol::SomfyTelis), 1) => Some(common::STOP),
            (Some(subghz::Protocol::SomfyTelis), 2) => Some(UP),
            (Some(subghz::Protocol::SomfyTelis), 4) => Some(DOWN),
            (Some(subghz::Protocol::SomfyTelis), 8) => Some(TEACH),
            _ => None,
        };
        match known {
            Some(words) => Line::of(sight.say(words)),
            None => Line::from_format(format_args!("{} {button:X}", sight.say(BUTTON))),
        }
    }
}
