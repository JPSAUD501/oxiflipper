// SPDX-License-Identifier: GPL-3.0-only

//! Remotes of TVs and of everything else that listens to infrared light: a saved one is a pad under the keys of the
//! device, and a new one is learned key by key, without a question in between.
//!
//! It is begun and not finished, so the device does not show it yet. What is learned cannot be saved, a signal that no
//! protocol knows is not kept, and the libraries, the air conditioners and the ways to change a remote are missing.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{
    Action, Axis, Content, Detail, Icon, Key, Line, List, Message, Name, Pad, Picture, Row, Side, Signal, Text, Touch,
    View, leap, step, within,
};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request, SignalSendResult};
use oxiflipper_ui::{
    Area, Around, Both, Card, Change, Choice, End, Ending, Entry, Language, Nature, Says, Shown, Sight, Step, To, Told,
    options, words::common,
};

mod button;
mod keys;
mod work;

pub use button::{Button, Kind};
use keys::{Keys, Learned, Saved};
pub use work::{Found, How, Opening, What, Work};

const REMOTES: Both = Both("Remotes", "Controles");
const LEARN: Both = Both("Learn a remote", "Aprender controle");
const WHAT_FOR: Both = Both("What is it for?", "É de quê?");
const POINT: Both = Both("Point and press", "Aponte e aperte");
const ALL_READ: Both = Both("All read. More?", "Leu tudo. Mais?");
const ONE_MORE: Both = Both("One more", "Mais uma");
const LEARNED: Both = Both("Remote read", "Controle lido");
const TEST: Both = Both("Test", "Testar");
const GO_ON: Both = Both("Read more", "Ler mais");
const REMOTE: Both = Both("Remote", "Controle");
const OPENING: Both = Both("Opening", "Abrindo");
const VOLUME: Both = Both("Volume", "Volume");
const CHANNEL: Both = Both("CH", "Canal");
const MORE: Both = Both("More", "Mais");
const ARROWS: Both = Both("Arrows", "Setas");
const ALL: Both = Both("All", "Tudo");
const NO_KEYS: Both = Both("No keys yet", "Sem teclas");
const NOT_ALL: Both = Both("Not all fit", "Não cabe tudo");
const SENDING: Both = Both("Sending", "Enviando");
const SENT: Both = Both("Sent", "Enviado");
const NOT_SENT: Both = Both("Not sent", "Não enviou");
const NOT_READ: Both = Both("Not read", "Não leu");
const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const NO_CARD: Both = Both("No SD card", "Sem cartão SD");
const GONE: Both = Both("It is not there any more", "Não está mais lá");
const DAMAGED: Both = Both("Damaged", "Com defeito");
const UNKNOWN: Both = Both("Unknown type", "Tipo desconhecido");

options! {
    pub struct Options {
        /// What the last remote that was learned is for.
        pub kind: Kind = Kind::Tv,
    }
}

pub struct Infrared {
    screen: Screen,
    keys: Keys,
    /// The person said here what the remote is for, and goes back there.
    has_kinds: bool,
}

