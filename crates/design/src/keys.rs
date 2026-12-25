// SPDX-License-Identifier: GPL-3.0-only

//! From contacts opening and closing to what the person meant. Time comes in as milliseconds, from any clock that does
//! not go back.

/// How long OK or Back stays down to count as held. A signal takes this long to be sent on purpose.
pub const HOLD: u32 = 500;
/// How long a direction stays down before it repeats, and how often it does.
pub const DELAY: u32 = 300;
pub const REPEAT: u32 = 110;
/// How long keys are ignored after a screen changes by itself, so that none lands on what was not there yet.
pub const SETTLE: u32 = 300;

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
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Touch {
    /// A direction as it goes down, so that it answers at once. OK and Back as they come up, because they can also be
    /// held.
    Press(Key),
    /// A direction that stays down.
    Repeat(Key),
    /// OK or Back, once, when it has been down for [`HOLD`].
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
    /// It is a Back from another screen. Held, it means the same on all of them, and a short one was not for this.
    is_only_held: bool,
}

/// Follows one key at a time. A second key ends the hold of the first, so whatever was being sent stops.
#[derive(Default)]
pub struct Keys {
    down: Option<Down>,
    /// What the second of two quick keys said, given on the next tick.
    next: Option<Touch>,
    ignored_until: Option<u32>,
    /// The key that counts all the same until then.
    kept: Option<Key>,
}

impl Keys {
    pub const fn new() -> Self {
        Self { down: None, next: None, ignored_until: None, kept: None }
    }

    /// `pressed` is named as in landscape. From here on it is the key the person means.
    pub fn down(&mut self, pressed: Key, turn: Turn, now: u32) -> Option<Touch> {
        let key = turn.key(pressed);
        let is_only_held = self.is_ignoring(key, now);
        if is_only_held && key != Key::Back {
            return None;
        }
        // Quick thumbs press the next key before they let go of the last one, which still counts.
        let ended = self.down.take().and_then(Self::end);
        // With three of them, what the second one said is still to be given, and it comes before this one.
        let ended = self.next.take().or(ended);
        self.down = Some(Down { pressed, key, since: now, last: None, is_only_held });
        let press = (!can_be_held(key)).then_some(Touch::Press(key));
        if ended.is_some() {
            self.next = press;
        }
        ended.or(press)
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
        let down = self.down.as_mut()?;
        let touch = match (can_be_held(down.key), down.last) {
            (true, None) if since(down.since, now) >= HOLD => Touch::Hold(down.key),
            (false, None) if since(down.since, now) >= DELAY => Touch::Repeat(down.key),
            (false, Some(last)) if since(last, now) >= REPEAT => Touch::Repeat(down.key),
            _ => return None,
        };
        down.last = Some(now);
        Some(touch)
    }

    /// For when the keys come to mean something else while one may still be down: it says nothing more until it is pressed
    /// again. Unlike after [`Self::settle`], a new press counts at once. Only Back can still get to its hold, which opens
    /// the quick panel from anywhere.
    pub fn let_go(&mut self) {
        self.next = None;
        self.down = self.down.filter(|down| down.key == Key::Back).map(|down| Down { is_only_held: true, ..down });
    }

    /// For when OK comes to mean something else by itself. Going back to a screen where it means the same does not need
    /// it, and then a person who tries again at once is not ignored.
    /// A key that was down says nothing more until it is pressed again.
    pub fn settle(&mut self, now: u32) {
        self.settle_but(None, now);
    }

    /// The same, but this key still does what it did, so a new press of it counts at once.
    pub fn settle_but(&mut self, kept: Option<Key>, now: u32) {
        self.let_go();
        (self.ignored_until, self.kept) = (Some(now.wrapping_add(SETTLE)), kept);
    }

    /// The key that is on its way to a hold, and how far it is, from 0 to [`HOLD`].
    pub fn holding(&self, now: u32) -> Option<(Key, u32)> {
        let down = self.down.filter(|down| can_be_held(down.key) && down.last.is_none())?;
        Some((down.key, since(down.since, now).min(HOLD)))
    }

    /// Whether this comes too soon after [`Self::settle`]. A held Back opens the quick panel from anywhere.
    pub fn ignores(&mut self, touch: Touch, now: u32) -> bool {
        let (Touch::Press(key) | Touch::Repeat(key) | Touch::Hold(key) | Touch::Release(key)) = touch;
        touch != Touch::Hold(Key::Back) && self.is_ignoring(key, now)
    }

    fn is_ignoring(&mut self, key: Key, now: u32) -> bool {
        // Half the range of the clock: more than that means the moment has passed.
        let ignoring = self.ignored_until.is_some_and(|until| until.wrapping_sub(now).wrapping_sub(1) < u32::MAX / 2);
        if !ignoring {
            self.ignored_until = None;
        }
        ignoring && self.kept != Some(key)
    }

