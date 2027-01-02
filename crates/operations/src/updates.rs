// SPDX-License-Identifier: GPL-3.0-only

//! Whoever is on the cable may have been trusted for all that comes, but not with a package: the person says yes on the
//! device to each one, after it was read to its end and they saw what speaks against it.

use core::cell::Cell;
use core::future::poll_fn;
use core::task::{Context, Poll};

use oxiflipper_app::Needs;
use oxiflipper_console::Effect;
use oxiflipper_device::Path;
use oxiflipper_device::updates::{Run, UpdateCommands, Updates, Work};
use oxiflipper_packages::{Against, Agreed, OnCard, Place, Ports, Weighed, Yes, hand_over, path, weigh};
use oxiflipper_ports::{Clock, Errands, Missed, Permit, PlainFiles, Stand, Stop, WakerSlot};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::card_code;
use oxiflipper_update::{Reason, Workspace, restore_settings, save_settings};
use oxiflipper_updating::Reader;

use crate::station::{self, Came, Does};
use crate::{Calls, Takes};

/// As long as the command line waits for any other answer.
const ANSWER_WITHIN: u64 = 60_000;
/// What [`save_settings`] adds to the name of a copy until it is whole.
const HALF: &str = ".new";

/// The command line sends each of them to where it can be done.
const ELSEWHERE: &str = "It is in another file";

type End = Result<(), &'static str>;
type Station<'s> = station::Station<'s, Asked, End>;
type Doing<'s> = station::Doing<'s, Asked, End>;

/// The display, where the person is asked about a package.
pub trait Offers {
    /// Shows it until the answer, or until it is called with none.
    fn show(&self, weighed: Option<&Weighed>);
    /// How the person reads who said yes, for the updater. None is a no.
    fn poll_answer(&self, cx: &mut Context<'_>) -> Poll<Option<Reader>>;
}

/// What a job of `update` gets from the device.
pub struct UpdateDrivers<'d> {
    pub device: Ports<'d>,
    pub offers: &'d dyn Offers,
    pub space: &'d mut Workspace,
}

struct Asked {
    work: Work,
    /// From the root of the card. None when there can be no such file.
    place: Option<Place>,
}

impl Does for Asked {
    fn effect(&self) -> Effect {
        self.work.effect()
    }
}

/// The person said yes on the display. Only [`agreed_to`] makes one.
struct Agreement(Reader);
impl Permit for Agreement {}

/// The answer to the command had time to leave, so the device may go.
struct Goes {
    is_told: Cell<bool>,
    waker: WakerSlot,
}

/// The command that installs a package, for as long as this is there. Without drivers it only reads a line. All that goes
/// step after step is plain code, and `stack` is where that stands.
pub async fn serve_updates(calls: &Calls, drivers: Option<UpdateDrivers<'_>>, stack: &impl Errands) -> ! {
    serve(calls, drivers, async |drivers, doing, place, goes| match doing.work.work {
        Work::Check => drivers.install(doing, place, goes, stack).await,
        Work::Backup | Work::Restore => says(doing, drivers, Err(ELSEWHERE)).await,
    })
    .await
}

/// The same for those that copy the settings. They are apart because they fit in memory as a part, beside what an archive
/// takes, and with the other they do not.
pub async fn serve_copies(calls: &Calls, drivers: Option<UpdateDrivers<'_>>, stack: &impl Errands) -> ! {
    serve(calls, drivers, async |drivers, doing, place, _| match doing.work.work {
        Work::Backup => drivers.save(doing, place, stack).await,
        // Half of it would leave some settings of each, so it goes on to its end, also when nobody waits for that.
        Work::Restore => {
            let restored = on(stack, |here| drivers.restore(here, place)).await;
            says(doing, drivers, restored).await;
        }
        Work::Check => says(doing, drivers, Err(ELSEWHERE)).await,
    })
    .await
}

