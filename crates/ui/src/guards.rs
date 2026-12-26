// SPDX-License-Identifier: GPL-3.0-only

//! Whether a key counts right now. A key is for the picture that was there as it went down, so none may land on what
//! came in its place. [`Keys`](oxiflipper_design::Keys) knows what the finger did, and this what it was meant for.

use oxiflipper_design::{Begins, Key, Meaning, TAP, Takes, Touch};

/// How long keys are ignored after a screen changes by itself, so that none lands on what was not there yet. The second
/// half of a double tap comes in this time, too.
pub const SETTLE: u32 = 300;
/// How long it takes to see what is there, before something is done that cannot be taken back: a question that comes
/// while the person goes through a list, a display that was dark, a script that could run again.
pub const ASKED: u32 = 700;

/// Something does not count for this long.
#[derive(Clone, Copy)]
struct Wait {
    time: u32,
    /// It did not begin while the key that it is about is still down. The next press of it is what has to wait.
    since: Option<u32>,
}

impl Wait {
    const fn new(time: u32, now: u32) -> Self {
        Self { time, since: Some(now) }
    }

    /// With a clock that goes round, more than half of its range means that the moment has passed.
    fn is_on(&self, now: u32) -> bool {
        self.since.is_none_or(|since| since.wrapping_add(self.time).wrapping_sub(now).wrapping_sub(1) < u32::MAX / 2)
    }

    /// Whichever of them ends later. While the key is down nobody knows when that is, so it is then the longer one from
    /// the moment the key is up.
    fn or_longer(self, before: Option<Self>, now: u32) -> Self {
        let Some(before) = before.filter(|before| before.is_on(now)) else { return self };
        let (Some(since), Some(before_that)) = (self.since, before.since) else {
            return Self { time: self.time.max(before.time), since: None };
        };
        let left = |since: u32, time| since.wrapping_sub(now).wrapping_add(time);
        if left(before_that, before.time) > left(since, self.time) { before } else { self }
    }
}

pub struct Guards {
    /// Each key that is down, whatever became of what it said, or that was a moment ago.
    fingers: [Option<Wait>; 6],
    /// What each key did as it went down, in the order of [`Key`]. It does that or nothing, however late it speaks.
    began_as: [Option<Meaning>; 6],
    /// What OK did when it is held, where that is something else.
    began_held: Option<Meaning>,
    /// What cannot be taken back, with each key that was down as another screen came, or right before. The finger that
    /// did something there is not for what is here.
    stale: [Option<Wait>; 6],
    /// Each key that came to do something else by itself, while the person was still on the way to what it did.
    unsure: [Option<Wait>; 6],
    /// Every key but this one, because another screen came by itself.
    settling: Option<(Wait, Option<Key>)>,
    /// The key that would be the second half of a double tap. After any other key it is not.
    tapped: Option<(Key, Wait)>,
    /// What cannot be taken back, because the screen just came, whoever brought it, or the display was dark.
    unread: Option<Wait>,
    /// Since when OK is down all the same, where it sends for as long as it is.
    resting: Option<u32>,
}

impl Guards {
    pub const fn new() -> Self {
        Self {
            fingers: [None; _],
            began_as: [None; _],
            began_held: None,
            stale: [None; _],
            unsure: [None; _],
            settling: None,
            tapped: None,
            unread: None,
            resting: None,
        }
    }

    /// The finger is on a key, whatever it does there.
    pub fn touch(&mut self, key: Key) {
        self.fingers[key as usize] = Some(Wait { time: SETTLE, since: None });
    }

    pub fn is_down(&self, key: Key) -> bool {
        self.fingers[key as usize].is_some_and(|finger| finger.since.is_none())
    }