    fn end(down: Down) -> Option<Touch> {
        match down.last {
            _ if !can_be_held(down.key) => None,
            Some(_) => Some(Touch::Release(down.key)),
            None => (!down.is_only_held).then_some(Touch::Press(down.key)),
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
        assert_eq!(keys.down(Key::Ok, Turn::Landscape, 0), None);
        assert_eq!(keys.tick(HOLD - 1), None);
        assert_eq!(keys.up(Key::Ok), Some(Touch::Press(Key::Ok)));

        keys.down(Key::Ok, Turn::Landscape, 1000);
        assert_eq!(keys.tick(1000 + HOLD), Some(Touch::Hold(Key::Ok)));
        assert_eq!(keys.tick(1000 + 3 * HOLD), None);
        assert_eq!(keys.up(Key::Ok), Some(Touch::Release(Key::Ok)));
    }

    #[test]
    fn a_direction_answers_at_once_and_then_repeats() {
        let mut keys = Keys::new();
        assert_eq!(keys.down(Key::Down, Turn::Landscape, 0), Some(Touch::Press(Key::Down)));
        assert_eq!(keys.tick(DELAY - 1), None);
        assert_eq!(keys.tick(DELAY), Some(Touch::Repeat(Key::Down)));
        assert_eq!(keys.tick(DELAY + REPEAT - 1), None);
        assert_eq!(keys.tick(DELAY + REPEAT), Some(Touch::Repeat(Key::Down)));
        assert_eq!(keys.up(Key::Down), None);
    }

    #[test]
    fn any_other_key_ends_a_hold() {
        let mut keys = Keys::new();
        keys.down(Key::Ok, Turn::Landscape, 0);
        keys.tick(HOLD);
        assert_eq!(keys.down(Key::Back, Turn::Landscape, HOLD + 50), Some(Touch::Release(Key::Ok)));
        assert_eq!(keys.up(Key::Ok), None);
        assert_eq!(keys.up(Key::Back), Some(Touch::Press(Key::Back)));
    }

    #[test]
    fn two_quick_keys_both_count() {
        let mut keys = Keys::new();
        keys.down(Key::Ok, Turn::Landscape, 0);
        assert_eq!(keys.down(Key::Right, Turn::Landscape, 80), Some(Touch::Press(Key::Ok)));
        assert_eq!(keys.tick(90), Some(Touch::Press(Key::Right)));
        assert_eq!(keys.up(Key::Ok), None);
        assert_eq!(keys.tick(80 + DELAY), Some(Touch::Repeat(Key::Right)));
    }

    #[test]
    fn three_quick_keys_count_in_their_order() {
        let mut keys = Keys::new();
        keys.down(Key::Ok, Turn::Landscape, 0);
        assert_eq!(keys.down(Key::Right, Turn::Landscape, 50), Some(Touch::Press(Key::Ok)));
        assert_eq!(keys.down(Key::Down, Turn::Landscape, 55), Some(Touch::Press(Key::Right)));
        assert_eq!(keys.tick(60), Some(Touch::Press(Key::Down)));
        assert_eq!(keys.tick(70), None);
    }

    #[test]
    fn a_key_from_before_a_change_says_nothing_after_it() {
        // The clock goes round in the middle.
        let start = u32::MAX - 100;
        let mut keys = Keys::new();
        keys.down(Key::Ok, Turn::Landscape, start);
        keys.settle(start.wrapping_add(50));
        assert_eq!(keys.tick(start.wrapping_add(50 + HOLD)), None);
        assert_eq!(keys.up(Key::Ok), None);

        keys.settle(start);
        assert_eq!(keys.down(Key::Down, Turn::Landscape, start.wrapping_add(SETTLE - 1)), None);
        assert_eq!(keys.down(Key::Down, Turn::Landscape, start.wrapping_add(SETTLE)), Some(Touch::Press(Key::Down)));
    }

    #[test]
    fn back_held_through_a_change_is_still_a_hold_and_a_short_one_is_nothing() {
        for up_at in [HOLD - 1, HOLD + 1] {
            let mut keys = Keys::new();
            keys.down(Key::Back, Turn::Landscape, 0);
            keys.settle(100);
            let is_held = up_at > HOLD;
            assert_eq!(keys.tick(up_at), is_held.then_some(Touch::Hold(Key::Back)));
            assert_eq!(keys.up(Key::Back), is_held.then_some(Touch::Release(Key::Back)));
        }
    }

    #[test]
    fn a_key_that_turns_the_picture_is_let_go_of_all_the_same() {
        let mut keys = Keys::new();
        assert_eq!(keys.down(Key::Right, Turn::Landscape, 0), Some(Touch::Press(Key::Right)));
        // Now it is held in portrait, where this key means Down.
        keys.up(Key::Right);
        assert_eq!(keys.tick(HOLD), None);
        assert_eq!(keys.down(Key::Right, Turn::Portrait, HOLD), Some(Touch::Press(Key::Down)));
    }
}
