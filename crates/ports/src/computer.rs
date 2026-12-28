// SPDX-License-Identifier: GPL-3.0-only

//! The device as a keyboard, a mouse and media keys.

use core::future::poll_fn;
use core::task::{Context, Poll};
use oxiflipper_stays::Stays;

use oxiflipper_hid::{Buttons, Key, Keyboard, Lamps, Media, Modifiers, Mouse, Name, Report, Slots};

use crate::Permit;

/// The computer or the phone at the other end of the cable or of the radio.
///
/// One job at a time has it, and there is a new job with nearly every key of the person. So the link does not end with a
/// job: see [`Computer::rest`].
///
/// A script that types has the same cable and the same radio, as [`Keyboard`](crate::Keyboard). One driver is behind both.
/// What only rests here gives way to it at once, and a script that types is [`Link::InUse`].
///
/// Nobody asks the person what to close. When they open a remote, the driver ends what else has the cable or the radio,
/// unless that breaks something, such as a card that a computer writes to. A program never takes anything away.
pub trait Computer {
    /// Is there from now on, as this. The same as before changes nothing: the link stays, and so does what is down. That
    /// is also so when the role leaves the way open, whatever way the link has.
    fn join(&self, role: &Role, by: Asker);

    /// How it is for somebody who only looks, and joins nothing. None is when the device is no keyboard, and nothing else
    /// has the cable or the radio either.
    fn now(&self) -> Option<State>;

    /// How it is, as soon as that is something else than `known`.
    fn poll_state(&self, cx: &mut Context<'_>, known: Option<State>) -> Poll<State>;

    /// Takes a report when there is room for it. All of them go out, in their order.
    fn poll_send(&self, cx: &mut Context<'_>, report: Report) -> Poll<Result<(), Gone>>;

    /// Asks a computer that is [`Link::Asleep`] to wake up, which may take it seconds. Not every computer lets a keyboard
    /// do it, and none says so. For any other link this does nothing.
    fn wake(&self);

    /// What the computer was last told is down.
    fn down(&self) -> Down;

    /// The job is over. Unless somebody joins again, what is down comes up after [`LETS_GO_AFTER`], and after
    /// [`LEAVES_AFTER`] the cable and the radio are what they were before.
    fn rest(&self);

    /// How the other side sees it by Bluetooth when the person chose this name. An empty one is the usual name.
    fn called(&self, name: &str) -> Name<19>;
}

/// In milliseconds. The next job takes over well before that.
pub const LETS_GO_AFTER: u32 = 50;
/// In milliseconds. A person who goes from one remote to another does not wait for the link again.
pub const LEAVES_AFTER: u32 = 5000;

/// For whom the device is a keyboard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Asker {
    Person,
    Program,
}

/// What the device is to the computer.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct Role {
    /// None is the cable when a computer is on it that no program talks to, and Bluetooth if not.
    pub way: Option<Way>,
    /// By Bluetooth. An empty one is the usual one.
    pub name: Name<19>,
    pub identity: Identity,
}

/// Who the computer sees on the cable.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Identity {
    /// A keyboard like many others.
    Common,
    /// The one that the person set for BadUSB. The driver knows it.
    BadUsb,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Way {
    Cable,
    Bluetooth,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub struct State {
    pub link: Link,
    /// All off while nobody is there. By Bluetooth many computers never say it.
    pub lamps: Lamps,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Stays)]
pub enum Link {
    /// Nobody is there yet, and this is how they can come.
    Waits(Way),
    Here(Way),
    /// A computer that knows the device is on the cable, and sleeps. A cable that was pulled out is [`Link::Waits`].
    Asleep,
    /// Something else has the way that was chosen, or both of them, and does not give it up. The link goes on by itself
    /// when that is over.
    InUse,
    /// There is no radio stack that we can use.
    NoRadio,
}

/// Nobody is there any more.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Gone;

/// All that is down at the same time.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Stays)]
pub struct Down {
    pub keyboard: Keyboard,
    pub media: Slots<Media, 2>,
    pub buttons: Buttons,
}

impl Down {
    pub fn keys(modifiers: Modifiers, key: Option<Key>) -> Self {
        let mut down = Self::default();
        down.keyboard.modifiers = modifiers;
        key.into_iter().for_each(|key| _ = down.keyboard.keys.press(key));
        down
    }

    pub fn media(media: Media) -> Self {
        let mut down = Self::default();
        down.media.press(media);
        down
    }

    pub fn buttons(buttons: Buttons) -> Self {
        Self { buttons, ..Self::default() }
    }
}

/// The link, for one job. It rests when it is dropped.
///
/// It can only look and let go. What presses anything are the [`Hands`], which need a permit.
pub struct Remote<'p> {
    computer: &'p dyn Computer,
}

impl<'p> Remote<'p> {
    pub fn new(computer: &'p dyn Computer, role: &Role, by: Asker) -> Self {
        computer.join(role, by);
        Self { computer }
    }

    /// How it is, once that is not what is `known`.
    pub async fn state(&self, known: Option<State>) -> State {
        poll_fn(|cx| self.computer.poll_state(cx, known)).await
    }

    pub fn down(&self) -> Down {
        self.computer.down()
    }

    /// Lets go of all but these, and says whether they were all still down.
    pub async fn keep(&self, modifiers: Modifiers, buttons: Buttons) -> Result<bool, Gone> {
        let now = self.computer.down();
        let now = (now.keyboard.modifiers, now.buttons);
        let kept = (now.0.without(now.0.without(modifiers)), now.1.without(now.1.without(buttons)));
        self.put(&Down { buttons: kept.1, ..Down::keys(kept.0, None) }).await?;
        Ok(kept == (modifiers, buttons))
    }

    pub fn hands<'r>(&'r self, _permit: &'r impl Permit) -> Hands<'r> {
        Hands { remote: self }
    }

    async fn put(&self, down: &Down) -> Result<(), Gone> {
        let now = self.computer.down();
        if now.buttons != down.buttons {
            self.send(Report::Mouse(Mouse { buttons: down.buttons, ..Mouse::default() })).await?;
        }
        if now.media != down.media {
            self.send(Report::Media(down.media)).await?;
        }
        if now.keyboard != down.keyboard {
            self.send(Report::Keyboard(down.keyboard)).await?;
        }
        Ok(())
    }

    async fn send(&self, report: Report) -> Result<(), Gone> {
        poll_fn(|cx| self.computer.poll_send(cx, report)).await
    }
}

impl Drop for Remote<'_> {
    fn drop(&mut self) {
        self.computer.rest();
    }
}

/// Presses keys and moves the pointer, for as long as the permit is there.
pub struct Hands<'r> {
    remote: &'r Remote<'r>,
}

impl Hands<'_> {
    /// From now on this is down, and nothing else.
    pub async fn put(&self, down: &Down) -> Result<(), Gone> {
        self.remote.put(down).await
    }

    /// Moves the pointer to the right and down, and the wheel up. The buttons stay as they are.
    pub async fn moves(&self, x: i8, y: i8, wheel: i8) -> Result<(), Gone> {
        let buttons = self.remote.down().buttons;
        self.remote.send(Report::Mouse(Mouse { buttons, x, y, wheel })).await
    }
}
