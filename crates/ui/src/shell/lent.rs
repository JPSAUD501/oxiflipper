// SPDX-License-Identifier: GPL-3.0-only

//! The display while a program has it: one on a phone, a computer or a module that draws there by itself. Whoever has the
//! link says that it was lent, brings the pictures and takes the keys. The person reads whose they are before the first
//! one, and Back takes the display back at once. The lock, an alarm and an empty battery come over it, and Back is for
//! those then.

use oxiflipper_design::{Content, Drawing, Icon, Key, Label, Message, Name, Picture, Text, Turn, View, system};
use oxiflipper_protocol::{
    gui::{InputKey, InputType},
    oxi::{ActorWay, ProblemCode},
};
use oxiflipper_stays::Stays;

use super::Shell;
use crate::{
    app::App,
    shown::{Eye, Seen},
    words::Both,
};

const HAS_IT: Both = Both("It has the display", "Está com a tela");
const COMES_HERE: Both = Both("What it shows comes here", "O que ele mostra vem aqui");
const TAKE_BACK: Both = Both("Take back", "Retomar");

/// How long the person has to read whose the pictures are, in milliseconds. No key is for the program before that.
const READ: u32 = 1_500;
/// When a key that stays down is long for a program, and how often it repeats then, in milliseconds. Read in upstream:
/// programs that were made for it go by these.
const LONG: u32 = 300;
const REPEAT: u32 = 150;

/// 128 by 64 dots, row by row, with the first dot in the lowest bit.
pub const LENT_PICTURE: usize = 1024;

/// The last picture of the program that has the display.
#[derive(Stays)]
pub struct LentPicture([u8; LENT_PICTURE]);

impl Default for LentPicture {
    fn default() -> Self {
        Self([0; LENT_PICTURE])
    }
}

pub(super) struct Lent<P> {
    who: Text<32>,
    way: ActorWay,
    /// Since when the person sees it.
    since: u32,
    is_read: bool,
    /// Its place is there from the start, so that a program that has the display can always draw.
    picture: P,
    /// The program drew one.
    has_picture: bool,
    keys: Handed,
}

/// A key that went down for the program.
#[derive(Clone, Copy)]
struct Down {
    key: InputKey,
    since: u32,
    /// When it last said that it stays down.
    last: Option<u32>,
}

/// What the keys say to the program, until its link has room for it.
struct Handed {
    /// By what the key is on the device.
    down: [Option<Down>; Key::ALL.len()],
    /// From the first to the last, and then nothing.
    events: [Option<(InputKey, InputType)>; 16],
}

impl Handed {
    const NONE: Self = Self { down: [None; _], events: [None; _] };

