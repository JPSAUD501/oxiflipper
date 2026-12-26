// SPDX-License-Identifier: GPL-3.0-only

use std::any::Any;

use oxiflipper_design::{Touch, View};
use oxiflipper_kit::{Answer, App, Change, Language, News, Part, Rights, Stroke, With, signal::Pulse};

/// An app that is open, whichever it is. Without it the shell and the host would be built once more for each app, which
/// was most of the work of every program that goes through all of them. What each of these is for is said at [`App`].
pub trait Opened: Any {
    /// The name of its own folder on the card.
    fn folder(&self) -> &'static str;
    fn rights(&self) -> Rights;
    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>));
    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change;
    fn is_playing(&self) -> bool;
    fn back(&mut self, with: &mut With<'_>) -> Option<Change>;
    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change;
    fn wakes(&self) -> Option<u32>;
    fn wake(&mut self, with: &mut With<'_>) -> Change;
    fn samples(&mut self, into: &mut [i16], with: &mut With<'_>) -> usize;
    fn strokes(&mut self, from: u32, into: &mut [Stroke], with: &mut With<'_>) -> usize;
    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change;
    fn pulses(&mut self, part: Part, into: &mut [Pulse], with: &mut With<'_>) -> usize;
    fn clock_set(&mut self, with: &mut With<'_>) -> Change;
    fn card_changed(&mut self, with: &mut With<'_>) -> Change;
    fn pause(&mut self, with: &mut With<'_>);
    fn leave(&mut self, with: &mut With<'_>);
    fn keeps_light(&self) -> bool;
}

impl<A: App + 'static> Opened for A {
    fn folder(&self) -> &'static str {
        A::ABOUT.folder
    }

    fn rights(&self) -> Rights {
        A::RIGHTS
    }

    fn show(&self, language: Language, show: &mut dyn FnMut(&View<'_>)) {
        App::show(self, language, show);
    }

    fn touch(&mut self, touch: Touch, is_ok: bool, with: &mut With<'_>) -> Change {
        App::touch(self, touch, is_ok, with)
    }

    fn is_playing(&self) -> bool {
        App::is_playing(self)
    }

    fn back(&mut self, with: &mut With<'_>) -> Option<Change> {
        App::back(self, with)
    }

    fn answered(&mut self, answer: Answer<'_>, with: &mut With<'_>) -> Change {
        App::answered(self, answer, with)
    }

    fn wakes(&self) -> Option<u32> {
        App::wakes(self)
    }

    fn wake(&mut self, with: &mut With<'_>) -> Change {
        App::wake(self, with)
    }

    fn samples(&mut self, into: &mut [i16], with: &mut With<'_>) -> usize {
        App::samples(self, into, with)
    }

    fn strokes(&mut self, from: u32, into: &mut [Stroke], with: &mut With<'_>) -> usize {
        App::strokes(self, from, into, with)
    }

    fn news(&mut self, news: News<'_>, with: &mut With<'_>) -> Change {
        App::news(self, news, with)
    }

    fn pulses(&mut self, part: Part, into: &mut [Pulse], with: &mut With<'_>) -> usize {
        App::pulses(self, part, into, with)
    }

    fn clock_set(&mut self, with: &mut With<'_>) -> Change {
        App::clock_set(self, with)
    }

    fn card_changed(&mut self, with: &mut With<'_>) -> Change {
        App::card_changed(self, with)
    }

    fn pause(&mut self, with: &mut With<'_>) {
        App::pause(self, with);
    }

    fn leave(&mut self, with: &mut With<'_>) {
        App::leave(self, with);
    }

    fn keeps_light(&self) -> bool {
        App::keeps_light(self)
    }
}
