// SPDX-License-Identifier: GPL-3.0-only

//! The key to log in, on the cable of the device, with its chip and its card.

use oxiflipper_app::Tell;
use oxiflipper_area_login::{Found, Work, job};
use oxiflipper_firmware_modules::LoginChip;
use oxiflipper_ports::{Asking, Clock, Files, KeyDesk, Keys, Permit, Random, Stop};
use oxiflipper_protocol::oxi::ProblemCode;

use crate::{
    arena::Arena,
    platform::cable::Users,
    ports::{
        curve::Curve,
        key_cable::{KeyCable, LoginKey, packets},
    },
};

/// What it has for good.
pub struct Login {
    pub users: &'static Users,
    pub key: &'static LoginKey,
    pub arena: &'static Arena,
    /// Only for this job, which is one at a time.
    pub keys: &'static KeyDesk,
    pub numbers: &'static dyn Random,
    pub asking: &'static Asking,
}

impl Login {
    /// Does one work. What it found is told, and a problem is only what came before the job could begin.
    pub async fn work(
        &self,
        work: Work,
        permit: Option<&impl Permit>,
        files: Files<'_>,
        clock: &dyn Clock,
        stop: &Stop,
        tell: &Tell<'_, Found>,
    ) -> Result<(), ProblemCode> {
        let mut hid = packets(self.arena).ok_or(ProblemCode::Failed)?;
        let mut curve = Curve::new(self.arena).ok_or(ProblemCode::Failed)?;
        let mut chip = LoginChip { keys: Keys::new(self.keys), random: self.numbers, clock, curve: &mut curve };
        match work {
            Work::Serve { insists } => {
                let mut cable = KeyCable::new(self.users, self.key, self.key);
                let parts =
                    job::Parts { cable: &mut cable, files, chip: &mut chip, clock, hid: &mut hid, asking: self.asking };
                job::serve(parts, insists, stop, tell).await;
            }
            Work::Make { start } => {
                let permit = permit.ok_or(ProblemCode::Refused)?;
                job::make(files, &mut chip, clock, hid.room(), start, permit, tell).await;
            }
        }
        Ok(())
    }
}
