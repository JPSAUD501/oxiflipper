// SPDX-License-Identifier: GPL-3.0-only

//! The radio for the app that is open. What the app may do is decided before this, in `crates/app-bluetooth`.

use core::task::{Context, Poll};

use oxiflipper_app_bluetooth::{AppBluetooth, Link, PIECE, Radio, Who};
use oxiflipper_bluetooth::{Beacon, Size};
use oxiflipper_hid::{Lamps, Report};
use oxiflipper_kit::{By, Refusal};
use oxiflipper_ports::Silent;
use oxiflipper_second_core::{AppFolder, AppUse, BeaconOf, Head, Layout};

use crate::{
    bluetooth::{Bluetooth, State},
    platform::roles::{Hold, Roles, Standing},
};

pub struct RadioOfApp<'r> {
    roles: &'r Roles,
    /// As the person reads it.
    name: &'r str,
    hold: Option<Hold<'r>>,
}

/// Bluetooth for an app, from when it opens until this is dropped, which ends all that it did.
pub const fn open<'r>(roles: &'r Roles, who: Who<'r>) -> AppBluetooth<'r, RadioOfApp<'r>> {
    AppBluetooth::new(RadioOfApp { roles, name: who.name, hold: None }, who)
}

impl RadioOfApp<'_> {
    const fn bluetooth(&self) -> &'static Bluetooth {
        self.roles.bluetooth()
    }
}

impl Radio for RadioOfApp<'_> {
    fn begin(&mut self, app: AppUse, layout: &Layout) -> Result<(), Refusal> {
        if matches!(self.bluetooth().now(), State::Broken(_)) {
            return Err(Refusal::NotPossible);
        }
        self.end();
        let hold = self.roles.take_for_app(self.name, app, layout).ok_or(Refusal::NotPossible)?;
        self.hold = Some(hold.map_err(|_| Refusal::InUse(By::Other))?);
        Ok(())
    }

    fn end(&mut self) {
        self.hold = None;
    }

    fn link(&self) -> Link {
        match self.hold.as_ref().map_or(Standing::Lost, Hold::standing) {
            Standing::Waits | Standing::Has(State::Starting) => Link::Waits,
            // It began, and rests all the same.
            Standing::Has(State::Resting) => Link::Impossible,
            Standing::Has(State::Paired(_)) => Link::There(self.bluetooth().sessions()),
            Standing::Has(State::Alone(_) | State::Connected(_) | State::ShowsCode(..) | State::ComparesCodes(..)) => {
                Link::Nobody
            }
            Standing::Has(State::Broken(_)) => Link::NoStack,
            Standing::Lost => Link::Taken,
        }
    }

    fn poll_link(&mut self, cx: &mut Context<'_>, known: Link) -> Poll<Link> {
        self.roles.wake_me(cx);
        let link = self.link();
        if link == known { Poll::Pending } else { Poll::Ready(link) }
    }

    fn forget(&mut self, folder: AppFolder) -> bool {
        self.roles.forget_app(folder)
    }

    fn set_beacon(&mut self, beacon: Option<Beacon>) {
        self.roles.set_beacon(BeaconOf::App, beacon);
    }

    fn silent(&self) -> Option<Silent> {
        self.roles.silent(BeaconOf::App)
    }

    fn poll_silent(&mut self, cx: &mut Context<'_>, known: Option<Silent>) -> Poll<Option<Silent>> {
        self.roles.poll_silent(cx, BeaconOf::App, known)
    }

    fn report(&mut self, report: Report) -> bool {
        self.bluetooth().try_report(report)
    }

    fn poll_reported(&mut self, cx: &mut Context<'_>) -> Poll<bool> {
        self.bluetooth().poll_reported(cx)
    }

    fn write(&mut self, bytes: &[u8]) -> usize {
        self.bluetooth().try_write(bytes)
    }

    fn size(&self, channel: u8) -> Option<Size> {
        self.bluetooth().size(channel)
    }

    fn set(&mut self, channel: u8, value: &[u8]) -> bool {
        self.bluetooth().try_set(channel, value)
    }

    fn poll_room(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        self.bluetooth().poll_room(cx)
    }

    fn poll_written(&mut self, cx: &mut Context<'_>, piece: &mut [u8; PIECE]) -> Poll<Head> {
        self.bluetooth().poll_written(cx, piece)
    }

    fn poll_lost(&mut self, cx: &mut Context<'_>) -> Poll<u16> {
        self.bluetooth().poll_lost(cx)
    }

    fn poll_lamps(&mut self, cx: &mut Context<'_>) -> Poll<Lamps> {
        self.bluetooth().poll_news(cx, |said| said.lamps.take())
    }
}
