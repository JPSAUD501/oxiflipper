// SPDX-License-Identifier: GPL-3.0-only

use core::{
    cell::Cell,
    future::{Future, pending, poll_fn},
};

use embassy_futures::select::{Either, Either4, select, select4};
use oxiflipper_calls::{Answer, Did, Event, LONGEST_NAME};
use oxiflipper_design::{Line, Turn, free_name, is_same_name};
use oxiflipper_kit::{
    Battery, Clock, Device, End as Typing, Entry, Language, Leaves, Naming, Next as Opens, Right, SAMPLES, Sound,
    Trouble, Typed, Units, bluetooth::Name, file_named, name_of, shipped_name,
};

use crate::{
    apart::apart,
    ask::{Folder, Given, Kind, Refused, bytes_of},
    cage::Cage,
    files::Home,
    guest::{End, Guest, Now},
    secrets::Slots,
    visit::{From, Heard, Job, Visit},
    window::Window,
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

    fn until(&self, time: u32) -> impl Future<Output = ()>;
    /// Comes back when a stream needs the next samples, with its number.
    fn hungry(&self) -> impl Future<Output = u32>;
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
pub async fn run<C: Cage, S: Sound, D: Device + Slots>(
    guest: &mut Guest<'_, C, Home<'_>, S, D>,
    visit: &Visit<'_>,
    world: &impl World,
    file: Option<&str>,
    random: u32,
) -> Result<Option<Opens>, End> {
    let window = guest.window();
    let lend = |is_on| lend(window, world, is_on);
    let watch = visit.watch(lend, |time| world.until(time));
    let host = Host { guest, visit, world, lit: Cell::new(world.time()) };
    let end = match select(watch, host.run(file, random)).await {
        Either::First(()) => Ok(None),
        // The person wanted it to be over, and it is.
        Either::Second(_) if visit.is_closing() => Ok(None),
        Either::Second(end) => end,
    };
    world.lend(false);
    end
}

/// What an app sends goes on only while the person sees what does it.
fn lend(window: &Window, world: &impl World, is_on: bool) {
    world.lend(is_on);
    if !is_on {
        window.leaves(Leaves::Panel);
    }
}

/// Who hears what the app did. It is the same one for all that an app is told, so that the wait for it is there once.
fn hears(visit: &Visit<'_>, world: &impl World, now: &Now, from: From) -> impl FnOnce(Did<'_>) -> Heard {
    move |did| visit.hear(did, from, world.time(), &now.clock)
}

struct Host<'a, 's, 'c, 'w, C, S, D, W> {
    guest: &'a mut Guest<'s, C, Home<'c>, S, D>,
    visit: &'a Visit<'w>,
    world: &'a W,
    lit: Cell<u32>,
}

/// Whether it goes on.
#[derive(PartialEq, Eq)]
#[expect(clippy::large_enum_variant, reason = "there is no heap")]
enum Next {
    GoesOn,
    Closed(Option<Opens>),
}

enum Due {
    /// Something of the hardware, or its driver wants more.
    Hardware,
    Job(Job),
    Samples(u32),
    Time,
}

impl<C: Cage, S: Sound, D: Device + Slots, W: World> Host<'_, '_, '_, '_, C, S, D, W> {
    async fn run(mut self, file: Option<&str>, random: u32) -> Result<Option<Opens>, End> {
        let mut next = self.tell(Event::Open { file, random }, From::Itself).await?;
        loop {
            if let Next::Closed(opens) = next {
                return Ok(opens.and_then(|opens| self.whole(opens)));
            }
            let due = self.wait().await;
            next = match due {
                Due::Hardware => apart(|| self.come()).await?,
                Due::Job(job) => apart(|| self.act(job)).await?,
                Due::Samples(stream) => {
                    let mut samples = [0; SAMPLES];
                    let count = {
                        let now = self.now();
                        apart(|| self.guest.samples(now, &mut samples)).await?
                    };
                    self.world.feed(stream, &samples[..count]);
                    Next::GoesOn
                }
                Due::Time => apart(|| self.go_on()).await?,
            };
        }
    }

    /// None is for what the app may not read, and for what is in its package, which nobody else opens.
    fn whole(&mut self, opens: Opens) -> Option<Opens> {
        let whole = match shipped_name(opens.file.as_str()) {
            None => self.guest.files().whole(opens.file.as_str()),
            Some(_) => Err(Trouble::Protected),
        };
        whole.ok().map(|file| Opens { file, ..opens })
    }

    async fn wait(&self) -> Due {
        let job = poll_fn(|cx| self.visit.poll_next(cx));
        let time = async {
            match self.soonest() {
                Some(time) => self.world.until(time).await,
                None => pending().await,
            }
        };
        match select4(self.guest.window().comes(), job, self.world.hungry(), time).await {
            Either4::First(()) => Due::Hardware,
            Either4::Second(job) => Due::Job(job),
            Either4::Third(stream) => Due::Samples(stream),
            Either4::Fourth(()) => Due::Time,
        }
    }

    fn light(&self) -> Option<u32> {
        self.visit.screen.keeps_light().then(|| self.lit.get().wrapping_add(LIGHT))
    }

    fn soonest(&self) -> Option<u32> {
        let now = self.world.time();
        let all = [self.visit.screen.wakes(), self.light(), self.visit.refusal()];
        all.into_iter().flatten().min_by_key(|time| time.wrapping_sub(now) as i32)
    }

    fn is_due(&self, time: Option<u32>) -> bool {
        time.is_some_and(|time| self.world.time().wrapping_sub(time) as i32 >= 0)
    }

    /// A time came that somebody waited for.
    async fn go_on(&mut self) -> Result<Next, End> {
        if self.is_due(self.light()) {
            self.lit.set(self.world.time());
            self.visit.go_on();
        }
        if self.is_due(self.visit.refusal()) {
            self.visit.take_refusal();
            let end = if self.guest.files().may(Right::Keyboard) { Typing::Lost } else { Typing::NotAllowed };
            let typed = Answer::Typed(Typed { end, count: 0, left_out: 0 });
            return self.tell(Event::Answered(typed), From::Answer).await;
        }
        if self.is_due(self.visit.screen.wakes()) {
            return self.tell(Event::Wake, From::Itself).await;
        }
        Ok(Next::GoesOn)
    }

    fn now(&self) -> Now {
        let (language, turn) = self.visit.seen();
        self.world.now(language, turn)
    }

    async fn tell(&mut self, event: Event<'_>, from: From) -> Result<Next, End> {
        self.lend();
        let now = self.now();
        let hear = hears(self.visit, self.world, &now, from);
        let heard = apart(|| self.guest.tell(event, now, hear)).await?;
        Ok(self.goes_on(heard))
    }

    async fn come(&mut self) -> Result<Next, End> {
        self.lend();
        let now = self.now();
        let hear = hears(self.visit, self.world, &now, From::Itself);
        let heard = apart(|| self.guest.come(now, hear)).await?;
        Ok(heard.map_or(Next::GoesOn, |heard| self.goes_on(heard)))
    }

    fn goes_on(&self, heard: Heard) -> Next {
        if heard.is_felt {
            self.world.felt();
        }
        if heard.is_closed { Next::Closed(heard.next) } else { Next::GoesOn }
    }

    fn lend(&self) {
        self.visit.lend(|is_on| lend(self.guest.window(), self.world, is_on));
    }

    async fn act(&mut self, job: Job) -> Result<Next, End> {
        match job {
            Job::Leave => {
                self.tell(Event::Leave, From::Itself).await?;
                return Ok(Next::Closed(None));
            }
            Job::Answer(given) => return apart(|| self.answer(given)).await,
            Job::Pause => return self.tell(Event::Pause, From::Itself).await,
            Job::Touch { touch, is_ok, is_game } => {
                let from = if is_game { From::Game } else { From::Key };
                return self.tell(Event::Touch { touch, is_ok }, from).await;
            }
            Job::Back => {
                let next = self.tell(Event::Back, From::Key).await;
                self.visit.answered_back();
                return next;
            }
            Job::Look => return self.tell(Event::Look, From::Itself).await,
            Job::ReadClock => return self.tell(Event::ClockSet, From::Itself).await,
            Job::LookAtCard => return self.tell(Event::CardChanged, From::Itself).await,
            Job::List => {
                let visit = self.visit;
                let Some(path) = visit.folder(Folder::begin) else { return Ok(Next::GoesOn) };
                let mut each = |entry: Entry<'_>| visit.folder(|folder| folder.take(entry)) == Some(true);
                let end = self.guest.files().look(path.as_str(), &mut each).await;
                self.visit.listed(end);
            }
            Job::CheckName => {
                if let Some((typed, ends, own)) = self.visit.name() {
                    let other = apart(|| self.check(typed.as_str(), ends.as_str(), own.as_ref())).await;
                    self.visit.named(other.as_ref().map(|(name, why)| (name.as_str(), *why)));
                }
            }
        }
        Ok(Next::GoesOn)
    }

    async fn answer(&mut self, given: Given) -> Result<Next, End> {
        let answer = match given {
            Given::Nothing => Answer::Nothing,
            Given::Number(number) => Answer::Number(number),
            Given::Date(date) => Answer::Date(date),
            Given::Time(time) => Answer::Time(time),
            Given::Typed => return self.answer_typed().await,
            Given::Several => return apart(|| self.hand_over()).await,
            Given::File => {
                let Some(file) = self.visit.folder(|folder| folder.chosen()).flatten() else {
                    return self.tell(Event::Answered(Answer::Nothing), From::Answer).await;
                };
                // It may read its own files anyway, so one of those takes the place of nothing.
                if file.as_str().starts_with('/') {
                    self.guest.files().choose(&file);
                }
                return self.tell(Event::Answered(Answer::File(file.as_str())), From::Answer).await;
            }
        };
        self.tell(Event::Answered(answer), From::Answer).await
    }

    async fn answer_typed(&mut self) -> Result<Next, End> {
        let make = Cell::new(Answered::Text);
        let mut text = self.visit.typed(|kind| {
            make.set(match kind {
                Kind::Text => Answered::Text,
                Kind::Secret => Answered::Secret,
                Kind::Hex => Answered::Hex,
                Kind::Name(_) => Answered::Name,
            });
        });
        let bytes = bytes_of(text.as_str());
        let answer = match make.get() {
            Answered::Text => Answer::Text(text.as_str()),
            Answered::Secret => Answer::Secret(text.as_str()),
            Answered::Hex => Answer::Hex(bytes.as_slice()),
            Answered::Name => Answer::Name(text.as_str().trim()),
        };
        let next = self.tell(Event::Answered(answer), From::Answer).await;
        text.wipe();
        next
    }

    /// The app hears of one after the other, and may read each meanwhile.
    async fn hand_over(&mut self) -> Result<Next, End> {
        let mut at = 0;
        while let Some((file, left)) = self.visit.folder(|folder| folder.pick(at)).flatten() {
            at += 1;
            self.guest.files().choose(&file);
            self.lend();
            let (now, event) = (self.now(), Event::Answered(Answer::OneOf { file: file.as_str(), left }));
            let hear = hears(self.visit, self.world, &now, From::OneOf { left });
            let heard = apart(|| self.guest.tell(event, now, hear)).await?;
            if let closed @ Next::Closed(_) = self.goes_on(heard) {
                return Ok(closed);
            }
        }
        Ok(Next::GoesOn)
    }

    /// None is that the file can have this name. Otherwise it is the closest one that it can have, and why.
    async fn check(&mut self, typed: &str, ends: &str, own: Option<&Line>) -> Option<(Line, Refused)> {
        let mut clean = Line::EMPTY;
        typed.trim().chars().for_each(|letter| _ = clean.push(if is_in_a_name(letter) { letter } else { '-' }));
        let is_clean = clean.as_str() == typed.trim();
        let kept = clean.as_str().trim_end_matches(['.', ' ']);
        let is_whole = is_clean && kept == clean.as_str() && !kept.is_empty();
        let wanted = if kept.is_empty() { "-" } else { kept };
        // Whoever makes the names cannot wait for the card, so each one that is taken is counted.
        let mut taken = 0;
        loop {
            let asked = Cell::new(0);
            let name = free_name(wanted, |_| asked.replace(asked.get() + 1) < taken);
            // None is one that is too long, which the app hears of as it saves.
            let Some(name) = name else { break (!is_whole).then(|| (Line::of(wanted), Refused::BadName)) };
            let is_own = own.is_some_and(|own| is_same_name(name.as_str(), name_of(own.as_str(), ends)));
            let is_taken = !is_own
                && match file_named(name.as_str(), ends, own) {
                    Ok(file) => self.guest.files().has(file.as_str()).await == Ok(true),
                    Err(_) => false,
                };
            if !is_taken {
                let why = if is_whole { Refused::Taken } else { Refused::BadName };
                break (taken > 0 || !is_whole).then_some((name, why));
            }
            taken += 1;
        }
    }
}

#[derive(Clone, Copy)]
enum Answered {
    Text,
    Secret,
    Hex,
    Name,
}

/// Whether a card takes this letter in the name of a file.
fn is_in_a_name(letter: char) -> bool {
    !letter.is_control() && !matches!(letter, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
}
