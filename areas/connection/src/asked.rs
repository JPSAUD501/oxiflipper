// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks of this area: to forget somebody, once the person said yes.

use oxiflipper_ui::Stays;
use oxiflipper_design::{
    Action, Content, Icon, Line, Message, Name, Picture, Question, Signal, Text, Touch, View, step,
};
use oxiflipper_ports::{PEER_NAME, Which};
use oxiflipper_protocol::oxi::{ConnectionForget, JobFound, ProblemCode};
use oxiflipper_ui::{Answer, Both, Change, End, Ending, Language, Nature, Says, Shown, words::common};

use crate::{
    Next, Work,
    words::{COMPUTER, CONNECTION, FORGETTING, KEEP, name_or},
};

const FORGOTTEN: Both = Both("Forgotten", "Esquecido");

fn message(icon: Icon, heading: &str) -> Content<'_> {
    Content::Message(Message { picture: Picture::Icon(icon), heading, body: "", progress: None })
}

/// A program asked for it, and the person said yes. It is over what they were at, and goes by itself.
#[derive(Stays)]
pub(crate) struct Forget {
    which: Which,
    name: Text<PEER_NAME>,
    /// None while it goes on.
    is_done: Option<bool>,
}

impl Forget {
    pub fn new(request: &ConnectionForget<'_>) -> Result<Self, ProblemCode> {
        let which = match request {
            ConnectionForget { all: true, .. } => Which::All,
            ConnectionForget { thing: 0, .. } => return Err(ProblemCode::Invalid),
            ConnectionForget { thing, .. } => Which::One(*thing),
        };
        Ok(Self { which, name: Text::whole(request.name).ok_or(ProblemCode::Invalid)?, is_done: None })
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
