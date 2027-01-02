// SPDX-License-Identifier: GPL-3.0-only

use core::{
    future::{Future, poll_fn},
    pin::pin,
    task::{Context, Poll},
};

use oxiflipper_calls::{Answer, Event, LONGEST_NAME, Rest};
use oxiflipper_design::{Line, Turn};
use oxiflipper_kit::{
    Battery, Bytes, Clock, Device, End as Typing, Language, Naming, Next as Opens, SAMPLES, Sound, Typed, Units,
    bluetooth::Name,
};
use oxiflipper_ports::Errands;

use crate::{
    ask::Given,
    cage::Cage,
    guest::{End, Guest, Now},
    secrets::Slots,
    visit::{From, Heard, Job, Visit},
    window::Comes,
};

/// How often the light of the display is kept on for an app that says that it is looked at, in milliseconds.
const LIGHT: u32 = 10_000;

/// All that an app has from outside of its cage and its folder. The firmware has the one of the chip.
pub trait World {
    /// In milliseconds, from a clock that goes round. It is the one of the shell.
    fn time(&self) -> u32;
    fn clock(&self) -> Clock;
    fn battery(&self) -> Battery;
    fn units(&self) -> Units;
    /// What the device is called.
    fn name(&self) -> Name<LONGEST_NAME>;
    fn naming(&self) -> Naming;

    /// All of that at once, for an app that is told something.
    fn now(&self, language: Language, turn: Turn) -> Now {
        Now {
            time: self.time(),
            language,
            units: self.units(),
            name: self.name(),
            turn,
            clock: self.clock(),
            battery: self.battery(),
            naming: self.naming(),
        }
    }

