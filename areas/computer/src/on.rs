// SPDX-License-Identifier: GPL-3.0-only

//! A remote while it is on, and what comes over it: nobody is there yet, the link was lost, which program for meetings.

use oxiflipper_design::{
    Action, Content, Detail, Fact, Icon, Key, List, Message, Name, Page, Picture, Row, Scroll, Signal, Text, Touch,
    Value, View, step,
};
use oxiflipper_hid::Modifiers;
use oxiflipper_ports::computer::{Link, Role, State, Way};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{
    Around, Both, Change, Choice, End, Ending, Nature, Says, Shared, Shown, Sight, Stays, Step, Told, words::common,
};

use crate::{
    Remote,
    meeting::{self, Program},
    pad::{Asks, Pad},
    settings::{Awake, BLUETOOTH, Button, CABLE, Options, System, turned},
    typing::Typing,
    work::{Does, Every, Found, Keeps, Known, Most, Speed, Work},
};

const CONNECTING: Both = Both("Connecting", "Conectando");
const HELP: Both = Both("Help", "Ajuda");
const START: Both = Both("Start", "Começar");
const WAITING_HELP: Both = Both(
    "1. On the PC or phone, open the settings of Bluetooth and choose the name on this display.\n2. If the name is \
     there and does not connect, forget it there. Then forget that device here, in Connection, and choose the name \
     again.\n3. With a cable: use one that also carries data.",
    "1. No PC ou celular, abra os ajustes de Bluetooth e escolha o nome que está nesta tela.\n2. Se o nome aparece e \
     não conecta, esqueça ele lá. Depois esqueça o aparelho aqui, em Conexão, e escolha o nome de novo.\n3. Com cabo: \
     use um que também passe dados.",
);

#[derive(Clone, Stays)]
pub struct On {
    pub remote: Remote,
    doing: Doing,
    over: Over,
    role: Role,
    /// How the computer is there, or how it can come.
    way: Way,
    /// It is there, or was a moment ago.
    is_here: bool,
    /// The dolphin was told that this remote was used.
    is_counted: bool,
    chosen: Chosen,
}

#[derive(Clone, Stays)]
#[allow(clippy::large_enum_variant, reason = "there is no heap to put the keyboard in")]
enum Doing {
    Pad(Pad),
    Typing(Typing),
    Awake {
        selected: usize,
    },
    /// The pointer moves now and then.
    Stirs,
    Clicker {
        is_on: bool,
        pressed: Option<Key>,
    },
}

/// What is over the remote.
#[derive(Clone, Stays)]
enum Over {
    Nothing,
    /// The device looks who is there.
    Connecting,
    /// Nobody is there.
    Waiting {
        is_lost: bool,
    },
    /// The computer on the cable sleeps.
    Asleep {
        /// The person asked it to wake up.
        is_asked: bool,
    },
    Help {
        scroll: Scroll,
        is_lost: bool,
    },
    /// Something has to come to its end first. The remote then goes on by itself.
    InUse,
    NoRadio,
    Programs {
        selected: usize,
    },
    MeetingHelp(Scroll),
}

/// What the work needs of the options. The work is asked for without them.
#[derive(Clone, Copy, Stays)]
struct Chosen {
    program: Program,
    system: System,
    speed: Speed,
    every: Every,
    rate: u8,
    button: Button,
}

impl Chosen {
    fn of(options: &Options) -> Self {
        Self {
            program: options.program,
            system: options.system,
            speed: options.speed.of_work(),
            every: options.every(),
            rate: options.click_rate.get() as u8,
            button: options.click_button,
        }
    }

    const fn meeting(self) -> (Program, System) {
        (self.program, self.system)
    }

    fn has_program(self) -> bool {
        self.program.is_on(self.system)
    }

    /// The rows of the list of programs, between the system and the help.
    fn programs(self) -> usize {
        Program::on(self.system).count()
    }

    /// The row of the program in use, or else of the first one.
    fn row(self) -> usize {
        1 + Program::on(self.system).position(|program| program == self.program).unwrap_or(0)
    }
}

