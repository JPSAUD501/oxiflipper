// SPDX-License-Identifier: GPL-3.0-only

/// For how long the person is called as often as the app says. Who did not come by then is not there, and a device that
/// goes on like that has no battery left when they are.
const PATIENCE: u32 = 5 * 60_000;
/// And how often after that.
const SELDOM: u32 = 60_000;

/// Calls the person again and again, until the app drops it because of a key.
#[derive(Clone, Copy, Debug)]
pub struct Alarm {
    began: u32,
    every: u32,
    /// How many more rounds. None is that it goes on until there is a key.
    left: Option<u8>,
    next: Option<u32>,
}

impl Alarm {
    /// The first round is now. `every` is from the start of one to the start of the next.
    pub const fn new(now: u32, every: u32) -> Self {
        Self { began: now, every, left: None, next: Some(now) }
    }

    /// Only so many times.
    #[must_use]
    pub const fn times(self, count: u8) -> Self {
        Self { left: Some(count), ..self }
    }

    pub const fn wakes(&self) -> Option<u32> {
        self.next
    }

    /// Whether there is a round now, and then the next one is set.
    pub fn is_due(&mut self, now: u32) -> bool {
        let Some(next) = self.next.filter(|next| now.wrapping_sub(*next) as i32 >= 0) else { return false };
        self.left = self.left.map(|left| left.saturating_sub(1));
        let every = if now.wrapping_sub(self.began) < PATIENCE { self.every } else { SELDOM };
        // The round after a late one does not come at once.
        let from = if now.wrapping_sub(next) < every { next } else { now };
        self.next = (self.left != Some(0)).then(|| from.wrapping_add(every));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// When the rounds are, with an app that is called each 10 ms.
    fn rounds(mut alarm: Alarm, now: u32, until: u32) -> usize {
        (0..until).step_by(10).filter(|after| alarm.is_due(now.wrapping_add(*after))).count()
    }

    #[test]
    fn it_calls_so_many_times_or_until_there_is_a_key_but_less_and_less() {
        // The clock goes round on the way.
        let now = u32::MAX - 5_000;
        assert_eq!(rounds(Alarm::new(now, 3_000).times(4), now, 60_000), 4);
        let alarm = Alarm::new(now, 1_000);
        assert_eq!(rounds(alarm, now, PATIENCE), 300);
        assert_eq!(rounds(alarm, now, PATIENCE + 10 * SELDOM), 310);
    }
}
