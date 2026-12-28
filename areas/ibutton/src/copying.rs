// SPDX-License-Identifier: GPL-3.0-only

//! The part that writes a key over another one: from the moment that the person holds the other key, until it is one more
//! of the same. All else is in the first part, and the key that is copied stays in the area while the code changes.

use oxiflipper_design::{
    Action, Content, Hold, Icon, Journey, Key as Button, Line, Message, Name, Picture, Progress, Signal, Touch, View,
};
use oxiflipper_ibutton::{Key, Model, Rom};
use oxiflipper_protocol::oxi::{
    JobFound, Operation, ProblemCode, Request, TagCopyPart, TagCopyResult, TagCopyResultEnd, TagCopyResultWhy,
};
use oxiflipper_ui::{Around, Change, Door, Ending, Nature, Says, Shown, Sight, Spot, Step, To, Told, words::common};

use crate::{
    Does, End, Filling, Found, Ibutton, Options, Part, Screen, Subject, Work,
    asked::{Copied, subject},
    show::{check, message, percent, warning},
    subject::rom_of,
    words as w,
};

pub(crate) struct Copying;

impl Ibutton {
    pub(crate) const fn copy_ready(part: Part) -> Screen {
        Screen::CopyReady { part, there: None, was_other: false }
    }

    fn is_own(&self, rom: Rom) -> bool {
        matches!(self.key(), Some(Key::Dallas(key)) if key.rom == rom)
    }

    /// Whether what goes over has a place in this one.
    fn is_alike(&self, part: Part, rom: Rom) -> bool {
        match (part, self.key()) {
            (Part::Number, _) => true,
            (Part::Memory, Some(Key::Dallas(key))) => key.model == Model::of_family(rom.family()),
            (Part::Memory, _) => false,
        }
    }

    /// The key that OK writes to.
    fn target(&self, part: Part, there: Option<Rom>, was_other: bool) -> Option<Rom> {
        there.filter(|rom| !was_other && !self.is_own(*rom) && self.is_alike(part, *rom))
    }

    fn write_over(&mut self) -> Step {
        self.screen = match &self.screen {
            Screen::CopyReady { part, there, was_other } => {
                let Some(over) = self.target(*part, *there, *was_other) else { return Change::Stay.into() };
                self.copied = Copied::over(Some(over));
                match part {
                    Part::Number => Screen::Copying,
                    Part::Memory => Screen::Filling { done: 0, total: self.memory() as u32, is: Filling::Going },
                }
            }
            Screen::Stopped { done, total } => {
                // It goes on with the same one, also when it was the first that answered.
                self.copied.over = self.copied.over.or(self.copied.had);
                Screen::Filling { done: *done, total: *total, is: Filling::Going }
            }
            Screen::Ended { part, .. } => Self::copy_ready(*part),
            _ => return Change::Stay.into(),
        };
        Change::Opened.into()
    }

    /// To the menu that it came from, which is in the other part.
    pub(crate) fn leave_copy(&mut self) -> Step {
        // What a program opened has nothing under it.
        if self.asked.is_some() {
            return Step::Leave;
        }
        self.screen = self.menu_on(match self.screen {
            Screen::Copying
            | Screen::CopyReady { part: Part::Number, .. }
            | Screen::Ended { part: Part::Number, .. } => Does::Copy,
            _ => Does::CopyMemory,
        });
        Change::Returned.into()
    }

    /// A copy is over.
    fn copied(&mut self, part: Part, ending: Ending) -> Step {
        self.screen = match (self.copied.end, ending) {
            (Some(end @ (End::Other | End::OtherKind)), _) => {
                Screen::CopyReady { part, there: None, was_other: end == End::Other }
            }
            (Some(end), _) => Screen::Ended { part, end },
            (None, Ending::Failed(code)) => return self.fail(code),
            (None, _) => return self.leave_copy(),
        };
        Change::Opened.into()
    }

