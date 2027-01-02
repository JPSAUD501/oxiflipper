// SPDX-License-Identifier: GPL-3.0-only

//! What goes on beside the screen, and how the card is. There is one place for each [`Beside`], so nothing can go on there
//! that the person does not see and that Back or a row of the quick panel does not end.

use oxiflipper_app::Needs;
use oxiflipper_design::{Cue, Signal};
use oxiflipper_protocol::{
    Written,
    oxi::{Effect, JobFound, ProblemCode, Request},
};

use super::{App, Does, Scene, Shell, once};
use crate::{
    app::{Change, Says},
    beside::{Beside, Goes},
    sdcard::SdCard,
    work::{By, Order, Permit, Place, Told, Work, is_same, needs_permit},
};

/// The place of one of them.
pub(super) struct Side<W> {
    /// Who turned it on, for one that lasts.
    on: Option<By>,
    runs: Option<Runs<W>>,
}

struct Runs<W> {
    /// There is none when it is over and still wanted. The same is not begun again.
    number: Option<u32>,
    work: W,
    place: Place,
    by: By,
    is_wanted: bool,
    /// The person stopped the program that wanted it, so it does not begin again for the screen that is left.
    is_stopped: bool,
}

/// What a person did with the card, until the device has said that it saw it.
#[derive(Clone, Copy)]
pub(super) enum Moved {
    In,
    Out,
}

/// What is wanted of one of them now.
struct Wanted<W> {
    work: W,
    place: Place,
    /// Nobody does where the person stopped the program.
    by: Option<By>,
}

impl<W> Side<W> {
    pub const NONE: Self = Self { on: None, runs: None };
}

impl<A: App> Shell<A> {
    /// What to begin beside the work in front, as [`Shell::order`] is for that one. [`Shell::wants`], [`Shell::change`] and
    /// [`Shell::tell`] are for both, by the number of the job. Whoever runs it asks for this as often as for the other.
    ///
    /// `begin` gives no number while something else has what it needs, and is asked again. One that has to give way to the
    /// job in front says so with [`Shell::gave_way`].
    pub fn order_beside(&mut self, mut begin: impl FnMut(Beside, &A::Work) -> Option<u32>) -> Option<Order<A::Work>> {
        for beside in Beside::ALL {
            self.check_beside(beside);
            if self.sides[beside as usize].runs.is_some() {
                continue;
            }
            let Some(Wanted { work, place, by: Some(by) }) = self.wanted_beside(beside) else { continue };
            if let Some(number) = begin(beside, &work) {
                self.app.begins_beside(beside, place, true);
                return Some(self.give_beside(beside, number, work, place, by));
            }
        }
        None
    }

    fn give_beside(&mut self, beside: Beside, number: u32, work: A::Work, place: Place, by: By) -> Order<A::Work> {
        self.is_stale = true;
        let runs = Runs { number: Some(number), work: work.clone(), place, by, is_wanted: true, is_stopped: false };
        self.sides[beside as usize].runs = Some(runs);
        let permit = needs_permit(&work).then(|| Permit::new(by, work.effect(), &self.program));
        Order { number, work, by, permit, place, beside: Some(beside) }
    }

    fn wanted_beside(&self, beside: Beside) -> Option<Wanted<A::Work>> {
        if beside.lasts() {
            let is_off = matches!(self.scene, Some((Scene::Off, _)));
            let by = self.sides[beside as usize].on.filter(|_| !is_off)?;
            return Some(Wanted { work: self.app.lasting(beside)?, place: Place::default(), by: Some(by) });
        }
        if beside == Beside::Lock {
            // The person chose it, and it is the picture of the lock that shows it, whatever is open behind that.
            let (work, place) = self.app.beside(beside).filter(|_| self.moves_behind_the_lock())?;
            return (!needs_permit(&work)).then_some(Wanted { work, place, by: Some(By::Person) });
        }
        if beside == Beside::Asked || self.is_covered() || self.is_locked() {
            return None;
        }
        let (work, place) = self.app.beside(beside)?;
        debug_assert!(!needs_permit(&work), "nobody said yes to what goes on beside a screen");
        (!needs_permit(&work)).then(|| Wanted { work, place, by: self.askers.of(place) })
    }

    fn check_beside(&mut self, beside: Beside) {
        if beside == Beside::Asked {
            return;
        }
        let wanted = self.wanted_beside(beside);
        let side = &mut self.sides[beside as usize];
        let Some(runs) = &mut side.runs else { return };
        let same = wanted.filter(|wanted| wanted.place == runs.place && is_same(&runs.work, &wanted.work));
        runs.is_wanted &= same.as_ref().is_some_and(|wanted| wanted.by.is_some());
        if runs.number.is_none() && same.is_none() {
            // The next one is another, or comes after a pause.
            side.runs = None;
        }
    }

