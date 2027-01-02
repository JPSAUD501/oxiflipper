// SPDX-License-Identifier: GPL-3.0-only

//! Only the charger knows if a cable is in. This tells the owner of the cable, and has the charger asked when somebody who
//! uses it has a doubt.

use embassy_futures::select::{Either, select};

use super::cable::Users;
use crate::power;

#[embassy_executor::task(embassy_executor = oxiflipper_firmware_lasting)]
pub async fn run(users: &'static Users) {
    let mut is_in = None;
    loop {
        match select(power::may_have_cable(is_in), users.doubted()).await {
            Either::First(now) => {
                users.plugged(now);
                is_in = Some(now);
            }
            Either::Second(()) => power::look_again(),
        }
    }
}
