// SPDX-License-Identifier: GPL-3.0-only

//! Remotes of TVs and of everything else that listens to infrared light: a saved one is a pad under the keys of the
//! device, and a new one is learned key by key, without a question in between.
//!
//! It is begun and not finished, so the device does not show it yet. What is learned cannot be saved, and the libraries,
//! the air conditioners and the ways to change a remote are missing.

#![no_std]
#![forbid(unsafe_code)]

use oxiflipper_design::{
    Action, Axis, Content, Detail, Icon, Key, Line, List, Message, Name, Pad, Picture, Row, Side, Signal, Text, Touch,
    View, leap, step, within,
};
use oxiflipper_protocol::oxi::{JobFound, Operation, ProblemCode, Request, SignalSendResult};
use oxiflipper_ui::{
    Answer, Area, Around, At, Both, Card, CardTrouble, Change, Choice, End, Ending, Entry, Errand, Kinds, Language,
    Nature, Pick, Returned, Route, Says, Shown, Sight, Spot, Stays, Step, Title, To, Told, Words, options,
    words::common,
};

mod button;
mod held;
mod keys;
mod work;

pub use button::{Button, Kind};
pub use held::{Hearing, Held};
pub use keys::Heard;
use keys::{Keys, Learned, Saved};
pub use work::{Found, How, Opening, What, Work};

const REMOTES: Both = Both("Remotes", "Controles");
const LEARN: Both = Both("Learn a remote", "Aprender controle");
const KIND: Both = Both("Kind of remote", "Tipo de controle");
const SAVED: Both = Both("Saved ones", "Já salvos");
const WHICH: Both = Both("Which remote", "Qual controle");
const QUICK_TAP: Both = Both("Just a quick tap", "Só um toque");
const POINT: Both = Both("Point and press", "Aponte e aperte");
const ALL_READ: Both = Both("All read. More?", "Leu tudo. Mais?");
const ONE_MORE: Both = Both("One more", "Mais uma");
const LEARNED: Both = Both("Remote read", "Controle lido");
const TEST: Both = Both("Test", "Testar");
const GO_ON: Both = Both("Read more", "Ler mais");
const REMOTE: Both = Both("Remote", "Controle");
const VOLUME: Both = Both("Volume", "Volume");
const CHANNEL: Both = Both("CH", "Canal");
const MORE: Both = Both("More", "Mais");
const ARROWS: Both = Both("Arrows", "Setas");
const ALL: Both = Both("All", "Tudo");
const NO_KEYS: Both = Both("No keys yet", "Sem teclas");
const SENDING: Both = Both("Sending", "Enviando");
const SENT: Both = Both("Sent", "Enviado");
const STOPPED: Both = Both("Stopped", "Parou");
const NOTHING_SENT: Both = Both("Nothing was sent", "Nada foi enviado");
const NOT_SENT: Both = Both("Not sent", "Não enviou");
const NOT_READ: Both = Both("Not read", "Não leu");
const DOES_NOT_OPEN: Both = Both("It does not open", "Não abre");
const GONE: Both = Both("It is not there any more", "Não está mais lá");
const DAMAGED: Both = Both("Damaged", "Com defeito");
const UNKNOWN: Both = Both("Unknown type", "Tipo desconhecido");

options! {
    pub struct Options {
        /// What the last remote that was learned is for.
        pub kind: Kind = Kind::Tv => KIND,
    }
}

#[derive(Stays)]
pub struct Infrared {
    screen: Screen,
    keys: Keys,
    /// The person began here, with what the remote is for, and goes back there.
    kinds: Option<Kind>,
}

/// Where remotes are saved, here and in Momentum.
const FOLDER: &str = "/ext/infrared";