async fn serve(
    calls: &Calls,
    mut drivers: Option<UpdateDrivers<'_>>,
    works: impl AsyncFn(&mut UpdateDrivers<'_>, &Doing<'_>, &Place, &Goes),
) -> ! {
    let station = Station::new(&calls.turns);
    let goes = Goes { is_told: Cell::new(false), waker: WakerSlot::new() };
    let does = async |doing: &Doing<'_>| {
        let Some(drivers) = &mut drivers else { return };
        match &doing.work.place {
            Some(place) => works(drivers, doing, place, &goes).await,
            None => says(doing, drivers, Err("There is no such place on the SD card")).await,
        }
    };
    station.serve(calls, UpdateCommands::new(UpdatesDoor { station: &station, goes: &goes }), does).await
}

/// Runs this until it is over. What it waits for stops when this is dropped.
async fn on<T>(stack: &impl Errands, work: impl FnOnce(Stand<'_>) -> T) -> T {
    stack.run(&Stop::new(), work).await
}

async fn says(doing: &Doing<'_>, drivers: &UpdateDrivers<'_>, ended: End) {
    let tell = &doing.tell();
    doing.unless_stopped(drivers.device.clock, || tell.fact(ended)).await;
}

impl UpdateDrivers<'_> {
    async fn install(&mut self, doing: &Doing<'_>, place: &Place, goes: &Goes, stack: &impl Errands) {
        let clock = self.device.clock;
        let (weighed, agreed, agreement) = match doing.unless_stopped(clock, || self.check(place, stack)).await {
            None => return,
            Some(Err(why)) => return says(doing, self, Err(why)).await,
            Some(Ok(checked)) => checked,
        };
        says(doing, self, Ok(())).await;
        doing.unless_stopped(clock, || goes.told()).await;
        // The command is over as soon as it told this, and that stops the job.
        if goes.is_told.get() {
            let yes = Yes { permit: &agreement, agreed, by_program: true, reader: agreement.0 };
            // It only comes back when the device did not start again.
            on(stack, |here| hand_over(here, self.device, &weighed, yes)).await;
        }
    }

    async fn save(&self, doing: &Doing<'_>, place: &Place, stack: &impl Errands) {
        let saved = doing.unless_stopped(self.device.clock, || on(stack, |here| self.back_up(here, place))).await;
        if saved != Some(Ok(())) {
            // There is no half of it when it did not get that far.
            on(stack, |here| {
                let half = half_of(place.as_str());
                _ = path(half.as_str()).map(|half| PlainFiles::new(self.device.card, here).delete(half));
            })
            .await;
        }
        if let Some(saved) = saved {
            says(doing, self, saved).await;
        }
    }

    /// Reads a package to its end and asks the person.
    async fn check(
        &mut self,
        place: &Place,
        stack: &impl Errands,
    ) -> Result<(Weighed, Agreed, Agreement), &'static str> {
        let Self { device, offers, space } = self;
        let weighed =
            on(stack, |here| weigh(&mut OnCard::new(PlainFiles::new(device.card, here), None), *device, place, space));
        let weighed = weighed.await.map_err(|missed| match missed {
            Missed::Stopped => sentence(Reason::CardRead),
            Missed::Card(error) => unread(card_code(error)),
        })?;
        let Against { has_other_options, is_unsigned, .. } = weighed.against;
        let agreed = Agreed { other_options: has_other_options, unsigned: is_unsigned };
        if weighed.against.stops(agreed) {
            return Err(against(&weighed.against));
        }
        let agreement = agreed_to(*offers, &weighed, device.clock).await?;
        Ok((weighed, agreed, agreement))
    }

    fn back_up(&self, here: Stand<'_>, place: &Place) -> End {
        let files = PlainFiles::new(self.device.card, here);
        // Those of this firmware are not among the files of Momentum until this writes them there.
        self.device.own.leave(files).map_err(|_| sentence(Reason::CardWrite))?;
        let saved = save_settings(&mut OnCard::new(files, None), place.as_str(), &|_| false, &mut [0; 512]);
        saved.map(|_| ()).map_err(sentence)
    }

    fn restore(&mut self, here: Stand<'_>, place: &Place) -> End {
        let card = &mut OnCard::new(PlainFiles::new(self.device.card, here), None);
        restore_settings(card, place.as_str(), self.space).map_err(sentence)?;
        self.device.own.chosen.restored();
        Ok(())
    }
}