    /// Whose place this job has.
    pub(super) fn name_beside(&self, number: u32) -> Option<&str> {
        self.sides[self.side_of(number)? as usize].runs.as_ref().map(|runs| runs.work.name())
    }

    fn side_of(&self, number: u32) -> Option<Beside> {
        let is_it = |beside: &Beside| {
            self.sides[*beside as usize].runs.as_ref().is_some_and(|runs| runs.number == Some(number))
        };
        Beside::ALL.into_iter().find(is_it)
    }

    /// Whether this job beside is to go on. There is no answer when it is not one of those.
    pub(super) fn wants_beside(&mut self, number: u32) -> Option<bool> {
        let beside = self.side_of(number)?;
        self.check_beside(beside);
        Some(self.sides[beside as usize].runs.as_ref().is_some_and(|runs| runs.is_wanted))
    }

    /// What this job is to go on with, when that is another value of its work. One that lasts is given again, too, when the
    /// person made it theirs: whoever has it keeps it for them.
    pub(super) fn change_beside(&mut self, number: u32) -> Option<Order<A::Work>> {
        let beside = self.side_of(number).filter(|_| self.wants_beside(number) == Some(true))?;
        let Wanted { work, place, by } = self.wanted_beside(beside)?;
        let by = by.filter(|_| beside.lasts());
        let is_other = |runs: &Runs<_>| runs.work != work || by.is_some_and(|by| by != runs.by);
        let runs = self.sides[beside as usize].runs.as_mut().filter(|runs| is_other(runs))?;
        (runs.work, runs.by) = (work.clone(), by.unwrap_or(runs.by));
        let by = runs.by;
        self.app.begins_beside(beside, place, false);
        let permit = needs_permit(&work).then(|| Permit::new(by, work.effect(), &self.program));
        Some(Order { number, work, by, permit, place, beside: Some(beside) })
    }

    pub(super) fn tell_beside(&mut self, number: u32, told: Told<A::Found>) -> Option<bool> {
        let (beside, is_wanted) = (self.side_of(number)?, self.wants_beside(number)?);
        let is_over = matches!(told, Told::Over(_));
        let mut news = None;
        if beside.lasts() {
            news = self.with(|app, device| app.lasted(beside, &told, device));
            self.is_stale = true;
        }
        let side = &mut self.sides[beside as usize];
        let runs = side.runs.as_mut()?;
        if beside == Beside::Asked {
            if let Told::Found(found) = told {
                self.gave = Some((number, found));
            } else if is_over {
                (side.runs, self.is_stale) = (None, true);
                self.app.is_done();
            }
            return Some(is_wanted);
        }
        let (work, place) = (runs.work.clone(), (!beside.lasts()).then_some(runs.place));
        if is_over {
            self.is_stale = true;
            let stays = !beside.lasts() && (is_wanted || runs.is_stopped);
            if stays {
                runs.number = None;
            } else {
                side.runs = None;
            }
            if is_wanted {
                // What gave up is off, so that nothing says that it is on.
                side.on = None;
            }
        }
        let mut change = Change::Stay;
        if beside == Beside::Lock {
            if is_wanted {
                // It is no news: it neither lights the device nor calls anybody.
                self.with(|app, device| app.heard_beside(beside, &work, place, told, device));
            }
        } else if is_wanted || beside.lasts() {
            // The screen of one that lasts stays until it is over, also after somebody turned it off.
            self.go_on_with(&mut once(|app: &mut A, device| {
                change = app.heard_beside(beside, &work, place, told, device);
                change
            }));
        }
        if let Some(news) = news.filter(|_| change == Change::Stay) {
            // With no room for one more, those that wait matter as much.
            let _ = self.come(news);
        }
        Some(is_wanted)
    }

    /// This job beside is over because the one in front needs what it had. It begins again as soon as it can. Nothing else
    /// is told of its end.
    pub fn gave_way(&mut self, number: u32) {
        if let Some(beside) = self.side_of(number) {
            (self.sides[beside as usize].runs, self.is_stale) = (None, true);
            if beside == Beside::Asked {
                self.app.is_done();
            }
        }
    }

    /// A program stops this job. What an area wants beside its screen ends with that screen, and not like this.
    pub(super) fn stop_beside(&mut self, number: u32) -> bool {
        let Some(beside) = self.side_of(number) else { return false };
        let side = &mut self.sides[beside as usize];
        let is_going = side.runs.as_ref().is_some_and(|runs| runs.is_wanted);
        if beside != Beside::Asked && !beside.lasts() || !is_going {
            return false;
        }
        side.on = None;
        if let Some(runs) = &mut side.runs {
            runs.is_wanted = false;
        }
        self.is_stale = true;
        true
    }

