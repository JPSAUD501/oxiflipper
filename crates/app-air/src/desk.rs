// SPDX-License-Identifier: GPL-3.0-only

use core::{cell::RefCell, convert::Infallible, future::poll_fn, task::Poll};

use embassy_futures::select::{Either3, select3};
use oxiflipper_calls::{OnAir, Writer, put_air_news};
use oxiflipper_infrared::{Raw, Signal};
use oxiflipper_kit::{Ban, By, MADE, News, Part, Radio, Refusal, Sent};
use oxiflipper_ports::{Antenna, Clock, WakerSlot};
use oxiflipper_sandbox::{Act, Can, Drivers, Window, YES_OR_NO, serve};
use oxiflipper_signal::{Carrier, Pulse};

use crate::{
    parts::stretched,
    state::{Air, Answer, Cut, Ears, Fresh, Hunger, Order, Out, Over, State, Task, Use, part_of},
};

/// The receiver takes the carrier away, so nobody knows which one it was. This is what most remotes have.
const CARRIER: Carrier = Carrier { frequency: 38_000, duty: 330_000 };
/// How many pulses the app hears of at once at most, which is what one row has.
pub(crate) const ROW: usize = 128;
/// How long the hardware stays with the app after the last thing that it did with it, in milliseconds. A scan asks for one
/// strength after the other, and to take the hardware each time takes longer than that. It is at rest meanwhile.
const LINGER: u64 = 1_000;

const _: () = assert!(Raw::MOST == Sent::LONGEST_PULSES, "light and radio share the way of a long signal");

/// A driver while it is in memory: what the app has going on, and room for what is long.
///
/// Three work with it, side by side in one task: what does the app's work, while the app waits, what has the hardware, for
/// as long as there is something to do with it, and what tells the app.
pub struct Desk<'d> {
    pub(crate) air: &'d Air,
    pub(crate) clock: &'d dyn Clock,
    pub(crate) room: RefCell<Room<'d>>,
}

/// What is too large for a stack. A driver that has no use for one of these has none of it.
pub(crate) struct Room<'d> {
    /// A whole signal.
    pub lengths: &'d mut [u32],
    /// What was just heard.
    pub row: &'d mut [Pulse],
    /// What the app gave of the signal that it makes.
    pub given: &'d mut [Pulse],
}

/// The room of a driver that sends.
pub struct Long {
    lengths: [u32; Raw::MOST],
    given: [Pulse; MADE],
}

/// And of one that hears pulses.
pub struct Short([Pulse; ROW]);

impl Long {
    pub const EMPTY: Self = Self { lengths: [0; _], given: [Pulse::low(0); _] };
}

impl Short {
    pub const EMPTY: Self = Self([Pulse::low(0); _]);
}

/// What one of them does for the app.
pub(crate) trait Does {
    const CAN: Can;

    /// What the one with the hardware or the files has to do for this. None is that it is done.
    fn order(desk: &Desk<'_>, ask: OnAir<'_>, to: &mut Writer<'_>) -> Result<Option<Order>, Refusal>;
}

/// The next thing for the app.
pub(crate) enum Next {
    /// It has to give so many pulses of the signal that it makes.
    Gives(Part, usize),
    News,
}

impl<'d> Desk<'d> {
    pub fn new(air: &'d Air, clock: &'d dyn Clock, long: Option<&'d mut Long>, short: Option<&'d mut Short>) -> Self {
        let (lengths, given): (&mut [u32], &mut [Pulse]) = match long {
            Some(Long { lengths, given }) => (lengths, given),
            None => (&mut [], &mut []),
        };
        let row: &mut [Pulse] = match short {
            Some(Short(row)) => row,
            None => &mut [],
        };
        Self { air, clock, room: RefCell::new(Room { lengths, row, given }) }
    }

