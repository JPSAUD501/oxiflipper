// SPDX-License-Identifier: GPL-3.0-only

//! The conversations with a contact key, over the calls that an app has for it.

use oxiflipper_kit::{
    ContactKeys, Missing, Refusal, WireTalk,
    ibutton::{Act, Answer, Job, Op, Step},
};

/// Goes on with it from its first step while there is a reason to, and gives what came out. None is that it stopped
/// before the end.
pub(crate) fn run<J: Job>(
    keys: &mut dyn ContactKeys,
    job: &mut J,
    mut goes_on: impl FnMut(&J) -> bool,
) -> Result<Option<J::Outcome>, Refusal> {
    let mut step = job.begin();
    loop {
        match step {
            Step::Done(outcome) => return Ok(Some(outcome)),
            Step::Do(_) if !goes_on(job) => return Ok(None),
            Step::Do(op) => step = job.go_on(ask(keys, op)?),
        }
    }
}

fn ask(keys: &mut dyn ContactKeys, Op { act, speed, pause }: Op) -> Result<Answer, Refusal> {
    let how = WireTalk { speed, has_reset: act == Act::Reset, pause };
    match act {
        Act::Reset => match keys.talk(how, &[], &mut []) {
            Ok(()) => Ok(Answer::Present(true)),
            Err(Refusal::Missing(Missing::Chip)) => Ok(Answer::Present(false)),
            Err(Refusal::Damaged) => Ok(Answer::Held),
            Err(refusal) => Err(refusal),
        },
        Act::Write(byte) => keys.talk(how, &[byte], &mut []).map(|()| Answer::Nothing),
        Act::Read => {
            let mut byte = [0];
            keys.talk(WireTalk { pause: 0, ..how }, &[], &mut byte)?;
            rest(keys, how)?;
            Ok(Answer::Byte(byte[0]))
        }
        Act::WriteBit(bit) => {
            keys.bit(bit, speed)?;
            rest(keys, how)?;
            Ok(Answer::Nothing)
        }
        Act::ReadBit => {
            let bit = keys.bit(true, speed)?;
            rest(keys, how)?;
            Ok(Answer::Bit(bit))
        }
    }
}

/// The wire is left alone for a while, as a key wants it that writes to itself.
fn rest(keys: &mut dyn ContactKeys, how: WireTalk) -> Result<(), Refusal> {
    if how.pause == 0 { Ok(()) } else { keys.talk(WireTalk { has_reset: false, ..how }, &[], &mut []) }
}
