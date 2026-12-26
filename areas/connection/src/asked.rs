// SPDX-License-Identifier: GPL-3.0-only

//! What somebody else asks of this area: another area, to free what the person wants to use, and a program, to forget
//! somebody once the person said yes.

use oxiflipper_design::{
    Action, Content, Icon, Line, Message, Name, Picture, Question, Signal, Text, Touch, View, step,
};
use oxiflipper_ports::{PEER_NAME, Which};
use oxiflipper_protocol::oxi::{ConnectionForget, JobFound, ProblemCode};
use oxiflipper_ui::{Answer, Both, Change, End, Ending, Language, Nature, Says, Shown, Wrong, words::common};

use crate::{
    Next, Work,
    words::{COMPUTER, CONNECTION, FORGETTING, KEEP, name_or},
};

const IN_USE: Both = Both("In use", "Em uso");
const USE_HERE: Both = Both("Use here", "Usar aqui");
const STOPPING: Both = Both("Stopping", "Parando");
const FORGOTTEN: Both = Both("Forgotten", "Esquecido");

fn message(icon: Icon, heading: &str) -> Content<'_> {
    Content::Message(Message { picture: Picture::Icon(icon), heading, body: "", progress: None })
}

/// The one question for something that is taken: the cable, Bluetooth, a radio, the pins.
pub(crate) struct InUse {
    who: Line,
    state: State,
}

enum State {
    Asks { selected: usize },
    Frees,
    Failed(ProblemCode),
}

impl InUse {
    pub const fn new(who: Line) -> Self {
        Self { who, state: State::Asks { selected: 0 } }
    }

    pub fn nature(&self) -> Nature {
        let says = match self.state {
            State::Asks { .. } => Says::Nothing,
            State::Frees => Says::Signal(Signal::Working),
            State::Failed(_) => Says::Signal(Signal::Failed),
        };
        Nature {
            says,
            is_awaited: matches!(self.state, State::Frees),
            is_only_for_person: matches!(self.state, State::Asks { selected: 1 }),
            ..Nature::STILL
        }
    }

    pub fn work(&self) -> Option<Work> {
        matches!(self.state, State::Frees).then(|| Work::Free { who: self.who.clone() })
    }

    pub const fn over(&mut self, ending: Ending) -> Next {
        match ending {
            Ending::Done => Next::Gives(Answer::Yes),
            Ending::Failed(code) => {
                self.state = State::Failed(code);
                Next::Here(Change::Opened)
            }
            Ending::Stopped => Next::Leaves,
        }
    }

    pub fn touch(&mut self, touch: Touch, is_ok: bool, is_back: bool) -> Next {
        match self.state {
            State::Asks { selected: 1 } if is_ok => {
                self.state = State::Frees;
                Next::Here(Change::Opened)
            }
            State::Asks { .. } if is_ok || is_back => Next::Leaves,
            State::Asks { selected } => {
                self.state = State::Asks { selected: step(selected, 2, touch) };
                Next::Here(Change::Moved)
            }
            State::Failed(code) if is_back => Next::Gives(Answer::NotDone(code)),
            State::Frees | State::Failed(_) => Next::Here(Change::Stay),
        }
    }

    pub fn show(&self, to: &mut Shown<'_>, language: Language) {
        let say = |words: Both| words.of(language);
        let who = Name(self.who.as_str());
        match self.state {
            State::Asks { selected } => {
                let answers = [Action::press(say(KEEP)), Action::press(say(USE_HERE))];
                let question =
                    Question { icon: Icon::Devices, thing: who, words: "", by: "", answers: &answers, selected };
                to.view("in-use", &View::new(say(IN_USE), Content::Question(question)));
            }
            State::Frees => {
                let back = Some(say(common::STOP));
                to.view("in-use.stopping", &View { back, ..View::new(who, Content::Loading(say(STOPPING))) });
            }
            State::Failed(_) => {
                to.view("in-use.failed", &View::new(who, message(Icon::Warning, say(common::FAILED))));
            }
        }
    }

    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        let with = |state| Self { who: Line::of("claude-pc"), state };
        give("", with(State::Asks { selected: 0 }));
        give("yes", with(State::Asks { selected: 1 }));
        give("", with(State::Frees));
        give("", with(State::Failed(ProblemCode::Failed)));
    }
}

/// A program asked for it, and the person said yes. It is over what they were at, and goes by itself.
pub(crate) struct Forget {
    which: Which,
    name: Text<PEER_NAME>,
    /// None while it goes on.
    is_done: Option<bool>,
}

impl Forget {
    pub fn new(request: &ConnectionForget<'_>) -> Result<Self, Wrong> {
        let which = match request {
            ConnectionForget { all: true, .. } => Which::All,
            ConnectionForget { thing: 0, .. } => return Err(Wrong::value("thing")),
            ConnectionForget { thing, .. } => Which::One(*thing),
        };
        Ok(Self { which, name: Text::whole(request.name).ok_or(Wrong::value("name"))?, is_done: None })
    }

    pub fn nature(&self) -> Nature {
        let (says, end) = match self.is_done {
            None => (Signal::Working, None),
            Some(true) => (Signal::Done, Some(End::Screen(1_000))),
            Some(false) => (Signal::Failed, None),
        };
        Nature { says: Says::Signal(says), end, is_awaited: self.is_done.is_none(), ..Nature::STILL }
    }

    pub fn work(&self) -> Option<Work> {
        self.is_done.is_none().then_some(Work::Forget(self.which))
    }

    pub fn over(&mut self, ending: Ending) -> Next {
        self.is_done = Some(ending == Ending::Done);
        Next::Here(Change::Opened)
    }

    pub fn found(&self) -> JobFound<'static> {
        if self.is_done == Some(true) { JobFound::ConnectionForget } else { JobFound::Unknown }
    }

    pub fn show(&self, to: &mut Shown<'_>, language: Language) {
        let say = |words: Both| words.of(language);
        let ours = if self.which == Which::All { CONNECTION } else { COMPUTER };
        let title = Name(name_or(self.name.as_str(), ours, language));
        match self.is_done {
            None => {
                let back = Some(say(common::STOP));
                to.view("forget.going", &View { back, ..View::new(title, Content::Loading(say(FORGETTING))) });
            }
            Some(true) => to.view("forgotten", &View::new(title, message(Icon::Check, say(FORGOTTEN)))),
            Some(false) => to.view("forget.failed", &View::new(title, message(Icon::Warning, say(common::FAILED)))),
        }
    }

    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        // While it goes on it only comes from a program that asked for it.
        for is_done in [true, false] {
            let name = Text::of("Pixel da Ana");
            give("", Self { which: Which::One(1), name, is_done: Some(is_done) });
        }
    }
}