enum Screen {
    Kinds {
        selected: usize,
    },
    Learn {
        selected: usize,
        sent: Sent,
    },
    Learned {
        selected: usize,
    },
    Opening,
    Pad {
        layer: Layer,
        pressed: Option<Pressed>,
    },
    Keys {
        selected: usize,
        sent: Sent,
    },
    /// A program asked for it by the name of the button.
    Sending {
        name: Text<{ work::NAME }>,
        times: u32,
        sent: u32,
    },
    Sent {
        sent: u32,
    },
    Problem {
        heading: Both,
        why: Both,
    },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Sent {
    Nothing,
    Now,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Layer {
    Volume,
    More,
    Arrows,
}

/// The key that was just used, and what of the remote it sends.
#[derive(Clone, Copy)]
struct Pressed {
    key: Key,
    at: usize,
    /// OK, which sends for as long as it is down.
    is_held: bool,
}

/// What a key of the pad does.
#[derive(Clone, Copy)]
enum Does {
    Sends {
        at: usize,
        repeats: bool,
    },
    Shows(Layer),
    /// The list of all keys.
    ShowsAll,
}

impl Infrared {
    const fn new(screen: Screen, keys: Keys) -> Self {
        Self { screen, keys, has_kinds: false }
    }

    fn kinds(kind: Kind) -> Self {
        let selected = Kind::ALL.iter().position(|other| *other == kind).unwrap_or(0);
        Self { screen: Screen::Kinds { selected }, has_kinds: true, ..Self::learn(kind) }
    }

    fn learn(kind: Kind) -> Self {
        let keys = Keys::Learned(Learned::new(kind));
        Self::new(Screen::Learn { selected: 0, sent: Sent::Nothing }, keys)
    }

    /// The remote itself: a pad when its keys have a place there, and if not all of them in a list.
    fn remote(&self) -> Screen {
        match self.has_pad() {
            true => Screen::Pad { layer: Layer::Volume, pressed: None },
            false => Screen::Keys { selected: 0, sent: Sent::Nothing },
        }
    }

    fn has_pad(&self) -> bool {
        [Button::VolumeUp, Button::VolumeDown].iter().all(|button| self.keys.find(*button).is_some())
    }

    fn does(&self, layer: Layer, key: Key) -> Option<Does> {
        let sends = |button, repeats| self.keys.find(button).map(|at| Does::Sends { at, repeats });
        match (layer, key) {
            (_, Key::Back) => None,
            (Layer::Volume, Key::Up) => sends(Button::VolumeUp, true),
            (Layer::Volume, Key::Down) => sends(Button::VolumeDown, true),
            (Layer::Volume, Key::Left) => sends(Button::ChannelDown, true),
            (Layer::Volume, Key::Right) => sends(Button::ChannelUp, true),
            (Layer::Volume, Key::Ok) => Some(Does::Shows(Layer::More)),
            (Layer::More, Key::Up) => sends(Button::Power, false),
            (Layer::More, Key::Down) => {
                let has_arrows = Button::ARROWS.iter().any(|button| self.keys.find(*button).is_some());
                has_arrows.then_some(Does::Shows(Layer::Arrows))
            }
            (Layer::More, Key::Left) => sends(Button::Mute, false),
            (Layer::More, Key::Right) => sends(Button::Input, false),
            (Layer::More, Key::Ok) => Some(Does::ShowsAll),
            (Layer::Arrows, Key::Up) => sends(Button::Up, true),
            (Layer::Arrows, Key::Down) => sends(Button::Down, true),
            (Layer::Arrows, Key::Left) => sends(Button::Left, true),
            (Layer::Arrows, Key::Right) => sends(Button::Right, true),
            (Layer::Arrows, Key::Ok) => sends(Button::Ok, true).or(Some(Does::ShowsAll)),
        }
    }

    fn touch_pad(&mut self, layer: Layer, touch: Touch, is_ok: bool) -> Step {
        let key = match touch {
            _ if is_ok => Key::Ok,
            Touch::Release(Key::Ok) => {
                self.screen = Screen::Pad { layer, pressed: None };
                return Change::Moved.into();
            }
            Touch::Press(key) | Touch::Repeat(key) if key != Key::Ok => key,
            _ => return Change::Stay.into(),
        };
        let is_held = key == Key::Ok;
        match self.does(layer, key) {
            None => Change::Stay.into(),
            Some(Does::Sends { repeats: false, .. }) if matches!(touch, Touch::Repeat(_)) => Change::Stay.into(),
            Some(Does::Sends { at, .. }) => {
                self.screen = Screen::Pad { layer, pressed: Some(Pressed { key, at, is_held }) };
                if is_held { Change::Moved } else { Change::Sent }.into()
            }
            Some(Does::Shows(layer)) => {
                self.screen = Screen::Pad { layer, pressed: None };
                Change::Keys.into()
            }
            Some(Does::ShowsAll) => {
                self.screen = Screen::Keys { selected: 0, sent: Sent::Nothing };
                Change::Opened.into()
            }
        }
    }

    /// From the remote to where the person came from.
    fn back(&mut self) -> Step {
        self.screen = match self.screen {
            Screen::Pad { layer: Layer::More | Layer::Arrows, .. } => {
                self.screen = Screen::Pad { layer: Layer::Volume, pressed: None };
                return Change::Keys.into();
            }
            Screen::Keys { .. } if self.has_pad() => Screen::Pad { layer: Layer::Volume, pressed: None },
            Screen::Pad { .. } | Screen::Keys { .. } if matches!(self.keys, Keys::Learned(_)) => {
                Screen::Learned { selected: 0 }
            }
            _ => return Step::Leave,
        };
        Change::Returned.into()
    }

    fn fail(&mut self, heading: Both, code: ProblemCode) -> Step {
        let why = match code {
            ProblemCode::NoCard => NO_CARD,
            ProblemCode::NotFound => GONE,
            ProblemCode::Invalid => DAMAGED,
            ProblemCode::Unsupported => UNKNOWN,
            _ => Both("", ""),
        };
        self.screen = Screen::Problem { heading, why };
        Change::Opened.into()
    }

    /// The name of the remote, or what we call one that has none yet.
    fn title(&self, language: Language) -> Line {
        match &self.keys {
            Keys::Saved(saved) => Line::of(saved.title()),
            Keys::Learned(_) => Line::of(REMOTE.of(language)),
        }
    }

    fn show_learn(&self, learned: &Learned, selected: usize, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let send = Action::at_once(sight.say(common::SEND)).sends();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let name;
            show(match learned.row(at) {
                (Some(button), Some(_)) => Row::new(Name(sight.say(button.words())), send).detail(Detail::Chosen(true)),
                (Some(button), None) => Row::fact(sight.say(button.words()), ""),
                (None, Some(message)) => {
                    name = learned.name(message);
                    Row::new(Name(name.as_str()), send).detail(Detail::Chosen(true))
                }
                (None, None) => Row::fact(sight.say(ONE_MORE), ""),
            });
        };
        let count = learned.rows();
        let title = sight.say(if learned.has_all() { ALL_READ } else { POINT });
        let list = List { count, selected, row: &row, empty: None };
        to.view("learn", &View { back: Some(sight.say(common::STOP)), ..View::new(title, Content::List(list)) });
    }

    fn show_pad(&self, layer: Layer, pressed: Option<Key>, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let words = |key| match self.does(layer, key)? {
            Does::Sends { at, repeats } => {
                // Under the thumb there is less room than in a list.
                let words = match (layer, key) {
                    (Layer::Arrows, Key::Left) => Both("Left", "Esq."),
                    (Layer::Arrows, Key::Right) => Both("Right", "Dir."),
                    _ => self.button_words(at)?,
                };
                Some(if repeats { Side::repeated(sight.say(words)) } else { Side::once(sight.say(words)) })
            }
            Does::Shows(_) => Some(Side::shows(sight.say(ARROWS))),
            Does::ShowsAll => None,
        };
        let axis = |one, other, both: Both| match (words(one), words(other)) {
            (Some(_), Some(_)) if layer == Layer::Volume => Axis::Adjust(sight.say(both)),
            (one, other) => Axis::Pair(one, other),
        };
        let center = match self.does(layer, Key::Ok) {
            Some(Does::Sends { .. }) => Action::at_once("OK").sends(),
            Some(Does::Shows(_)) => Action::press(sight.say(MORE)),
            _ => Action::press(sight.say(ALL)),
        };
        let vertical = axis(Key::Up, Key::Down, VOLUME);
        let horizontal = axis(Key::Left, Key::Right, CHANNEL);
        let title = self.title(sight.language());
        let pad = Pad { vertical, horizontal, center, pressed };
        to.view("remote", &View::new(Name(title.as_str()), Content::Pad(pad)));
    }

    /// Of a key that has a place on the pad, which is always one of ours.
    fn button_words(&self, at: usize) -> Option<Both> {
        Button::ALL.into_iter().find(|button| self.keys.find(*button) == Some(at)).map(Button::words)
    }

    fn show_keys(&self, selected: usize, sent: Sent, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let send = Action::at_once(sight.say(common::SEND)).sends();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            if at == self.keys.count() {
                return show(Row::fact(sight.say(NOT_ALL), ""));
            }
            let name = self.keys.say(at, sight.language());
            let is_sent = at == selected && sent != Sent::Nothing;
            show(Row::new(Name(name.as_str()), send).detail(Detail::Chosen(is_sent)));
        };
        let empty =
            Message { picture: Picture::Icon(Icon::Remote), heading: sight.say(NO_KEYS), body: "", progress: None };
        let list = List { count: self.rows(), selected, row: &row, empty: Some(empty) };
        let title = self.title(sight.language());
        to.view("remote.keys", &View::new(Name(title.as_str()), Content::Menu(list)));
    }

