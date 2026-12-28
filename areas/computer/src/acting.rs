// SPDX-License-Identifier: GPL-3.0-only

//! What a program does with the keyboard and the mouse, by the same work as the person.

use oxiflipper_badusb::{Layout, key, media, modifier};
use oxiflipper_design::{Content, Icon, Line, Message, Name, Picture, Signal, Text, View};
use oxiflipper_hid::Buttons;
use oxiflipper_ports::computer::{Down, Link, Role, State, Way};
use oxiflipper_protocol::oxi::{
    ComputerClick, ComputerClickResult, ComputerConnectResult, ComputerConnectWay, ComputerKeepAwake,
    ComputerKeepAwakeResult, ComputerPoint, ComputerPointButton, ComputerPointThen, ComputerPress, ComputerPressResult,
    ComputerReadResult, ComputerReadResultState, ComputerType, ComputerTypeResult, JobFound, MeetingPress,
    MeetingPressSystem, MeetingPressWhat, ProblemCode, Request,
};
use oxiflipper_ui::{Both, Change, Choice, End, Ending, Nature, Says, Shown, Sight, Stays, Step, Told, words::common};

use crate::{
    PC_OR_PHONE,
    meeting::{Keys, Program},
    on,
    settings::{Options, System},
    work::{Does, Every, Found, Keeps, Known, Most, Now, Press, Then, Work},
};

/// What a program was told that it can ask for, and no more.
const LONGEST_HOLD: u32 = 10_000;
const LONGEST_TALK: u32 = 60_000;
const MOST_TIMES: u32 = 100;
const FASTEST: u32 = 100;
const LONGEST_CLICKS: u32 = 3_600_000;
const LONGEST_AWAKE: u32 = 43_200_000;
const SHORTEST_REST: u32 = 100;
const LONGEST_REST: u32 = 1_800_000;
const FARTHEST: u32 = 10_000;
/// In milliseconds. The computer stays connected for so long after the last thing that was done with it.
const STAYS: u32 = 60_000;

#[derive(Clone, Stays)]
pub struct Acting {
    role: Role,
    does: Does,
    is_over: bool,
    /// Presses, letters, clicks or moves.
    done: u32,
    way: Way,
    link: Option<Link>,
}

impl Acting {
    pub fn new(request: &Request<'_>, options: &Options) -> Result<Self, ProblemCode> {
        let mut way = None;
        let does = match request {
            Request::ComputerConnect(connect) => {
                way = match connect.way {
                    ComputerConnectWay::AsSet => None,
                    ComputerConnectWay::Cable => Some(Way::Cable),
                    ComputerConnectWay::Bluetooth => Some(Way::Bluetooth),
                };
                Some(Does::Connects)
            }
            Request::ComputerPress(press) => presses(press),
            Request::ComputerType(ComputerType { text, gap_ms, layout }) => {
                let text = Line::whole(text).filter(|text| !text.as_str().is_empty() && *gap_ms <= LONGEST_HOLD);
                text.zip(Text::whole(layout)).map(|(text, layout)| Does::Types { text, gap_ms: *gap_ms, layout })
            }
            Request::ComputerPoint(point) => points(point),
            Request::ComputerClick(click) => clicks(click),
            Request::ComputerKeepAwake(awake) => stirs(awake),
            Request::ComputerLeave => Some(Does::Leaves),
            Request::MeetingPress(press) => meets(press, options),
            _ => return Err(ProblemCode::Unsupported),
        };
        let role = options.role(way);
        let way = role.way.unwrap_or(Way::Bluetooth);
        Ok(Self { role, does: does.ok_or(ProblemCode::Invalid)?, is_over: false, done: 0, way, link: None })
    }

    /// It is there for the next thing, and does nothing by itself.
    const fn waits(&self) -> bool {
        self.is_over
    }