async fn agreed_to(offers: &dyn Offers, weighed: &Weighed, clock: &dyn Clock) -> Result<Agreement, &'static str> {
    /// The question goes away, however the wait for its answer ends.
    struct Shown<'o>(&'o dyn Offers);
    impl Drop for Shown<'_> {
        fn drop(&mut self) {
            self.0.show(None);
        }
    }
    offers.show(Some(weighed));
    let shown = Shown(offers);
    match clock.within(ANSWER_WITHIN, || poll_fn(|cx| shown.0.poll_answer(cx))).await {
        Some(Some(reader)) => Ok(Agreement(reader)),
        Some(None) => Err("Not allowed on the Flipper"),
        None => Err("Nobody answered on the Flipper"),
    }
}

impl Goes {
    fn tell(&self) {
        self.is_told.set(true);
        self.waker.wake();
    }

    async fn told(&self) {
        poll_fn(|cx| {
            self.waker.register(cx.waker());
            if self.is_told.get() { Poll::Ready(()) } else { Poll::Pending }
        })
        .await;
    }
}

/// The jobs, as the command asks for them.
struct UpdatesDoor<'s> {
    station: &'s Station<'s>,
    goes: &'s Goes,
}

impl Updates for UpdatesDoor<'_> {
    fn start(&mut self, work: Work, path: &str) {
        let place = Path::read(path).ok().and_then(|path| {
            let path = path.on_card().trim_start_matches('/');
            // One that is cut would be another file, and this is the longest that there is.
            let has_room = half_of(path).as_str().len() == path.len() + HALF.len();
            (!path.is_empty() && has_room).then(|| Place::of(path))
        });
        self.station.start(Asked { work, place });
    }

    fn ended(&mut self) -> Option<End> {
        loop {
            if let Came::Fact(ended) = self.station.look()? {
                return Some(ended);
            }
        }
    }

    fn stop(&mut self) {
        self.station.stop();
    }

    fn restart(&mut self) {
        self.goes.tell();
    }
}

impl Takes for UpdateCommands<UpdatesDoor<'_>> {
    /// Nothing of the bench.
    fn needs(_: &Run) -> Option<Needs> {
        None
    }
}

const fn against(against: &Against) -> &'static str {
    match against.problem {
        Some(problem) => sentence(problem.reason),
        None if against.battery.is_some() => "The battery is too low, so the Flipper has to be plugged in",
        // What is left was agreed to.
        None => "There is no updater of Oxiflipper on the SD card",
    }
}

const fn sentence(reason: Reason) -> &'static str {
    match reason {
        Reason::NotWhole => "It is not whole",
        Reason::Damaged => "It is damaged",
        Reason::OtherModel(_) => "It is for other hardware",
        Reason::TooOld(_) => "It is too old",
        Reason::Outside => "It would write where nothing may be written",
        Reason::CardRead => "The SD card cannot be read",
        Reason::CardWrite => "The SD card cannot be written to",
        Reason::NoRoom(_) => "The SD card has no room for it",
        Reason::NotWritten | Reason::NotEqual => "The chip did not take it",
        Reason::ChipOptions => "The chip is not set up as usual",
        Reason::Unknown => "Nobody knows why",
    }
}

/// Nobody could look at the package. One that is not good has a [`sentence`] about it.
const fn unread(why: ProblemCode) -> &'static str {
    match why {
        ProblemCode::NoCard => "There is no SD card",
        ProblemCode::NotFound => "There is no package with this name",
        _ => sentence(Reason::CardRead),
    }
}

fn half_of(path: &str) -> Place {
    Place::from_format(format_args!("{path}{HALF}"))
}
