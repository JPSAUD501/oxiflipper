// SPDX-License-Identifier: GPL-3.0-only

//! The job of a chat. No screen has one, so it is here and in no area.

use oxiflipper_chat::Around;
use oxiflipper_design::Signal;
use oxiflipper_ports::{Antenna, Clock, Limits, Packets, Person, Radio, Sign};
use oxiflipper_protocol::oxi::ProblemCode;
use oxiflipper_ui::Ending;

use crate::{Doing, Station};

/// Talks with others on a frequency until it is stopped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Talk {
    pub(crate) hertz: u32,
    pub(crate) from: Antenna,
    pub(crate) limits: Limits,
}

/// Each new message that somebody else sent.
struct Notices<'s>(&'s Station);

impl Person for Notices<'_> {
    fn signal(&self, _: Signal) {
        self.0.notice();
    }

    fn own(&self, _: Sign) {}

    fn quiet(&self) {}
}

impl Doing<'_, Talk> {
    pub async fn run<R: Radio + Packets>(&self, radio: &mut R, clock: &dyn Clock) {
        self.go(clock, || async {
            let Some(permit) = self.permit() else { return Ending::Failed(ProblemCode::Refused) };
            let Talk { hertz, from, limits } = self.work;
            if radio.may_send(hertz, limits).is_err() {
                return Ending::Failed(ProblemCode::Region);
            }
            let station = self.station();
            let around = Around { clock, person: &Notices(station), permit, limits, stop: self.stop() };
            match station.chat.run(radio, hertz, from, around).await {
                Ok(()) => Ending::Done,
                Err(_) => Ending::Failed(ProblemCode::Failed),
            }
        })
        .await;
    }
}
