// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::poll_fn,
    hint::black_box,
    task::{Context, Poll},
};

use oxiflipper_badusb::Layout;
use oxiflipper_hid::{Key, Keyboard as Keys, Media, Modifiers, Report, Slots};
use oxiflipper_kit::{By, End, Refusal, STROKES, Stroke, Through, Typed};
use oxiflipper_ports::{self as ports, Clock, Keyboard, Me, NotReady, Permit};
use oxiflipper_sandbox::{Types, Window};

/// How long it waits for a computer, in milliseconds. Who forgot that they asked does not get it typed an hour later.
const PATIENCE: u64 = 120_000;
/// How long a computer that found the keyboard gets to listen to it. Before that it loses what is typed. A starting point.
const SETTLES: u64 = 500;

/// A text of the app on its way to a computer or a phone, by the cable or by air, for an
/// [`Ask::Type`](oxiflipper_kit::Ask::Type).
///
/// Whoever [types](type_for) for the app polls it, and gives it the strokes when it wants more. Each is wiped once it is
/// typed, and all of them when this is dropped. Then all keys are up too.
pub struct Typing<'k> {
    keyboard: ports::Typing<'k>,
    clock: &'k dyn Clock,
    layout: &'k Layout,
    count: u32,
    typed: Typed,
    strokes: [Stroke; STROKES],
    /// The next one of them, and how many there are.
    next: usize,
    given: usize,
    /// The app has no more.
    is_whole: bool,
    /// Since when the computer listens, once it does.
    since: Option<u64>,
    began: u64,
    has_begun: bool,
    does: Does,
    percent: Option<u8>,
}

#[derive(Clone, Copy)]
enum Does {
    Nothing,
    Presses(Report),
    LetsGo(Report),
    Rests(u64),
}

/// What whoever runs the app has to do next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// To show how far it is, from 0 to 100. Before the first of these it waits for a computer.
    Percent(u8),
    /// To ask the app for so many strokes, from this one on, and to put them in [`Typing::room`].
    Hungry { from: u32, most: usize },
    /// To tell the app.
    Over(Typed),
}

/// The sandbox saw that the person pressed a key for it, before anybody comes to type.
struct Began;
impl Permit for Began {}

/// Types what the person of the app behind this window began, tells the window how far it is, and comes back when it is over.
/// `me` says who the device is there.
pub async fn type_for(
    window: &Window,
    keyboard: &mut dyn Keyboard,
    me: &dyn Fn(Through) -> Me,
    clock: &dyn Clock,
    layout: &Layout,
) {
    let desk = window.types();
    let Some(Types { through, count, takes_over }) = desk.take() else { return };
    let mut typing = match Typing::begin(keyboard, &Began, &me(through), takes_over, clock, layout, count) {
        Ok(typing) => typing,
        Err(NotReady::InUse(by)) => return desk.cannot(Refusal::InUse(By::Other), by.as_str()),
        Err(NotReady::Failed) => return desk.cannot(Refusal::Broken, ""),
    };
    desk.is_called(typing.keyboard.called().as_str());
    let typed = loop {
        let step = poll_fn(|cx| match desk.poll_stops(cx) {
            Poll::Ready(()) => Poll::Ready(None),
            Poll::Pending => typing.poll(cx).map(Some),
        });
        match step.await {
            Some(Step::Percent(percent)) => desk.is_at(percent),
            Some(Step::Hungry { from, .. }) => match window.strokes(from, typing.room()).await.map(<[_]>::len) {
                Some(given) => typing.fed(given),
                None => break typing.typed,
            },
            Some(Step::Over(typed)) => break typed,
            None => break typing.typed,
        }
    };
    drop(typing);
    desk.over(typed);
}

impl<'k> Typing<'k> {
    /// `me` says by which way, and as whom. What the app itself is there has to be over, as it would be in the way. With `takes_over`, which is a yes of the person, whoever has that way has to go.
    pub fn begin(
        keyboard: &'k mut dyn Keyboard,
        permit: &'k impl Permit,
        me: &Me,
        takes_over: bool,
        clock: &'k dyn Clock,
        layout: &'k Layout,
        count: u32,
    ) -> Result<Self, NotReady> {
        let keyboard = ports::Typing::begin(keyboard, permit, me, takes_over)?;
        Ok(Self {
            keyboard,
            clock,
            layout,
            count,
            typed: Typed { end: End::Stopped, count: 0, left_out: 0 },
            strokes: [Stroke::Rest(0); _],
            next: 0,
            given: 0,
            is_whole: false,
            since: None,
            began: clock.now(),
            has_begun: false,
            does: Does::Nothing,
            percent: None,
        })
    }

