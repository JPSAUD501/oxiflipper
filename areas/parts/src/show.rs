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

    pub(crate) fn draw(&self, to: &mut Shown<'_>, sight: &Sight<'_, NoOptions>) {
        let (say, language) = (|words: Both| sight.say(words), sight.language());
        let title = say(self.title(sight));
        let mut show = |name, icon, heading: &str, body: &str, ok: Both, commits: bool| {
            let content = Content::Message(Message { picture: Picture::Icon(icon), heading, body, progress: None });
            let action = Action::press(say(ok));
            let action = Some(if commits { action.commits() } else { action });
            to.view(name, &View { action, ..View::new(title, content) });
        };
        match &self.page {
            Page::Look { .. } | Page::PutBack { restarts: false, .. } => {
                let name = if matches!(self.page, Page::Look { is_after: true }) { "done" } else { "" };
                let name = if matches!(self.page, Page::PutBack { .. }) { "going" } else { name };
                let content = Content::Loading(say(LOOKING));
                to.view(name, &View { back: Some(say(common::STOP)), ..View::new(title, content) });
            }
            Page::Found => {
                let why = self.stands.why(self.here.as_str());
                let heading = say(match why {
                    Why::Missing => MISSING,
                    Why::Damaged => DAMAGED,
                    Why::Older => OLDER,
                    Why::Newer => NEWER,
                    Why::Other => OTHER,
                });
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
                let icon = if why == Why::Missing { Icon::SdCard } else { Icon::Warning };
                show("found", icon, heading, body, ok, false);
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
        }
    }
}