    /// A key goes down where it does this. Says what of it counts, if anything does. `commits` is whether that cannot
    /// be taken back, also when it only comes once the person could read what it is about.
    ///
    /// Who is in a hurry does not tap twice, but again and again. So a tap that does not count makes the next one wait
    /// as long, for whatever cannot be taken back. Anything else waits once: who hits a key that ends something means
    /// it.
    pub fn begin(&mut self, key: Key, meaning: Option<Meaning>, commits: bool, now: u32) -> Option<Begins> {
        self.tick(now);
        self.began_as[key as usize] = meaning;
        self.tapped = self.tapped.filter(|(tapped, _)| key == *tapped);
        let starts = meaning.is_some_and(|meaning| meaning.takes == Takes::Down);
        self.resting = (key == Key::Ok && starts && self.tapped.is_some()).then_some(now);

        let settling = self.settling.filter(|(_, kept)| *kept != Some(key)).map(|(wait, _)| wait);
        let tapped = self.tapped.map(|(_, wait)| wait);
        let of_commits = [self.unread, self.stale[key as usize]].map(|wait| wait.filter(|_| commits));
        let waits = [tapped, settling, self.unsure[key as usize]];
        // Only what a held key does cannot be taken back, so a tap takes no time away from it.
        let is_held = meaning.is_some_and(|meaning| meaning.takes == Takes::Hold);
        if is_held && waits.iter().all(Option::is_none) && of_commits.iter().any(Option::is_some) {
            return Some(Begins::OnlyPressed);
        }
        let waits = waits.into_iter().chain(of_commits);
        if let Some(time) = waits.flatten().map(|wait| wait.time).max() {
            if commits {
                self.wait(key, time, now);
            }
            // Held, it opens the quick panel from anywhere.
            return (key == Key::Back).then_some(Begins::OnlyHeld);
        }
        if commits && meaning.is_none() {
            self.wait(key, SETTLE, now);
        }
        let is_press = meaning.is_some_and(|meaning| meaning.takes == Takes::Press);
        Some(if starts {
            Begins::Held
        } else if commits && is_press {
            Begins::UntilUp
        } else {
            Begins::Pressed
        })
    }

    /// OK also has a second use here, when it is held. `begins` is what counts of a press. When it is too early for what
    /// the second one does, only the press is left.
    pub fn begin_held(&mut self, held: Option<Meaning>, begins: Option<Begins>) -> Option<Begins> {
        self.began_held = held;
        let waits = [self.unread, self.stale[Key::Ok as usize]];
        let is_early = held.is_some_and(|held| held.commits) && waits.iter().any(Option::is_some);
        begins.map(|begins| if is_early && begins == Begins::Pressed { Begins::OnlyPressed } else { begins })
    }

    /// The key is up.
    pub fn end(&mut self, key: Key, now: u32) {
        self.resting = self.resting.filter(|_| key != Key::Ok);
        let tapped = self.tapped.iter_mut().filter(|(tapped, _)| *tapped == key).map(|(_, wait)| wait);
        let waits = [&mut self.fingers, &mut self.unsure, &mut self.stale]
            .into_iter()
            .filter_map(|waits| waits[key as usize].as_mut());
        for wait in tapped.chain(waits) {
            wait.since.get_or_insert(now);
        }
    }

    fn wait_for(&self, key: Key, time: u32, now: u32) -> Wait {
        Wait { time, since: (!self.is_down(key)).then_some(now) }
    }

    pub fn is_resting(&self) -> bool {
        self.resting.is_some()
    }

    /// Whether OK was down for long enough by now to be no tap. It says so once.
    pub fn has_rested(&mut self, now: u32) -> bool {
        let has_rested = self.resting.is_some_and(|since| now.wrapping_sub(since) >= TAP);
        if has_rested {
            (self.resting, self.tapped) = (None, None);
        }
        has_rested && !self.is_unsure(Key::Ok, now)
    }

    /// Whether what cannot be taken back is not done with this key yet. The picture says so.
    pub fn is_too_early(&self, key: Key, now: u32) -> bool {
        let is_on = |wait: Wait| wait.is_on(now);
        self.is_unsure(key, now)
            || self.unread.is_some_and(is_on)
            || self.stale[key as usize].is_some_and(is_on)
            || self.settling.is_some_and(|(wait, kept)| kept != Some(key) && is_on(wait))
            || self.tapped.is_some_and(|(tapped, wait)| tapped == key && is_on(wait))
    }

    pub fn is_unsure(&self, key: Key, now: u32) -> bool {
        self.unsure[key as usize].is_some_and(|wait| wait.is_on(now))
    }

    /// This key does nothing for so long, or for longer when it already waits. Nothing that changes again and again may
    /// take Back away, so each is on its own.
    pub fn wait(&mut self, key: Key, time: u32, now: u32) {
        self.unsure[key as usize] = Some(self.wait_for(key, time, now).or_longer(self.unsure[key as usize], now));
    }

    /// Another screen came by itself. This key still does what it did, so a person who tries again at once is not
    /// ignored.
    pub fn settle_but(&mut self, kept: Option<Key>, now: u32) {
        self.settling = Some((Wait::new(SETTLE, now), kept));
    }

    /// What came is what the person asked for.
    pub fn listen(&mut self) {
        self.settling = None;
    }

