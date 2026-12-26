// SPDX-License-Identifier: GPL-3.0-only

//! The keys that a program presses, and those that it is told about. A program speaks of what a touch was, as every
//! Flipper does, and the interface knows only of keys that go down and come up.

use oxiflipper_design::{HOLD, Key};
use oxiflipper_protocol::gui::{InputKey, InputType};

/// How many things to do can wait for the interface, which does one each time that it looks.
const MOST_ASKED: usize = 32;
const MOST_HAPPENED: usize = 16;
/// When a key that is down is a long one for programs, and how often it repeats then, as upstream has it.
const LONG: u64 = 300;
const REPEAT: u64 = 150;

/// The first that went in comes out first.
struct Queue<T, const N: usize> {
    places: [Option<T>; N],
    first: usize,
    count: usize,
}

impl<T, const N: usize> Queue<T, N> {
    const fn new() -> Self {
        Self { places: [const { None }; N], first: 0, count: 0 }
    }

    fn first(&self) -> Option<&T> {
        self.places[self.first].as_ref()
    }

    /// False when there is no room.
    fn put(&mut self, thing: T) -> bool {
        let has_room = self.count < N;
        if has_room {
            self.places[(self.first + self.count) % N] = Some(thing);
            self.count += 1;
        }
        has_room
    }

    fn take(&mut self) -> Option<T> {
        let thing = self.places[self.first].take()?;
        self.first = (self.first + 1) % N;
        self.count -= 1;
        Some(thing)
    }
}

/// A key goes down or comes up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Move {
    pub key: Key,
    pub is_down: bool,
}

#[derive(Clone, Copy)]
struct Down {
    since: u64,
    /// Its program wants what a held key does, whenever it lets go of it.
    is_long: bool,
}

/// What programs did with the keys, until the interface does it in the same order.
pub struct Pressing {
    asked: Queue<(Key, InputType), MOST_ASKED>,
    down: [Option<Down>; Key::ALL.len()],
    /// Every key that is down comes up before anything else.
    lets_go: bool,
}

impl Default for Pressing {
    fn default() -> Self {
        Self::new()
    }
}

impl Pressing {
    pub const fn new() -> Self {
        Self { asked: Queue::new(), down: [None; Key::ALL.len()], lets_go: false }
    }

