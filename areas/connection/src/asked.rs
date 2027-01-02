// SPDX-License-Identifier: GPL-3.0-only

//! What a program asks of this area: to forget somebody, once the person said yes.

use oxiflipper_design::{Content, Icon, Message, Name, Picture, Signal, Text, View};
use oxiflipper_ports::{PEER_NAME, Which};
use oxiflipper_protocol::oxi::{ConnectionForget, JobFound};
use oxiflipper_ui::{Change, End, Ending, Language, Nature, Says, Shown, Stays, Wrong};

use crate::{Next, Work, always::name_or, links::show_not_forgotten, words::*};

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
        let (is_awaited, is_only_for_person) = (self.is_done.is_none(), self.is_done == Some(false));
        Nature { says: Says::Signal(says), end, is_awaited, is_only_for_person, ..Nature::STILL }
    }

    pub fn work(&self) -> Option<Work> {
        self.is_done.is_none().then_some(Work::Forget(self.which))
    }

    pub fn over(&mut self, ending: Ending) -> Next {
        self.is_done = Some(ending == Ending::Done);
        Next::Here(Change::Opened)
    }

    pub fn touch(&mut self, is_ok: bool, is_back: bool) -> Next {
        match self.is_done {
            _ if is_back => Next::Leaves,
            Some(false) if is_ok => {
                self.is_done = None;
                Next::Here(Change::Opened)
            }
            _ => Next::Here(Change::Stay),
        }
    }

    pub fn found(&self) -> JobFound<'static> {
        if self.is_done == Some(true) { JobFound::ConnectionForget } else { JobFound::Unknown }
    }

    pub fn show(&self, to: &mut Shown<'_>, language: Language) {
        let say = |words: Word| words.of(language);
        let ours = if self.which == Which::All { CONNECTION } else { COMPUTER };
        let title = Name(name_or(self.name.as_str(), ours, to.voice()));
        match self.is_done {
            None => {
                let back = Some(say(STOP));
                to.view("forget.going", &View { back, ..View::new(title, Content::Loading(say(FORGETTING))) });
            }
            Some(true) => to.view("forgotten", &View::new(title, message(Icon::Check, say(FORGOTTEN)))),
            Some(false) => show_not_forgotten(title.into(), self.which == Which::All, to, language),
        }
    }

    pub fn scenes(give: &mut dyn FnMut(&'static str, Self)) {
        // While it goes on it only comes from a program that asked for it.
        for is_done in [true, false] {
            let name = Text::of("Pixel da Ana");
            give("by-a-program", Self { which: Which::One(1), name, is_done: Some(is_done) });
        }
    }
}