    /// What is there to be written over. Without a key that takes it OK does nothing.
    fn show_ready(
        &self,
        to: &mut Shown<'_>,
        sight: &Sight<'_, Options>,
        part: Part,
        there: Option<Rom>,
        was_other: bool,
    ) {
        let title = self.subject.as_ref().map(Subject::title).unwrap_or_default();
        let language = sight.language();
        let kind = self.key().map_or("", |key| w::kind_name(key.protocol()));
        let say = |words| Line::of(sight.say(words));
        // It listens until one comes.
        let nothing = Picture::Holding(Hold::Key);
        let something = Picture::Icon(Icon::Contact);
        let (picture, heading, body) = match (there, part) {
            _ if was_other => (nothing, say(w::TAKE_OFF), say(w::PUT_FIRST_BACK)),
            (None, _) if self.is_unfed => (nothing, say(w::PUT_NEW), say(w::UNFED)),
            (None, Part::Number) => (nothing, say(w::PUT_NEW), say(w::BLANKS)),
            (None, Part::Memory) => (nothing, say(w::PUT_NEW), w::same_type(kind, language)),
            (Some(rom), _) if self.is_own(rom) => (something, say(w::SAME), say(w::PUT_THE_OTHER)),
            (Some(rom), _) if !self.is_alike(part, rom) => (something, w::not_a(kind, language), say(w::PUT_SAME_TYPE)),
            (Some(rom), Part::Number) => (something, w::it_is(rom, language), say(w::IT_LOSES_NUMBER)),
            (Some(rom), Part::Memory) => (something, w::it_is(rom, language), say(w::IT_LOSES_MEMORY)),
        };
        let content = Content::Invite(message(picture, heading.as_str(), body.as_str()));
        let target = self.target(part, there, was_other);
        let action = target.map(|_| Action::press(sight.say(w::COPY)).commits());
        let name = if part == Part::Number { "copy.ready" } else { "memory.ready" };
        to.view(name, &View { action, ..View::new(Name(title.as_str()), content) });
    }
}

impl Door<Ibutton> for Copying {
    /// Nothing leads here from outside but a program, which [asks](Door::ask).
    fn open(&self, _: &mut Ibutton, _: To<'_>, _: &mut Around<'_, '_, Options>) -> Option<()> {
        None
    }

    fn ask(
        &self,
        area: &mut Ibutton,
        request: &Request<'_>,
        _: &mut Around<'_, '_, Options>,
    ) -> Result<(), ProblemCode> {
        let Request::TagCopy(request) = request else { return Err(ProblemCode::Unsupported) };
        let over = match request.over {
            [] => None,
            over => Some(rom_of(over).ok_or(ProblemCode::Invalid)?),
        };
        let subject = subject(request.path, request.kind, request.uid)?;
        let screen = match (request.part, subject.key()) {
            (TagCopyPart::Number, Some(Key::Cyfral(_) | Key::Metakom(_))) => return Err(ProblemCode::Unsupported),
            (TagCopyPart::Number, _) => Screen::Copying,
            // Nobody said what is in it.
            (TagCopyPart::Memory, Some(_)) => return Err(ProblemCode::Invalid),
            (TagCopyPart::Memory, None) => Screen::Filling { done: 0, total: 0, is: Filling::Going },
        };
        area.begin_with(subject, screen);
        (area.copied, area.asked) = (Copied::over(over), Some(Operation::TagCopy));
        Ok(())
    }

    fn nature(&self, area: &Ibutton) -> Nature {
        let says = match &area.screen {
            Screen::Copying | Screen::Filling { .. } => Says::Signal(Signal::Working),
            Screen::Ended { end: End::Copied(_) | End::MemoryCopied, .. } => Says::Signal(Signal::Done),
            Screen::Ended { end: End::NoChange | End::NoKey | End::Same, .. }
            | Screen::CopyReady { was_other: true, .. } => Says::Signal(Signal::Attention),
            Screen::Ended { .. } => Says::Signal(Signal::Failed),
            _ => Says::Nothing,
        };
        let is_other = matches!(area.screen, Screen::CopyReady { was_other: true, .. });
        let end = is_other.then_some(oxiflipper_ui::End::Screen(2000));
        let is_awaited = matches!(area.screen, Screen::Copying | Screen::Filling { .. });
        Nature { says, end, is_awaited, ..Nature::STILL }
    }

