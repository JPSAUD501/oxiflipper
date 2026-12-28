// SPDX-License-Identifier: GPL-3.0-only

//! The job of a chat. No screen has one, so it is here and in no area.

use oxiflipper_chat::{Around, Chat};
use oxiflipper_design::Signal;
use oxiflipper_ports::{Antenna, Clock, Limits, Packets, Person, Radio, Sign, Stop};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::{Ending, Permit};

use crate::Turns;

/// Talks with others on a frequency until it is stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Talk {
    pub hertz: u32,
    pub from: Antenna,
    pub limits: Limits,
}

/// Each new message that somebody else sent.
struct Notices<'t>(&'t Turns);

impl Person for Notices<'_> {
    fn signal(&self, _: Signal) {
        self.0.notice();
    }

    fn own(&self, _: Sign) {}

    fn quiet(&self) {}
}

impl Talk {
    pub async fn run<R: Radio + Packets>(
        &self,
        chat: &Chat,
        turns: &Turns,
        radio: &mut R,
        permit: Option<&Permit>,
        stop: &Stop,
        clock: &dyn Clock,
    ) -> Ending {
        let Some(permit) = permit else { return Ending::Failed(ProblemCode::Refused) };
        let Self { hertz, from, limits } = *self;
        if radio.may_send(hertz, limits).is_err() {
            return Ending::Failed(ProblemCode::Region);
        }
        let around = Around { clock, person: &Notices(turns), permit, limits, stop };
        match chat.run(radio, hertz, from, around).await {
            Ok(()) => Ending::Done,
            Err(_) => Ending::Failed(ProblemCode::Failed),
        }
    }
}