#[derive(Stays)]
enum Screen {
    Kinds {
        selected: usize,
    },
    Learn {
        selected: usize,
        sent: Sent,
        /// What was wrong with the last thing that was heard, in the place of the title.
        wrong: Option<Words>,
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
        /// Before it was all of them.
        is_stopped: bool,
    },
    Problem {
        heading: Words,
        why: Words,
        /// There is none where nothing is left to go back to.
        before: Option<Before>,
    },
}

/// The screen where something failed. Nothing that is on it is lost.
#[derive(Clone, Copy, Stays)]
enum Before {
    Learn { selected: usize },
    Learned,
    Pad(Layer),
    Keys { selected: usize },
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Sent {
    Nothing,
    Now,
    Done,
}

#[derive(Clone, Copy, PartialEq, Eq, Stays)]
enum Layer {
    Volume,
    More,
    Arrows,
}

/// The key that was just used, and what of the remote it sends.
#[derive(Clone, Copy, Stays)]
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

impl Default for Infrared {
    fn default() -> Self {
        Self::new(Self::listen(0), Keys::Learned(Learned::new(Kind::Tv)))
    }
}

impl Infrared {
    const fn new(screen: Screen, keys: Keys) -> Self {
        Self { screen, keys, kinds: None }
    }

    fn choose(&mut self, kind: Kind) {
        self.learn(kind);
        self.screen = Screen::Kinds { selected: Kind::ALL.iter().position(|other| *other == kind).unwrap_or(0) };
        self.kinds = Some(kind);
    }

    fn learn(&mut self, kind: Kind) {
        self.keys = Keys::Learned(Learned::new(kind));
        self.screen = Self::listen(0);
    }

    const fn listen(selected: usize) -> Screen {
        Screen::Learn { selected, sent: Sent::Nothing, wrong: None }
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

    /// Back out of what was begun here.
    fn leave(&mut self) -> Step {
        let Some(kind) = self.kinds.filter(|_| !matches!(self.screen, Screen::Kinds { .. })) else {
            return Step::Leave;
        };
        self.choose(kind);
        Change::Returned.into()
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
            Screen::Problem { before: Some(before), .. } => match before {
                Before::Learn { selected } => Self::listen(selected),
                Before::Learned => Screen::Learned { selected: 0 },
                Before::Pad(layer) => Screen::Pad { layer, pressed: None },
                Before::Keys { selected } => Screen::Keys { selected, sent: Sent::Nothing },
            },
            // There is no way back to what was learned.
            Screen::Learned { .. } => return Step::Leave,
            _ => return self.leave(),
        };
        Change::Returned.into()
    }

    fn fail(&mut self, heading: Both, code: ProblemCode) -> Step {
        if let Some(trouble) = CardTrouble::of(code) {
            return Step::Card(match &self.keys {
                Keys::Saved(saved) => trouble.titled(Title::Theirs(Line::of(saved.title()))),
                Keys::Learned(_) => trouble,
            });
        }
        let why = match code {
            ProblemCode::NotFound => GONE,
            ProblemCode::Invalid | ProblemCode::Damaged => DAMAGED,
            ProblemCode::Unsupported => UNKNOWN,
            _ => Both("", ""),
        };
        let before = match self.screen {
            Screen::Learn { selected, sent: Sent::Now, .. } => Some(Before::Learn { selected }),
            Screen::Learn { .. } if self.keys.count() > 0 => Some(Before::Learned),
            Screen::Learned { .. } => Some(Before::Learned),
            Screen::Pad { layer, .. } => Some(Before::Pad(layer)),
            Screen::Keys { selected, .. } => Some(Before::Keys { selected }),
            Screen::Problem { before, .. } => before,
            Screen::Learn { .. }
            | Screen::Kinds { .. }
            | Screen::Opening
            | Screen::Sending { .. }
            | Screen::Sent { .. } => None,
        };
        self.screen = Screen::Problem { heading: heading.into(), why: why.into(), before };
        Change::Opened.into()
    }

    /// The name of the remote, or what we call one that has none yet.
    fn title(&self, language: Language) -> Line {
        match &self.keys {
            Keys::Saved(saved) => Line::of(saved.title()),
            Keys::Learned(_) => Line::of(REMOTE.of(language)),
        }
    }

