// SPDX-License-Identifier: GPL-3.0-only

//! In the place of `src/platform/drivers.rs`: everything is possible, so the host reads every call of an app. What the
//! drivers do then is in `apps.rs`, because nothing says yet which of them gets which call.

use core::future::{Future, ready};

use oxiflipper_calls::{Computer, KeyUse, NfcRequest, OnAir, OnBluetooth, RfidUse, WireUse, Wired, Writer};
use oxiflipper_kit::{
    Came, Layer, Part, Refusal,
    nfc::{Frame, Step},
};
use oxiflipper_sandbox::Drivers;

use crate::handed;

#[derive(Clone, Copy)]
pub struct AppDrivers;

type Done = Result<(), Refusal>;

impl Drivers for AppDrivers {
    fn stop(&mut self, _: Part) -> impl Future<Output = ()> {
        ready(handed())
    }

    fn keep_sending(&mut self, _: Part) -> impl Future<Output = Done> {
        ready(handed())
    }

    fn air(&mut self, _: OnAir<'_>, _: &mut Writer<'_>) -> impl Future<Output = Done> {
        ready(handed())
    }

    fn nfc(&mut self, _: NfcRequest<'_>) -> impl Future<Output = Done> {
        ready(handed())
    }

    fn nfc_exchange(&mut self, _: Layer, _: &[u8], _: &mut [u8]) -> impl Future<Output = Result<usize, Refusal>> {
        ready(handed())
    }

    fn nfc_step(&mut self, _: Step<'_>, _: &mut Frame) -> impl Future<Output = Result<Came, Refusal>> {
        ready(handed())
    }

    fn rfid(&mut self, _: RfidUse<'_>) -> impl Future<Output = Done> {
        ready(handed())
    }

    fn contact_key(&mut self, _: KeyUse<'_>) -> impl Future<Output = Done> {
        ready(handed())
    }

    fn wired(&mut self, _: Wired<'_>, _: &mut Writer<'_>) -> impl Future<Output = Done> {
        ready(handed())
    }

    fn one_wire(&mut self, _: WireUse<'_>, _: &mut Writer<'_>) -> impl Future<Output = Done> {
        ready(handed())
    }

    fn computer(&mut self, _: Computer<'_>, _: &mut Writer<'_>) -> impl Future<Output = Done> {
        ready(handed())
    }

    fn bluetooth(&mut self, _: OnBluetooth<'_>, _: &mut Writer<'_>) -> impl Future<Output = Done> {
        ready(handed())
    }
}