impl On {
    pub fn new(remote: Remote, options: &Options) -> Self {
        let doing = match remote {
            Remote::Keyboard | Remote::Numbers => Doing::Typing(Typing::new(remote, 0)),
            Remote::Awake => Doing::Awake { selected: 0 },
            Remote::Clicker => Doing::Clicker { is_on: false, pressed: None },
            _ => Doing::Pad(Pad::new(remote)),
        };
        let (role, chosen) = (options.role(None), Chosen::of(options));
        let way = role.way.unwrap_or(Way::Bluetooth);
        Self { remote, doing, over: Over::Connecting, role, way, is_here: false, is_counted: false, chosen }
    }

    fn is_open(&self) -> bool {
        matches!(self.over, Over::Nothing)
    }

    pub fn nature(&self) -> Nature {
        let says = match (&self.over, &self.doing) {
            (Over::Connecting | Over::Waiting { is_lost: false }, _) => Says::Signal(Signal::Working),
            (Over::Asleep { is_asked: true }, _) => Says::Signal(Signal::Sending),
            (Over::Waiting { is_lost: true } | Over::Asleep { is_asked: false }, _) => Says::Signal(Signal::Attention),
            (Over::Nothing, Doing::Stirs | Doing::Clicker { is_on: true, .. }) => Says::Signal(Signal::Sending),
            (Over::Nothing, Doing::Pad(pad)) if pad.is_held() => Says::SendingWhileHeld,
            (Over::Nothing, Doing::Typing(typing)) if typing.is_held() => Says::SendingWhileHeld,
            _ => Says::Nothing,
        };
        let has_mark = match &self.doing {
            Doing::Pad(pad) => pad.has_mark(),
            Doing::Clicker { pressed, .. } => pressed.is_some(),
            _ => false,
        };
        let is_kept = matches!((&self.over, &self.doing), (Over::Nothing, Doing::Pad(pad)) if pad.keeps());
        // Who has the remote sees that a computer is there, also when nothing on the screen moves.
        let is_there = self.is_open() && self.way == Way::Bluetooth;
        let keeps = if is_kept { Some(Signal::Sending) } else { is_there.then_some(Signal::Working) };
        let end = (self.is_open() && has_mark).then_some(End::Mark(200));
        let is_meeting = matches!(self.over, Over::Connecting | Over::Waiting { .. });
        Nature { says, end, keeps, is_meeting, ..Nature::STILL }
    }

