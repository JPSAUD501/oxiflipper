// SPDX-License-Identifier: GPL-3.0-only

use oxiflipper_hash::{Sha256, sha256};

pub fn call() {
    keep![Sha256::new, Sha256::default, Sha256::update, Sha256::finish, sha256];
}
