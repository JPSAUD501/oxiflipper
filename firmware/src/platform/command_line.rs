// SPDX-License-Identifier: GPL-3.0-only

//! Only the interface knows whether the device is locked. This tells the owner of the cable, so that a computer finds no
//! command line meanwhile.

use super::cable::Users;
use crate::interface;

#[embassy_executor::task]
pub async fn run(users: &'static Users) {
    loop {
        users.close(!interface::opened().await);
    }
}