    pub fn show(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>, known: Option<&Known>) {
        let title = Name(sight.say(self.remote.words()));
        match &self.over {
            Over::Nothing => self.show_open(to, sight),
            Over::Connecting => {
                to.view(self.remote.key(), &View::new(title, Content::Loading(sight.say(CONNECTING))));
            }
            Over::Waiting { is_lost } => {
                let other = match self.way {
                    Way::Cable => BLUETOOTH,
                    Way::Bluetooth => CABLE,
                };
                waiting(sight, self.remote.words(), known, self.way, *is_lost, &mut |view| {
                    let right = Some(Action::press(sight.say(other)));
                    to.view("waiting", &View { right, more: Some(sight.say(HELP)), ..*view });
                });
            }
            Over::Asleep { is_asked } => asleep(sight, self.remote.words(), *is_asked, &mut |view| {
                let right = Some(Action::press(sight.say(BLUETOOTH)));
                let wakes = Action::press(sight.say(Both("Wake", "Acordar"))).sends();
                let action = (!is_asked).then_some(wakes);
                to.view(if *is_asked { "waking" } else { "asleep" }, &View { action, right, ..*view });
            }),
            Over::Help { scroll, .. } => {
                let page = Page::new(sight.say(WAITING_HELP), scroll);
                to.view("waiting.help", &View::new(sight.say(HELP), Content::Page(page)));
            }
            Over::InUse => {
                let is_cable = self.way == Way::Cable;
                let message = Message {
                    picture: Picture::Icon(if is_cable { Icon::Usb } else { Icon::Bluetooth }),
                    heading: sight.say(if is_cable { Shared::Cable } else { Shared::Bluetooth }.is_in_use()),
                    body: sight.say(Both("You go on when it ends", "Você continua quando terminar")),
                    progress: None,
                };
                let right = Some(Action::press(sight.say(if is_cable { BLUETOOTH } else { CABLE })));
                to.view("in-use", &View { right, ..View::new(title, Content::Message(message)) });
            }
            Over::NoRadio => {
                let message = Message {
                    picture: Picture::Icon(Icon::Bluetooth),
                    heading: sight.say(Both("No Bluetooth", "Sem Bluetooth")),
                    body: sight.say(Both("It works by cable", "Funciona pelo cabo")),
                    progress: None,
                };
                let action = Some(Action::press(sight.say(CABLE)));
                to.view("no-radio", &View { action, ..View::new(title, Content::Message(message)) });
            }
            Over::Programs { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let program = at.checked_sub(1).and_then(|at| Program::on(sight.options.system).nth(at));
                    show(match program {
                        _ if at == 0 => {
                            let now = sight.say(sight.options.system.words());
                            Row::new(sight.say(crate::SYSTEM), Action::press(sight.say(common::CHANGE)))
                                .detail(Detail::Choice(now.into()))
                        }
                        Some(program) => {
                            let name = Name(sight.say(program.words()));
                            let row = Row::new(name, Action::press(sight.say(common::USE)));
                            row.detail(Detail::Chosen(program == sight.options.program))
                        }
                        None => Row::new(sight.say(HELP), Action::press(sight.say(common::OPEN))).detail(Detail::More),
                    });
                };
                let count = Program::on(sight.options.system).count() + 2;
                let list = List { count, selected: *selected, row: &row, empty: None };
                to.view("meeting.program", &View::new(sight.say(meeting::PROGRAM), Content::List(list)));
            }
            Over::MeetingHelp(scroll) => {
                let general = sight.say(meeting::HELP);
                let text = match sight.options.program.help() {
                    Some(help) => Text::<800>::from_format(format_args!("{}\n{general}", sight.say(help))),
                    None => Text::of(general),
                };
                let page = Page::new(text.as_str(), scroll);
                to.view("meeting.help", &View::new(sight.say(HELP), Content::Page(page)));
            }
        }
    }

    fn show_open(&self, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let options = sight.options;
        let title = Name(sight.say(self.remote.words()));
        match &self.doing {
            Doing::Pad(pad) => pad.show(to, sight, self.chosen.meeting()),
            Doing::Typing(typing) => typing.show(to, sight),
            Doing::Awake { selected } => {
                let row = |at: usize, show: &mut dyn FnMut(Row<'_>)| {
                    let change = |words| Row::new(sight.say(words), Action::press(sight.say(common::CHANGE)));
                    let minutes = |number: i32| Text::<8>::from_format(format_args!("{number} min"));
                    match at {
                        0 => show(Row::of(Action::press(sight.say(START)).sends())),
                        1 => {
                            let every = sight.say(options.awake.words());
                            show(change(crate::EVERY).detail(Detail::Choice(every.into())));
                        }
                        2 => {
                            let least = minutes(options.awake_least.get());
                            show(change(crate::AT_LEAST).detail(Detail::Choice(least.as_str().into())));
                        }
                        _ => {
                            let most = minutes(options.awake_most.get());
                            show(change(crate::AT_MOST).detail(Detail::Choice(most.as_str().into())));
                        }
                    }
                };
                let list = List { count: awake_rows(options), selected: *selected, row: &row, empty: None };
                to.view("awake", &View::new(title, Content::Menu(list)));
            }
            Doing::Stirs => {
                let moves = sight.say(Both("Moves the mouse every", "Mexe o mouse a cada"));
                let body = match options.every() {
                    Every::Milliseconds(_) => {
                        Text::<48>::from_format(format_args!("{moves} {}", sight.say(options.awake.words())))
                    }
                    Every::Between(least, most) => match (least / 60_000, most / 60_000) {
                        (least, most) if least == most => Text::from_format(format_args!("{moves} {least}\u{a0}min")),
                        (least, most) => {
                            let to = sight.say(Both("to", "a"));
                            Text::from_format(format_args!("{moves} {least} {to} {most}\u{a0}min"))
                        }
                    },
                };
                let message = Message {
                    picture: Picture::Emitting(Icon::Mouse),
                    heading: sight.say(Both("The PC stays awake", "O PC não dorme")),
                    body: body.as_str(),
                    progress: None,
                };
                let back = Some(sight.say(common::STOP));
                to.view("awake.on", &View { back, ..View::new(title, Content::Message(message)) });
            }
            Doing::Clicker { is_on, pressed } => {
                let rate = options.click_rate.get();
                let state = match is_on {
                    true => Both("Clicking", "Clicando"),
                    false if rate == 100 => Both("The fastest", "O mais rápido"),
                    false => Both("Stopped", "Parado"),
                };
                let button = Fact::new(sight.say(crate::BUTTON), sight.say(options.click_button.words()));
                let number = Text::<4>::from_format(format_args!("{rate}"));
                let value = Value {
                    number: number.as_str(),
                    facts: &[Fact::new(sight.say(crate::A_SECOND), ""), Fact { sideways: true, ..button }],
                    state: sight.say(state),
                    is_off: false,
                    sends: *is_on,
                    pressed: *pressed,
                };
                let action = Action::press(sight.say(if *is_on { common::STOP } else { START }));
                let action = Some(if *is_on { action } else { action.sends() });
                let back = is_on.then(|| sight.say(common::STOP));
                to.view("clicker", &View { action, back, ..View::new(title, Content::Value(value)) });
            }
        }
    }

    /// None is for leaving it.
    pub fn touch(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Option<Step> {
        let is_back = touch == Touch::Press(Key::Back);
        let step = match &mut self.over {
            Over::Nothing => return self.touch_open(touch, is_ok, around),
            _ if is_back => return self.back(),
            Over::Connecting => Change::Stay,
            Over::Asleep { is_asked } if is_ok && !*is_asked => {
                *is_asked = true;
                Change::Opened
            }
            Over::Waiting { .. } | Over::Asleep { .. } | Over::InUse if touch == Touch::Press(Key::Right) => {
                self.takes(if self.way == Way::Cable { Way::Bluetooth } else { Way::Cable });
                self.over = Over::Waiting { is_lost: false };
                Change::Keys
            }
            Over::Waiting { is_lost } if touch == Touch::Press(Key::Down) => {
                self.over = Over::Help { scroll: Scroll::default(), is_lost: *is_lost };
                Change::Opened
            }
            Over::Waiting { .. } | Over::Asleep { .. } => Change::Stay,
            Over::Help { scroll, .. } | Over::MeetingHelp(scroll) => {
                scroll.touch(touch);
                Change::Stay
            }
            Over::NoRadio if is_ok => {
                self.takes(Way::Cable);
                self.over = Over::Connecting;
                Change::Opened
            }
            Over::InUse | Over::NoRadio => Change::Stay,
            Over::Programs { selected } => {
                let options = &mut *around.options;
                let (at, last) = (*selected, self.chosen.programs() + 1);
                let sideways = matches!(touch, Touch::Press(Key::Left | Key::Right));
                if at == 0 && (is_ok || sideways) {
                    options.system = turned(options.system, false);
                    if options.program != Program::Unknown && !options.program.is_on(options.system) {
                        options.program = Program::GoogleMeet;
                    }
                } else if is_ok && at == last {
                    self.over = Over::MeetingHelp(Scroll::default());
                    return Some(Change::Opened.into());
                } else if is_ok {
                    if let Some(program) = Program::on(options.system).nth(at - 1) {
                        if program != options.program {
                            // Its microphone is another one.
                            self.doing = Doing::Pad(Pad::new(self.remote));
                        }
                        options.program = program;
                    }
                    self.over = Over::Nothing;
                    self.chosen = Chosen::of(options);
                    return Some(Change::Returned.into());
                } else {
                    *selected = step(at, last + 1, touch);
                }
                self.chosen = Chosen::of(options);
                Change::Moved
            }
        };
        Some(step.into())
    }

    /// One step back from what is over the remote.
    fn back(&mut self) -> Option<Step> {
        self.over = match self.over {
            Over::Help { is_lost, .. } => Over::Waiting { is_lost },
            Over::MeetingHelp(_) => Over::Programs { selected: self.chosen.programs() + 1 },
            Over::Programs { .. } if self.chosen.has_program() => Over::Nothing,
            _ => return None,
        };
        Some(Change::Returned.into())
    }

    /// This way, for this time only.
    fn takes(&mut self, way: Way) {
        (self.way, self.role.way, self.is_here) = (way, Some(way), false);
    }

    fn touch_open(&mut self, touch: Touch, is_ok: bool, around: &mut Around<'_, '_, Options>) -> Option<Step> {
        let (turn, now) = (around.settings().turn, around.now);
        let options = &mut *around.options;
        let is_back = touch == Touch::Press(Key::Back);
        let change = match &mut self.doing {
            Doing::Pad(pad) => match pad.touch(touch, is_ok, self.chosen.meeting(), now) {
                Asks::Here(change) => change,
                Asks::Programs => {
                    self.over = Over::Programs { selected: self.chosen.row() };
                    Change::Opened
                }
                Asks::Leaves => return None,
            },
            Doing::Typing(typing) => typing.touch(touch, is_ok, turn)?,
            _ if is_back => return None,
            Doing::Awake { selected: 0 } if is_ok => {
                self.doing = Doing::Stirs;
                Change::Opened
            }
            Doing::Awake { selected } => {
                let by = match touch {
                    _ if is_ok => 1,
                    Touch::Press(Key::Right) | Touch::Repeat(Key::Right) => 1,
                    Touch::Press(Key::Left) | Touch::Repeat(Key::Left) => -1,
                    _ => {
                        *selected = step(*selected, awake_rows(options), touch);
                        return Some(Change::Moved.into());
                    }
                };
                let (least, most) = (&mut options.awake_least, &mut options.awake_most);
                match *selected {
                    1 if !matches!(touch, Touch::Repeat(_)) => options.awake = turned(options.awake, by < 0),
                    // Neither passes the other one.
                    2 if by < 0 || least.get() < most.get() => *least = least.step(by),
                    3 if by > 0 || least.get() < most.get() => *most = most.step(by),
                    _ => return Some(Change::Stay.into()),
                }
                Change::Moved
            }
            Doing::Stirs => Change::Stay,
            Doing::Clicker { is_on, pressed } => match touch {
                _ if is_ok => {
                    *pressed = None;
                    *is_on = !*is_on;
                    Change::Keys
                }
                Touch::Press(key @ (Key::Up | Key::Down)) | Touch::Repeat(key @ (Key::Up | Key::Down)) => {
                    *pressed = Some(key);
                    options.click_rate = options.click_rate.step(if key == Key::Up { 1 } else { -1 });
                    Change::Moved
                }
                Touch::Press(key @ (Key::Left | Key::Right)) => {
                    *pressed = None;
                    options.click_button = turned(options.click_button, key == Key::Left);
                    Change::Moved
                }
                _ => Change::Stay,
            },
        };
        self.chosen = Chosen::of(options);
        Some(change.into())
    }

    /// The mark of the last key goes.
    pub fn end(&mut self) -> Change {
        match &mut self.doing {
            Doing::Pad(pad) => _ = pad.stop(),
            Doing::Clicker { pressed, .. } => *pressed = None,
            _ => {}
        }
        Change::Stay
    }

    /// Ends what goes on. None is for leaving it, when that is only that it is there.
    pub fn stop(&mut self) -> Option<Change> {
        if !self.is_open() {
            return None;
        }
        let before = self.work();
        let change = match &mut self.doing {
            Doing::Pad(pad) => pad.stop().then_some(Change::Moved),
            Doing::Typing(typing) => typing.stop().then_some(Change::Moved),
            Doing::Awake { .. } => None,
            Doing::Stirs => {
                self.doing = Doing::Awake { selected: 0 };
                Some(Change::Returned)
            }
            Doing::Clicker { is_on, pressed } => {
                *pressed = None;
                core::mem::take(is_on).then_some(Change::Keys)
            }
        };
        // When only the mark of a key went, the link goes on.
        change.filter(|_| self.work() != before)
    }

    pub fn work(&self) -> Option<Work> {
        let does = match (&self.over, &self.doing) {
            // It cannot be there while the person says what to do.
            (Over::NoRadio, _) => return None,
            (Over::Asleep { is_asked: true }, _) => Does::Connects,
            (Over::Nothing, Doing::Pad(pad)) => pad.does(self.chosen.meeting(), self.chosen.speed),
            (Over::Nothing, Doing::Typing(typing)) => typing.does(),
            (Over::Nothing, Doing::Stirs) => Does::Stirs { every: self.chosen.every, most_ms: 0 },
            (Over::Nothing, Doing::Clicker { is_on: true, .. }) => {
                Does::Clicks { button: self.chosen.button.buttons(), rate: self.chosen.rate, most: Most::NoEnd }
            }
            _ => Does::Waits { keeps: Keeps::keys(Modifiers::NONE) },
        };
        Some(Work { role: self.role, does })
    }

    /// It looks from the start who is there. A pause under another screen is no lost link.
    pub fn begins(&mut self) {
        self.is_here = false;
    }

    pub fn heard(&mut self, work: &Work, told: Told<Found>, options: &Options) -> Change {
        let before = core::mem::replace(&mut self.chosen, Chosen::of(options));
        let is_other = self.remote == Remote::Meeting && before.meeting() != self.chosen.meeting();
        let change = match told {
            Told::Found(Found::State(state)) => self.is(state),
            Told::Found(Found::Known(known)) => match &mut self.doing {
                Doing::Typing(typing) => match typing.knows(known.signs) {
                    true => Change::Keys,
                    false => Change::Stay,
                },
                _ => Change::Stay,
            },
            Told::Found(Found::LetGo) => match self.lets_go() {
                true => Change::Keys,
                false => Change::Stay,
            },
            Told::Over(Ending::Failed(ProblemCode::NotFound)) => {
                self.leave_all();
                self.over = Over::Waiting { is_lost: true };
                Change::Opened
            }
            Told::Over(Ending::Failed(ProblemCode::Busy)) => {
                self.leave_all();
                self.over = Over::InUse;
                Change::Opened
            }
            Told::Over(_) => {
                match &mut self.doing {
                    Doing::Pad(pad) => pad.is_over(&work.does),
                    Doing::Typing(typing) => typing.is_over(),
                    _ => {}
                }
                Change::Stay
            }
            Told::Found(Found::Now(_)) | Told::Progress { .. } => Change::Stay,
        };
        // The keys are for another program from here on, and no picture said so yet.
        if is_other && change == Change::Stay { Change::Keys } else { change }
    }

    fn is(&mut self, State { link, lamps }: State) -> Change {
        let was_here = core::mem::replace(&mut self.is_here, matches!(link, Link::Here(_)));
        let over = match link {
            Link::Here(way) => {
                self.way = way;
                let is_shown = match &mut self.doing {
                    Doing::Typing(typing) => typing.set_num_lock(lamps.num_lock),
                    _ => false,
                };
                match self.over {
                    Over::Nothing if is_shown => return Change::Progress,
                    Over::Nothing | Over::Programs { .. } | Over::MeetingHelp(_) => return Change::Stay,
                    _ if self.remote == Remote::Meeting && !self.chosen.has_program() => {
                        Over::Programs { selected: self.chosen.row() }
                    }
                    _ => Over::Nothing,
                }
            }
            Link::Waits(way) => {
                let is_same = way == self.way;
                self.way = way;
                self.leave_all();
                match self.over {
                    Over::Help { .. } => return Change::Stay,
                    Over::Waiting { .. } if is_same && !was_here => return Change::Stay,
                    _ => Over::Waiting { is_lost: was_here },
                }
            }
            Link::Asleep => {
                self.way = Way::Cable;
                self.leave_all();
                match self.over {
                    Over::Asleep { .. } => return Change::Stay,
                    _ => Over::Asleep { is_asked: false },
                }
            }
            Link::InUse | Link::NoRadio => {
                self.leave_all();
                if link == Link::InUse { Over::InUse } else { Over::NoRadio }
            }
        };
        self.over = over;
        Change::Opened
    }

    /// Nothing is down on a computer that is not there, and nothing goes on by itself when it is back.
    fn leave_all(&mut self) {
        self.lets_go();
        match &mut self.doing {
            Doing::Pad(pad) => pad.is_gone(),
            Doing::Typing(_) | Doing::Awake { .. } => {}
            Doing::Stirs => self.doing = Doing::Awake { selected: 0 },
            Doing::Clicker { is_on, .. } => *is_on = false,
        }
    }

    fn lets_go(&mut self) -> bool {
        match &mut self.doing {
            Doing::Pad(pad) => pad.let_go(),
            Doing::Typing(typing) => typing.let_go(),
            _ => false,
        }
    }

    /// Whether somebody is there for the first time since this remote is open.
    pub fn is_first_time(&mut self) -> bool {
        self.is_here && !core::mem::replace(&mut self.is_counted, true)
    }

    /// For the scenes: with somebody there.
    pub fn here(self) -> Self {
        Self { over: Over::Nothing, is_here: true, ..self }
    }

    fn with(self, over: Over) -> Self {
        Self { over, ..self }
    }
}