    fn say(&mut self, key: InputKey, r#type: InputType) -> bool {
        // The end of each key that is down has a place, however long the program hears nothing.
        let kept = if r#type == InputType::Release { 0 } else { Key::ALL.len() };
        let is_room = self.events.iter().filter(|event| event.is_none()).count() > kept;
        if let Some(place) = self.events.iter_mut().find(|event| event.is_none()).filter(|_| is_room) {
            *place = Some((key, r#type));
        }
        is_room
    }

    fn press(&mut self, pressed: Key, key: InputKey, now: u32) {
        if self.say(key, InputType::Press) {
            self.down[pressed as usize] = Some(Down { key, since: now, last: None });
        }
    }

    fn lift(&mut self, pressed: Key) {
        if let Some(down) = self.down[pressed as usize].take() {
            if down.last.is_none() {
                self.say(down.key, InputType::Short);
            }
            self.say(down.key, InputType::Release);
        }
    }

    /// The keys are for something else now. No short press comes of it.
    fn let_go(&mut self) {
        for at in 0..self.down.len() {
            if let Some(down) = self.down[at].take() {
                self.say(down.key, InputType::Release);
            }
        }
    }

    fn tick(&mut self, now: u32) {
        for at in 0..self.down.len() {
            let Some(down) = self.down[at] else { continue };
            let r#type = match down.last {
                None if now.wrapping_sub(down.since) >= LONG => InputType::Long,
                Some(last) if now.wrapping_sub(last) >= REPEAT => InputType::Repeat,
                _ => continue,
            };
            self.say(down.key, r#type);
            self.down[at] = Some(Down { last: Some(now), ..down });
        }
    }

    fn is_any_down(&self) -> bool {
        self.down.iter().any(Option::is_some)
    }
}

impl<A: App> Shell<A> {
    /// A program asked for the display and may have it, by the rules of the link. `who` is empty for one that never said
    /// its name. When this is a problem, the program hears it, and nothing changed. One is that there is no room for its
    /// pictures beside what is open.
    ///
    /// On a locked device it gets it behind the lock, because the link only lets one do so that may work there.
    pub fn lends(&mut self, who: &str, way: ActorWay) -> Result<(), ProblemCode> {
        let picture = if self.is_locked() {
            if self.refused.is_some() {
                return Err(ProblemCode::StoppedByPerson);
            }
            if self.lent.is_some() || self.scene.is_some() || self.works_locked() {
                return Err(ProblemCode::Busy);
            }
            self.app.place_for_picture().ok_or(ProblemCode::Full)?
        } else {
            self.admit(0)?;
            if self.is_covered() || self.app.nature().goes_on() || self.nature().is_sending() {
                return Err(ProblemCode::Busy);
            }
            let picture = self.app.place_for_picture().ok_or(ProblemCode::Full)?;
            // It comes again when the program is done.
            self.guests.step_aside();
            self.quiet();
            self.acts();
            picture
        };
        let who = Text::of(who);
        self.lent =
            Some(Lent { who, way, since: self.now, is_read: false, picture, has_picture: false, keys: Handed::NONE });
        (self.changed, self.is_stale) = (self.now, true);
        self.settle();
        self.fingers.forget();
        Ok(())
    }

    /// A picture of the program that has the display. It is nothing when none has it any more.
    pub fn draws(&mut self, picture: &[u8; LENT_PICTURE]) {
        if let Some(lent) = &mut self.lent {
            lent.picture.0.copy_from_slice(picture);
            lent.has_picture = true;
            self.is_stale |= lent.is_read;
        }
    }

    /// The program gave the display back, or its link ended. The person finds the screen where they were.
    pub fn lent_is_over(&mut self) {
        if self.lent.take().is_none() {
            return;
        }
        if self.is_covered() {
            self.is_stale = true;
        } else if self.guests.is_on() {
            self.has_news |= core::mem::take(&mut self.is_unseen);
        } else {
            self.uncover();
            self.settle();
        }
    }

    /// Whether something of the device is over the display that a program has. Then Back is for that, and takes nothing
    /// from the program: whoever stops programs at the link with Back asks here first.
    pub fn is_over_lent(&self) -> bool {
        self.lent.is_some() && !self.is_lent_in_front()
    }

    /// Gives the program what the keys said, in order, until `give` is false because there is no room at its link. The
    /// rest is there the next time.
    pub fn give_keys(&mut self, mut give: impl FnMut(InputKey, InputType) -> bool) {
        let Some(lent) = &mut self.lent else { return };
        while let Some((key, r#type)) = lent.keys.events[0] {
            if !give(key, r#type) {
                return;
            }
            lent.keys.events.rotate_left(1);
            if let Some(last) = lent.keys.events.last_mut() {
                *last = None;
            }
        }
    }

    pub(super) fn is_lent_in_front(&self) -> bool {
        let is_under = self.locked.is_some() || self.panel.is_some() || self.scene.is_some();
        self.lent.is_some() && !is_under && !self.guests.is_on()
    }

    /// Whether the screens are out of sight, also when something that came by itself is over what covers them.
    pub(super) fn is_behind(&self) -> bool {
        self.is_locked() || self.lent.is_some()
    }

    /// Back went down. It says whether that took the display from a program. The program is refused for a while, as after
    /// any Back that stops one.
    pub(super) fn take_lent_back(&mut self) -> bool {
        if !self.is_lent_in_front() {
            return false;
        }
        self.lent = None;
        (self.refused, self.acted) = (Some(self.now), None);
        self.take_from_program();
        self.uncover();
        self.settle();
        true
    }

    /// A key that goes down in front of it. It says whether the key is for the program, or for nobody yet.
    pub(super) fn press_lent(&mut self, pressed: Key) -> bool {
        if !self.is_lent_in_front() {
            return false;
        }
        (self.used, self.lit, self.is_delayed) = (self.now, Some(self.now), false);
        // Its picture stays as it was made, and so do its keys, unless all of it is the other way round.
        let turn = if self.settings.turn == Turn::LeftHanded { Turn::LeftHanded } else { Turn::Landscape };
        if let Some(lent) = self.lent.as_mut().filter(|lent| lent.is_read) {
            lent.keys.press(pressed, named(turn.key(pressed)), self.now);
        }
        true
    }

    pub(super) fn lift_lent(&mut self, pressed: Key) {
        if let Some(lent) = &mut self.lent {
            lent.keys.lift(pressed);
        }
    }

    /// When [`Self::go_on_lent`] has something to do, in milliseconds, while no key is down.
    pub(super) fn lent_is_read_in(&self) -> Option<u32> {
        let lent = self.lent.as_ref().filter(|lent| !lent.is_read && self.is_lent_in_front())?;
        Some(READ.saturating_sub(self.now.wrapping_sub(lent.since)))
    }

    pub(super) fn go_on_lent(&mut self) {
        let (is_in_front, now) = (self.is_lent_in_front(), self.now);
        let Some(lent) = &mut self.lent else { return };
        if !is_in_front {
            lent.keys.let_go();
            if !lent.is_read {
                lent.since = now;
            }
            return;
        }
        if !lent.is_read && now.wrapping_sub(lent.since) >= READ {
            (lent.is_read, self.is_stale) = (true, true);
        }
        lent.keys.tick(now);
        if lent.keys.is_any_down() {
            (self.used, self.lit) = (now, Some(now));
        }
    }

    #[inline(never)]
    pub(super) fn show_lent(&self, eye: &mut dyn Eye, lent: &Lent<A::Picture>) {
        let say = |words: Both| words.of(self.settings.language);
        let title: Label<'_> =
            if lent.who.as_str().is_empty() { say(nameless(lent.way)).into() } else { Name(lent.who.as_str()).into() };
        let picture = (lent.is_read && lent.has_picture).then(|| Drawing::of(128, 64, &lent.picture.0)).flatten();
        if let Some(picture) = picture {
            let draw = |canvas: &mut oxiflipper_design::Canvas<'_>| system::draw_lent(canvas, &picture);
            return eye.see("", "lent.picture", Seen::View(&View::new(title, Content::Drawing(&draw))));
        }
        let picture = Picture::Icon(match lent.way {
            ActorWay::Bluetooth => Icon::Bluetooth,
            ActorWay::Header => Icon::Pins,
            ActorWay::Usb | ActorWay::Simulator => Icon::Usb,
            ActorWay::App => Icon::App,
        });
        let message = Message { picture, heading: say(HAS_IT), body: say(COMES_HERE), progress: None };
        let view = View { back: Some(say(TAKE_BACK)), ..View::new(title, Content::Message(message)) };
        eye.see("", "lent", Seen::View(&view));
    }
}

/// What the person knows of a program that never said its name: where it comes from.
const fn nameless(way: ActorWay) -> Both {
    match way {
        ActorWay::Bluetooth => Both("By Bluetooth", "Por Bluetooth"),
        ActorWay::Header => Both("A module", "Um módulo"),
        ActorWay::Usb | ActorWay::Simulator => Both("By cable", "Pelo cabo"),
        ActorWay::App => Both("An app", "Um app"),
    }
}

const fn named(key: Key) -> InputKey {
    match key {
        Key::Up => InputKey::Up,
        Key::Down => InputKey::Down,
        Key::Left => InputKey::Left,
        Key::Right => InputKey::Right,
        Key::Ok => InputKey::Ok,
        Key::Back => InputKey::Back,
    }
}