    /// A press of this key brought another picture, and many people tap twice.
    pub fn expect_a_second_tap(&mut self, key: Key, time: u32, now: u32) {
        self.tapped = Some((key, self.wait_for(key, time, now)));
    }

    /// A key lit the display. Nobody read yet what is there.
    pub fn wake(&mut self, now: u32) {
        self.come(ASKED, now);
    }

    fn come(&mut self, time: u32, now: u32) {
        self.unread = Some(Wait::new(time, now).or_longer(self.unread, now));
    }

    /// Another screen came, and what was unsure was about the one before.
    pub fn forget(&mut self, now: u32) {
        self.unsure = [None; _];
        self.uncover(now);
    }

    /// The same screen is there again, from under the panel or the lock. What was unsure about it still is.
    pub fn uncover(&mut self, now: u32) {
        self.stale = self.fingers;
        self.come(SETTLE, now);
    }

    /// The clock may go round, so what is over does not wait for it.
    pub fn tick(&mut self, now: u32) {
        let is_on = |wait: &Wait| wait.is_on(now);
        self.unsure = self.unsure.map(|wait| wait.filter(is_on));
        self.fingers = self.fingers.map(|wait| wait.filter(is_on));
        self.stale = self.stale.map(|wait| wait.filter(is_on));
        self.settling = self.settling.filter(|(wait, _)| is_on(wait));
        self.tapped = self.tapped.filter(|(_, wait)| is_on(wait));
        self.unread = self.unread.filter(is_on);
    }

    /// Every key counts, and none was just now on something else.
    pub fn is_at_rest(&self) -> bool {
        let waits = [&self.fingers, &self.unsure, &self.stale].into_iter().flatten();
        waits.flatten().next().is_none()
            && self.settling.is_none()
            && self.tapped.is_none()
            && self.unread.is_none()
            && self.resting.is_none()
    }

    /// What was there for this touch as its key went down.
    pub fn began_as(&self, touch: Touch) -> Option<Meaning> {
        let first = self.began_as[key_of(touch) as usize];
        if touch == Touch::Hold(Key::Ok) { self.began_held.or(first) } else { first }
    }

    pub const fn began_held(&self) -> Option<Meaning> {
        self.began_held
    }
}

pub const fn key_of(touch: Touch) -> Key {
    let (Touch::Press(key) | Touch::Repeat(key) | Touch::Hold(key) | Touch::Release(key)) = touch;
    key
}

#[cfg(test)]
mod tests {
    use oxiflipper_design::{Action, Canvas, Content, Frame, Icon, Message, Moment, Name, Picture, Turn, View};

    use super::*;

    fn meaning(action: Action<'_>) -> Option<Meaning> {
        let mut frame = Frame::new();
        let message = Message { picture: Picture::Icon(Icon::Radio), heading: "", body: "", progress: None };
        let view = View { action: Some(action), ..View::new(Name("Gate"), Content::Message(message)) };
        view.draw(&mut Canvas::new(&mut frame, Turn::Landscape, Moment::default()));
        frame.meaning(Key::Ok)
    }

    /// When the first of these taps of OK counts, this long one after the other.
    fn first(guards: &mut Guards, action: Action<'_>, start: u32, pause: u32) -> Option<u32> {
        let meaning = meaning(action);
        (1..=8).find(|tap| {
            let now = start.wrapping_add(tap * pause);
            guards.tick(now);
            guards.begin(Key::Ok, meaning, action.commits, now).is_some()
        })
    }

    /// The clock goes round while they wait.
    const START: u32 = u32::MAX - 400;

    #[test]
    fn who_taps_again_and_again_does_nothing_with_it() {
        type Begin = fn(&mut Guards);
        let waits: [(Begin, u32); 5] = [
            // Another key brought the picture, and OK was still down for the one before.
            (
                |guards| {
                    guards.touch(Key::Ok);
                    guards.forget(START);
                    guards.end(Key::Ok, START);
                },
                SETTLE,
            ),
            (|guards| guards.expect_a_second_tap(Key::Ok, SETTLE, START), SETTLE),
            (|guards| guards.wait(Key::Ok, ASKED, START), ASKED),
            (|guards| guards.wake(START), ASKED),
            (|guards| guards.settle_but(None, START), SETTLE),
        ];
        let run = Action::press("Run").sends().commits();
        for (begin, time) in waits {
            for pause in (80..time).step_by(20) {
                let mut guards = Guards::new();
                begin(&mut guards);
                assert_eq!(first(&mut guards, run, START, pause), None, "{pause} of {time}");
                // It counts as soon as the person took the time, and the picture says when.
                let then = START.wrapping_add(8 * pause + time);
                assert!(guards.is_too_early(Key::Ok, then.wrapping_sub(1)) && !guards.is_too_early(Key::Ok, then));
                assert!(guards.begin(Key::Ok, meaning(run), true, then).is_some());
            }
        }
    }