    fn show(&self, area: &Ibutton, to: &mut Shown<'_>, sight: &Sight<'_, Options>) {
        let language = sight.language();
        let title = area.subject.as_ref().map(Subject::title).unwrap_or_default();
        let title = Name(title.as_str());
        let stop = Some(sight.say(common::STOP));
        match &area.screen {
            Screen::CopyReady { part, there, was_other } => area.show_ready(to, sight, *part, *there, *was_other),
            Screen::Copying => {
                let message = Message {
                    progress: Some(Progress::Unknown),
                    ..message(Picture::Emitting(Icon::Contact), sight.say(w::COPYING), sight.say(w::HOLD_STILL))
                };
                to.view("copy", &View { back: stop, ..View::new(title, Content::Message(message)) });
            }
            Screen::Filling { done, total, is } => {
                let part = w::part_of(*done as usize, *total as usize, language);
                let (heading, body) = match is {
                    Filling::Going => (w::COPYING, part.as_str()),
                    Filling::Away => (w::PUT_BACK, part.as_str()),
                    Filling::Other => (w::ANOTHER_KEY, sight.say(w::PUT_FIRST)),
                };
                let journey = Journey { heading: sight.say(heading), body, percent: percent(*done, *total) };
                to.view("memory", &View { back: stop, ..View::new(title, Content::Journey(journey)) });
            }
            Screen::Stopped { done, total } => {
                let body = w::are_new(*done as usize, *total as usize, language);
                let message = Message {
                    progress: Some(Progress::Paused(percent(*done, *total))),
                    ..warning(sight.say(w::STOPPED), body.as_str())
                };
                let action = Some(Action::press(sight.say(w::GO_ON)).commits());
                to.view("memory.stopped", &View { action, ..View::new(title, Content::Message(message)) });
            }
            Screen::Ended { part, end } => {
                let blank;
                let (is_done, heading, body) = match (end, part) {
                    (End::Copied(kind), _) => {
                        blank = w::blank_is(*kind, language);
                        (true, w::COPIED, blank.as_str())
                    }
                    (End::MemoryCopied, _) => (true, w::MEMORY_COPIED, sight.say(w::NUMBER_STAYED)),
                    (End::Same, _) => (true, w::SAME, sight.say(w::NOTHING_CHANGED)),
                    (End::NoChange, _) if area.is_unfed => (false, w::NO_CHANGE, sight.say(w::UNFED)),
                    (End::NoKey, _) if area.is_unfed => (false, w::NO_KEY, sight.say(w::UNFED)),
                    (End::NoChange, Part::Number) => (false, w::NO_CHANGE, sight.say(w::USE_BLANK)),
                    (End::NoChange, Part::Memory) => (false, w::NO_CHANGE, sight.say(w::LOCKED)),
                    (End::NoKey, _) => (false, w::NO_KEY, sight.say(w::PRESS_IT)),
                    (End::Other | End::OtherKind, _) => (false, w::ANOTHER_KEY, sight.say(w::NOTHING_COPIED)),
                };
                let heading = sight.say(heading);
                let content = Content::Message(match end {
                    _ if is_done => check(heading, body),
                    End::NoKey => message(Picture::Icon(Icon::Eye), heading, body),
                    _ => warning(heading, body),
                });
                let action = Some(Action::press(sight.say(if is_done { w::ANOTHER_COPY } else { common::TRY_AGAIN })));
                let name = if *part == Part::Number { "copy.over" } else { "memory.over" };
                to.view(name, &View { action, ..View::new(title, content) });
            }
            _ => {}
        }
    }

    fn touch(&self, area: &mut Ibutton, touch: Touch, is_ok: bool, _: &mut Around<'_, '_, Options>) -> Step {
        if touch == Touch::Press(Button::Back) {
            return area.leave_copy();
        }
        area.asked = None;
        if is_ok { area.write_over() } else { Change::Stay.into() }
    }

    fn end(&self, area: &mut Ibutton, _: &mut Around<'_, '_, Options>) -> Step {
        let Screen::CopyReady { was_other, .. } = &mut area.screen else { return Change::Stay.into() };
        *was_other = false;
        Change::Corrected.into()
    }