    pub fn nature(&self) -> Nature {
        match self.waits() {
            true => Nature { end: Some(End::Screen(STAYS)), ..Nature::STILL },
            false => {
                let is_meeting = self.does == Does::Connects && !matches!(self.link, Some(Link::Here(_)));
                Nature { says: Says::Signal(Signal::Sending), is_meeting, ..Nature::STILL }
            }
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>, known: Option<&Known>) {
        let stop = Some(sight.say(common::STOP));
        if self.does == Does::Connects && !self.is_over {
            if self.link == Some(Link::Asleep) {
                return on::asleep(sight, PC_OR_PHONE, true, &mut |view| {
                    to.view("waking", &View { back: stop, ..*view });
                });
            }
            return on::waiting(sight, PC_OR_PHONE, known, self.way, false, &mut |view| {
                to.view("connecting", &View { back: stop, ..*view });
            });
        }
        if self.does == Does::Leaves {
            let words = sight.say(Both("Disconnecting", "Encerrando"));
            return to.view("leaving", &View::new(Name(sight.say(PC_OR_PHONE)), Content::Loading(words)));
        }
        let is_mouse = matches!(self.does, Does::Points { .. } | Does::Clicks { .. } | Does::Stirs { .. });
        let icon = if is_mouse { Icon::Mouse } else { Icon::Keyboard };
        let (picture, heading, back) = match (self.waits(), is_mouse) {
            (true, _) => (Picture::Icon(Icon::Computer), Both("Connected", "Conectado"), None),
            (false, true) => (Picture::Emitting(icon), Both("Using the mouse", "Usando o mouse"), stop),
            (false, false) => (Picture::Emitting(icon), Both("Using the keyboard", "Usando o teclado"), stop),
        };
        let body = sight.say(Both("By a paired program", "Por um programa pareado"));
        let message = Message { picture, heading: sight.say(heading), body, progress: None };
        let name = if self.waits() { "connected" } else { "acting" };
        to.view(name, &View { back, ..View::new(Name(sight.say(PC_OR_PHONE)), Content::Message(message)) });
    }

    pub fn work(&self) -> Work {
        let does = if self.waits() { Does::Waits { keeps: Keeps::All } } else { self.does.clone() };
        Work { role: self.role, does }
    }

    pub fn heard(&mut self, told: Told<Found>) -> Step {
        match told {
            Told::Progress { done, .. } => {
                self.done = done;
                Change::Progress.into()
            }
            Told::Found(Found::State(state)) => {
                let slept = self.link.replace(state.link) == Some(Link::Asleep);
                if !self.is_over && slept != (state.link == Link::Asleep) {
                    return Change::Opened.into();
                }
                let is_there = match state.link {
                    Link::Here(way) | Link::Waits(way) => {
                        let is_other = core::mem::replace(&mut self.way, way) != way;
                        if is_other && !self.is_over {
                            return Change::Opened.into();
                        }
                        matches!(state.link, Link::Here(_))
                    }
                    Link::Asleep | Link::InUse | Link::NoRadio => false,
                };
                // Nobody is there for the next thing.
                if self.waits() && !is_there { Step::Leave } else { Change::Stay.into() }
            }
            Told::Found(_) => Change::Progress.into(),
            Told::Over(Ending::Done) if !self.is_over && self.does != Does::Leaves => {
                self.is_over = true;
                Change::Opened.into()
            }
            Told::Over(_) => Step::Leave,
        }
    }

    pub fn found<'a>(&self, known: Option<&'a Known>) -> JobFound<'a> {
        let done = self.done;
        match self.does {
            Does::Connects => {
                let way = match self.link {
                    Some(Link::Here(Way::Cable)) => ComputerConnectWay::Cable,
                    Some(Link::Here(Way::Bluetooth)) => ComputerConnectWay::Bluetooth,
                    _ => ComputerConnectWay::AsSet,
                };
                let name = known.map_or("", |known| known.name.as_str());
                JobFound::ComputerConnect(ComputerConnectResult { way, name })
            }
            Does::Taps { press: Press::All(_), .. } => JobFound::ComputerPress(ComputerPressResult { pressed: done }),
            Does::Types { .. } => JobFound::ComputerType(ComputerTypeResult { typed: done }),
            Does::Points { .. } => JobFound::ComputerPoint,
            Does::Clicks { .. } => JobFound::ComputerClick(ComputerClickResult { clicked: done }),
            Does::Stirs { .. } => JobFound::ComputerKeepAwake(ComputerKeepAwakeResult { moved: done }),
            Does::Leaves => JobFound::ComputerLeave,
            _ => JobFound::MeetingPress,
        }
    }

    /// For the scenes: a program types a text.
    pub fn typing(options: &Options) -> Self {
        let does = Does::Types { text: Line::of("Hello"), gap_ms: 0, layout: Text::default() };
        Self { does, is_over: false, ..Self::connected(options) }
    }

    /// For the scenes: a program is done, and the computer is still there.
    pub fn connected(options: &Options) -> Self {
        let (role, does) = (options.role(None), Does::Connects);
        let link = Some(Link::Here(Way::Bluetooth));
        Self { role, does, is_over: true, done: 0, way: Way::Bluetooth, link }
    }
}

/// How the device is as a keyboard, for a program.
pub fn now(Now { state, name, program, system }: &Now) -> JobFound<'_> {
    use ComputerReadResultState as Is;
    let of = |way| match way {
        Way::Cable => ComputerConnectWay::Cable,
        Way::Bluetooth => ComputerConnectWay::Bluetooth,
    };
    let (is, way) = match state.map(|state| state.link) {
        None => (Is::Nothing, ComputerConnectWay::AsSet),
        Some(Link::Waits(way)) => (Is::Waits, of(way)),
        Some(Link::Here(way)) => (Is::Connected, of(way)),
        Some(Link::Asleep) => (Is::Asleep, ComputerConnectWay::Cable),
        Some(Link::InUse) => (Is::InUse, ComputerConnectWay::AsSet),
        Some(Link::NoRadio) => (Is::NoBluetooth, ComputerConnectWay::AsSet),
    };
    let lamps = state.map(|State { lamps, .. }| lamps).unwrap_or_default();
    JobFound::ComputerRead(ComputerReadResult {
        state: is,
        way,
        name: name.as_str(),
        num_lock: lamps.num_lock,
        caps_lock: lamps.caps_lock,
        program: if *program == Program::Unknown { "" } else { program.key() },
        system: match system {
            System::Pc => MeetingPressSystem::WindowsOrLinux,
            System::Mac => MeetingPressSystem::Macos,
        },
    })
}

