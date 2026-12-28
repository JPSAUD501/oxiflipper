// SPDX-License-Identifier: GPL-3.0-only

//! An app with one screen, for what is not about screens.

use oxiflipper_design::{Action, Key, Name, Touch, Turn, View};
use oxiflipper_kit::{Answer, App, Card, Change, Command, Language, News, Part, Rights, Scene, With, signal::Pulse};
use oxiflipper_stage::{Slot, Stage};

use super::common;

/// What such an app does. OK, Left and Right say on the picture that they send, and Up and Down do not.
pub trait Does: Sized {
    const RIGHTS: Rights;
    /// Whether what OK does cannot be taken back.
    const COMMITS: bool = false;
    const ROOM: usize = 0;
    const COMMAND: Option<Command> = None;
    const IS_LED: bool = false;

    fn open(with: &mut With<'_>) -> Self;

    fn key(&mut self, key: Key, with: &mut With<'_>);

    fn news(&mut self, _news: News<'_>, _with: &mut With<'_>) {}

    /// Whether there was a screen to go back to.
    fn back(&mut self) -> bool {
        false
    }

    fn wakes(&self) -> Option<u32> {
        None
    }

    fn wake(&mut self, _with: &mut With<'_>) {}

    fn card_changed(&mut self, _with: &mut With<'_>) -> Change {
        Change::Stay
    }

    fn pulses(&mut self, _part: Part, _into: &mut [Pulse], _with: &mut With<'_>) -> usize {
        0
    }
    /// What this key asks the person, and then it does nothing else.
    fn asks(&mut self, _key: Key) -> Option<Change> {
        None
    }

    /// The text that the person wrote.
    fn answered(&mut self, _text: &str) {}
}

pub struct Plain<D>(pub D);

impl<D: Does> App for Plain<D> {
    const ABOUT: oxiflipper_kit::About = common::ABOUT;
    const RIGHTS: Rights = D::RIGHTS;
    const ROOM: usize = D::ROOM;
    const SCENES: &'static [Scene] = &[];
    const COMMAND: Option<Command> = D::COMMAND;
    const IS_LED: bool = D::IS_LED;

    fn open(_file: Option<&str>, with: &mut With<'_>) -> Self {
        Self(D::open(with))
    }

    fn show(&self, _language: Language, show: &mut dyn FnMut(&View<'_>)) {
        let action = Action::press("Do").sends();
        show(&View {
            title: Name("Thing").into(),
            action: Some(if D::COMMITS { action.commits() } else { action }),
            left: Some(Action::press("This").sends()),
            right: Some(Action::press("That").sends()),
            ..common::screen("")
        });
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        let key = match touch {
            _ if is_ok => Key::Ok,
            Touch::Press(key) => key,
            _ => return Change::Progress,
        };
        if let Some(asks) = self.0.asks(key) {
            return asks;
        }
        self.0.key(key, with);
        Change::Progress
    }

    fn back(&mut self, _with: &mut With<'_>) -> Option<Change> {
        self.0.back().then_some(Change::Returned)
    }

    fn answered(&mut self, answer: Answer<'_>, _with: &mut With<'_>) -> Change {
        if let Answer::Text(text) = answer {
            self.0.answered(text);
        }
        Change::Returned
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        self.0.news(news, with);
        Change::Progress
    }

    fn wakes(&self) -> Option<u32> {
        self.0.wakes()
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        self.0.wake(with);
        Change::Progress
    }

    fn card_changed(&mut self, with: &mut With<'_>) -> Change {
        self.0.card_changed(with)
    }

    fn pulses(&mut self, part: Part, into: &mut [Pulse], with: &mut With<'_>) -> usize {
        self.0.pulses(part, into, with)
    }
}

pub fn stage<D: Does + 'static>() -> Stage<Plain<D>> {
    Stage::new(Slot::new(Card::In(&[])), Language::English, Turn::Landscape)
}
