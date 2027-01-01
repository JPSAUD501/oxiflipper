// SPDX-License-Identifier: GPL-3.0-only

//! What is asked on a 1-Wire bus. The app waits for each answer, so these are no jobs.

use core::future::poll_fn;
use core::task::Poll;

use oxiflipper_calls::Writer;
use oxiflipper_ibutton::{Act, Answer, Host, Job, Op, Rom, Search, Speed, Step};
use oxiflipper_kit::{By, Missing, Refusal, Which, WireTalk};
use oxiflipper_signal::Level;

use crate::host::Master;

pub(crate) async fn talk(
    master: &mut impl Master,
    how: WireTalk,
    write: &[u8],
    read: u16,
    to: &mut Writer<'_>,
) -> Result<(), Refusal> {
    let WireTalk { speed, has_reset, pause } = how;
    let op = |act| Op { act, speed, pause: 0 };
    if has_reset {
        match one(master, op(Act::Reset)).await? {
            Answer::Present(true) => {}
            Answer::Held => return Err(Refusal::Damaged),
            _ => return Err(Refusal::Missing(Missing::Chip)),
        }
    }
    for byte in write {
        one(master, op(Act::Write(*byte))).await?;
    }
    if pause > 0 {
        master.slot(oxiflipper_edges::Slot { low: 0, look: None, rest: pause }).await;
    }
    for _ in 0..read {
        let Answer::Byte(byte) = one(master, op(Act::Read)).await? else { return Err(Refusal::Damaged) };
        to.raw(&[byte]);
    }
    Ok(())
}

/// To read a bit is to write a one and to look at the wire meanwhile.
pub(crate) async fn bit(master: &mut impl Master, bit: bool, speed: Speed) -> Result<bool, Refusal> {
    let act = if bit { Act::ReadBit } else { Act::WriteBit(false) };
    Ok(one(master, Op { act, speed, pause: 0 }).await? == Answer::Bit(true))
}

/// The number that comes after this one, among those that are wanted.
pub(crate) async fn next(
    master: &mut impl Master,
    which: Which,
    after: Option<[u8; 8]>,
) -> Result<Option<[u8; 8]>, Refusal> {
    let mut search = match which {
        Which::All => Search::new(),
        Which::Family(family) => Search::family(family),
        Which::Alarmed => Search::alarmed(),
    };
    if let Some(after) = after {
        search = search.after(Rom(after));
    }
    let mut host = Host::new(Noting { job: search, reset: None });
    run(master, &mut host).await?;
    // It begins with the last one, when that is still there.
    if let Some(Some(rom)) = host.outcome()
        && Some(rom.0) == after
    {
        if !host.job().job.has_more() {
            return Ok(None);
        }
        host.again();
        run(master, &mut host).await?;
    }
    match (host.job().reset, host.outcome()) {
        (Some(Answer::Held), _) => Err(Refusal::Damaged),
        (Some(Answer::Present(true)), Some(Some(rom))) if rom.is_right() && rom.0 != [0; 8] => Ok(Some(rom.0)),
        (Some(Answer::Present(true)), Some(Some(_))) => Err(Refusal::Damaged),
        (Some(Answer::Present(true)), _) => Ok(None),
        _ => Err(Refusal::Missing(Missing::Chip)),
    }
}

async fn one(master: &mut impl Master, op: Op) -> Result<Answer, Refusal> {
    let mut host = Host::new(One(op));
    run(master, &mut host).await?;
    host.outcome().copied().ok_or(Refusal::Damaged)
}

/// Stops where somebody else has the pin, which every slot asks.
async fn run<J: Job>(master: &mut impl Master, host: &mut Host<J>) -> Result<(), Refusal> {
    while let Some(slot) = host.slot() {
        if let Some(by) = lost(master).await {
            return Err(Refusal::InUse(by));
        }
        let is_high = master.slot(slot).await;
        host.saw(if is_high { Level::High } else { Level::Low });
    }
    Ok(())
}

pub(crate) async fn lost(master: &mut impl Master) -> Option<By> {
    poll_fn(|cx| {
        Poll::Ready(match master.poll_lost(cx) {
            Poll::Ready(by) => Some(by),
            Poll::Pending => None,
        })
    })
    .await
}

/// A job of one step.
struct One(Op);

impl Job for One {
    type Outcome = Answer;

    fn begin(&mut self) -> Step<Answer> {
        Step::Do(self.0)
    }

    fn go_on(&mut self, answer: Answer) -> Step<Answer> {
        Step::Done(answer)
    }
}

/// A search that also knows what came of its reset: none of the wanted chips is not the same as no chip.
struct Noting {
    job: Search,
    reset: Option<Answer>,
}

impl Job for Noting {
    type Outcome = Option<Rom>;

    fn begin(&mut self) -> Step<Option<Rom>> {
        self.job.begin()
    }

    fn go_on(&mut self, answer: Answer) -> Step<Option<Rom>> {
        if matches!(answer, Answer::Present(_) | Answer::Held) {
            self.reset = Some(answer);
        }
        self.job.go_on(answer)
    }
}
