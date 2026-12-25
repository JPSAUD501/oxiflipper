// SPDX-License-Identifier: GPL-3.0-only

//! From contacts opening and closing to what the person meant. Time comes in as milliseconds, from any clock that does
//! not go back.

/// How long OK or Back stays down to count as held.
pub const HOLD: u32 = 500;
/// How long a direction stays down before it repeats, and how often it does.
pub const DELAY: u32 = 300;
pub const REPEAT: u32 = 110;
/// A key that is down for longer than this is no tap.
pub const TAP: u32 = 150;

/// A key by what it does for the person, whichever way the device is held.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Ok,
    Back,
}

impl Key {
    /// Each at the place that `key as usize` gives.
    pub const ALL: [Self; 6] = [Self::Up, Self::Down, Self::Left, Self::Right, Self::Ok, Self::Back];
}

/// How the person holds the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Turn {
    /// The keys on the right.
    #[default]
    Landscape,
    /// The keys on the left.
    LeftHanded,
    /// The display above the keys.
    Portrait,
}

impl Turn {
    pub const ALL: [Self; 3] = [Self::Landscape, Self::LeftHanded, Self::Portrait];

    /// The key the person means by the one that was pressed, named as in landscape.
    pub const fn key(self, pressed: Key) -> Key {
        match (self, pressed) {
            (Self::Landscape, key) | (_, key @ (Key::Ok | Key::Back)) => key,
            (Self::LeftHanded, Key::Up) | (Self::Portrait, Key::Right) => Key::Down,
            (Self::LeftHanded, Key::Down) | (Self::Portrait, Key::Left) => Key::Up,
            (Self::LeftHanded, Key::Left) | (Self::Portrait, Key::Up) => Key::Right,
            (Self::LeftHanded, Key::Right) | (Self::Portrait, Key::Down) => Key::Left,
        }
    }

    /// The other way round: the key to press for what the person means.
    pub const fn pressed(self, key: Key) -> Key {
        // Each way is a half or a quarter of a turn, so three more of them bring a key back to where it was.
        self.key(self.key(self.key(key)))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Touch {
    /// A direction as it goes down, so that it answers at once. OK and Back as they come up, because they can also be
    /// held, and so does any key that does what cannot be taken back.
    Press(Key),
    /// A direction that stays down.
    Repeat(Key),
    /// OK or Back, once, when it has been down for [`HOLD`], or at once where OK acts while it is down.
    Hold(Key),
    /// The end of a hold.
    Release(Key),
}

#[derive(Clone, Copy)]
struct Down {
    /// The key itself. What it means may change while it is down, when the person turns the picture with it.
    pressed: Key,
    key: Key,
    since: u32,
    /// When the last `Hold` or `Repeat` was given.
    last: Option<u32>,
    begins: Begins,
}

/// What a key is for as it goes down.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Begins {
    Pressed,
    /// It acts for as long as it is down, so it is held from the start.
    Held,
    /// A short one was not meant for this. Held, Back means the same everywhere, and nothing else is left of another
    /// key.
    OnlyHeld,
    /// For what cannot be taken back. It is done as the key comes up, however long that takes, and until then any other
    /// key is the way out of it.
    UntilUp,
    /// It is too early for what a held one does. A short one is never more than a letter, or a hint of how it is done.
    OnlyPressed,
}

/// Follows one key at a time. A second key ends the hold of the first, so whatever was being sent stops. Back also
/// takes back an OK that is not up yet: it is the way out of what the person is about to do.
#[derive(Default)]
pub struct Keys {
    down: Option<Down>,
    /// What the second of two quick keys said, given on the next tick. Only a key that ended another one waits here. An
    /// arrow under an OK that is on its way does not get this far: the shell keeps it until OK is up.
    next: Option<Touch>,
}

impl Keys {
    pub const fn new() -> Self {
        Self { down: None, next: None }
    }

    /// `pressed` is named as in landscape. From here on it is the key the person means.
    pub fn down(&mut self, pressed: Key, turn: Turn, begins: Begins, now: u32) -> Option<Touch> {
        let key = turn.key(pressed);
        let starts = begins == Begins::Held;
        if begins == Begins::OnlyHeld && key != Key::Back {
            return None;
        }
        self.touch(key);
        // Quick thumbs press the next key before they let go of the last one, which still counts.
        let ended = self.down.take().and_then(Self::end);
        // With three of them, what the second one said is still to be given, and it comes before this one.
        let ended = self.next.take().or(ended);
        self.down = Some(Down { pressed, key, since: now, last: starts.then_some(now), begins });
        let press = match can_be_held(key) {
            _ if begins == Begins::UntilUp => None,
            true if starts => Some(Touch::Hold(key)),
            true => None,
            false => Some(Touch::Press(key)),
        };
        if ended.is_some() {
            self.next = press;
        }
        ended.or(press)
    }