    /// Looks each time that this one is woken, until there is something.
    pub(crate) async fn wait<T>(&self, slot: &WakerSlot, mut look: impl FnMut(&mut State) -> Option<T>) -> T {
        poll_fn(|cx| {
            slot.register(cx.waker());
            self.air.with(&mut look).map_or(Poll::Pending, Poll::Ready)
        })
        .await
    }

    /// Does what the app behind this window asks for, and tells it what comes of it. It goes on beside the one with the
    /// hardware.
    pub(crate) async fn serve<D: Does>(&self, window: &Window) -> Infallible {
        let mut person = |act| match act {
            Act::Locks(is_locked) => self.air.lock(is_locked),
            Act::Leaves(_) => _ = self.air.leave(),
            Act::Key(true) => self.air.key_down(),
            Act::Key(false) => self.air.key_up(),
        };
        let news = async {
            loop {
                match window.idle(self.next()).await {
                    Some(Next::News) => self.tell_next(&mut |news| _ = window.tell(news, put_air_news)),
                    Some(Next::Gives(part, count)) => {
                        let mut pulses = [Pulse::low(0); MADE];
                        if let Some(pulses) = window.pulses(part, &mut pulses[..count.min(MADE)]).await {
                            self.gave(part, pulses);
                        }
                    }
                    None => {}
                }
            }
        };
        let (mut hand, mut room) = (Hand::<D>::new(self), [0; YES_OR_NO]);
        match select3(window.watch(&mut person), serve(window, &mut hand, &mut room), news).await {
            Either3::First(never) | Either3::Second(never) | Either3::Third(never) => never,
        }
    }

    /// An app that is asked for pulses has 40 ms, so that comes before anything else.
    pub(crate) async fn next(&self) -> Next {
        self.wait(&self.air.host, |state| {
            if let Hunger::Wants(part, count) = state.hunger {
                state.hunger = Hunger::Waits(part);
                return Some(Next::Gives(part, count));
            }
            (state.ended[0].is_some() || state.fresh.is_some()).then_some(Next::News)
        })
        .await
    }

