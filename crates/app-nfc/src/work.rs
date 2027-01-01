// SPDX-License-Identifier: GPL-3.0-only

use core::{
    convert::Infallible,
    future::{pending, poll_fn},
    mem,
};

use embassy_futures::select::{Either, select};
use oxiflipper_kit::{
    Came, Refusal,
    nfc::{Frame, Heard, Reader, Send, Step, Technology},
};
use oxiflipper_ports::{Field as _, NearFault, Permit, Reach};

use crate::{
    Desk,
    desk::{Job, Mail, Say},
    shared::{Acting, Sign},
};

/// What says that a key began it. The desk lets nothing get here without one, and this is made nowhere else.
struct ByKey;

impl Permit for ByKey {}

impl Desk {
    /// Until the app wants nothing more of the radio, which is off then.
    pub async fn work(&self, near: &mut impl Reach) {
        while let Some((number, job)) = self.job() {
            // What is not to be done any more does nothing more, so it is asked last.
            if let Either::Second(Err(_)) = select(self.changed(number), self.go_on(near, job)).await {
                // The chip does not do it any more.
                self.lose(Refusal::Broken);
            }
        }
    }

    async fn go_on(&self, near: &mut impl Reach, job: Job) -> Result<Infallible, NearFault> {
        let shared = &self.shared;
        match job {
            Job::Watch => Err(near.watch(&mut |is_there| shared.tell(Sign::Field(is_there), None)).await),
            Job::Act(front) => Err(near.act(&ByKey, &front, &mut Acting::new(shared)).await),
            Job::Hold => {
                let mut field = near.field();
                field.on(Technology::A).await?;
                pending().await
            }
            Job::Steps => {
                let mut field = near.field();
                loop {
                    let say = poll_fn(|cx| self.poll_step(cx)).await;
                    let mut single = Single { say, came: Came::Silence, frame: Frame::new(), was_given: false };
                    field.talk(&mut single).await?;
                    self.came(single.came, single.frame);
                }
            }
        }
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
