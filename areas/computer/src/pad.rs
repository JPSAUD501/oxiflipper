// SPDX-License-Identifier: GPL-3.0-only

//! The remotes that are a pad under the keys of the device. Which key does what is one table, and the picture, the touch
//! and the work all come from it.

use oxiflipper_design::{Action, Axis, Content, Key, Name, Pad as Picture, Side, Touch, Turn, View};
use oxiflipper_hid::{Buttons, Key as Usage, Media, Modifiers};
use oxiflipper_ui::{Both, Change, Choice, Shown, Sight, Stays};

use crate::{
    Remote,
    meeting::{Keys, Program},
    settings::{Options, System},
    work::{Along, Does, Finger, Keeps, Press, Speed},
};

/// One pad while it is on.
#[derive(Clone, PartialEq, Debug, Stays)]
pub struct Pad {
    remote: Remote,
    layer: Layer,
    /// The key that was just used.
    pressed: Option<Key>,
    going: Going,
    /// Whether the microphone of the meeting is on. The computer never says it, so it is what we take it for.
    is_on: bool,
    /// Whether the pointer is over the video of the phone.
    is_centered: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
enum Layer {
    First,
    /// The other buttons and the wheel of the mouse, or what else there is for a meeting.
    More,
    /// The left button of the mouse stays down.
    Drags,
}

/// What the computer is told right now.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
enum Going {
    Nothing,
    Once(Sends),
    /// For as long as OK is down.
    Talks,
    /// For as long as an arrow is down. Since when, in milliseconds, because the pointer gets faster.
    Moves {
        right: i8,
        down: i8,
        since: u32,
        now: u32,
    },
}

/// What is sent once with a key.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
enum Sends {
    Press(Press),
    Meeting(Keys),
    Wheel(i8),
    Video(Finger),
    /// The left button goes down and stays there.
    Drag,
}

/// What a key does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    Sends(Sends),
    /// The same again and again while the key is down.
    Repeats(Sends),
    /// It moves the pointer for as long as the key is down: to the right and down.
    Moves(i8, i8),
    Talks,
    /// The microphone is not as this device takes it for.
    Corrects,
    Shows(Layer),
    Programs,
    LetsGo,
}

/// What two arrows do together, or each for itself.
#[derive(Clone, Copy)]
enum Arrows {
    /// The first is for Up and for Right, which are more.
    Adjusts(Both, Sends, Sends),
    Each([Option<(Both, Act)>; 2]),
}

/// All that a pad does.
struct Plan {
    /// Up and Down.
    vertical: Arrows,
    /// Left and Right.
    horizontal: Arrows,
    ok: (Both, Act),
    held: Option<(Both, Act)>,
}

/// What a touch asks of the area that has the pad.
pub enum Asks {
    Here(Change),
    /// The list of the programs for meetings.
    Programs,
    Leaves,
}

const UP: Both = Both("Up", "Cima");
const DOWN: Both = Both("Down", "Baixo");
const LEFT: Both = Both("Left", "Esq.");
const RIGHT: Both = Both("Right", "Dir.");
const VOLUME: Both = Both("Volume", "Volume");
const PLAY: Both = Both("Play", "Tocar");
/// The browser goes one page back, which in front of an audience is the end of the slides.
const LEAVE_PAGE: Both = Both("Leave page", "Sair da página");
const LEAVE_SITE: Both = Both("Leave site", "Sair do site");

const fn key(key: Usage) -> Sends {
    keys(Modifiers::NONE, key)
}

const fn keys(modifiers: Modifiers, key: Usage) -> Sends {
    Sends::Press(Press::Keys(modifiers, key))
}

const fn media(media: Media) -> Sends {
    Sends::Press(Press::Media(media))
}

const fn button(button: Buttons) -> Sends {
    Sends::Press(Press::Buttons(button))
}

const COMPUTER_VOLUME: Arrows = Arrows::Adjusts(VOLUME, media(Media::VOLUME_UP), media(Media::VOLUME_DOWN));

impl Pad {
    pub const fn new(remote: Remote) -> Self {
        Self { remote, layer: Layer::First, pressed: None, going: Going::Nothing, is_on: false, is_centered: false }
    }