    /// Tells what the app hears next, from where it is.
    pub(crate) fn tell_next(&self, tell: &mut dyn FnMut(&News<'_>)) {
        let room = self.room.borrow();
        let (over, fresh) = self.air.with(|state| match state.next_end() {
            None => (None, state.fresh.take()),
            over => (over, None),
        });
        // No more than there is room for ever gets there.
        let pulses = |part, count| room.row.get(..count).map(|pulses| News::Pulses(part, pulses));
        let raw = |count| Raw::new(CARRIER, room.lengths.get(..count)?);
        let news = match (over, &fresh) {
            (Some(Over::Ended(part, ending)), _) => News::Ended(part, ending),
            (Some(Over::Lost(part, refusal)), _) => News::Lost(part, refusal),
            (None, None) => return,
            (None, Some(fresh)) => match fresh {
                Fresh::Message(message) => News::Infrared(Signal::Known(*message)),
                Fresh::Lengths(count) => match raw(*count) {
                    Some(raw) => News::Infrared(Signal::Raw(raw)),
                    None => News::Broken(Part::Infrared, 0),
                },
                Fresh::Pulses(part, count) => pulses(*part, *count).unwrap_or(News::Broken(*part, 0)),
                Fresh::Silence(part) => News::Silence(*part),
                Fresh::Code(code, strength) => News::Code(code, *strength),
                Fresh::Packet { bytes, count, strength, quality } => {
                    News::Packet(bytes.get(..*count).unwrap_or_default(), *strength, *quality)
                }
                Fresh::Broken(part) => News::Broken(*part, 0),
            },
        };
        tell(&news);
        if let Some(Fresh::Lengths(_)) = fresh {
            self.air.with(|state| state.free(|is| is == Use::Catches));
        }
        // There is room for the next one.
        self.air.runner.wake();
    }

    /// What the app gave when it was asked. None of them is the end of its signal.
    pub(crate) fn gave(&self, part: Part, pulses: &[Pulse]) {
        self.air.with(|state| {
            // It may be over by now.
            if state.hunger == Hunger::Waits(part) {
                let given = &mut self.room.borrow_mut().given;
                let count = given.iter_mut().zip(pulses).map(|(place, pulse)| *place = stretched(*pulse)).count();
                state.hunger = Hunger::Given(count);
            }
        });
        self.air.runner.wake();
    }

    /// Whether a signal comes in pieces now.
    pub(crate) fn gathers(&self) -> bool {
        self.air.with(|state| matches!(state.lengths_are, Use::Gathers(_)))
    }

    /// Adds a piece of a long signal to those before it. With the last one it says how long the signal is.
    pub(crate) fn gather(&self, piece: &mut dyn Iterator<Item = u32>, goes_on: bool) -> Result<Option<usize>, Refusal> {
        let lengths = &mut self.room.borrow_mut().lengths;
        self.air.with(|state| {
            let mut count = match state.lengths_are {
                Use::Gathers(count) => count,
                _ => 0,
            };
            if let Some(Fresh::Lengths(_)) = state.fresh {
                // There is one room, and the app did not hear of what was in it yet.
                state.fresh = Some(Fresh::Broken(Part::Infrared));
            }
            state.lengths_are = Use::Nobody;
            for length in piece {
                *lengths.get_mut(count).ok_or(Refusal::NotPossible)? = length;
                count += 1;
            }
            if goes_on {
                state.lengths_are = Use::Gathers(count);
                return Ok(None);
            }
            if count == 0 {
                return Err(Refusal::NotPossible);
            }
            state.lengths_are = Use::Sends;
            Ok(Some(count))
        })
    }

    /// The next thing for who has the hardware. After a while without any it goes back.
    pub(crate) async fn task<D: Does>(&self, from: Antenna, chosen: Antenna) -> Task {
        let next = || self.wait(&self.air.runner, |state| state.task(D::CAN, from, chosen));
        self.clock.within(LINGER, next).await.unwrap_or(Task::Leave)
    }

    pub(crate) fn begin(&self, ears: Ears) {
        self.air.with(|state| {
            state.ears = Some(ears);
            // What was not told yet is of what it listened to before.
            state.fresh = None;
        });
        self.air.answer(Ok(Answer::Done));
    }

    /// Asks the one with the hardware, and waits for its answer.
    async fn ask(&self, order: Order) -> Result<Answer, Refusal> {
        self.air.with(|state| (state.order, state.answer, state.is_asked) = (Some(order), None, true));
        self.air.runner.wake();
        self.wait(&self.air.hand, |state| state.answer.take().inspect(|_| state.is_asked = false)).await
    }

    /// Ends what the app sends with this part, to send something else.
    async fn make_way(&self, part: Part) -> Result<(), Refusal> {
        self.air.with(|state| {
            if let Some(other) = state.other(part) {
                return Err(Refusal::InUse(By::App(other)));
            }
            if let Some(out) = &mut state.sending {
                out.cut.get_or_insert(Cut::App);
            }
            Ok(())
        })?;
        self.air.runner.wake();
        self.wait(&self.air.hand, |state| state.sending.is_none().then_some(())).await;
        // The person may have gone back since the key.
        self.air.with(|state| if state.is_over { Err(Refusal::NotAllowed(Ban::Key)) } else { Ok(()) })
    }

    /// This driver begins to listen. While a signal goes out it does when that is over.
    pub(crate) fn listen(&self, ears: Ears) -> Result<Option<Order>, Refusal> {
        self.air.with(|state| {
            if let Some(other) = state.other(ears.part()) {
                return Err(Refusal::InUse(By::App(other)));
            }
            if state.sending.is_some() {
                state.ears = Some(ears);
                return Ok(None);
            }
            Ok(Some(Order::Listen(ears)))
        })
    }

    /// Whether the app does nothing that is in the way of a question about this part. What it listens to there is not.
    pub(crate) fn is_free(&self, part: Part) -> Result<(), Refusal> {
        self.air.with(|state| match (state.other(part), &state.sending) {
            (Some(other), _) => Err(Refusal::InUse(By::App(other))),
            (None, Some(_)) => Err(Refusal::InUse(By::App(part))),
            (None, None) => Ok(()),
        })
    }

    async fn work<D: Does>(&self, ask: OnAir<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        let can = Can::for_air(&ask);
        if can != D::CAN {
            return self.work_of_others(ask, can, to).await;
        }
        let is_piece = matches!(ask, OnAir::SendRaw { .. } | OnAir::SendPulses { .. });
        if !is_piece {
            self.air.forget_pieces();
        } else if !self.gathers() {
            // The room for a long signal may be that of the one that goes out now.
            self.make_way(part_of(can)).await?;
        }
        let Some(order) = D::order(self, ask, to)? else { return Ok(()) };
        if let Some(part) = order.sends() {
            self.make_way(part).await?;
            self.air.with(|state| state.sending = Some(Out { part, cut: None }));
        }
        match self.ask(order).await? {
            Answer::Done => {}
            Answer::Strength(strength) => to.put(strength),
            Answer::Has(has) => to.put(has),
            Answer::Buttons(buttons) => to.put(buttons),
        }
        Ok(())
    }

    /// Something for another driver, with something of this one in its way.
    async fn work_of_others(&self, ask: OnAir<'_>, can: Can, to: &mut Writer<'_>) -> Result<(), Refusal> {
        self.air.forget_pieces();
        if sends(&ask) {
            self.make_way(part_of(can)).await?;
        } else if let Some(ears) = Ears::of(&ask) {
            if self.listen(ears)?.is_none() {
                return Ok(());
            }
        } else if let OnAir::Has(radio) = ask {
            // While one of the two sends nobody can ask the other, so it is as it was before.
            if self.is_free(Part::SubGhz).is_err() {
                to.put(radio != Radio::Outside || self.air.with(|state| state.has_module));
                return Ok(());
            }
        } else {
            self.is_free(part_of(can))?;
        }
        // Nothing is in its way any more, and this one goes.
        self.air.pass_on();
        core::future::pending().await
    }
}

/// Whether something goes out for it.
const fn sends(ask: &OnAir<'_>) -> bool {
    matches!(
        ask,
        OnAir::SendInfrared { .. }
            | OnAir::SendRaw { .. }
            | OnAir::MakeInfrared { .. }
            | OnAir::SendCode { .. }
            | OnAir::SendPulses { .. }
            | OnAir::SendPacket { .. }
            | OnAir::MakeRadio { .. }
            | OnAir::SendFile { .. }
            | OnAir::PressFile { .. }
    )
}

/// What does the app's work with one driver.
pub(crate) struct Hand<'h, 'd, D>(&'h Desk<'d>, core::marker::PhantomData<D>);

impl<'h, 'd, D> Hand<'h, 'd, D> {
    pub const fn new(desk: &'h Desk<'d>) -> Self {
        Self(desk, core::marker::PhantomData)
    }
}

impl<D: Does> Drivers for Hand<'_, '_, D> {
    const CAN: Can = D::CAN;

    async fn air(&mut self, ask: OnAir<'_>, to: &mut Writer<'_>) -> Result<(), Refusal> {
        let Self(desk, _) = self;
        desk.air.serves(true);
        let done = desk.work::<D>(ask, to).await;
        desk.air.serves(false);
        done
    }

    async fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.0.air.with(|state| state.keep(part));
        Ok(())
    }

    async fn stop(&mut self, part: Part) {
        let Self(desk, _) = self;
        desk.air.with(|state| state.stop(part));
        desk.air.runner.wake();
        // It is off by the time that the app goes on.
        desk.wait(&desk.air.hand, |state| state.sending.as_ref().is_none_or(|out| out.part != part).then_some(()))
            .await;
    }
}
