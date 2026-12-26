// SPDX-License-Identifier: GPL-3.0-only

//! Does what is asked of the keys that nobody can read.

use embassy_time::{Duration, Instant, Timer};
use oxiflipper_ports::{Block, How, KeyDesk, NoCipher};

use crate::{
    second_core::{Fault, SecondCore},
    secrets::Secrets,
};

/// The second core is off for a moment when the device starts and when Bluetooth changes its role. Upstream gives it a
/// second to start.
const ON_WITHIN: Duration = Duration::from_secs(2);
const LOOK_EVERY: Duration = Duration::from_millis(20);

#[embassy_executor::task]
pub async fn run(desk: &'static KeyDesk, secrets: &'static Secrets, core: &'static SecondCore) -> ! {
    loop {
        let mut question = desk.next().await;
        let how = question.how;
        let answer = work(how, question.blocks(), secrets, core).await;
        desk.answer(answer.map(|()| question));
    }
}

/// It can be dropped where it waits, and then the blocks are of no use.
pub async fn work(how: How, blocks: &mut [Block], secrets: &Secrets, core: &SecondCore) -> Result<(), NoCipher> {
    let end = Instant::now() + ON_WITHIN;
    let mut cipher = loop {
        match secrets.open(core, how.slot, how.direction, &how.start).await {
            Ok(cipher) => break cipher,
            Err(Fault::Off) if Instant::now() < end => Timer::after(LOOK_EVERY).await,
            Err(Fault::Refused(_)) => return Err(NoCipher::NoKey),
            Err(fault) => {
                defmt::warn!("the keys are out of reach: {}", fault);
                return Err(NoCipher::Silent);
            }
        }
    };
    cipher.go_on(blocks);
    if let Err(fault) = cipher.close().await {
        // What was worked on is right, and the key leaves before the next one comes.
        defmt::warn!("a key stays in its place: {}", fault);
    }
    Ok(())
}
