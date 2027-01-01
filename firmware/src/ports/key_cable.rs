// SPDX-License-Identifier: GPL-3.0-only

use core::{
    pin::pin,
    task::{Context, Poll},
};

use embassy_futures::select::select;
use oxiflipper_ports::{self as ports, CableLost, NoComputer, User};
use oxiflipper_u2f::{Hid, Packet};
use oxiflipper_usb::{By, Gone, LoginDesk, SecurityKey, SecurityKeyState, State, User as OnCable};

use crate::{
    arena::Arena,
    kept::Kept,
    placed::Placed,
    platform::cable::{Claim, Role, Stage, Users},
};

/// For a program on the cable that did not say its name. It is the same word in both languages.
const NAMELESS: &str = "USB";

/// The device as a key to log in. There is one of this, for good, and it only moves packets.
pub struct LoginKey(LoginDesk);

/// The cable for a job that is such a key. It gets the cable in [`start`](ports::KeyCable::start), and gives it back when
/// it rests or is dropped.
pub struct KeyCable {
    users: &'static Users,
    key: &'static LoginKey,
    claim: Option<Claim<'static>>,
}

/// The state of the packets, for as long as the job goes on. It has room for the longest message, 7.6 KB, so it is in no
/// stack. None when the arena has no room for it.
pub fn packets(arena: &'static Arena) -> Option<Kept<Hid>> {
    // The job gives it its first channel.
    Kept::new(arena, || Hid::new(0))
}

impl LoginKey {
    pub const fn new() -> Self {
        Self(LoginDesk::new())
    }
}

impl Role for LoginKey {
    /// It leaves at once when it is recalled: whoever answered is gone, and the end of an answer would never come.
    fn play<'s>(&'s self, stage: Stage<'s>, arena: &'s Arena) -> Option<Placed<'s>> {
        Placed::new(arena, || async move {
            let room = stage.room(SecurityKeyState);
            let move_packets = async {
                select(stage.users.recalled(), self.0.play(SecurityKey::new(&room))).await;
            };
            stage.play(&room, pin!(move_packets)).await;
        })
    }
}

impl KeyCable {
    pub const fn new(users: &'static Users, key: &'static LoginKey) -> Self {
        Self { users, key, claim: None }
    }
}

impl ports::KeyCable for KeyCable {
    fn user(&self) -> Option<User> {
        let (OnCable::Program(name) | OnCable::Job(name)) = self.users.look().user?;
        Some(User::of(if name.is_empty() { NAMELESS } else { name.as_str() }))
    }

    fn has_cable(&self) -> bool {
        self.users.look().plug.is_some()
    }

    /// Whoever calls this asked for the [`user`](ports::KeyCable::user) before, so it is for the person.
    fn start(&mut self) {
        self.key.0.begin();
        self.claim = self.users.claim("Login key", By::Person, self.key).ok();
    }

    fn poll_change(&mut self, cx: &mut Context<'_>, is_here: bool) -> Poll<()> {
        self.key.0.poll_change(cx, is_here)
    }

    fn poll_read(&mut self, cx: &mut Context<'_>) -> Poll<Packet> {
        self.key.0.poll_read(cx)
    }

    fn poll_write(&mut self, cx: &mut Context<'_>, packet: &Packet) -> Poll<Result<(), NoComputer>> {
        self.key.0.poll_write(cx, packet).map_err(|Gone| NoComputer)
    }

    fn poll_sent(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), NoComputer>> {
        self.key.0.poll_sent(cx).map_err(|Gone| NoComputer)
    }

    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<CableLost> {
        let Some(claim) = &self.claim else { return Poll::Pending };
        match claim.state() {
            State::Lost => Poll::Ready(CableLost::Taken(self.user().unwrap_or_else(|| User::of(NAMELESS)))),
            State::NoRoom => Poll::Ready(CableLost::NoRoom),
            // The same as before, so this only leaves the waker for the next one.
            state => claim.poll_state(cx, Some(state)).map(|_| CableLost::NoRoom),
        }
    }

    fn rest(&mut self) {
        self.claim = None;
    }
}