    #[test]
    fn what_can_be_taken_back_waits_only_once_for_what_came_by_itself() {
        let mut guards = Guards::new();
        guards.wake(START);
        assert_eq!(first(&mut guards, Action::at_once("Send").sends(), START, 100), Some(1));
        guards.wait(Key::Ok, SETTLE, START);
        assert_eq!(first(&mut guards, Action::press("Open"), START, 100), Some(3));
        guards.settle_but(Some(Key::Ok), START);
        assert_eq!(first(&mut guards, Action::press("Open"), START, 100), Some(1));
        assert_eq!(guards.begin(Key::Back, None, false, START), Some(Begins::OnlyHeld));
        assert_eq!(guards.begin(Key::Down, None, false, START), None);
    }

    #[test]
    fn who_hits_the_key_that_ends_something_ends_it() {
        for pause in (80..SETTLE).step_by(20) {
            let mut guards = Guards::new();
            guards.expect_a_second_tap(Key::Ok, SETTLE, START);
            let tap = first(&mut guards, Action::press("End"), START, pause);
            assert_eq!(tap, Some(SETTLE.div_ceil(pause)), "{pause}");
        }
    }

    #[test]
    fn what_a_key_has_to_wait_for_begins_when_it_is_up() {
        let run = meaning(Action::press("Run").commits());
        let (other, up) = (START.wrapping_add(50), START.wrapping_add(2 * ASKED));
        let waits: [fn(&mut Guards); 3] = [
            |guards| guards.expect_a_second_tap(Key::Ok, ASKED, START),
            |guards| guards.wait(Key::Ok, ASKED, START),
            // This tap does not count, and makes the next one wait.
            |guards| {
                guards.wake(START);
                assert_eq!(guards.begin(Key::Ok, meaning(Action::press("Run").commits()), true, START), None);
            },
        ];
        for begin in waits {
            let mut guards = Guards::new();
            guards.touch(Key::Ok);
            begin(&mut guards);
            // Another finger goes up first.
            guards.end(Key::Up, other);
            guards.tick(up);
            guards.end(Key::Ok, up);
            assert!(guards.is_too_early(Key::Ok, up.wrapping_add(ASKED - 1)));
            assert!(guards.begin(Key::Ok, run, true, up.wrapping_add(ASKED)).is_some());
        }
    }

    #[test]
    fn no_wait_makes_another_one_shorter() {
        for (is_down, second) in [(false, 0), (false, 200), (true, 200)] {
            let mut guards = Guards::new();
            if is_down {
                guards.touch(Key::Ok);
            }
            guards.wait(Key::Ok, ASKED, START);
            guards.wait(Key::Ok, SETTLE, START.wrapping_add(second));
            guards.end(Key::Ok, START.wrapping_add(second));
            let end = START.wrapping_add(ASKED + if is_down { second } else { 0 });
            assert!(guards.is_unsure(Key::Ok, end.wrapping_sub(1)) && !guards.is_unsure(Key::Ok, end), "{second}");
        }
        // The finger comes back between them.
        let mut guards = Guards::new();
        guards.wait(Key::Ok, ASKED, START);
        guards.touch(Key::Ok);
        guards.wait(Key::Ok, SETTLE, START.wrapping_add(100));
        guards.end(Key::Ok, START.wrapping_add(110));
        assert!(guards.is_unsure(Key::Ok, START.wrapping_add(ASKED - 1)));
        // One that ends later counts.
        let mut guards = Guards::new();
        guards.wait(Key::Ok, ASKED, START);
        guards.wait(Key::Ok, SETTLE, START.wrapping_add(500));
        assert!(guards.is_unsure(Key::Ok, START.wrapping_add(799)));
    }

    #[test]
    fn another_key_ends_a_double_tap() {
        let mut guards = Guards::new();
        guards.expect_a_second_tap(Key::Ok, SETTLE, START);
        assert!(guards.begin(Key::Down, None, false, START.wrapping_add(50)).is_some());
        assert_eq!(first(&mut guards, Action::press("Open"), START, 100), Some(1));
    }
}
