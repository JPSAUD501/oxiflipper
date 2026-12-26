// SPDX-License-Identifier: GPL-3.0-only

//! Between the charger, which knows whether a cable is in, and whoever wants the cable.

use embassy_futures::select::{Either, select};

use super::cable::Users;
use crate::power;

#[embassy_executor::task]
pub async fn run(users: &'static Users) {
    let mut is_in = false;
    loop {
        match select(power::cable(!is_in), users.doubted()).await {
            Either::First(()) => {
                is_in = !is_in;
                users.plugged(is_in);
            }
            Either::Second(()) => power::look(),
        }
    }
}
