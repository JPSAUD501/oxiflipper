// SPDX-License-Identifier: GPL-3.0-only

//! What the device does as a whole, between the drivers and the screens. Each file is the one owner of something, and says
//! who may have it, and when.

#[expect(dead_code, reason = "whoever has the shell makes no turn of the programs yet")]
pub mod answers;
#[expect(dead_code, reason = "nothing opens an app yet")]
pub mod app;
#[expect(dead_code, reason = "whoever starts the tasks claims the cable for nothing yet")]
pub mod at_cable;
#[expect(dead_code, reason = "no area that is open turns it on or off")]
pub mod beacon;
pub mod cable;
pub mod card;
pub mod chosen;
pub mod comfort;
#[expect(dead_code, reason = "whoever starts the tasks does not run it yet")]
pub mod commands;
pub mod condition;
#[expect(dead_code, reason = "whoever starts the tasks does not run it yet")]
pub mod console;
pub mod drivers;
pub mod ending;
#[expect(dead_code, reason = "nobody opens home yet")]
pub mod factory_keys;
#[expect(dead_code, reason = "the shell does not apply the settings yet")]
pub mod guise;
#[expect(dead_code, reason = "nobody opens home yet")]
pub mod home;
pub mod jobs;
#[expect(dead_code, reason = "whoever has the shell makes no turn of it yet")]
pub mod link;
#[expect(dead_code, reason = "nothing starts it yet")]
pub mod lock;
pub mod minutes;
#[expect(dead_code, reason = "nobody lets their screens come yet")]
pub mod notices;
pub mod plug;
pub mod presence;
pub mod region;
#[expect(dead_code, reason = "no area that is open takes the radio")]
pub mod roles;
pub mod rooms;
#[expect(dead_code, reason = "nobody does the works of the areas and no command yet")]
pub mod sets;
pub mod settings;
pub mod theme;
pub mod trash;