    /// Whether this goes on.
    pub fn goes_on(&self, beside: Beside) -> bool {
        let Side { on, runs } = &self.sides[beside as usize];
        on.is_some() || runs.as_ref().is_some_and(|runs| runs.is_wanted && runs.number.is_some())
    }

    /// What there is to know of. The picture of the lock is not that.
    pub(super) fn goes(&self) -> Goes {
        let listens_locked = self.works_locked() && self.listens_for_person();
        let is_on =
            |beside| beside != Beside::Lock && self.goes_on(beside) || beside == Beside::Listening && listens_locked;
        let is_at_work =
            |beside: Beside| self.sides[beside as usize].runs.as_ref().is_some_and(|runs| runs.number.is_some());
        Goes::of(is_on, is_at_work)
    }

    /// Turns on again what was on before the restart. Whoever has the files keeps it, from [`Shell::goes_on`]. One that does
    /// not [come back](Beside::comes_back) stays off.
    pub fn was_on(&mut self, beside: Beside) {
        if beside.comes_back() {
            self.sides[beside as usize].on = Some(By::Person);
            self.is_stale = true;
        }
    }

    /// Somebody turned it on or off, with a key whose picture said what that does.
    pub(super) fn turn(&mut self, beside: Beside, is_on: bool, does: Does, by: By) {
        let is_allowed = does.sends || does.commits;
        debug_assert!(!is_on || is_allowed, "nothing on the picture says that this key turns something on");
        let has_it = beside.lasts() && self.app.lasting(beside).is_some();
        let side = &mut self.sides[beside as usize];
        side.on = match is_on {
            // A program does not take it from the person by turning it on once more.
            true if is_allowed && has_it => Some(if side.on == Some(By::Person) { By::Person } else { by }),
            true => side.on,
            false => None,
        };
        self.is_stale = true;
    }

    /// Turns one that lasts on or off for a program that asks for it by name, and not with a row of a screen. The mark and
    /// the edge of the display say so, and it ends with Back, with the lock and with [`Shell::program_left`].
    pub fn turn_for_program(&mut self, beside: Beside, is_on: bool) -> Result<(), ProblemCode> {
        if !beside.lasts() || self.app.lasting(beside).is_none() {
            return Err(ProblemCode::Unsupported);
        }
        if self.refused.is_some() {
            return Err(ProblemCode::StoppedByPerson);
        }
        if self.is_locked() {
            return Err(ProblemCode::Locked);
        }
        if self.scene.is_some() || self.screen_says() == Says::Critical {
            return Err(ProblemCode::Busy);
        }
        let side = &mut self.sides[beside as usize];
        side.on = is_on.then_some(side.on.unwrap_or(By::Agent));
        self.acts();
        Ok(())
    }

    /// The link of the program is over, or its pairing was taken back: what it had beside the screen ends. What the person
    /// turned on as well is theirs.
    pub fn program_left(&mut self) {
        self.gave = None;
        self.take_sides_from_program();
        self.is_stale = true;
    }

    /// Whether a program has something here.
    pub(super) fn is_beside_acting(&self) -> bool {
        self.sides.iter().any(|Side { on, runs }| {
            let runs_for = runs.as_ref().filter(|runs| runs.is_wanted && runs.number.is_some()).map(|runs| runs.by);
            // Once the person turned it on it is theirs, whoever began it.
            on.or(runs_for) == Some(By::Agent)
        })
    }

    pub(super) fn take_sides_from_program(&mut self) {
        for (side, beside) in self.sides.iter_mut().zip(Beside::ALL) {
            let is_of_person = side.on == Some(By::Person);
            side.on = side.on.filter(|by| *by == By::Person);
            if let Some(runs) = side.runs.as_mut().filter(|runs| runs.by == By::Agent && !is_of_person) {
                (runs.is_wanted, runs.is_stopped) = (false, !beside.lasts());
            }
        }
    }

    /// Begins an operation that has no screen, while whatever is open stays open. It minds no finger on a key, because it
    /// takes nothing away under it.
    pub(super) fn ask_beside(
        &mut self,
        number: u32,
        request: &Request<'_>,
        most: Effect,
    ) -> Option<Result<Order<A::Work>, ProblemCode>> {
        let work = self.with(|app, device| app.does(request, device))?;
        Some(work.and_then(|work| {
            let order = self.begin_beside(number, work, most);
            if order.is_err() {
                self.app.is_done();
            }
            order
        }))
    }