fn awake_rows(options: &Options) -> usize {
    if options.awake == Awake::Random { 4 } else { 2 }
}

/// Nobody is there: how the computer or the phone can come.
pub fn waiting(
    sight: &Sight<'_, Options>,
    what: Both,
    known: Option<&Known>,
    way: Way,
    is_lost: bool,
    show: &mut dyn FnMut(&View<'_>),
) {
    let name = known.map_or("", |known| known.name.as_str());
    let (picture, heading, body) = match way {
        // The name is what the person looks for over there.
        Way::Bluetooth => (Picture::Receiving(Icon::Bluetooth), name, common::CHOOSE_IN_BLUETOOTH),
        Way::Cable => (
            Picture::Icon(Icon::Usb),
            sight.say(Both("Plug in the cable", "Ligue o cabo")),
            Both("On the PC or phone", "No PC ou celular"),
        ),
    };
    let (heading, body) = match is_lost {
        true => (
            sight.say(Both("Connection lost", "Conexão perdida")),
            Both("It goes on when it is back", "Continua quando voltar"),
        ),
        false => (heading, body),
    };
    let message = Message { picture, heading, body: sight.say(body), progress: None };
    show(&View::new(Name(sight.say(what)), Content::Message(message)));
}

/// The computer on the cable sleeps, or was asked to wake up.
pub fn asleep(sight: &Sight<'_, Options>, what: Both, is_asked: bool, show: &mut dyn FnMut(&View<'_>)) {
    let (heading, body) = match is_asked {
        // It never says that it will not.
        true => (
            Both("Waking it up", "Acordando"),
            Both("If it stays off, use its own keys", "Se não ligar, use as teclas dele"),
        ),
        false => (Both("It is asleep", "Está dormindo"), Both("The PC on the cable", "O PC que está no cabo")),
    };
    let picture = Picture::Icon(Icon::Computer);
    let message = Message { picture, heading: sight.say(heading), body: sight.say(body), progress: None };
    show(&View::new(Name(sight.say(what)), Content::Message(message)));
}