    pub fn press(&mut self, key: InputKey, r#type: InputType) {
        if !self.asked.put((key_of(key), r#type)) {
            // One that is lost could be the one that lets go of a key.
            self.let_go();
        }
    }

    /// What was not done yet is not done any more, and no key stays down.
    pub fn let_go(&mut self) {
        self.asked = Queue::new();
        self.lets_go = true;
    }

    /// The next that a key does now. Call it again after that: a key that is only touched goes down and comes up.
    pub fn next(&mut self, now: u64) -> Option<Move> {
        loop {
            if self.lets_go {
                if let Some(key) = Key::ALL.into_iter().find(|key| self.down[*key as usize].take().is_some()) {
                    return Some(Move { key, is_down: false });
                }
                self.lets_go = false;
            }
            let (key, r#type) = *self.asked.first()?;
            let down = &mut self.down[key as usize];
            match (r#type, *down) {
                (InputType::Release, Some(Down { since, is_long })) => {
                    if is_long && now < since + u64::from(HOLD) {
                        return None;
                    }
                    self.asked.take();
                    *down = None;
                    return Some(Move { key, is_down: false });
                }
                (InputType::Long, Some(down)) if !down.is_long => {
                    self.asked.take();
                    self.down[key as usize] = Some(Down { is_long: true, ..down });
                }
                // It comes up by itself when its program says no more than this.
                (InputType::Short | InputType::Long | InputType::Repeat, None) => {
                    *down = Some(Down { since: now, is_long: r#type == InputType::Long });
                    self.asked.places[self.asked.first] = Some((key, InputType::Release));
                    return Some(Move { key, is_down: true });
                }
                (InputType::Press, None) => {
                    self.asked.take();
                    *down = Some(Down { since: now, is_long: false });
                    return Some(Move { key, is_down: true });
                }
                // The key says these by itself while it is down, and nothing when it is up.
                _ => _ = self.asked.take(),
            }
        }
    }

    /// When [`Pressing::next`] has something, if nothing else is asked for.
    pub fn wakes_at(&self) -> Option<u64> {
        if self.lets_go {
            return Some(0);
        }
        let (key, r#type) = self.asked.first()?;
        Some(match (r#type, self.down[*key as usize]) {
            (InputType::Release, Some(Down { since, is_long: true })) => since + u64::from(HOLD),
            _ => 0,
        })
    }
}

/// What the keys do, in the words of programs.
pub struct Watching {
    down: Option<(Key, u64, bool)>,
    happened: Queue<(InputKey, InputType), MOST_HAPPENED>,
}

impl Default for Watching {
    fn default() -> Self {
        Self::new()
    }
}

impl Watching {
    pub const fn new() -> Self {
        Self { down: None, happened: Queue::new() }
    }

    pub fn moved(&mut self, Move { key, is_down }: Move, now: u64) {
        self.look(now);
        let name = name_of(key);
        if is_down {
            self.happened.put((name, InputType::Press));
            self.down = Some((key, now + LONG, false));
        } else {
            // One that went down before another one is no short one, and only comes up.
            if let Some((_, _, false)) = self.down.take_if(|(down, ..)| *down == key) {
                self.happened.put((name, InputType::Short));
            }
            self.happened.put((name, InputType::Release));
        }
    }

    /// The next thing that happened. What a program does not take in time is lost.
    pub fn next(&mut self, now: u64) -> Option<(InputKey, InputType)> {
        self.look(now);
        self.happened.take()
    }

    fn look(&mut self, now: u64) {
        let Some((key, at, is_long)) = &mut self.down else { return };
        if now < *at {
            return;
        }
        let r#type = if *is_long { InputType::Repeat } else { InputType::Long };
        self.happened.put((name_of(*key), r#type));
        // After a pause it repeats once, and not once for each time that nobody looked.
        (*at, *is_long) = (now + REPEAT, true);
    }
}

const fn key_of(key: InputKey) -> Key {
    match key {
        InputKey::Up => Key::Up,
        InputKey::Down => Key::Down,
        InputKey::Right => Key::Right,
        InputKey::Left => Key::Left,
        InputKey::Ok => Key::Ok,
        InputKey::Back => Key::Back,
    }
}

const fn name_of(key: Key) -> InputKey {
    match key {
        Key::Up => InputKey::Up,
        Key::Down => InputKey::Down,
        Key::Right => InputKey::Right,
        Key::Left => InputKey::Left,
        Key::Ok => InputKey::Ok,
        Key::Back => InputKey::Back,
    }
}

/// The key that does the same as a letter on a screen that takes no text.
pub fn key_for(letter: u8) -> Option<InputKey> {
    Some(match letter {
        0x11 => InputKey::Up,
        0x12 => InputKey::Down,
        0x13 => InputKey::Right,
        0x14 => InputKey::Left,
        b'\r' => InputKey::Ok,
        0x08 | 0x1b => InputKey::Back,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use super::*;

    /// All that the keys do, in milliseconds, when the interface looks every 10.
    fn play(pressing: &mut Pressing, from: u64) -> Vec<(u64, Key, bool)> {
        (from..from + 2_000)
            .step_by(10)
            .filter_map(|now| pressing.next(now).map(|Move { key, is_down }| (now, key, is_down)))
            .collect()
    }

    #[test]
    fn what_programs_send_at_once_is_what_a_finger_does() {
        use InputType::{Long, Press, Release, Repeat, Short};
        let mut pressing = Pressing::new();
        // As qFlipper sends a click, a script a long touch, and an old one only the middle of it.
        for (key, r#type) in [
            (InputKey::Ok, Press),
            (InputKey::Ok, Short),
            (InputKey::Ok, Release),
            (InputKey::Back, Press),
            (InputKey::Back, Long),
            (InputKey::Back, Repeat),
            (InputKey::Back, Release),
            (InputKey::Up, Short),
            (InputKey::Down, Long),
            (InputKey::Left, Release),
        ] {
            pressing.press(key, r#type);
        }
        let done = [
            (0, Key::Ok, true),
            (10, Key::Ok, false),
            (20, Key::Back, true),
            (520, Key::Back, false),
            (530, Key::Up, true),
            (540, Key::Up, false),
            (550, Key::Down, true),
            (1_050, Key::Down, false),
        ];
        assert_eq!(play(&mut pressing, 0), done);
        assert_eq!(pressing.wakes_at(), None);
    }

    #[test]
    fn a_key_never_stays_down_when_its_program_is_gone_or_too_quick() {
        let mut pressing = Pressing::new();
        pressing.press(InputKey::Ok, InputType::Press);
        assert_eq!(play(&mut pressing, 0), [(0, Key::Ok, true)]);
        for _ in 0..MOST_ASKED + 1 {
            pressing.press(InputKey::Up, InputType::Short);
        }
        assert_eq!(play(&mut pressing, 5_000), [(5_000, Key::Ok, false)]);
    }

    #[test]
    fn a_program_hears_of_keys_as_from_every_flipper() {
        let mut watching = Watching::new();
        let mut all = Vec::new();
        for now in (0..1_000).step_by(10) {
            for (at, key, is_down) in
                [(0, Key::Ok, true), (100, Key::Ok, false), (200, Key::Up, true), (800, Key::Up, false)]
            {
                if at == now {
                    watching.moved(Move { key, is_down }, now);
                }
            }
            while let Some((key, r#type)) = watching.next(now) {
                all.push((now, key, r#type));
            }
        }
        use InputType::{Long, Press, Release, Repeat, Short};
        let expected = [
            (0, InputKey::Ok, Press),
            (100, InputKey::Ok, Short),
            (100, InputKey::Ok, Release),
            (200, InputKey::Up, Press),
            (500, InputKey::Up, Long),
            (650, InputKey::Up, Repeat),
            (800, InputKey::Up, Repeat),
            (800, InputKey::Up, Release),
        ];
        assert_eq!(all, expected);
    }
}
