// SPDX-License-Identifier: GPL-3.0-only

//! What the [`Shell`](crate::Shell) and the screens in it tell each other.

use oxiflipper_design::{Canvas, Pattern, Signal, Touch, system::ASKING};

use crate::shell::Settings;

/// What the shell runs: the screens, and what they are about.
pub trait App {
    /// What the screen that is on is like. It is asked again whenever something changes.
    fn nature(&self) -> Nature;

    fn draw(&self, canvas: &mut Canvas<'_>, settings: &Settings);

    /// `is_ok` is whether the touch does what the picture says OK does. A held Back never gets here.
    fn touch(&mut self, touch: Touch, is_ok: bool, settings: &mut Settings, now: u32) -> Change;

    /// The time of this screen is over.
    fn end(&mut self) -> Change;

    /// The person stops the work, or says no to the question. What was found so far stays on the screen. When there is
    /// nothing to keep, it goes one step back.
    fn stop(&mut self) -> Change;

    /// To the first screen, where nothing goes on.
    fn home(&mut self);
}

/// What the shell needs to know about a screen.
#[derive(Clone, Copy)]
pub struct Nature {
    pub says: Says,
    /// When it goes on by itself, if it does. Work that goes on when something happens has none.
    pub end: Option<End>,
    /// It is work that will be over, however long it takes, so the light of the display stays on for who waits for it.
    /// To listen, or to use a badge, has no end.
    pub is_awaited: bool,
}

impl Nature {
    /// Nothing goes on, and it stays until the person leaves.
    pub const STILL: Self = Self { says: Says::Nothing, end: None, is_awaited: false };

    pub(crate) fn pattern(self) -> Option<Pattern> {
        match self.says {
            Says::Nothing => None,
            Says::Critical => Some(Signal::Working.pattern()),
            Says::Signal(signal) => Some(signal.pattern()),
            Says::SendingWhileHeld => Some(Signal::Sending.pattern()),
            Says::Asking => Some(ASKING),
        }
    }

    pub(crate) fn is_at_work(self) -> bool {
        self.is_sending() || matches!(self.says, Says::Signal(Signal::Working) | Says::Critical)
    }

    pub(crate) fn is_sending(self) -> bool {
        matches!(self.says, Says::Signal(Signal::Sending) | Says::SendingWhileHeld)
    }

    /// Something ends here when the person says so.
    pub(crate) fn goes_on(self) -> bool {
        self.is_at_work() || self.says == Says::Asking
    }
}

/// What a screen says to who is not looking.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Says {
    Nothing,
    /// While it is [`Signal::Working`] or [`Signal::Sending`] the screen is at work, and Back stops it before it
    /// leaves. Sending only begins with an [`Action::sends`](oxiflipper_design::Action::sends) that the person did, and
    /// what sends once and is done with it is a [`Change::Sent`] instead.
    Signal(Signal),
    /// It sends for as long as OK stays down, as a gate does. It ends with [`Touch::Release`] or, when something else
    /// took the key, with [`App::stop`].
    SendingWhileHeld,
    /// Something that breaks when it stops halfway: the firmware is being written. No key does anything until it is
    /// over, neither the panel nor the lock comes over it, and [`Shell::happened`](crate::Shell::happened) takes
    /// nothing. Only [`Shell::went_on`](crate::Shell::went_on) and [`App::end`] get past it. Its screen says not to
    /// turn the device off. It does not begin while [`Shell::is_stopping`](crate::Shell::is_stopping).
    Critical,
    /// It asks for something that only the person can allow. No key from before answers it, and Back is no. A yes opens
    /// a screen that says so, because nothing else tells it from a no, and from a question that was taken back in time.
    Asking,
}

/// In milliseconds.
#[derive(Clone, Copy)]
pub enum End {
    /// Another picture comes, this long after the screen opened or this last happened on it, whatever the person does
    /// there. It does not come while a key is down, unless the screen is at work.
    Screen(u32),
    /// Only the mark of the last key goes, this long after the last [`Change`], when no key is down. The keys may
    /// change with it: see [`Change::Keys`].
    Mark(u32),
}

/// What a touch, the time or an event did.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// Nothing, or something that does not start the [`Moment`](oxiflipper_design::Moment) again, such as a page that
    /// scrolled, or a number that is only news. It is wrong from an event when what OK acts on changed: a hold on its
    /// way would go on to the other thing.
    Stay,
    /// The same work got closer to its end: more of a card was read. Whatever moves on the picture goes on as well, and
    /// the display stays lit. So does a hold, when the picture says that it is for the same: as with [`Change::Stay`],
    /// what OK acts on has to be the same. This also goes for [`Change::Heard`].
    Progress,
    /// Another thing is selected, or was used, on the same screen. What was being sent is over.
    Moved,
    /// The same, and it gave one command, as a key of a remote does: see [`Shell::command`](crate::Shell::command).
    Sent,
    /// The keys do something else now, on the same screen. The one that is down has to be pressed again.
    Keys,
    /// What the person is about to accept is not what they gave, on the same screen: a name got a number because
    /// another thing has it. No key counts until there was time to see it, so the second half of a double tap accepts
    /// nothing.
    Corrected,
    /// Something came while the work goes on, on the same screen: a radio heard a remote. This is said once, over what
    /// the work says, and the [`Moment`](oxiflipper_design::Moment) goes on.
    Heard(Signal),
    /// A new screen. What was being sent on the one before is over.
    Opened,
    /// A screen from before.
    Returned,
}

impl Change {
    /// The person is told of a new screen, and not of one more step on the one they saw.
    pub(crate) const fn is_new(self) -> bool {
        matches!(self, Self::Opened | Self::Returned | Self::Keys)
    }
}
