// SPDX-License-Identifier: GPL-3.0-only

//! What each screen looks like.

use oxiflipper_design::{
    Action, Canvas, Content, Icon, Journey, Line, Message, Name, Page as Reading, Picture, Question, Text, View,
};
use oxiflipper_packages::words::{
    BATTERY, COPY_AGAIN, COPY_ALL, DAMAGED as BAD_PACKAGE, DID_NOT_START, INSTALL, NOT_OFF, NOT_WHOLE, NOTHING_CHANGED,
    PLUG_IT, PUT_BACK, TRUST, UNSIGNED,
};
use oxiflipper_ui::{Both, NoOptions, Shown, Sight, words::common};
use oxiflipper_update::Reason;
use oxiflipper_updating::{INSTALLING, draw_on, time_left};

use crate::{
    Offer, Page, Parts, Why, title_of,
    words::{self, *},
    work::ON_THE_WAY,
};

impl Parts {
    /// What the person wanted. Without that, the one thing that is damaged, or the card.
    fn title(&self, sight: &Sight<'_, NoOptions>) -> Both {
        let alone = if self.stands.count == self.stands.here + 1 { self.stands.first.as_str() } else { "" };
        let title = |name: &str| title_of(name, sight.area_of(name));
        title(self.wants.as_str()).or_else(|| title(alone)).unwrap_or(TITLE)
    }

