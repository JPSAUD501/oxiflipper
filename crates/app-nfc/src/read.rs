// SPDX-License-Identifier: GPL-3.0-only

use core::{
    convert::Infallible,
    future::{Future, pending, poll_fn},
    mem,
};

use embassy_futures::select::{Either, Either3, select, select3};
use oxiflipper_calls::{NfcRequest, put_nfc_news};
use oxiflipper_kit::{
    Came, Part, Refusal,
    nfc::{Frame, Heard, Reader, Send, Step, Technology},
};
use oxiflipper_ports::{Field as _, NearFault, Reach};
use oxiflipper_sandbox::{Act, Can, Drivers, Window, serve};

use crate::{
    Desk, Said,
    desk::{Does, Job, Listens, Mail, Say},
    signs::Sign,
};

/// The device as a reader, or as one that only looks for cards or for the field of another reader.
#[derive(Clone, Copy)]
pub struct Reads<'d>(&'d Desk);

impl Desk {
    /// Passes on to the desk what the person does.
    pub(crate) fn acts(&self, act: Act) {
        match act {
            Act::Locks(is_locked) => self.lock(is_locked),
            Act::Leaves(how) => self.leave(how),
            Act::Key(_) => {}
        }
    }

    pub(crate) fn stops(&self, part: Part) {
        if part == Part::Nfc {
            self.stop();
        }
    }

    pub(crate) fn keeps(&self, part: Part) -> Result<(), Refusal> {
        if part == Part::Nfc { self.keep_sending() } else { Err(Refusal::NotPossible) }
    }
}

impl<'d> Reads<'d> {
    pub const fn new(desk: &'d Desk) -> Self {
        Self(desk)
    }

    /// Does what the app behind this window asks for, and tells it what comes of it, for as long as the app is open.
    pub async fn serve(self, window: &Window) -> Infallible {
        let desk = self.0;
        let news = async move {
            loop {
                if let Some(news) = window.idle(self.said()).await.and_then(|said| said.news(None)) {
                    window.tell(&news, put_nfc_news);
                }
            }
        };
        let mut port = self;
        match select3(window.watch(&mut |act| desk.acts(act)), serve(window, &mut port), news).await {
            Either3::First(never) | Either3::Second(never) | Either3::Third(never) => never,
        }
    }

    /// What the app hears next.
    pub fn said(self) -> impl Future<Output = Said> {
        let Self(desk) = self;
        desk.signs.next(move || desk.signs.take(desk.is_locked()))
    }

    /// Until the app wants nothing more of this, and the radio is off then.
    pub async fn work(self, near: &mut impl Reach) {
        let Self(desk) = self;
        while let Some((number, job)) = desk.job(Self::CAN) {
            // What is not to be done any more does nothing more, so it is asked last.
            if let Either::Second(Err(_)) = select(desk.changed(number), self.go_on(near, job)).await {
                // The chip does not do it any more.
                desk.lose(Refusal::Broken);
            }
        }
    }

    async fn go_on(self, near: &mut impl Reach, job: Job) -> Result<Infallible, NearFault> {
        let Self(desk) = self;
        if let Job::Watch = job {
            return Err(near.watch(&mut |is_there| _ = desk.signs.tell(Sign::Field(is_there))).await);
        }
        let mut field = near.field();
        if let Job::Hold = job {
            field.on(Technology::A).await?;
            return pending().await;
        }
        loop {
            let say = poll_fn(|cx| desk.poll_step(cx)).await;
            let mut single = Single { say, came: Came::Silence, frame: Frame::new(), was_given: false };
            field.talk(&mut single).await?;
            desk.came(single.came, single.frame);
        }
    }
}

impl Drivers for Reads<'_> {
    const CAN: Can = Can::NFC_READS.or(Can::NFC_ASKS);

    async fn stop(&mut self, part: Part) {
        self.0.stops(part);
    }

    async fn keep_sending(&mut self, part: Part) -> Result<(), Refusal> {
        self.0.keeps(part)
    }

    async fn nfc(&mut self, request: NfcRequest<'_>) -> Result<(), Refusal> {
        match request {
            NfcRequest::Look => self.0.listen(Listens::Cards),
            NfcRequest::WatchField => self.0.listen(Listens::Field),
            NfcRequest::BeReader => self.0.begin(Does::Reads),
            NfcRequest::HoldField => self.0.begin(Does::Holds),
            _ => Err(Refusal::NotPossible),
        }
    }

    async fn nfc_step(&mut self, step: Step<'_>, into: &mut Frame) -> Result<Came, Refusal> {
        let mail = match step {
            Step::Send(send) => Mail::Say(Say {
                technology: send.technology,
                frame: send.frame.clone(),
                gap: send.gap,
                listen: send.listen,
            }),
            Step::Reset(time) => Mail::TurnOff(time),
            Step::Wait(_) | Step::Over => return Ok(Came::Silence),
        };
        let (came, frame) = self.0.step(mail).await?;
        into.clone_from(&frame);
        Ok(came)
    }
}

/// One step of the reader that the app is.
struct Single {
    say: Mail,
    came: Came,
    frame: Frame,
    was_given: bool,
}

impl Reader for Single {
    fn next(&mut self) -> Step<'_> {
        if mem::replace(&mut self.was_given, true) {
            return Step::Over;
        }
        match &self.say {
            Mail::Say(Say { technology, frame, gap, listen }) => {
                Step::Send(Send { technology: *technology, frame, gap: *gap, listen: *listen })
            }
            Mail::TurnOff(time) => Step::Reset(*time),
            _ => Step::Over,
        }
    }

    fn heard(&mut self, heard: Heard<'_>) {
        self.came = Came::of(heard, &mut self.frame);
    }
}
