// SPDX-License-Identifier: GPL-3.0-only

#![cfg(any(not(feature = "code"), feature = "connection"))]

pub use oxiflipper_area_connection::Connection;
use oxiflipper_area_connection::{self as connection, Found};
use oxiflipper_ports::{Clock, Links, Permit};
use oxiflipper_ui::Ending;

use crate::Job;

pub struct ConnectionPorts<'p> {
    /// Who is let in is kept beside the links themselves, in the flash.
    pub links: &'p dyn Links,
    pub clock: &'p dyn Clock,
}

pub(crate) async fn work(job: Job<'_, Connection>) -> Ending {
    let ConnectionPorts { links, clock } = job.ports;
    let permit = job.permit.map(|permit| permit as &dyn Permit);
    let found = async |found: Found| job.tell.fact(found).await;
    job.stop.race(|| connection::work(job.work, permit, links, clock, found)).await.unwrap_or(Ending::Stopped)
}