    fn plan(&self, (program, system): (Program, System), turn: Turn) -> Plan {
        let is_upright = turn == Turn::Portrait;
        let each = |one, other| Arrows::Each([Some(one), Some(other)]);
        let pointer = |ok, held| Plan {
            vertical: each((UP, Act::Moves(0, -1)), (DOWN, Act::Moves(0, 1))),
            horizontal: each((LEFT, Act::Moves(-1, 0)), (RIGHT, Act::Moves(1, 0))),
            ok,
            held,
        };
        let music = |vertical| Plan {
            vertical,
            horizontal: each(
                (Both("Track −", "Faixa −"), Act::Sends(media(Media::PREVIOUS_TRACK))),
                (Both("Track +", "Faixa +"), Act::Sends(media(Media::NEXT_TRACK))),
            ),
            ok: (PLAY, Act::Sends(media(Media::PLAY_PAUSE))),
            held: None,
        };
        match (self.remote, self.layer) {
            (Remote::Music, _) => music(COMPUTER_VOLUME),
            (Remote::AppleMusic, _) => {
                let command = Modifiers::LEFT_GUI;
                music(Arrows::Adjusts(VOLUME, keys(command, Usage::UP), keys(command, Usage::DOWN)))
            }
            (Remote::Movie, _) => Plan {
                vertical: COMPUTER_VOLUME,
                horizontal: each(
                    (Both("Rewind", "Recuar"), Act::Repeats(key(Usage::LEFT))),
                    (Both("Forward", "Avançar"), Act::Repeats(key(Usage::RIGHT))),
                ),
                ok: (PLAY, Act::Sends(media(Media::PLAY_PAUSE))),
                held: None,
            },
            (Remote::Shorts, _) => Plan {
                vertical: each(
                    (Both("Previous", "Anterior"), Act::Sends(Sends::Video(Finger::Up))),
                    (Both("Next", "Próximo"), Act::Sends(Sends::Video(Finger::Down))),
                ),
                horizontal: COMPUTER_VOLUME,
                ok: (Both("Tap", "Toque"), Act::Sends(Sends::Video(Finger::Taps(1)))),
                held: Some((Both("Like", "Curtir"), Act::Sends(Sends::Video(Finger::Taps(2))))),
            },
            (Remote::Mouse, Layer::First) => pointer(
                (Both("Click", "Clicar"), Act::Sends(button(Buttons::LEFT))),
                Some((Both("Buttons", "Botões"), Act::Shows(Layer::More))),
            ),
            (Remote::Mouse, Layer::Drags) => pointer((Both("Let go", "Soltar"), Act::LetsGo), None),
            (Remote::Mouse, Layer::More) => Plan {
                vertical: Arrows::Adjusts(Both("Scroll", "Rolar"), Sends::Wheel(1), Sends::Wheel(-1)),
                horizontal: each(
                    (Both("Middle", "Meio"), Act::Sends(button(Buttons::MIDDLE))),
                    (Both("Right click", "Botão dir."), Act::Sends(button(Buttons::RIGHT))),
                ),
                ok: (Both("Drag", "Arrastar"), Act::Sends(Sends::Drag)),
                held: None,
            },
            (Remote::Meeting, Layer::First) => {
                let one = |words, keys| program.press(keys, system).map(|_| (words, Act::Sends(Sends::Meeting(keys))));
                let sides = [one(Both("Hand", "Mão"), Keys::Hand), one(Both("Camera", "Câmera"), Keys::Camera)];
                let ok = match self.is_on {
                    // Never a word that could be how the microphone is.
                    true => (Both("Mute", "Mutar"), Act::Sends(Sends::Meeting(Keys::Microphone))),
                    false => (Both("Talk", "Falar"), Act::Talks),
                };
                Plan {
                    vertical: Arrows::Each([
                        one(
                            if self.is_on { Both("Turn off", "Desligar") } else { Both("Turn on", "Ligar") },
                            Keys::Microphone,
                        ),
                        Some((Both("More", "Mais"), Act::Shows(Layer::More))),
                    ]),
                    horizontal: if sides == [None; 2] { COMPUTER_VOLUME } else { Arrows::Each(sides) },
                    ok,
                    held: None,
                }
            }
            (Remote::Meeting, _) => {
                let is = Both("It is not", "Não está");
                Plan {
                    vertical: COMPUTER_VOLUME,
                    horizontal: Arrows::Each([Some((is, Act::Corrects)), None]),
                    ok: (Both("Program", "Programa"), Act::Programs),
                    held: None,
                }
            }
            // The others are no pads.
            _ => Plan {
                vertical: each((UP, Act::Repeats(key(Usage::UP))), (DOWN, Act::Repeats(key(Usage::DOWN)))),
                horizontal: Arrows::Adjusts(Both("Slide", "Slide"), key(Usage::RIGHT), key(Usage::LEFT)),
                ok: (Both("Space", "Espaço"), Act::Sends(key(Usage::SPACE))),
                held: Some((if is_upright { LEAVE_SITE } else { LEAVE_PAGE }, Act::Sends(media(Media::BACK)))),
            },
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>, meeting: (Program, System)) {
        let plan = self.plan(meeting, sight.settings.turn);
        let axis = |arrows| match arrows {
            Arrows::Adjusts(words, ..) => Axis::Adjust(sight.say(words)),
            Arrows::Each([one, other]) => {
                let side = |key: Option<(Both, Act)>| {
                    let (words, act) = key?;
                    let words = sight.say(words);
                    Some(match act {
                        Act::Sends(_) => Side::once(words),
                        Act::Repeats(_) => Side::repeated(words),
                        Act::Moves(..) | Act::Talks => Side::held(words),
                        Act::Corrects | Act::Shows(_) | Act::Programs | Act::LetsGo => Side::shows(words),
                    })
                };
                Axis::Pair(side(one), side(other))
            }
        };
        let (words, act) = plan.ok;
        let words = sight.say(words);
        let center = match act {
            // It goes as OK goes down, so a slip of the finger never leaves the microphone open.
            Act::Talks | Act::Sends(Sends::Meeting(_)) => Action::at_once(words).sends(),
            Act::Sends(_) | Act::Repeats(_) | Act::Moves(..) => Action::press(words).sends(),
            Act::Corrects | Act::Shows(_) | Act::Programs | Act::LetsGo => Action::press(words),
        };
        let held = plan.held.map(|(words, act)| {
            let action = Action::hold(sight.say(words)).harmless();
            if matches!(act, Act::Sends(_)) { action.sends() } else { action }
        });
        let pad =
            Picture { vertical: axis(plan.vertical), horizontal: axis(plan.horizontal), center, pressed: self.pressed };
        let title = match self.remote {
            // The most expensive mistake here is to talk to nobody, or to everybody. The program is under More.
            Remote::Meeting if self.is_on => Both("Mic on", "Mic ligado"),
            Remote::Meeting => Both("Mic off", "Mic desligado"),
            remote => remote.words(),
        };
        to.view(self.remote.key(), &View { held, ..View::new(Name(sight.say(title)), Content::Pad(pad)) });
    }

    /// What this key does, and whether it does it again while it stays down.
    fn act(&self, key: Key, is_held: bool, meeting: (Program, System)) -> Option<Act> {
        // What a key does is the same however the device is held, and only its words are not.
        let plan = self.plan(meeting, Turn::Landscape);
        let of = |arrows, is_first: bool, is_more: bool| match arrows {
            Arrows::Adjusts(_, more, less) => Some(Act::Repeats(if is_more { more } else { less })),
            Arrows::Each([one, other]) => (if is_first { one } else { other }).map(|(_, act)| act),
        };
        match key {
            Key::Up => of(plan.vertical, true, true),
            Key::Down => of(plan.vertical, false, false),
            Key::Left => of(plan.horizontal, true, false),
            Key::Right => of(plan.horizontal, false, true),
            Key::Ok => plan.held.filter(|_| is_held).or(Some(plan.ok)).map(|(_, act)| act),
            Key::Back => None,
        }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, meeting: (Program, System), now: u32) -> Asks {
        let is_repeat = matches!(touch, Touch::Repeat(_));
        let key = match touch {
            Touch::Press(Key::Back) => return self.back(),
            Touch::Press(Key::Ok) | Touch::Hold(Key::Ok) if is_ok => Key::Ok,
            Touch::Press(key) | Touch::Hold(key) | Touch::Repeat(key) if key != Key::Ok => key,
            Touch::Release(key) => return Asks::Here(self.release(key, now)),
            _ => return Asks::Here(Change::Stay),
        };
        // What went out with the key before is no longer for this screen.
        if matches!(self.going, Going::Once(_)) {
            (self.pressed, self.going) = (None, Going::Nothing);
        }
        let act = self.act(key, matches!(touch, Touch::Hold(_)), meeting);
        // An arrow that is held only acts where the picture says that it does.
        let is_held_arrow = key != Key::Ok && matches!(touch, Touch::Hold(_));
        let Some(act) = act.filter(|act| matches!(act, Act::Moves(..)) == is_held_arrow) else {
            return Asks::Here(Change::Stay);
        };
        Asks::Here(match act {
            Act::Repeats(sends) | Act::Sends(sends) if matches!(act, Act::Repeats(_)) || !is_repeat => {
                self.pressed = Some(key);
                self.going = Going::Once(sends);
                match sends {
                    Sends::Meeting(Keys::Microphone) => self.is_on = !self.is_on,
                    Sends::Drag => self.shows(Layer::Drags),
                    // They are here for one use, and the wheel for more.
                    Sends::Press(Press::Buttons(_)) if self.layer == Layer::More => self.shows(Layer::First),
                    _ => {}
                }
                Change::Sent
            }
            Act::Moves(right, down) => {
                let along = match self.going {
                    Going::Moves { right: x, down: y, since, .. } => {
                        // A finger that goes from one side to the other goes there.
                        let or = |new: i8, old: i8| if new == 0 { old } else { new };
                        Going::Moves { right: or(right, x), down: or(down, y), since, now }
                    }
                    _ => Going::Moves { right, down, since: now, now },
                };
                (self.pressed, self.going) = (Some(key), along);
                Change::Moved
            }
            Act::Talks => {
                (self.pressed, self.going) = (Some(key), Going::Talks);
                Change::Moved
            }
            Act::Corrects if !is_repeat => {
                self.is_on = !self.is_on;
                self.shows(Layer::First);
                Change::Keys
            }
            Act::Shows(layer) if !is_repeat => {
                self.shows(layer);
                Change::Keys
            }
            Act::LetsGo => {
                self.shows(Layer::First);
                Change::Keys
            }
            Act::Programs => return Asks::Programs,
            _ => Change::Stay,
        })
    }

    fn shows(&mut self, layer: Layer) {
        self.layer = layer;
        if !matches!(self.going, Going::Once(_)) {
            (self.pressed, self.going) = (None, Going::Nothing);
        }
    }

    fn release(&mut self, key: Key, now: u32) -> Change {
        match (&mut self.going, key) {
            (Going::Talks, Key::Ok) => {}
            (Going::Moves { right, down, now: last, .. }, _) => {
                match key {
                    Key::Left if *right < 0 => *right = 0,
                    Key::Right if *right > 0 => *right = 0,
                    Key::Up if *down < 0 => *down = 0,
                    Key::Down if *down > 0 => *down = 0,
                    _ => return Change::Stay,
                }
                if (*right, *down) != (0, 0) {
                    *last = now;
                    return Change::Moved;
                }
            }
            _ => return Change::Stay,
        }
        (self.pressed, self.going) = (None, Going::Nothing);
        Change::Moved
    }

    fn back(&mut self) -> Asks {
        if self.layer == Layer::First {
            return Asks::Leaves;
        }
        (self.pressed, self.going) = (None, Going::Nothing);
        self.layer = Layer::First;
        Asks::Here(Change::Keys)
    }

    /// Ends what goes on, and says whether anything did.
    pub fn stop(&mut self) -> bool {
        let was_going = matches!(self.going, Going::Talks | Going::Moves { .. });
        (self.pressed, self.going) = (None, Going::Nothing);
        was_going
    }

    /// The left button came up behind this screen.
    pub fn let_go(&mut self) -> bool {
        let is_dragging = self.layer == Layer::Drags;
        if is_dragging {
            self.layer = Layer::First;
        }
        is_dragging
    }

    /// The computer is not there any more. What it does when it is back is the choice of the person.
    pub fn is_gone(&mut self) {
        *self = Self { is_on: self.is_on, ..Self::new(self.remote) };
    }

    /// What it sent is over. The mark of its key stays for its time.
    pub fn is_over(&mut self, does: &Does) {
        self.is_centered |= matches!(does, Does::Swipes { .. });
        if matches!(self.going, Going::Once(_)) {
            self.going = Going::Nothing;
        }
    }

    pub const fn is_held(&self) -> bool {
        matches!(self.going, Going::Talks | Going::Moves { .. })
    }

    /// Something on the computer stays as this left it: the microphone is on, or the left button is down.
    pub fn keeps(&self) -> bool {
        self.is_on || self.layer == Layer::Drags
    }

    pub const fn has_mark(&self) -> bool {
        self.pressed.is_some() && !self.is_held()
    }

    pub fn does(&self, (program, system): (Program, System), speed: Speed) -> Does {
        let keeps = match self.layer {
            Layer::Drags => Keeps::buttons(Buttons::LEFT),
            _ => Keeps::NOTHING,
        };
        let taps = |press| Does::Taps { press, keeps: Keeps::NOTHING, hold_ms: 0, times: 1 };
        let done = match self.going {
            Going::Nothing => None,
            Going::Once(sends) => match sends {
                Sends::Press(press) => Some(taps(press)),
                Sends::Meeting(keys) => program.press(keys, system).map(|(press, _)| taps(press)),
                Sends::Wheel(wheel) => Some(Does::Rolls(wheel)),
                Sends::Video(with) => Some(Does::Swipes { with, centers: !self.is_centered }),
                Sends::Drag => Some(Does::Puts(keeps)),
            },
            Going::Talks => {
                program.press(Keys::Talk, system).map(|(press, how)| Does::Holds { press, keeps, how, for_ms: 0 })
            }
            Going::Moves { right, down, since, now } => {
                Some(Does::Moves { along: Along { right, down, for_ms: now.wrapping_sub(since) }, speed, keeps })
            }
        };
        done.unwrap_or(Does::Waits { keeps })
    }

    /// For the scenes: how it is after some keys.
    pub const fn after(self, is_on: bool, is_more: bool) -> Self {
        Self { is_on, layer: if is_more { Layer::More } else { Layer::First }, ..self }
    }

    pub const fn dragging(self) -> Self {
        Self { layer: Layer::Drags, ..self }
    }
}