    /// With no more than the part has that the screen is in.
    pub(crate) fn draw(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words: Both| sight.say(words), sight.language());
        match &self.page {
            Page::Look { is_after } => self.looks(if *is_after { "done" } else { "" }, to, sight),
            Page::Found => {
                let why = self.why;
                let heading = say(why.words());
                let (line, number): (Line, Text<16>);
                let (heading, body, ok) = match &self.offer {
                    Offer::Nothing => {
                        line = words::copy(self.here.as_str(), language);
                        (heading, line.as_str(), HOW)
                    }
                    Offer::Broken(Reason::NotWhole) => (say(NOT_WHOLE), say(COPY_ALL), common::TRY_AGAIN),
                    Offer::Broken(_) => (say(BAD_PACKAGE), say(COPY_AGAIN), common::TRY_AGAIN),
                    Offer::Package { other: Some([major, minor, patch]), .. } => {
                        number = Text::from_format(format_args!("{major}.{minor}.{patch}"));
                        line = words::only(number.as_str(), language);
                        (line.as_str(), say(CHANGES), INSTALL)
                    }
                    Offer::Package { .. } if matches!(why, Why::Older | Why::Newer) => {
                        line = words::versions(self.stands.number.as_str(), self.here.as_str(), language);
                        (heading, line.as_str(), PUT_BACK)
                    }
                    Offer::Package { .. } => (heading, say(RESTARTS), PUT_BACK),
                };
                Says { picture: why.icon(), heading, body, ok, commits: false }.show(
                    "found",
                    self.title(sight),
                    to,
                    sight,
                );
            }
            _ => {}
        }
    }

    fn looks(&self, name: &'static str, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let content = Content::Loading(sight.say(LOOKING));
        to.view(
            name,
            &View { back: Some(sight.say(common::STOP)), ..View::new(sight.say(self.title(sight)), content) },
        );
    }

    pub(crate) fn draw_bare(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words: Both| sight.say(words), sight.language());
        let mut show = |name, picture, heading: &str, body: &str, ok: Both, commits: bool| {
            Says { picture, heading, body, ok, commits }.show(name, self.title(sight), to, sight);
        };
        match &self.page {
            Page::Seek { is_after } => self.looks(if *is_after { "done" } else { "" }, to, sight),
            Page::PutBack { restarts: false, .. } => self.looks("going", to, sight),
            Page::Lacks => {
                let line: Line;
                let (body, ok) = match &self.offer {
                    Offer::Package { .. } => (say(RESTARTS), PUT_BACK),
                    Offer::Broken(_) => (say(COPY_ALL), common::TRY_AGAIN),
                    Offer::Nothing => {
                        line = words::copy(self.here.as_str(), language);
                        (line.as_str(), HOW)
                    }
                };
                let heading = if matches!(self.offer, Offer::Broken(_)) { NOT_WHOLE } else { self.why.words() };
                show("found", self.why.icon(), say(heading), body, ok, false);
            }
            Page::How { scroll } => {
                let text = words::how(self.here.as_str(), language);
                let content = Content::Page(Reading::new(text.as_str(), scroll));
                let action = Some(Action::press(say(LOOK_AGAIN)));
                to.view("how", &View { action, ..View::new(say(HOW), content) });
            }
            Page::Ask { selected } => {
                let Offer::Package { name, other, .. } = &self.offer else { return };
                let yes = if other.is_some() { INSTALL } else { PUT_BACK };
                let answers = [Action::press(say(common::NO)), Action::press(say(yes)).commits()];
                let question = Question {
                    icon: Icon::Shield,
                    thing: Name(name.as_str()),
                    words: say(UNSIGNED),
                    by: "",
                    answers: &answers,
                    selected: *selected,
                };
                to.view("ask", &View::new(say(TRUST), Content::Question(question)));
            }
            Page::PutBack { .. } => {
                // The same picture as that of the updater, which goes on with it.
                let (heading, left) = (say(INSTALLING), time_left(ON_THE_WAY, language));
                let draw = |canvas: &mut Canvas<'_>| draw_on(canvas, heading, left.as_str(), ON_THE_WAY.bar, language);
                let content = Content::Journey(Journey { heading, body: say(NOT_OFF), percent: ON_THE_WAY.bar });
                to.view("restart", &View { drawn: Some(&draw), ..View::new("", content) });
            }
            Page::Battery => show("battery", Icon::Power, say(BATTERY), say(PLUG_IT), common::TRY_AGAIN, true),
            Page::InUse => show("in-use", Icon::SdCard, say(IN_USE), say(LET_GO), common::TRY_AGAIN, false),
            Page::AllHere { refused } => {
                let ok = if self.wants.as_str().is_empty() { common::CLOSE } else { common::OPEN };
                show(
                    "all",
                    Icon::Check,
                    say(ALL_HERE),
                    refused.as_ref().map_or(say(CAN_OPEN), |words| words.of(language)),
                    ok,
                    false,
                );
            }
            Page::NotBack(reason) => {
                let (heading, body) = match reason {
                    None => (DAMAGED_AGAIN, TRY_ANOTHER),
                    Some(Reason::NotWhole) => (NOT_WHOLE, COPY_ALL),
                    Some(Reason::Damaged) => (BAD_PACKAGE, COPY_AGAIN),
                    Some(Reason::CardRead | Reason::CardWrite) => (NOT_BACK, TRY_ANOTHER),
                    Some(_) => (NOT_BACK, COPY_AGAIN),
                };
                show("failed", Icon::Warning, say(heading), say(body), common::TRY_AGAIN, false);
            }
            Page::NotRestarted => {
                let (heading, body) = (say(DID_NOT_START), say(NOTHING_CHANGED));
                show("restart.failed", Icon::Warning, heading, body, common::TRY_AGAIN, false);
            }
            Page::Look { .. } | Page::Found => {}
        }
    }
}

/// A screen that says one thing, and what to do about it.
struct Says<'a> {
    picture: Icon,
    heading: &'a str,
    body: &'a str,
    ok: Both,
    /// What is done is not undone with Back.
    commits: bool,
}

impl Says<'_> {
    fn show(self, name: &'static str, title: Both, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let Self { picture, heading, body, ok, commits } = self;
        let content = Content::Message(Message { picture: Picture::Icon(picture), heading, body, progress: None });
        let action = Action::press(sight.say(ok));
        let action = Some(if commits { action.commits() } else { action });
        to.view(name, &View { action, ..View::new(sight.say(title), content) });
    }
}

impl Why {
    const fn words(self) -> Both {
        match self {
            Self::Missing => MISSING,
            Self::Damaged => DAMAGED,
            Self::Older => OLDER,
            Self::Newer => NEWER,
            Self::Other => OTHER,
        }
    }

    fn icon(self) -> Icon {
        if self == Self::Missing { Icon::SdCard } else { Icon::Warning }
    }
}