    fn begin_beside(&mut self, number: u32, work: A::Work, most: Effect) -> Result<Order<A::Work>, ProblemCode> {
        let is_critical = self.screen_says() == Says::Critical;
        if self.scene.is_some() || is_critical || self.sides[Beside::Asked as usize].runs.is_some() {
            return Err(ProblemCode::Busy);
        }
        let in_front = self.given.as_ref().map_or(Needs::NOTHING, |given| given.work.needs());
        if work.needs().and(in_front.or(self.used_beside(|_, _| true))).is_none() {
            return Err(ProblemCode::Busy);
        }
        let is_quiet = !matches!(work.effect(), Effect::Sends | Effect::Critical);
        debug_assert!(is_quiet && work.effect() <= most, "{} needs a screen that says so", work.name());
        if !is_quiet || work.effect() > most {
            return Err(ProblemCode::Failed);
        }
        self.gave = None;
        self.acts();
        Ok(self.give_beside(Beside::Asked, number, work, Place::default(), By::Agent))
    }

    /// What goes on beside the screen uses and does not give to a program. Only what listens for a screen of a program
    /// makes room, as that screen is left.
    pub(super) fn kept_from_program(&self) -> Needs {
        self.used_beside(|beside, runs| beside == Beside::Asked || runs.by == By::Person || needs_permit(&runs.work))
    }

    fn used_beside(&self, counts: impl Fn(Beside, &Runs<A::Work>) -> bool) -> Needs {
        let sides = Beside::ALL.into_iter().zip(&self.sides);
        let runs = sides.filter_map(|(beside, side)| Some((beside, side.runs.as_ref()?)));
        let counted = runs.filter(|(beside, runs)| runs.number.is_some() && counts(*beside, runs));
        counted.fold(Needs::NOTHING, |all, (_, runs)| all.or(runs.work.needs()))
    }

    /// What this job without a screen found. It is there until the next one begins.
    pub fn found_by(&self, number: u32) -> Written<JobFound<'_>> {
        let found = self.gave.as_ref().filter(|(of, _)| *of == number);
        found.map(|(_, found)| self.app.gave(found)).unwrap_or_default()
    }

    /// How the card is, whenever that changes. Every area that is open hears of it, and a screen that waited for a card goes
    /// on by itself. While something [critical](Says::Critical) goes on they hear it after that.
    pub fn sd_card(&mut self, card: SdCard) {
        self.card_moved = match (self.card, card) {
            // When the device starts there is a card already or there is none, and nobody did anything.
            (None, _) => None,
            (Some(SdCard::Missing), SdCard::Missing)
            | (Some(SdCard::Reading), SdCard::Ready { .. } | SdCard::Bad(_)) => self.card_moved,
            (Some(SdCard::Missing), _) => Some(Moved::In),
            (Some(_), SdCard::Missing) => Some(Moved::Out),
            _ => None,
        };
        (self.card, self.card_news, self.is_stale) = (Some(card), Some(card), true);
        self.tell_of_card();
    }

    pub(super) fn tell_of_card(&mut self) {
        let is_free = self.screen_says() != Says::Critical && !self.is_stopping();
        let Some(card) = self.card_news.take_if(|_| is_free) else { return };
        let mut change = Change::Stay;
        self.go_on_with(&mut |app, device| {
            change = app.sd_card(card, device);
            change
        });
        let moved = self.card_moved.take();
        if self.is_locked() || self.scene.is_some() {
            return;
        }
        match (moved, card) {
            (Some(Moved::In), SdCard::Ready { .. }) => self.cue(Cue::CardIn),
            // The screen that came says so already.
            (Some(Moved::In), SdCard::Bad(_)) if change == Change::Stay => {
                self.say_once(Some(Signal::Failed.pattern()))
            }
            (Some(Moved::In), SdCard::Reading) => self.card_moved = moved,
            (Some(Moved::Out), SdCard::Missing) if !self.says_of_card() => self.cue(Cue::CardOut),
            _ => {}
        }
    }

    /// Whether the person hears without this that the card is out: from the screen that is on, or from a work that has
    /// something to do with the card, which fails now or let go of it.
    fn says_of_card(&self) -> bool {
        let is_news = matches!(self.screen_says(), Says::Signal(signal) if !signal.pattern().lasts() || signal == Signal::Attention);
        let is_at_work = |work: &A::Work| matches!(work.effect(), Effect::Changes | Effect::Replaces);
        is_news || self.given.as_ref().is_some_and(|given| given.is_wanted && is_at_work(&given.work))
    }

    /// So many bytes more are needed for what this job saves. Whoever does it says so before its end, which is
    /// [`ProblemCode::Full`].
    pub fn lacks(&mut self, number: u32, bytes: u64) {
        if self.wants(number) {
            self.app.lacks(bytes);
        }
    }
}