    fn stop(&self, area: &mut Ibutton, _: &mut Around<'_, '_, Options>) -> Step {
        let Screen::Filling { done, total, .. } = area.screen else { return area.leave_copy() };
        area.screen = Screen::Stopped { done, total };
        Change::Opened.into()
    }

    fn work(&self, area: &Ibutton) -> Option<Work> {
        match &area.screen {
            Screen::CopyReady { .. } => Some(Work::Look),
            Screen::Copying => Some(Work::Copy { what: area.what()?, over: area.copied.over }),
            Screen::Filling { .. } => Some(Work::CopyMemory { what: area.what()?, over: area.copied.over }),
            _ => None,
        }
    }

    fn begins(&self, area: &mut Ibutton, work: &Work) {
        (area.fault, area.is_unfed) = (None, false);
        if let Work::Copy { over, .. } | Work::CopyMemory { over, .. } = work {
            area.copied = Copied::over(*over);
        }
    }

    fn heard(&self, area: &mut Ibutton, work: &Work, told: Told<Found>, _: &mut Around<'_, '_, Options>) -> Step {
        let ending = match told {
            Told::Progress { done: now, total: all } => {
                if let Screen::Filling { done, total, is } = &mut area.screen {
                    (*done, *total, *is) = (now, all, Filling::Going);
                    (area.copied.written, area.copied.total) = (now, all);
                }
                return Change::Progress.into();
            }
            Told::Found(found) => {
                match (&mut area.screen, found) {
                    (_, Found::Unfed(now)) => {
                        area.is_unfed = now;
                        return Change::Progress.into();
                    }
                    (Screen::CopyReady { there, .. }, Found::There(now)) => {
                        *there = now;
                        return Change::Corrected.into();
                    }
                    (Screen::Filling { is, .. }, Found::Away { is_other }) => {
                        *is = if is_other { Filling::Other } else { Filling::Away };
                        return Change::Progress.into();
                    }
                    (_, Found::Had(rom)) => area.copied.had = Some(rom),
                    (_, Found::Ended(end)) => area.copied.end = Some(end),
                    (_, found) => area.hear_of_file(found),
                }
                return Change::Stay.into();
            }
            Told::Over(ending) => ending,
        };
        match work {
            Work::Copy { .. } => area.copied(Part::Number, ending),
            Work::CopyMemory { .. } => area.copied(Part::Memory, ending),
            // Whatever still wants it is stopped there.
            _ => Change::Stay.into(),
        }
    }

    fn fold(&self, area: &Ibutton) -> Option<Spot> {
        let is_whole = matches!(area.screen, Screen::CopyReady { .. } | Screen::Ended { .. });
        area.spot().filter(|_| is_whole)
    }

    fn is_unsaved(&self, area: &Ibutton) -> bool {
        area.has_new()
    }

    fn found<'a>(&self, area: &'a Ibutton) -> JobFound<'a> {
        if area.asked != Some(Operation::TagCopy) {
            return JobFound::Unknown;
        }
        let Copied { had, end, written, total, .. } = &area.copied;
        let blank = if let Some(End::Copied(blank)) = end { w::blank_name(*blank) } else { "" };
        let had = had.as_ref().map_or(&[][..], |rom| &rom.0);
        let end = match end {
            None => TagCopyResultEnd::None,
            Some(End::Copied(_) | End::MemoryCopied) => TagCopyResultEnd::Copied,
            Some(End::Same) => TagCopyResultEnd::Same,
            Some(End::NoKey) => TagCopyResultEnd::NoCardThere,
            Some(End::Other) => TagCopyResultEnd::OtherCard,
            Some(End::OtherKind) => TagCopyResultEnd::OtherKind,
            Some(End::NoChange) => TagCopyResultEnd::NoChange,
        };
        let (written, total) = (*written, *total);
        // A key does not say why it stays as it is.
        let why = TagCopyResultWhy::NotSaid;
        JobFound::TagCopy(TagCopyResult { end, had, blank, written, total, is_locked: false, why })
    }
}