    /// The finger is on another key, named as the person means it, whatever that one does. Give it here also when it
    /// does nothing: the person may only want to get out of what OK is about to do. Says whether it was the way out of
    /// what cannot be taken back. Then it does not begin more of that.
    pub fn touch(&mut self, key: Key) -> bool {
        let was_armed = self.armed().is_some();
        self.down = self.down.filter(|down| {
            let is_ok = down.key == Key::Ok && down.last.is_none();
            key == down.key || !(down.begins == Begins::UntilUp || key == Key::Back && is_ok)
        });
        was_armed && self.armed().is_none()
    }

    /// Whether this key is down for something that did not begin yet.
    pub fn is_on_its_way(&self, key: Key) -> bool {
        self.down.is_some_and(|down| down.key == key && down.last.is_none())
    }

    /// The key that is down for what is done as it comes up.
    pub fn armed(&self) -> Option<Key> {
        self.down.filter(|down| down.begins == Begins::UntilUp).map(|down| down.key)
    }

    pub fn up(&mut self, pressed: Key) -> Option<Touch> {
        self.down.take_if(|down| down.pressed == pressed).and_then(Self::end)
    }

    /// While a key is down, a screen does not leave by itself: the person is doing something with it.
    pub const fn is_down(&self) -> bool {
        self.down.is_some()
    }

    /// Call it at least once per frame while a key is down.
    pub fn tick(&mut self, now: u32) -> Option<Touch> {
        if let Some(touch) = self.next.take() {
            return Some(touch);
        }
        let down = self.down.as_mut().filter(|down| down.begins != Begins::UntilUp)?;
        let touch = match (can_be_held(down.key), down.last) {
            (true, None) if since(down.since, now) >= HOLD => Touch::Hold(down.key),
            (false, None) if since(down.since, now) >= DELAY => Touch::Repeat(down.key),
            (false, Some(last)) if since(last, now) >= REPEAT => Touch::Repeat(down.key),
            _ => return None,
        };
        down.last = Some(now);
        // Whoever held it did not want a short one either.
        (down.begins != Begins::OnlyPressed).then_some(touch)
    }

    /// For when the keys come to mean something else while one may still be down: it says nothing more until it is
    /// pressed again. Only Back can still get to its hold, which opens the quick panel from anywhere.
    pub fn let_go(&mut self) {
        self.next = None;
        self.down =
            self.down.filter(|down| down.key == Key::Back).map(|down| Down { begins: Begins::OnlyHeld, ..down });
    }

    /// The key that is on its way to a hold, and how far it is, from 0 to [`HOLD`].
    pub fn holding(&self, now: u32) -> Option<(Key, u32)> {
        let down = self
            .down
            .filter(|down| can_be_held(down.key) && down.last.is_none())
            .filter(|down| !matches!(down.begins, Begins::OnlyPressed | Begins::UntilUp))?;
        Some((down.key, since(down.since, now).min(HOLD)))
    }