    fn show_learn(
        &self,
        learned: &Learned,
        selected: usize,
        wrong: Option<&Words>,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
    ) {
        let send = Action::at_once(sight.say(common::SEND)).sends();
        let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
            let name;
            show(match learned.row(at) {
                (Some(button), Some(_)) => Row::new(Name(sight.say(button.words())), send).detail(Detail::Chosen(true)),
                (Some(button), None) => Row::fact(sight.say(button.words()), ""),
                (None, Some(heard)) => {
                    name = learned.name(heard);
                    Row::new(Name(name.as_str()), send).detail(Detail::Chosen(true))
                }
                (None, None) => Row::fact(sight.say(ONE_MORE), ""),
            });
        };
        let count = learned.rows();
        let title = wrong
            .map_or(sight.say(if learned.has_all() { ALL_READ } else { POINT }), |wrong| wrong.of(sight.language()));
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
                return show(Row::fact(sight.say(common::NOT_ALL), ""));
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
        guests: &[],
    };
    type Options = Options;
    type Work = Work;
    type Found = Found;
    type Held = Held;

    fn open(&mut self, to: To<'_>, around: &mut Around<'_, '_, Options>) -> Option<()> {
        let kind = around.options.kind;
        match to {
            To::Screen(At { entry: "", about: "", row }) => {
                self.choose(kind);
                if let (Screen::Kinds { selected }, Some(row)) = (&mut self.screen, row) {
                    *selected = row.min(Kind::ALL.len());
                }
            }
            To::Screen(At { entry: "learn", .. }) => self.learn(kind),
            To::File(path) | To::Screen(At { entry: "", about: path, .. }) => {
                self.keys = Keys::Saved(Saved::new(Line::whole(path)?));
                self.screen = Screen::Opening;
            }
            // A remote has many buttons, so none is meant.
            To::Screen(_) | To::Use(_) | To::Errand(_) => return None,
        }
        Some(())
    }

    fn nature(&self) -> Nature {
        let says = match self.screen {
            Screen::Learn { sent: Sent::Now, .. }
            | Screen::Keys { sent: Sent::Now, .. }
            | Screen::Pad { pressed: Some(Pressed { is_held: true, .. }), .. } => Says::SendingWhileHeld,
            Screen::Learn { .. } => Says::Signal(Signal::Working),
            Screen::Learned { .. } | Screen::Sent { is_stopped: false, .. } => Says::Signal(Signal::Done),
            Screen::Sending { .. } => Says::Signal(Signal::Sending),
            Screen::Problem { .. } => Says::Signal(Signal::Failed),
            Screen::Kinds { .. }
            | Screen::Opening
            | Screen::Pad { .. }
            | Screen::Keys { .. }
            | Screen::Sent { is_stopped: true, .. } => Says::Nothing,
        };
        let end = match self.screen {
            Screen::Pad { pressed: Some(Pressed { is_held: false, .. }), .. } => Some(End::Mark(200)),
            Screen::Keys { sent: Sent::Done, .. } => Some(End::Mark(600)),
            Screen::Sent { is_stopped: false, .. } => Some(End::Screen(1000)),
            // It has a number to read.
            Screen::Sent { is_stopped: true, .. } => Some(End::Screen(3000)),
            _ => None,
        };
        Nature { says, end, is_awaited: matches!(self.screen, Screen::Sending { .. }), ..Nature::STILL }
    }

    fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        match (&self.screen, &self.keys) {
            (Screen::Kinds { selected }, _) => {
                let open = Action::press(sight.say(common::OPEN));
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let Some(kind) = Kind::ALL.get(at) else {
                        return show(Row::new(sight.say(SAVED), open).icon(Icon::Folder));
                    };
                    let icon = match kind {
                        Kind::Tv | Kind::Projector => Icon::Tv,
                        Kind::Sound => Icon::Sound,
                        Kind::Any => Icon::Remote,
                    };
                    show(Row::new(sight.say(kind.words()), open).icon(icon));
                };
                let list = List { count: Kind::ALL.len() + 1, selected: *selected, row: &row, empty: None };
                to.view("", &View::new(sight.say(LEARN), Content::List(list)));
            }
            (Screen::Learn { selected, wrong, .. }, Keys::Learned(learned)) => {
                self.show_learn(learned, *selected, wrong.as_ref(), to, sight);
            }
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
                to.view("opening", &View::new(Name(title.as_str()), Content::Loading(sight.say(common::OPENING))));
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
            (Screen::Sent { sent, is_stopped }, _) => {
                let title = self.title(sight.language());
                let times = times_sent(*sent, sight.language());
                let (icon, heading, body) = match (is_stopped, sent) {
                    (false, _) => (Icon::Check, SENT, ""),
                    (true, 0) => (Icon::Remote, STOPPED, sight.say(NOTHING_SENT)),
                    (true, _) => (Icon::Remote, STOPPED, times.as_str()),
                };
                let message =
                    Message { picture: Picture::Icon(icon), heading: sight.say(heading), body, progress: None };
                to.view("sent", &View::new(Name(title.as_str()), Content::Message(message)));
            }
            (Screen::Problem { heading, why, .. }, _) => {
                let title = self.title(sight.language());
                let message = Message {
                    picture: Picture::Icon(Icon::Warning),
                    heading: heading.of(sight.language()),
                    body: why.of(sight.language()),
                    progress: None,
                };
                to.view("problem", &View::new(Name(title.as_str()), Content::Message(message)));
            }
        }
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Step {
        let is_back = touch == Touch::Press(Key::Back);
        let rows = self.rows();
        match &mut self.screen {
            Screen::Pad { layer, .. } if !is_back => {
                let layer = *layer;
                self.touch_pad(layer, touch, is_ok)
            }
            Screen::Kinds { selected } if is_ok => {
                let Some(kind) = Kind::ALL.get(*selected).copied() else {
                    let folder = Line::of(FOLDER);
                    let files = Kinds::new(Self::CARD.files).unwrap_or_default();
                    let pick = Pick { title: Title::Ours(WHICH.into()), files, takes_folder: false, folder };
                    return Step::Go(Route::Errand(Errand::Pick(pick)));
                };
                around.options.kind = kind;
                self.learn(kind);
                self.kinds = Some(kind);
                Change::Opened.into()
            }
            Screen::Learned { selected: 0 } if is_ok => {
                self.screen = self.remote();
                Change::Opened.into()
            }
            Screen::Learned { .. } if is_ok => {
                let selected = if let Keys::Learned(learned) = &self.keys { learned.next() } else { 0 };
                self.screen = Self::listen(selected);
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
                *selected = step(*selected, Kind::ALL.len() + 1, touch);
                Change::Moved.into()
            }
            Screen::Learned { selected } => {
                *selected = step(*selected, 2, touch);
                Change::Moved.into()
            }
            Screen::Learn { selected, .. } => {
                if let Keys::Learned(learned) = &self.keys {
                    self.screen = Self::listen(leap(*selected, learned.rows(), touch));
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

    fn end(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::Pad { pressed, .. } => *pressed = None,
            Screen::Learn { sent, .. } | Screen::Keys { sent, .. } => *sent = Sent::Nothing,
            Screen::Sent { .. } => return Step::Leave,
            _ => return Change::Stay.into(),
        }
        Change::Moved.into()
    }

    fn stop(&mut self, _: &mut Around<'_, '_, Options>) -> Step {
        match &mut self.screen {
            Screen::Pad { pressed, .. } => *pressed = None,
            Screen::Keys { sent, .. } => *sent = Sent::Nothing,
            Screen::Learn { sent: sent @ Sent::Now, .. } => *sent = Sent::Nothing,
            Screen::Learn { .. } if self.keys.count() > 0 => {
                self.screen = Screen::Learned { selected: 0 };
                return Change::Opened.into();
            }
            Screen::Sending { sent, .. } => {
                self.screen = Screen::Sent { sent: *sent, is_stopped: true };
                return Change::Opened.into();
            }
            _ => return self.leave(),
        }
        Change::Returned.into()
    }

    /// What was on its way when it was stopped still went out.
    fn stopped(&mut self, work: &Work, done: u32, _: &mut Around<'_, '_, Options>) -> Step {
        match (work, &mut self.screen) {
            (Work::Send { .. }, Screen::Sent { sent, is_stopped: true }) if *sent != done => {
                *sent = done;
                Change::Progress.into()
            }
            _ => Change::Stay.into(),
        }
    }

    fn work(&self) -> Option<Work> {
        let held = |what| Work::Send { what, how: How::Held };
        match (&self.screen, &self.keys) {
            (Screen::Opening, Keys::Saved(saved)) => Some(Work::Open { path: saved.path().clone() }),
            (Screen::Learn { selected, sent: Sent::Now, .. }, _) => self.learned(*selected).map(held),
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

    fn begins(&mut self, work: &Work) {
        match work {
            Work::Open { path } => self.keys = Keys::Saved(Saved::new(path.clone())),
            // What was learned before stays, and so does the remote that sends.
            Work::Learn | Work::Send { .. } => {}
        }
    }

    fn heard(&mut self, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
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
            (Work::Learn, Told::Found(found)) => {
                let (Screen::Learn { selected, wrong, .. }, Keys::Learned(learned)) =
                    (&mut self.screen, &mut self.keys)
                else {
                    return Change::Stay.into();
                };
                *wrong = match found {
                    Found::Heard(heard) => {
                        let Some(next) = learned.hear(*selected, heard) else { return Change::Stay.into() };
                        self.screen = Self::listen(next);
                        return Change::Heard(Signal::Done).into();
                    }
                    Found::TooLong => Some(QUICK_TAP.into()),
                    Found::Full => Some(common::NOT_ALL.into()),
                    Found::Key { .. } => return Change::Stay.into(),
                };
                Change::Heard(Signal::Failed).into()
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
                self.screen = Screen::Sent { sent, is_stopped: false };
                Change::Opened.into()
            }
            (Work::Send { .. }, Told::Over(Ending::Failed(code))) => self.fail(NOT_SENT, code),
            _ => Change::Stay.into(),
        }
    }

    fn returned(&mut self, with: Returned<'_>, _: &mut Around<'_, '_, Options>) -> Step {
        match with {
            Returned::Answer(Answer::Path(path)) => {
                (self.screen, self.keys) = (Screen::Opening, Keys::Saved(Saved::new(path.clone())));
                Change::Opened.into()
            }
            Returned::Left | Returned::Answer(_) => Change::Returned.into(),
            Returned::NotOpened(code) => {
                let why = if code == ProblemCode::TooManyOpen { common::TOO_MANY } else { Both("", "") };
                self.screen = Screen::Problem { heading: DOES_NOT_OPEN.into(), why: why.into(), before: None };
                Change::Opened.into()
            }
        }
    }

    fn fold(&self) -> Option<Spot> {
        let spot = Spot::new("infrared");
        match (&self.screen, &self.keys) {
            (Screen::Kinds { selected }, _) => Some(spot.on_row(*selected)),
            // What was learned is nowhere else.
            (Screen::Pad { .. } | Screen::Keys { .. } | Screen::Opening, Keys::Saved(saved))
                if self.kinds.is_none() =>
            {
                Some(spot.about(saved.path().clone()))
            }
            _ => None,
        }
    }

    fn ask(&mut self, request: &Request<'_>, _: &mut Around<'_, '_, Options>) -> Result<(), ProblemCode> {
        let Request::SignalSend(request) = request else { return Err(ProblemCode::Unsupported) };
        self.keys = Keys::Saved(Saved::new(Line::whole(request.path).ok_or(ProblemCode::Invalid)?));
        let name = Text::whole(request.button).ok_or(ProblemCode::NotFound)?;
        self.screen = Screen::Sending { name, times: request.times.max(1), sent: 0 };
        Ok(())
    }

    fn found(&self) -> JobFound<'_> {
        match self.screen {
            Screen::Sending { sent, .. } | Screen::Sent { sent, .. } => JobFound::SignalSend(SignalSendResult { sent }),
            _ => JobFound::Unknown,
        }
    }

    fn is_unsaved(&self) -> bool {
        matches!(self.keys, Keys::Learned(_)) && self.keys.count() > 0
    }

    fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        const TV: &str = "/ext/infrared/TV da sala.ir";
        let saved = |names: &[&str]| {
            let mut saved = Saved::new(Line::of(TV));
            names.iter().for_each(|name| saved.push(name, oxiflipper_files::Place::START));
            Keys::Saved(saved)
        };
        let message = |command| {
            oxiflipper_infrared::Message::new(oxiflipper_infrared::Protocol::Samsung32, 7, command).map(Heard::Known)
        };
        let learned = |kind: Kind, count: u32| {
            let mut learned = Learned::new(kind);
            for heard in (0..count).filter_map(message) {
                learned.hear(learned.next(), heard);
            }
            Keys::Learned(learned)
        };
        let recorded = || {
            let mut learned = Learned::new(Kind::Any);
            for (at, lengths) in [(0, 67), (1, 67), (2, 1024)] {
                learned.hear(learned.next(), Heard::Recorded { at, lengths });
            }
            Keys::Learned(learned)
        };
        let nothing = Sent::Nothing;

        give("", Self { screen: Screen::Kinds { selected: 0 }, kinds: Some(Kind::Tv), ..Self::default() });
        give("", Self::default());
        for (words, kind, count, selected) in [
            ("some", Kind::Tv, 3, 3),
            ("other", Kind::Any, 2, 2),
            ("send", Kind::Any, 2, 1),
            ("all", Kind::Sound, 9, 9),
        ] {
            give(words, Self::new(Self::listen(selected), learned(kind, count)));
        }
        give("recorded", Self::new(Self::listen(1), recorded()));
        let wrong = |wrong: Both| Screen::Learn { selected: 3, sent: nothing, wrong: Some(wrong.into()) };
        give("too-long", Self::new(wrong(QUICK_TAP), learned(Kind::Tv, 3)));
        give("full", Self::new(wrong(common::NOT_ALL), recorded()));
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
        give("too-many", Self::new(keys(99), saved(&["Key"; 101])));
        // The one that sends is not here, because it only comes from a program that asks for it.
        give("", Self::new(Screen::Sent { sent: 1, is_stopped: false }, saved(&[])));
        give("stopped", Self::new(Screen::Sent { sent: 3, is_stopped: true }, saved(&[])));
        give("stopped-early", Self::new(Screen::Sent { sent: 0, is_stopped: true }, saved(&[])));
        give(
            "",
            Self::new(Screen::Problem { heading: DOES_NOT_OPEN.into(), why: UNKNOWN.into(), before: None }, saved(&[])),
        );
        give(
            "gone",
            Self::new(Screen::Problem { heading: NOT_SENT.into(), why: GONE.into(), before: None }, saved(&[])),
        );
    }
}

fn times_sent(count: u32, language: Language) -> Line {
    match (language, count) {
        (Language::English, 1) => Line::of("Sent once"),
        (Language::English, _) => Line::from_format(format_args!("Sent {count} times")),
        (Language::Portuguese, 1) => Line::of("Enviado 1 vez"),
        (Language::Portuguese, _) => Line::from_format(format_args!("Enviado {count} vezes")),
    }
}