    /// Ready at this time. Whoever asks is woken then.
    fn poll_until(&self, cx: &mut Context<'_>, time: u32) -> Poll<()>;
    /// Ready when a stream needs the next samples, with its number.
    fn poll_hungry(&self, cx: &mut Context<'_>) -> Poll<u32>;
    /// Fewer than [`SAMPLES`] are the last ones.
    fn feed(&self, stream: u32, samples: &[i16]);
    /// Whether the light, the sound and the motor are the app's from now on. Without them all of it stops.
    fn lend(&self, is_on: bool);
    /// The person did something with a key that is worth to be felt.
    fn felt(&self);
}

/// Runs an app that was not told anything yet, from its first screen until it closes. Whoever drops this drops the app
/// with it, wherever it is.
///
/// One thing at a time crosses, in the order in which a person misses it: that the app closes, what they answered, the
/// keys, and then what it only asked to be told. The card has the same order: what the app reads and saves while it does one
/// of those, and between them the files of a question.
///
/// `file` is what the person opened it with, and `random` where its numbers start. What comes back is what the app wants to
/// have opened after it, with its whole path: a file that it may read itself, and that may be gone.
pub async fn run<C: Cage, E: Errands, S: Sound, D: Device + Slots>(
    guest: &mut Guest<'_, '_, C, E, S, D>,
    visit: &Visit<'_>,
    world: &impl World,
    file: Option<&str>,
    random: u32,
) -> Result<Option<Opens>, End> {
    let mut host = Host { guest, visit, world, lit: world.time(), picked: 0 };
    let end = {
        let mut work = pin!(host.work(file, random));
        let end = poll_fn(|cx| match visit.poll_over(cx, world) {
            Poll::Ready(()) => Poll::Ready(Ok(None)),
            Poll::Pending => work.as_mut().poll(cx),
        });
        end.await
    };
    world.lend(false);
    // The person wanted it to be over, and it is.
    if visit.is_closing() { Ok(None) } else { end }
}

struct Host<'a, 's, 'c, 'w, C, E, S, D, W> {
    guest: &'a mut Guest<'s, 'c, C, E, S, D>,
    visit: &'a Visit<'w>,
    world: &'a W,
    /// When the light was last kept on for it.
    lit: u32,
    /// How many of the files that the person chose the app has heard of.
    picked: usize,
}

/// What there is to do for an app that did what it was told.
enum Due {
    /// Something of the hardware, or its driver wants more.
    Hardware,
    Job(Job),
    Samples(u32),
    Time,
}

enum Does {
    Waits,
    /// The app hears something, which has this length.
    Tells(usize, Then),
    /// The card says what is in a folder, or whether a name is free.
    Looks {
        has_name: bool,
    },
    Ends {
        opens: bool,
    },
}

/// What to do with what the app gives for what it was told.
#[derive(Clone, Copy)]
enum Then {
    Hears(From),
    /// It was a Back.
    HearsBack,
    /// It was one of several files, and so many come after it.
    HearsOneOf(u16),
    Feeds(u32),
    /// It is for a driver.
    Gives,
    Ends,
}

impl<C: Cage, E: Errands, S: Sound, D: Device + Slots, W: World> Host<'_, '_, '_, '_, C, E, S, D, W> {
    async fn work(&mut self, file: Option<&str>, random: u32) -> Result<Option<Opens>, End> {
        let mut does = self.tell(&Event::Open { file, random }, Then::Hears(From::Itself))?;
        loop {
            does = match does {
                Does::Waits => {
                    let due = poll_fn(|cx| self.poll_due(cx)).await;
                    self.guest.window().works();
                    self.begin(due)?
                }
                Does::Tells(length, then) => {
                    let length = self.guest.cross(length).await?;
                    if let Then::Gives = then {
                        self.guest.gives(length).await?;
                    }
                    self.finish(length, then)?
                }
                Does::Looks { has_name } => {
                    let visit = self.visit;
                    self.guest
                        .on_card(&mut |home, here| match has_name {
                            true => visit.look_for_name(home, here),
                            false => visit.look_into_folder(home, here),
                        })
                        .await;
                    Does::Waits
                }
                Does::Ends { opens } => return Ok(if opens { self.guest.opens() } else { None }),
            };
        }
    }

    fn poll_due(&self, cx: &mut Context<'_>) -> Poll<Due> {
        // Of several files the app hears one right after the other.
        if self.picked == 0 && self.guest.window().poll_comes(cx).is_ready() {
            return Poll::Ready(Due::Hardware);
        }
        if self.guest.window().types().poll_new(cx).is_ready() {
            self.visit.types_on();
        }
        if let Poll::Ready(job) = self.visit.poll_next(cx) {
            return Poll::Ready(Due::Job(job));
        }
        if let Poll::Ready(stream) = self.world.poll_hungry(cx) {
            return Poll::Ready(Due::Samples(stream));
        }
        let now = self.world.time();
        let all = [self.visit.screen.wakes(), self.light(), self.visit.refusal()];
        match all.into_iter().flatten().min_by_key(|time| time.wrapping_sub(now) as i32) {
            Some(time) => self.world.poll_until(cx, time).map(|()| Due::Time),
            None => Poll::Pending,
        }
    }

    fn light(&self) -> Option<u32> {
        self.visit.screen.keeps_light().then(|| self.lit.wrapping_add(LIGHT))
    }

    fn is_due(&self, time: Option<u32>) -> bool {
        time.is_some_and(|time| self.world.time().wrapping_sub(time) as i32 >= 0)
    }

    fn tell(&mut self, event: &Event<'_>, then: Then) -> Result<Does, End> {
        self.tell_as(event, false, then)
    }

    fn tell_as(&mut self, event: &Event<'_>, is_led: bool, then: Then) -> Result<Does, End> {
        self.visit.lend(self.world);
        let (language, turn) = self.visit.seen();
        let length = self.guest.begin(event, is_led, &self.world.now(language, turn))?;
        Ok(Does::Tells(length, then))
    }

    fn begin(&mut self, due: Due) -> Result<Does, End> {
        let (event, then) = match due {
            Due::Hardware => match self.guest.window().take() {
                None => return Ok(Does::Waits),
                Some(Comes::News { is_key }) => {
                    return self.tell_as(&Event::News(Rest::FOLLOWS), is_key, Then::Hears(From::Itself));
                }
                Some(Comes::Pulses { part, most }) => (Event::Pulses { part, most }, Then::Gives),
                Some(Comes::Strokes { from, most }) => (Event::Strokes { from, most }, Then::Gives),
            },
            Due::Samples(stream) => (Event::Samples, Then::Feeds(stream)),
            Due::Time => return self.go_on(),
            Due::Job(job) => match job {
                Job::Typed(typed) => (Event::Answered(Answer::Typed(typed)), Then::Hears(From::Answer)),
                Job::List => return Ok(Does::Looks { has_name: false }),
                Job::CheckName => return Ok(Does::Looks { has_name: true }),
                Job::Answer(given) => return self.answer(given),
                Job::Touch { touch, is_ok, is_game } => {
                    let from = if is_game { From::Game } else { From::Key };
                    (Event::Touch { touch, is_ok }, Then::Hears(from))
                }
                Job::Back => (Event::Back, Then::HearsBack),
                Job::Leave => (Event::Leave, Then::Ends),
                Job::Pause => (Event::Pause, Then::Hears(From::Itself)),
                Job::Look => (Event::Look, Then::Hears(From::Itself)),
                Job::ReadClock => (Event::ClockSet, Then::Hears(From::Itself)),
                Job::LookAtCard => (Event::CardChanged, Then::Hears(From::Itself)),
            },
        };
        self.tell(&event, then)
    }

    /// A time came that somebody waited for.
    fn go_on(&mut self) -> Result<Does, End> {
        if self.is_due(self.light()) {
            self.lit = self.world.time();
            self.visit.go_on();
        }
        if self.is_due(self.visit.refusal()) {
            self.visit.take_refusal();
            let typed = Answer::Typed(Typed { end: Typing::NotAllowed, count: 0, left_out: 0 });
            return self.tell(&Event::Answered(typed), Then::Hears(From::Answer));
        }
        if self.is_due(self.visit.screen.wakes()) {
            return self.tell(&Event::Wake, Then::Hears(From::Itself));
        }
        Ok(Does::Waits)
    }

    /// The app answered, and what it gave is there.
    fn finish(&mut self, length: usize, then: Then) -> Result<Does, End> {
        let (from, left) = match then {
            Then::Hears(from) => (from, 0),
            Then::HearsBack => (From::Key, 0),
            Then::HearsOneOf(left) => (From::Answer, left),
            Then::Ends => (From::Itself, 0),
            Then::Gives => return Ok(Does::Waits),
            Then::Feeds(stream) => return self.feed(length, stream),
        };
        let Self { visit, world, .. } = self;
        let mut heard = Heard::default();
        let said = self.guest.said(length, &mut |did| heard = visit.hear(did, from, left, *world));
        if let Then::HearsBack = then {
            visit.answered_back();
        }
        said?;
        if heard.is_felt {
            world.felt();
        }
        match then {
            Then::Ends => Ok(Does::Ends { opens: false }),
            _ if heard.is_closed => Ok(Does::Ends { opens: heard.opens }),
            _ => Ok(Does::Waits),
        }
    }

    /// The samples are on the stack only for as long as this takes.
    #[inline(never)]
    fn feed(&mut self, length: usize, stream: u32) -> Result<Does, End> {
        let mut samples = [0; SAMPLES];
        let count = self.guest.samples(length, &mut samples)?;
        self.world.feed(stream, &samples[..count]);
        Ok(Does::Waits)
    }

    fn answer(&mut self, given: Given) -> Result<Does, End> {
        let answer = match given {
            Given::Nothing => Answer::Nothing,
            Given::Number(number) => Answer::Number(number),
            Given::Date(date) => Answer::Date(date),
            Given::Time(time) => Answer::Time(time),
            Given::Typed => return self.answer_typed(),
            Given::Several => return self.hand_over(),
            Given::File => match self.visit.folder(|folder| folder.chosen()).flatten() {
                Some(file) => return self.answer_file(&file, None),
                None => Answer::Nothing,
            },
        };
        self.tell(&Event::Answered(answer), Then::Hears(From::Answer))
    }

    /// From here on the app may read this file. Of several, so many come after it.
    fn answer_file(&mut self, file: &Line, left: Option<u16>) -> Result<Does, End> {
        // It may read its own files anyway, so one of those takes the place of nothing.
        if left.is_some() || file.as_str().starts_with('/') {
            self.guest.home().choose(file);
        }
        let file = file.as_str();
        match left {
            Some(left) => self.tell(&Event::Answered(Answer::OneOf { file, left }), Then::HearsOneOf(left)),
            None => self.tell(&Event::Answered(Answer::File(file)), Then::Hears(From::Answer)),
        }
    }

    fn answer_typed(&mut self) -> Result<Does, End> {
        let (mut text, mut bytes) = (self.visit.text(), Bytes::default());
        let answer = self.visit.answer(text.as_str(), &mut bytes);
        let does = self.tell(&Event::Answered(answer), Then::Hears(From::Answer));
        text.wipe();
        does
    }

    /// The app hears of one after the other, and may read each meanwhile.
    fn hand_over(&mut self) -> Result<Does, End> {
        let picked = self.visit.folder(|folder| folder.pick(self.picked)).flatten();
        let Some((file, left)) = picked else {
            self.picked = 0;
            return Ok(Does::Waits);
        };
        self.picked = if left == 0 { 0 } else { self.picked + 1 };
        self.answer_file(&file, Some(left))
    }
}