    fn end(down: Down) -> Option<Touch> {
        match down.last {
            _ if down.begins == Begins::UntilUp => Some(Touch::Press(down.key)),
            _ if !can_be_held(down.key) => None,
            Some(_) => Some(Touch::Release(down.key)),
            None => (down.begins != Begins::OnlyHeld).then_some(Touch::Press(down.key)),
        }
    }
}

const fn can_be_held(key: Key) -> bool {
    matches!(key, Key::Ok | Key::Back)
}

const fn since(then: u32, now: u32) -> u32 {
    now.wrapping_sub(then)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_short_ok_is_a_press_and_a_long_one_is_only_a_hold() {
        let mut keys = Keys::new();
        assert_eq!(keys.down(Key::Ok, Turn::Landscape, Begins::Pressed, 0), None);
        assert_eq!(keys.tick(HOLD - 1), None);
        assert_eq!(keys.up(Key::Ok), Some(Touch::Press(Key::Ok)));

        keys.down(Key::Ok, Turn::Landscape, Begins::Pressed, 1000);
        assert_eq!(keys.tick(1000 + HOLD), Some(Touch::Hold(Key::Ok)));
        assert_eq!(keys.tick(1000 + 3 * HOLD), None);
        assert_eq!(keys.up(Key::Ok), Some(Touch::Release(Key::Ok)));
    }

    #[test]
    fn a_direction_answers_at_once_and_then_repeats() {
        let mut keys = Keys::new();
        assert_eq!(keys.down(Key::Down, Turn::Landscape, Begins::Pressed, 0), Some(Touch::Press(Key::Down)));
        assert_eq!(keys.tick(DELAY - 1), None);
        assert_eq!(keys.tick(DELAY), Some(Touch::Repeat(Key::Down)));
        assert_eq!(keys.tick(DELAY + REPEAT - 1), None);
        assert_eq!(keys.tick(DELAY + REPEAT), Some(Touch::Repeat(Key::Down)));
        assert_eq!(keys.up(Key::Down), None);
    }

    #[test]
    fn any_other_key_ends_a_hold() {
        let mut keys = Keys::new();
        keys.down(Key::Ok, Turn::Landscape, Begins::Pressed, 0);
        keys.tick(HOLD);
        assert_eq!(keys.down(Key::Back, Turn::Landscape, Begins::Pressed, HOLD + 50), Some(Touch::Release(Key::Ok)));
        assert_eq!(keys.up(Key::Ok), None);
        assert_eq!(keys.up(Key::Back), Some(Touch::Press(Key::Back)));
    }

    #[test]
    fn back_takes_back_an_ok_that_is_not_up_yet() {
        let mut keys = Keys::new();
        keys.down(Key::Ok, Turn::Landscape, Begins::Pressed, 0);
        assert_eq!(keys.down(Key::Back, Turn::Landscape, Begins::Pressed, 60), None);
        assert_eq!(keys.up(Key::Ok), None);
        assert_eq!(keys.up(Key::Back), Some(Touch::Press(Key::Back)));
    }

    #[test]
    fn what_cannot_be_taken_back_waits_for_the_key_to_come_up() {
        let mut keys = Keys::new();
        for key in [Key::Ok, Key::Right] {
            assert_eq!(keys.down(key, Turn::Landscape, Begins::UntilUp, 0), None);
            assert_eq!((keys.tick(3 * HOLD), keys.holding(3 * HOLD)), (None, None));
            assert_eq!(keys.up(key), Some(Touch::Press(key)));
        }

        keys.down(Key::Ok, Turn::Landscape, Begins::UntilUp, 5000);
        assert_eq!(keys.down(Key::Up, Turn::Landscape, Begins::Pressed, 5090), Some(Touch::Press(Key::Up)));
        assert_eq!((keys.tick(5100), keys.up(Key::Ok)), (None, None));
    }

    #[test]
    fn two_quick_keys_both_count() {
        let mut keys = Keys::new();
        keys.down(Key::Back, Turn::Landscape, Begins::Pressed, 0);
        assert_eq!(keys.down(Key::Right, Turn::Landscape, Begins::Pressed, 80), Some(Touch::Press(Key::Back)));
        assert_eq!(keys.tick(90), Some(Touch::Press(Key::Right)));
        assert_eq!(keys.up(Key::Back), None);
        assert_eq!(keys.tick(80 + DELAY), Some(Touch::Repeat(Key::Right)));
    }

    #[test]
    fn three_quick_keys_count_in_their_order() {
        let mut keys = Keys::new();
        keys.down(Key::Back, Turn::Landscape, Begins::Pressed, 0);
        assert_eq!(keys.down(Key::Right, Turn::Landscape, Begins::Pressed, 50), Some(Touch::Press(Key::Back)));
        assert_eq!(keys.down(Key::Down, Turn::Landscape, Begins::Pressed, 55), Some(Touch::Press(Key::Right)));
        assert_eq!(keys.tick(60), Some(Touch::Press(Key::Down)));
        assert_eq!(keys.tick(70), None);
    }

    #[test]
    fn a_key_from_before_a_change_says_nothing_after_it() {
        // The clock goes round in the middle.
        let start = u32::MAX - 100;
        let mut keys = Keys::new();
        keys.down(Key::Ok, Turn::Landscape, Begins::Pressed, start);
        keys.let_go();
        assert_eq!(keys.tick(start.wrapping_add(50 + HOLD)), None);
        assert_eq!(keys.up(Key::Ok), None);
    }

    #[test]
    fn back_held_through_a_change_is_still_a_hold_and_a_short_one_is_nothing() {
        for up_at in [HOLD - 1, HOLD + 1] {
            let mut keys = Keys::new();
            keys.down(Key::Back, Turn::Landscape, Begins::Pressed, 0);
            keys.let_go();
            let is_held = up_at > HOLD;
            assert_eq!(keys.tick(up_at), is_held.then_some(Touch::Hold(Key::Back)));
            assert_eq!(keys.up(Key::Back), is_held.then_some(Touch::Release(Key::Back)));
        }
    }

    #[test]
    fn a_key_that_turns_the_picture_is_let_go_of_all_the_same() {
        let mut keys = Keys::new();
        assert_eq!(keys.down(Key::Right, Turn::Landscape, Begins::Pressed, 0), Some(Touch::Press(Key::Right)));
        // Now it is held in portrait, where this key means Down.
        keys.up(Key::Right);
        assert_eq!(keys.tick(HOLD), None);
        assert_eq!(keys.down(Key::Right, Turn::Portrait, Begins::Pressed, HOLD), Some(Touch::Press(Key::Down)));
    }
}