    /// Of the list of all keys. The last one only says that there is more.
    fn rows(&self) -> usize {
        self.keys.count() + usize::from(matches!(&self.keys, Keys::Saved(saved) if saved.is_cut()))
    }

    /// What was learned on this row.
    fn learned(&self, at: usize) -> Option<What> {
        match &self.keys {
            Keys::Learned(learned) => learned.row(at).1.map(What::Learned),
            Keys::Saved(_) => None,
        }
    }
}

impl Area for Infrared {
    const CARD: Card = Card {
        name: "infrared",
        title: REMOTES,
        icon: Icon::Remote,
        is_in_menu: true,
        entries: &[Entry { name: "learn", words: LEARN }],
        files: &[".ir"],
        operations: &[Operation::SignalSend],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;

    fn open(to: To<'_>, around: &mut Around<'_, Options>) -> Option<Self> {
        let kind = around.options.kind;
        match to {
            To::Start => Some(Self::kinds(kind)),
            To::Entry("learn") => Some(Self::learn(kind)),
            To::Entry(_) => None,
            To::File(path) => {
                let keys = Keys::Saved(Saved::new(Line::whole(path)?));
                Some(Self::new(Screen::Opening, keys))
            }
        }
    }

    fn nature(&self) -> Nature {
        let says = match self.screen {
            Screen::Learn { sent: Sent::Now, .. }
            | Screen::Keys { sent: Sent::Now, .. }
            | Screen::Pad { pressed: Some(Pressed { is_held: true, .. }), .. } => Says::SendingWhileHeld,
            Screen::Learn { .. } => Says::Signal(Signal::Working),
            Screen::Learned { .. } | Screen::Sent { .. } => Says::Signal(Signal::Done),
            Screen::Sending { .. } => Says::Signal(Signal::Sending),
            Screen::Problem { .. } => Says::Signal(Signal::Failed),
            Screen::Kinds { .. } | Screen::Opening | Screen::Pad { .. } | Screen::Keys { .. } => Says::Nothing,
        };
        let end = match self.screen {
            Screen::Pad { pressed: Some(Pressed { is_held: false, .. }), .. } => Some(End::Mark(200)),
            Screen::Keys { sent: Sent::Done, .. } => Some(End::Mark(600)),
            Screen::Sent { .. } => Some(End::Screen(1000)),
            _ => None,
        };
        Nature { says, end, is_awaited: matches!(self.screen, Screen::Sending { .. }) }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match (&self.screen, &self.keys) {
            (Screen::Kinds { selected }, _) => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let kind = Kind::ALL[at];
                    let icon = match kind {
                        Kind::Tv | Kind::Projector => Icon::Tv,
                        Kind::Sound => Icon::Sound,
                        Kind::Any => Icon::Remote,
                    };
                    show(Row::new(sight.say(kind.words()), Action::press(sight.say(common::OPEN))).icon(icon));
                };
                let list = List { count: Kind::ALL.len(), selected: *selected, row: &row, empty: None };
                to.view("", &View::new(sight.say(WHAT_FOR), Content::List(list)));
            }
            (Screen::Learn { selected, .. }, Keys::Learned(learned)) => self.show_learn(learned, *selected, to, sight),
            (Screen::Learned { selected }, _) => {
                let count = self.keys.count();
                let keys = sight.say(if count == 1 { Both("key", "tecla") } else { Both("keys", "teclas") });
                let thing = Line::from_format(format_args!("{count} {keys}"));
                let actions = [Action::press(sight.say(TEST)), Action::press(sight.say(GO_ON))];
                let thing = Name(thing.as_str());
                let found =
                    oxiflipper_design::Found { icon: Icon::Remote, thing, actions: &actions, selected: *selected };
                to.view("learned", &View::new(sight.say(LEARNED), Content::Found(found)));
            }
            // Only what is learned gets there.
            (Screen::Learn { .. }, Keys::Saved(_)) => {}
            (Screen::Opening, _) => {
                let title = self.title(sight.language());
                to.view("opening", &View::new(Name(title.as_str()), Content::Loading(sight.say(OPENING))));
            }
            (Screen::Pad { layer, pressed }, _) => {
                self.show_pad(*layer, pressed.map(|pressed| pressed.key), to, sight);
            }
            (Screen::Keys { selected, sent }, _) => self.show_keys(*selected, *sent, to, sight),
            (Screen::Sending { name, .. }, _) => {
                let title = self.title(sight.language());
                let title = match name.as_str() {
                    "" => title,
                    name => Line::from_format(format_args!("{}, {name}", title.as_str())),
                };
                let message = Message {
                    picture: Picture::Emitting(Icon::Remote),
                    heading: sight.say(SENDING),
                    body: "",
                    progress: None,
                };
                let back = Some(sight.say(common::STOP));
                to.view("sending", &View { back, ..View::new(Name(title.as_str()), Content::Message(message)) });
            }
            (Screen::Sent { .. }, _) => {
                let title = self.title(sight.language());
                let message =
                    Message { picture: Picture::Icon(Icon::Check), heading: sight.say(SENT), body: "", progress: None };
                to.view("sent", &View::new(Name(title.as_str()), Content::Message(message)));
            }
            (Screen::Problem { heading, why }, _) => {
                let title = self.title(sight.language());
                let message = Message {
                    picture: Picture::Icon(Icon::Warning),
                    heading: sight.say(*heading),
                    body: sight.say(*why),
                    progress: None,
                };
                to.view("problem", &View::new(Name(title.as_str()), Content::Message(message)));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        let rows = self.rows();
        match &mut self.screen {
            Screen::Pad { layer, .. } if !is_back => {
                let layer = *layer;
                self.touch_pad(layer, touch, is_ok)
            }
            Screen::Kinds { selected } if is_ok => {
                around.options.kind = Kind::ALL[within(*selected, Kind::ALL.len())];
                *self = Self { has_kinds: true, ..Self::learn(around.options.kind) };
                Change::Opened.into()
            }
            Screen::Learned { selected: 0 } if is_ok => {
                self.screen = self.remote();
                Change::Opened.into()
            }
            Screen::Learned { .. } if is_ok => {
                let selected = if let Keys::Learned(learned) = &self.keys { learned.next() } else { 0 };
                self.screen = Screen::Learn { selected, sent: Sent::Nothing };
                Change::Opened.into()
            }
            Screen::Learn { sent, .. } | Screen::Keys { sent, .. } if is_ok => {
                *sent = Sent::Now;
                Change::Moved.into()
            }
            Screen::Learn { sent, .. } | Screen::Keys { sent, .. } if touch == Touch::Release(Key::Ok) => {
                if *sent != Sent::Now {
                    return Change::Stay.into();
                }
                *sent = Sent::Done;
                Change::Moved.into()
            }
            _ if is_back => self.back(),
            // What came up with a key goes with it.
            _ if !matches!(touch, Touch::Press(_) | Touch::Repeat(_)) => Change::Stay.into(),
            Screen::Kinds { selected } => {
                *selected = step(*selected, Kind::ALL.len(), touch);
                Change::Moved.into()
            }
            Screen::Learned { selected } => {
                *selected = step(*selected, 2, touch);
                Change::Moved.into()
            }
            Screen::Learn { selected, sent } => {
                if let Keys::Learned(learned) = &self.keys {
                    (*selected, *sent) = (leap(*selected, learned.rows(), touch), Sent::Nothing);
                }
                Change::Moved.into()
            }
            Screen::Keys { selected, sent } => {
                (*selected, *sent) = (leap(*selected, rows, touch), Sent::Nothing);
                Change::Moved.into()
            }
            Screen::Opening
            | Screen::Pad { .. }
            | Screen::Sending { .. }
            | Screen::Sent { .. }
            | Screen::Problem { .. } => Change::Stay.into(),
        }
    }

    fn end(&mut self) -> Step {
        match &mut self.screen {
            Screen::Pad { pressed, .. } => *pressed = None,
            Screen::Learn { sent, .. } | Screen::Keys { sent, .. } => *sent = Sent::Nothing,
            Screen::Sent { .. } => return Step::Leave,
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn stop(&mut self) -> Step {
        match &mut self.screen {
            Screen::Pad { pressed, .. } => *pressed = None,
            Screen::Keys { sent, .. } => *sent = Sent::Nothing,
            Screen::Learn { sent: sent @ Sent::Now, .. } => *sent = Sent::Nothing,
            Screen::Learn { .. } if self.keys.count() > 0 => {
                self.screen = Screen::Learned { selected: 0 };
                return Change::Opened.into();
            }
            Screen::Learn { .. } if self.has_kinds => {
                let Keys::Learned(learned) = &self.keys else { return Step::Leave };
                *self = Self::kinds(learned.kind());
            }
            _ => return Step::Leave,
        }
        Change::Returned.into()
    }

    fn work(&self) -> Option<Work> {
        let held = |what| Work::Send { what, how: How::Held };
        match (&self.screen, &self.keys) {
            (Screen::Opening, Keys::Saved(saved)) => Some(Work::Open { path: saved.path().clone() }),
            (Screen::Learn { selected, sent: Sent::Now }, _) => self.learned(*selected).map(held),
            (Screen::Learn { .. }, _) => Some(Work::Learn),
            (Screen::Keys { selected, sent: Sent::Now }, _) => self.keys.what(within(*selected, self.rows())).map(held),
            (Screen::Pad { pressed: Some(Pressed { at, is_held, .. }), .. }, _) => {
                let how = if *is_held { How::Held } else { How::Times(1) };
                Some(Work::Send { what: self.keys.what(*at)?, how })
            }
            (Screen::Sending { name, times, .. }, Keys::Saved(saved)) => {
                let what = What::Named { path: saved.path().clone(), name: name.clone() };
                Some(Work::Send { what, how: How::Times(*times) })
            }
            _ => None,
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>) -> Step {
        match (work, told) {
            (Work::Open { .. }, Told::Found(Found::Key { name, place })) => {
                if let Keys::Saved(saved) = &mut self.keys {
                    saved.push(name.as_str(), place);
                }
                Change::Stay.into()
            }
            (Work::Open { .. }, Told::Over(Ending::Done)) => {
                self.screen = self.remote();
                Change::Opened.into()
            }
            (Work::Open { .. }, Told::Over(Ending::Failed(code))) => self.fail(DOES_NOT_OPEN, code),
            (Work::Learn, Told::Found(Found::Heard(message))) => {
                let (Screen::Learn { selected, sent }, Keys::Learned(learned)) = (&mut self.screen, &mut self.keys)
                else {
                    return Change::Stay.into();
                };
                let Some(next) = learned.hear(*selected, message) else { return Change::Stay.into() };
                (*selected, *sent) = (next, Sent::Nothing);
                Change::Heard(Signal::Done).into()
            }
            (Work::Learn, Told::Over(Ending::Failed(code))) => self.fail(NOT_READ, code),
            (Work::Send { .. }, Told::Progress { done, .. }) => {
                if let Screen::Sending { sent, .. } = &mut self.screen {
                    *sent = done;
                }
                Change::Stay.into()
            }
            (Work::Send { .. }, Told::Over(Ending::Done)) => {
                let Screen::Sending { sent, .. } = self.screen else { return Change::Stay.into() };
                self.screen = Screen::Sent { sent };
                Change::Opened.into()
            }
            (Work::Send { .. }, Told::Over(Ending::Failed(code))) => self.fail(NOT_SENT, code),
            _ => Change::Stay.into(),
        }
    }

    fn ask(request: &Request<'_>, _: &mut Around<'_, Options>) -> Result<Self, ProblemCode> {
        let Request::SignalSend(request) = request else { return Err(ProblemCode::Unsupported) };
        let path = Line::whole(request.path).ok_or(ProblemCode::Invalid)?;
        let name = Text::whole(request.button).ok_or(ProblemCode::NotFound)?;
        let screen = Screen::Sending { name, times: request.times.max(1), sent: 0 };
        Ok(Self::new(screen, Keys::Saved(Saved::new(path))))
    }

    fn found(&self) -> JobFound<'_> {
        match self.screen {
            Screen::Sending { sent, .. } | Screen::Sent { sent } => JobFound::SignalSend(SignalSendResult { sent }),
            _ => JobFound::Unknown,
        }
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        const TV: &str = "/ext/infrared/TV da sala.ir";
        let saved = |names: &[&str]| {
            let mut saved = Saved::new(Line::of(TV));
            names.iter().for_each(|name| saved.push(name, oxiflipper_files::Place::START));
            Keys::Saved(saved)
        };
        let message = |command| oxiflipper_infrared::Message::new(oxiflipper_infrared::Protocol::Samsung32, 7, command);
        let learned = |kind: Kind, count: u32| {
            let mut learned = Learned::new(kind);
            for message in (0..count).filter_map(message) {
                learned.hear(learned.next(), message);
            }
            Keys::Learned(learned)
        };
        let nothing = Sent::Nothing;

        give("", Self::kinds(Kind::Tv));
        give("", Self::learn(Kind::Tv));
        for (words, kind, count, selected) in [
            ("some", Kind::Tv, 3, 3),
            ("other", Kind::Any, 2, 2),
            ("send", Kind::Any, 2, 1),
            ("all", Kind::Sound, 9, 9),
        ] {
            give(words, Self::new(Screen::Learn { selected, sent: nothing }, learned(kind, count)));
        }
        give("", Self::new(Screen::Learned { selected: 0 }, learned(Kind::Tv, 12)));
        give("go-on", Self::new(Screen::Learned { selected: 1 }, learned(Kind::Tv, 1)));
        give("", Self::new(Screen::Opening, saved(&[])));
        let names = Button::ALL.map(Button::name);
        for (words, layer) in [("", Layer::Volume), ("more", Layer::More), ("arrows", Layer::Arrows)] {
            give(words, Self::new(Screen::Pad { layer, pressed: None }, saved(&names)));
        }
        let few = [Button::VolumeUp, Button::VolumeDown, Button::Power, Button::Up].map(Button::name);
        for (words, layer) in [("few", Layer::Volume), ("few-more", Layer::More), ("few-arrows", Layer::Arrows)] {
            give(words, Self::new(Screen::Pad { layer, pressed: None }, saved(&few)));
        }
        let keys = |selected| Screen::Keys { selected, sent: nothing };
        give("", Self::new(keys(1), saved(&names)));
        give("empty", Self::new(keys(0), saved(&[])));
        give("too-many", Self::new(keys(100), saved(&["Key"; 101])));
        // The one that sends is not here, because it only comes from a program that asks for it.
        give("", Self::new(Screen::Sent { sent: 1 }, saved(&[])));
        give("", Self::new(Screen::Problem { heading: DOES_NOT_OPEN, why: UNKNOWN }, saved(&[])));
        give("gone", Self::new(Screen::Problem { heading: NOT_SENT, why: GONE }, saved(&[])));
        give("no-card", Self::new(Screen::Problem { heading: NOT_SENT, why: NO_CARD }, saved(&[])));
    }
}
