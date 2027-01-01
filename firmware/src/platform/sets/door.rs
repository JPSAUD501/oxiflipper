// SPDX-License-Identifier: GPL-3.0-only

//! A reader of doors, which has two wires of the header and the contact of the bench.

use core::marker::PhantomData;

use oxiflipper_ports::Stop;

use super::{Done, Header, Lacks, OnHeader, Sets, WithHeader};
use crate::{
    header::{edges::News, owner::Brings},
    ports::reader::DoorPort,
};

pub async fn drive(sets: Sets, stop: &Stop, does: WithHeader<'_>) -> Done {
    let mut bench = stop.race(|| sets.shared.bench.take()).await.map_err(|_| Lacks::Turn)?;
    let news = News::new();
    // SAFETY: it is dropped with this, before the news.
    let mut reader = unsafe { DoorPort::new(Some(Brings::bench(&mut bench)), &news) };
    let does = does(Header { driver: OnHeader::Reader(&mut reader), longer: PhantomData }).ok_or(Lacks::Room)?;
    Ok(does.await)
}