    /// Where the strokes go that it is hungry for.
    pub fn room(&mut self) -> &mut [Stroke] {
        let most = usize::try_from(self.count.saturating_sub(self.typed.count)).unwrap_or(STROKES);
        &mut self.strokes[..most.min(STROKES)]
    }

    /// So many of them are there now. Fewer than it asked for are the last ones.
    pub fn fed(&mut self, given: usize) {
        let most = self.room().len();
        self.is_whole = given < most;
        (self.next, self.given) = (0, given.min(most));
    }

    /// Types the next stroke when it is ready. Call it again after every step but the last.
    pub fn poll(&mut self, cx: &mut Context<'_>) -> Poll<Step> {
        let known = self.since;
        while let Poll::Ready(since) = self.keyboard.poll_computer(cx, self.since) {
            self.since = since;
        }
        // One that left and came back does not know what was typed on it.
        if self.has_begun && self.since != known {
            return self.over(End::Lost);
        }
        let Some(since) = self.since else {
            return match self.clock.poll_until(cx, self.began + PATIENCE) {
                Poll::Ready(()) => self.over(End::Lost),
                Poll::Pending => Poll::Pending,
            };
        };
        if !self.has_begun && self.clock.poll_until(cx, since + SETTLES).is_pending() {
            return Poll::Pending;
        }
        self.has_begun = true;
        loop {
            let percent = (u64::from(self.typed.count) * 100 / u64::from(self.count.max(1))).min(100) as u8;
            if self.percent != Some(percent) {
                self.percent = Some(percent);
                return Poll::Ready(Step::Percent(percent));
            }
            match self.does {
                Does::Nothing => {
                    if self.next == self.given {
                        let most = self.room().len();
                        if self.is_whole || most == 0 {
                            return self.over(End::Whole);
                        }
                        return Poll::Ready(Step::Hungry { from: self.typed.count, most });
                    }
                    self.take_next();
                }
                Does::Presses(report) | Does::LetsGo(report) => match self.keyboard.poll_send(cx, &report) {
                    Poll::Pending => return Poll::Pending,
                    Poll::Ready(Err(_)) => return self.over(End::Lost),
                    Poll::Ready(Ok(())) => {
                        self.does = match (self.does, report) {
                            (Does::Presses(_), Report::Media(_)) => Does::LetsGo(Report::Media(Slots::default())),
                            (Does::Presses(_), _) => Does::LetsGo(Report::Keyboard(Keys::default())),
                            _ => Does::Nothing,
                        };
                        if let Does::LetsGo(_) = self.does {
                            self.typed.count += 1;
                        }
                    }
                },
                Does::Rests(until) => {
                    if self.clock.poll_until(cx, until).is_pending() {
                        return Poll::Pending;
                    }
                    self.does = Does::Nothing;
                }
            }
        }
    }

    fn take_next(&mut self) {
        let Some(place) = self.strokes.get_mut(self.next) else { return };
        let stroke = core::mem::replace(place, Stroke::Rest(0));
        black_box(place);
        self.next += 1;
        self.does = match stroke {
            Stroke::Letter(letter) => match self.key_of(letter) {
                Some((modifiers, key)) => press(modifiers, key),
                None => {
                    self.typed.count += 1;
                    self.typed.left_out += 1;
                    Does::Nothing
                }
            },
            Stroke::Key(modifiers, key) => press(modifiers, key),
            Stroke::Media(key) => {
                let mut keys: Slots<Media, 2> = Slots::default();
                keys.press(key);
                Does::Presses(Report::Media(keys))
            }
            Stroke::Rest(long) => {
                self.typed.count += 1;
                Does::Rests(self.clock.now() + u64::from(long))
            }
        };
    }

    /// These two are the same on every keyboard, and not every file with a layout has them.
    fn key_of(&self, letter: char) -> Option<(Modifiers, Key)> {
        self.layout.stroke(letter).or(match letter {
            '\n' => Some((Modifiers::NONE, Key::ENTER)),
            '\t' => Some((Modifiers::NONE, Key::TAB)),
            _ => None,
        })
    }

    fn over(&mut self, end: End) -> Poll<Step> {
        self.typed.end = end;
        self.wipe();
        Poll::Ready(Step::Over(self.typed))
    }

    fn wipe(&mut self) {
        self.strokes = [Stroke::Rest(0); _];
        self.does = Does::Nothing;
        // Nobody reads them any more, and the compiler may not say that so there was no need to write them.
        black_box((&mut self.strokes, &mut self.does));
    }
}

fn press(modifiers: Modifiers, key: Key) -> Does {
    let mut keys = Keys { modifiers, ..Keys::default() };
    keys.keys.press(key);
    Does::Presses(Report::Keyboard(keys))
}

impl Drop for Typing<'_> {
    fn drop(&mut self) {
        self.wipe();
    }
}
