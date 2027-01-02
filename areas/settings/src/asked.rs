// SPDX-License-Identifier: GPL-3.0-only

//! A question before something that does not come back, for the person here and for one that a program asked for.

use oxiflipper_design::{Action, Content, Icon, Name, Question, View};
use oxiflipper_ui::{Shown, Voice, words::Spoken};

use crate::{
    always::*,
    say::{self, Short, short},
};

pub(crate) struct Asked<W: 'static> {
    pub title: W,
    pub icon: Icon,
    pub no: W,
    pub yes: W,
}

pub(crate) static FORMATS: Asked<Always> = Asked { title: FORMAT_FOR_GOOD, icon: Icon::SdCard, no: KEEP, yes: FORMAT };
pub(crate) static RESETS: Asked<Always> = Asked { title: RESET_THEM, icon: Icon::Warning, no: KEEP, yes: RESET_SHORT };
pub(crate) static WIPES: Asked<Always> = Asked { title: FOR_GOOD, icon: Icon::Trash, no: KEEP, yes: DELETE_ALL };

/// What a question is about, and who wants it when that is a program.
#[derive(Default)]
pub(crate) struct Over<'a> {
    pub thing: &'a str,
    pub words: &'a str,
    pub by: &'a str,
}

impl<W: Spoken + Copy> Asked<W> {
    pub fn show(&self, screen: &'static str, over: &Over<'_>, selected: usize, to: &mut Shown<'_>) {
        let voice = to.voice();
        let say = |words: W| voice.say(words);
        let answers = [Action::press(say(self.no)), Action::press(say(self.yes)).commits()];
        let Over { thing, words, by } = *over;
        let question = Question { icon: self.icon, thing: Name(thing), words, by, answers: &answers, selected };
        to.view(screen, &View::new(say(self.title), Content::Question(question)));
    }
}

/// All of a card, as the question says it.
pub(crate) fn all_of_it(kilobytes: u64, voice: Voice<'_>) -> Short {
    short!("{}: {}", voice.say(ALL_OF_IT_GOES), say::size(kilobytes, voice.language).as_str())
}