fn stirs(awake: &ComputerKeepAwake) -> Option<Does> {
    let ComputerKeepAwake { every_ms, for_ms, at_least_ms, at_most_ms } = *awake;
    let rests = SHORTEST_REST..=LONGEST_REST;
    let every = match (every_ms, at_least_ms, at_most_ms) {
        (0, 0, 0) => Every::Milliseconds(5_000),
        (SHORTEST_REST.., 0, 0) => Every::Milliseconds(every_ms),
        (0, least, most) if least <= most && rests.contains(&least) && rests.contains(&most) => {
            Every::Between(least, most)
        }
        _ => return None,
    };
    let most_ms = if for_ms == 0 { LONGEST_AWAKE } else { for_ms };
    (most_ms <= LONGEST_AWAKE).then_some(Does::Stirs { every, most_ms })
}

fn presses(press: &ComputerPress<'_>) -> Option<Does> {
    let mut down = Down::default();
    for word in press.keys.split_ascii_whitespace() {
        if let Some(modifier) = modifier(word) {
            down.keyboard.modifiers |= modifier;
        } else if let Some(key) = key(word) {
            down.keyboard.keys.press(key).then_some(())?;
        } else if let Some(media) = media(word) {
            down.media.press(media).then_some(())?;
        } else {
            let mut letters = word.chars();
            let letter = letters.next().filter(|_| letters.as_str().is_empty())?;
            // "T" is the key, and SHIFT has a name of its own.
            let (modifiers, key) = Layout::US.stroke(letter.to_ascii_lowercase())?;
            down.keyboard.modifiers |= modifiers;
            down.keyboard.keys.press(key).then_some(())?;
        }
    }
    let is_allowed = down != Down::default() && press.hold_ms <= LONGEST_HOLD && press.times <= MOST_TIMES;
    is_allowed.then_some(Does::Taps {
        press: Press::All(down),
        keeps: Keeps::All,
        hold_ms: press.hold_ms,
        times: press.times.max(1),
    })
}

const fn button(button: ComputerPointButton) -> Buttons {
    match button {
        ComputerPointButton::Left => Buttons::LEFT,
        ComputerPointButton::Right => Buttons::RIGHT,
        ComputerPointButton::Middle => Buttons::MIDDLE,
    }
}

fn points(point: &ComputerPoint) -> Option<Does> {
    let ComputerPoint { x, y, wheel, .. } = *point;
    let then = match point.then {
        ComputerPointThen::Nothing => Then::Nothing,
        ComputerPointThen::Click => Then::Click,
        ComputerPointThen::ClickTwice => Then::Twice,
        ComputerPointThen::Down => Then::Down,
        ComputerPointThen::Up => Then::Up,
    };
    let is_near = [x, y, wheel].into_iter().all(|way| way.unsigned_abs() <= FARTHEST);
    is_near.then_some(Does::Points { x, y, wheel, buttons: button(point.button), then })
}

fn clicks(click: &ComputerClick) -> Option<Does> {
    let most = match (click.times, click.for_ms) {
        (times @ 1.., 0) => Most::Times(times),
        (0, milliseconds @ 1..=LONGEST_CLICKS) => Most::Milliseconds(milliseconds),
        _ => return None,
    };
    let rate = u8::try_from(click.rate.max(1)).ok().filter(|rate| u32::from(*rate) <= FASTEST)?;
    Some(Does::Clicks { button: button(click.button), rate, most })
}

fn meets(press: &MeetingPress<'_>, options: &Options) -> Option<Does> {
    let program = match press.program {
        "" => options.program,
        name => Program::ALL.iter().copied().find(|program| program.key() == name)?,
    };
    let system = match press.system {
        MeetingPressSystem::AsSet => options.system,
        MeetingPressSystem::WindowsOrLinux => System::Pc,
        MeetingPressSystem::Macos => System::Mac,
    };
    let keys = match press.what {
        MeetingPressWhat::Microphone => Keys::Microphone,
        MeetingPressWhat::Camera => Keys::Camera,
        MeetingPressWhat::Hand => Keys::Hand,
        MeetingPressWhat::Talk => Keys::Talk,
    };
    let (keys, how) = program.press(keys, system)?;
    let keeps = Keeps::All;
    match (press.what, press.hold_ms) {
        (MeetingPressWhat::Talk, for_ms @ 1..=LONGEST_TALK) => Some(Does::Holds { press: keys, keeps, how, for_ms }),
        (MeetingPressWhat::Talk, _) => None,
        _ => Some(Does::Taps { press: keys, keeps, hold_ms: 0, times: 1 }),
    }
}