pub fn scenes(options: &Options, give: &mut dyn FnMut(&'static str, On)) {
    let on = |remote| On::new(remote, options).here();
    let pad = |remote, pad: Pad| On { doing: Doing::Pad(pad), ..on(remote) };
    for remote in Remote::ALL.iter().copied() {
        if matches!(remote, Remote::Keyboard) {
            let signs = (b' '..=b'~').fold(0, |all, sign| all | 1u128 << sign);
            give("", On { doing: Doing::Typing(Typing::new(remote, signs)), ..on(remote) });
        } else if remote != Remote::Meeting {
            give("", on(remote));
        }
    }
    give("connecting", On::new(Remote::Slides, options));
    give("", On { doing: Doing::Stirs, ..on(Remote::Awake) });
    give("on", On { doing: Doing::Clicker { is_on: true, pressed: None }, ..on(Remote::Clicker) });
    let mouse = Pad::new(Remote::Mouse);
    give("buttons", pad(Remote::Mouse, mouse.clone().after(false, true)));
    give("dragging", pad(Remote::Mouse, mouse.dragging()));
    let meeting = Pad::new(Remote::Meeting);
    for (words, program, is_on, is_more) in [
        ("", Program::GoogleMeet, false, false),
        ("on", Program::GoogleMeet, true, false),
        ("more", Program::GoogleMeet, false, true),
        ("more-on", Program::GoogleMeet, true, true),
        ("no-hand", Program::Signal, false, false),
        ("volume", Program::SlackHuddle, false, false),
    ] {
        let on = pad(Remote::Meeting, meeting.clone().after(is_on, is_more));
        give(words, On { chosen: Chosen { program, ..on.chosen }, ..on });
    }
    let waiting = |way, is_lost| On { way, ..on(Remote::Slides).with(Over::Waiting { is_lost }) };
    give("bluetooth", waiting(Way::Bluetooth, false));
    give("cable", waiting(Way::Cable, false));
    give("lost", waiting(Way::Bluetooth, true));
    give("", on(Remote::Slides).with(Over::Asleep { is_asked: false }));
    give("", on(Remote::Slides).with(Over::Asleep { is_asked: true }));
    give("", on(Remote::Slides).with(Over::Help { scroll: Scroll::default(), is_lost: false }));
    give("", on(Remote::Slides).with(Over::InUse));
    give("", on(Remote::Slides).with(Over::NoRadio));
    give("", on(Remote::Meeting).with(Over::Programs { selected: 1 }));
    give("", on(Remote::Meeting).with(Over::MeetingHelp(Scroll::default())));
}
